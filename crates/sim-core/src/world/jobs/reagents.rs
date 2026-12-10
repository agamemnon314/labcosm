use super::World;
use crate::ids::{JobId, StationId, TaskId};
use crate::job::{
    Job, JobDriver, JobKind, JobLease, TOIL_CONSUME_REAGENT, TOIL_GOTO_REAGENT,
    TOIL_PICKUP_REAGENT, Toil, ToilAction, ToilCompleteMode,
};
use crate::task::ReagentAmount;
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn task_consumes_and_produces(
        &self,
        task_id: Option<TaskId>,
    ) -> (Vec<ReagentAmount>, Vec<ReagentAmount>) {
        let Some(tid) = task_id else {
            return (Vec::new(), Vec::new());
        };
        let Some(node) = self.wf().and_then(|wf| wf.tasks.find_node(tid)) else {
            return (Vec::new(), Vec::new());
        };
        match node {
            crate::task::TaskNode::Atomic { spec, .. } => (
                spec.material.consumes.clone(),
                spec.material.produces.clone(),
            ),
            crate::task::TaskNode::Composite { .. } => (Vec::new(), Vec::new()),
        }
    }

    pub(super) fn reserve_job_reagents(
        &mut self,
        consumes: &[ReagentAmount],
    ) -> Vec<ReagentAmount> {
        let mut reserved = Vec::new();
        for item in consumes {
            if item.amount == 0 {
                continue;
            }
            let ledger = self
                .reagents
                .get_mut(&item.reagent_id)
                .expect("verified typed reagent ledger");
            ledger
                .try_reserve(item.amount)
                .expect("verified reservable reagent");
            reserved.push(*item);
        }
        reserved
    }

    pub(super) fn append_reagent_pickup_toils(
        &self,
        toils: &mut Vec<Toil>,
        target_station: Option<StationId>,
        consumes: &[ReagentAmount],
    ) {
        for item in consumes {
            if item.amount == 0 {
                continue;
            }
            let r_pos = self.reagents[&item.reagent_id].interaction_pos;
            toils.push(Toil {
                debug_name: TOIL_GOTO_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station,
                target_pos: Some(r_pos),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_PICKUP_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station,
                target_pos: Some(r_pos),
                action: ToilAction::PickupReagent {
                    reagent_id: item.reagent_id,
                    amount: item.amount,
                },
            });
        }
    }

    pub(super) fn append_reagent_consume_toils(
        &self,
        toils: &mut Vec<Toil>,
        target_station: Option<StationId>,
        work_pos: Option<crate::GridPos>,
        consumes: &[ReagentAmount],
    ) {
        for item in consumes {
            if item.amount == 0 {
                continue;
            }
            toils.push(Toil {
                debug_name: TOIL_CONSUME_REAGENT.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station,
                target_pos: work_pos,
                action: ToilAction::ConsumeReagent {
                    reagent_id: item.reagent_id,
                    amount: item.amount,
                },
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn launch_station_reagent_delay_job(
        &mut self,
        w_idx: usize,
        station_id: StationId,
        st_name: &str,
        st_inter: crate::GridPos,
        task_id: Option<TaskId>,
        kind: JobKind,
        work_toil_name: &str,
        work_ticks: u64,
        extra_auto: u64,
        consumes: &[ReagentAmount],
        now: SimTick,
    ) -> (JobId, SimTick) {
        let worker_id = self.workers[w_idx].id;
        let worker_name = self.workers[w_idx].name.clone();
        let job_id = self.ids.alloc_job_id();
        let reserved = self
            .reservations
            .reserve(station_id, worker_id, job_id, None, now);
        debug_assert!(reserved, "launch_station_reagent_delay_job station busy");

        let reserved_reagents = self.reserve_job_reagents(consumes);
        let attention_permille = self.task_attention_permille(task_id);
        let mut toils = Vec::new();
        self.append_reagent_pickup_toils(&mut toils, Some(station_id), consumes);
        toils.push(Toil {
            debug_name: crate::job::TOIL_GOTO_INTERACTION.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: Some(station_id),
            target_pos: Some(st_inter),
            action: ToilAction::None,
        });
        // Reagent-only setup physically consumes its charge as preparation begins.
        // A failed later start retains that cost. Sample loading consumes on commit.
        self.append_reagent_consume_toils(&mut toils, Some(station_id), Some(st_inter), consumes);
        toils.push(Toil {
            debug_name: work_toil_name.to_owned(),
            complete_mode: ToilCompleteMode::Delay,
            default_duration: work_ticks,
            target_station: Some(station_id),
            target_pos: Some(st_inter),
            action: ToilAction::None,
        });
        let job = Job {
            environment_impact: self.admitted_impact(task_id, Some(station_id)),
            equipment_mode: None,
            id: job_id,
            kind,
            target_station: Some(station_id),
            walk_ticks: 0,
            duration_ticks: work_ticks,
            start_tick: now,
            lease: JobLease {
                batch_members: Vec::new(),
                station: Some(station_id),
                samples: Vec::new(),
                reserved_reagents,
                attention_permille,
            },
        };
        if let Some(tid) = task_id {
            self.wf_bind_job_tasks(job_id, vec![tid]);
        }
        let driver = JobDriver::start(&job, toils);
        self.workers[w_idx].cur_job = Some(job);
        self.workers[w_idx].cur_driver = Some(driver);
        let task_prefix = task_id.map_or_else(String::new, |tid| format!("[{tid}] "));
        self.logs.record(
            now,
            "job_start",
            format!("{task_prefix}{worker_name}({worker_id}) 取料并前往 {st_name}（{job_id}）"),
        );
        if let Some(cond) = self.settle_workflow_launch_toils(w_idx, now) {
            self.cleanup_current_job(w_idx, cond, now);
        }
        (
            job_id,
            SimTick(now.0.saturating_add(work_ticks).saturating_add(extra_auto)),
        )
    }

    pub(in crate::world) fn commit_task_produces(&mut self, task_id: Option<TaskId>, now: SimTick) {
        let (_, produces) = self.task_consumes_and_produces(task_id);
        for item in produces {
            if item.amount == 0 {
                continue;
            }
            let ledger = self
                .reagents
                .get_mut(&item.reagent_id)
                .expect("verified output reagent ledger");
            ledger
                .try_produce(item.amount)
                .expect("reagent produce conservation");
            let name = ledger.name.clone();
            let in_stock = ledger.in_stock;
            self.logs.record(
                now,
                "reagent_produced",
                format!(
                    "[{tid}] 产出 +{amt} 份 {name}（{}，现库存 {in_stock}）",
                    item.reagent_id,
                    tid = task_id.expect("produce requires task_id"),
                    amt = item.amount
                ),
            );
        }
    }
}
