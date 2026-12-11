pub(super) mod claim;
mod coop;
mod coop_pick;
pub(super) mod grant;
pub(super) mod refresh;
mod sample;
mod unified;
mod unified_collect;
pub(super) mod unload;

use super::{UnattendedUnboundRun, World};
use crate::ids::{JobId, SkillMask, TaskId, WorkerId};
use crate::station::{ProcessRun, ProcessStage};
use crate::task::precedence::{GateOutcome, eval_resume_gates, eval_start_gates};
use crate::task::{TaskNode, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn arbitrate_work(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        if !self.has_workflow() || self.expect_wf().tasks.iter_nodes().next().is_none() {
            return Vec::new();
        }
        self.sweep_expired_pending_tasks(now);
        self.expect_wf_mut().tasks.refresh_ready_set(now);
        let mut granted = self.grant_station_requests(now);
        self.dispatch_cancelling_unloads(now);
        self.dispatch_unattended_tasks(now);
        granted.extend(self.dispatch_unified_candidates(now));
        let added = self.refresh_worker_requests(now);
        if added {
            granted.extend(self.grant_station_requests(now));
        }
        self.expect_wf_mut().tasks.refresh_ready_set(now);
        granted
    }

    pub(in crate::world) fn sweep_expired_pending_tasks(&mut self, now: SimTick) {
        let candidates = self.expect_wf_mut().tasks.expirable_candidates();
        let mut expired: Vec<(usize, TaskId, TaskId, crate::task::PrecedenceKind)> = Vec::new();
        for (idx, task_id) in candidates {
            let outcome = match self.expect_wf().tasks.get(idx) {
                TaskNode::Atomic {
                    status: TaskStatus::Pending,
                    ..
                } => eval_start_gates(&self.expect_wf().tasks, task_id, now),
                TaskNode::Atomic {
                    spec,
                    status: TaskStatus::Suspended { .. },
                    work_progress_ticks,
                    ..
                } => {
                    let rem = self
                        .resume_work_duration(
                            task_id,
                            spec.time.work_ticks.saturating_sub(*work_progress_ticks),
                        )
                        .saturating_add(spec.time.auto_ticks)
                        .max(1);
                    eval_resume_gates(&self.expect_wf().tasks, task_id, rem, now)
                }
                _ => continue,
            };
            if let GateOutcome::HardExpired { predecessor, kind } = outcome {
                expired.push((idx, task_id, predecessor, kind));
            }
        }
        for (idx, task_id, predecessor, kind) in expired {
            self.expect_wf_mut().wait_queue.remove_by_task(task_id);
            self.expect_wf_mut()
                .tasks
                .mark_expired(idx, predecessor, kind, now);
            self.logs.record(
                now,
                "task_expired",
                format!(
                    "[{task_id}] 超过 {predecessor} ({}) 时间窗上限而失效",
                    kind.short_code()
                ),
            );
        }
    }

    fn dispatch_unattended_tasks(&mut self, now: SimTick) {
        let candidates: Vec<(usize, TaskId)> = self
            .expect_wf()
            .tasks
            .iter_nodes()
            .enumerate()
            .filter_map(|(idx, node)| match node {
                TaskNode::Atomic {
                    id,
                    spec,
                    auto_claim: true,
                    status: TaskStatus::Pending,
                    ..
                } if spec.personnel.worker_count == 0
                    && !spec
                        .primary_station_hint()
                        .is_some_and(|sid| self.is_batch_station(sid)) =>
                {
                    Some((idx, *id))
                }
                _ => None,
            })
            .collect();

        for (t_idx, task_id) in candidates {
            self.start_unattended_candidate(t_idx, task_id, now);
        }
    }

    fn start_unattended_candidate(&mut self, t_idx: usize, task_id: TaskId, now: SimTick) {
        let (spec, legacy_kind) = match self.expect_wf().tasks.get(t_idx) {
            TaskNode::Atomic {
                spec, legacy_kind, ..
            } => (spec.clone(), legacy_kind.clone()),
            TaskNode::Composite { .. } => return,
        };
        let probe_pos = self.workers[0].pos;
        let Ok((resolved_station, _)) = self.check_task_preconditions(
            None,
            probe_pos,
            SkillMask::NONE,
            1000,
            false,
            task_id,
            &spec,
            legacy_kind.as_ref(),
            now,
        ) else {
            return;
        };
        for item in &spec.material.consumes {
            if item.amount == 0 {
                continue;
            }
            let ledger = self
                .reagents
                .get_mut(&item.reagent_id)
                .expect("verified unattended reagent");
            let unit_cost = ledger.unit_cost_milli;
            ledger
                .try_consume_direct(item.amount)
                .expect("verified direct consume");
            self.expect_wf_mut()
                .tasks
                .record_material_cost(task_id, i64::from(item.amount).saturating_mul(unit_cost));
        }
        let products = self
            .admitted_finish(Some(task_id), resolved_station)
            .products;
        let impact = self.admitted_impact(Some(task_id), resolved_station);
        let total_ticks = spec.nominal_min_duration();
        let expected_end = SimTick(now.0.saturating_add(total_ticks));
        self.expect_wf_mut().tasks.mark_autonomous(
            t_idx,
            WorkerId(0),
            JobId(0),
            resolved_station,
            now,
            expected_end,
        );
        if let Some(st_idx) = resolved_station.and_then(|sid| self.station_idx(sid)) {
            self.start_unattended_station_process(
                task_id,
                st_idx,
                impact,
                total_ticks,
                products,
                now,
            );
        } else {
            self.expect_wf_mut()
                .unattended_unbound
                .push(UnattendedUnboundRun {
                    products,
                    environment_impact: impact,
                    work_pos: match spec.facility.target {
                        crate::FacilityTarget::Unbound { work_pos } => work_pos,
                        _ => None,
                    },
                    task_id,
                    started_tick: now,
                    ticks_remaining: total_ticks,
                    total_ticks,
                });
            self.logs.record(
                now,
                "unattended_start",
                format!("[{task_id}] 独立计时任务启动（{total_ticks}t）"),
            );
        }
    }

    fn start_unattended_station_process(
        &mut self,
        task_id: TaskId,
        st_idx: usize,
        impact: crate::EnvironmentImpact,
        total_ticks: u64,
        products: crate::material::DeclaredYield,
        now: SimTick,
    ) {
        let sid = self.stations[st_idx].id;
        let st_name = self.stations[st_idx].name.clone();
        let process_id = self.ids.alloc_process_id();
        let mode = self.admitted_mode(task_id, 0, total_ticks, 0);
        self.expect_wf_mut().process_bindings.insert(
            process_id,
            crate::world::workflow::ProcessTaskBinding {
                task_id,
                station_id: sid,
                worker_id: WorkerId(0),
                setup_job_id: JobId(0),
                task_start_tick: now,
                started_auto_tick: now,
                walk_ticks: 0,
                load_ticks: mode.load_ticks,
                auto_ticks: total_ticks,
                sample_id: None,
                completed_tick: None,
                settled: false,
            },
        );
        self.stations[st_idx].stage_load(
            ProcessRun {
                thermal: None,
                products,
                operation: None,
                environment_impact: impact,
                id: process_id,
                stage: ProcessStage::Loaded,
                mode,
                ticks_remaining: total_ticks,
                started_by: WorkerId(0),
                setup_job_id: JobId(0),
                auto_start_tick: now,
                walk_ticks: 0,
                sample_id: None,
            },
            now,
        );
        self.physical_events.push(
            now,
            crate::PhysicalEventKind::ProcessStarted {
                station: sid,
                process: process_id,
            },
        );
        self.logs.record(
            now,
            "unattended_start",
            format!("[{task_id}] 无人值守任务于 {st_name} 自动启动（{total_ticks}t）"),
        );
    }
}
