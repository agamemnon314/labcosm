use super::World;
use crate::ids::StationId;
use crate::material::SampleLocation;
use crate::record::{CompletionRecord, SimLogEntry};
use crate::task::{TaskKind, TaskRecord, TaskStatus};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn tick_autonomous_stations(&mut self, now: SimTick) -> bool {
        let mut freed = false;
        let mut order: Vec<(StationId, usize)> = self
            .stations
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        order.sort_by_key(|(sid, _)| *sid);

        for (station_id, st_idx) in order {
            let Some(proc) = self.stations[st_idx].autonomous_process.as_mut() else {
                continue;
            };
            if now <= proc.auto_start_tick {
                continue;
            }
            proc.ticks_remaining = proc.ticks_remaining.saturating_sub(1);
            proc.ticks_spent = proc.ticks_spent.saturating_add(1);
            if proc.ticks_remaining > 0 {
                continue;
            }

            let done = self.stations[st_idx]
                .autonomous_process
                .take()
                .expect("autonomous_process checked Some");
            let st_name = self.stations[st_idx].name.clone();

            if let Some(sample_id) = done.sample_id {
                self.stations[st_idx].output_sample = Some(sample_id);
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::StationOutput { station_id };
                }

                let t_idx = self.tasks.iter().position(|t| t.id == done.task_id);
                let followup_opt = t_idx.and_then(|ti| match &self.tasks[ti].kind {
                    TaskKind::SampleProcess { followup, .. } => followup.clone(),
                    _ => None,
                });
                let cancel_req = t_idx.is_some_and(|ti| self.tasks[ti].cancel_requested);

                if !cancel_req && let Some(next_step) = followup_opt {
                    if let Some(ti) = t_idx {
                        self.tasks[ti].status = TaskStatus::Completed {
                            worker_id: done.started_by,
                            job_id: done.setup_job_id,
                            completed_tick: now,
                        };
                    }
                    if let Some(s_idx) = self.sample_idx(sample_id) {
                        self.samples[s_idx].completed_stations.push(station_id);
                        self.samples[s_idx].owner_task = None;
                    }
                    self.completions.push(CompletionRecord {
                        job_id: done.setup_job_id,
                        task_id: Some(done.task_id),
                        worker_id: done.started_by,
                        station_id,
                        start_tick: done.task_start_tick,
                        completed_tick: now,
                        walk_ticks: done.walk_ticks,
                        duration_ticks: done.setup_ticks,
                        auto_ticks: done.total_auto_ticks,
                    });
                    // Step A completion unlocks exactly one downstream Step B task!
                    let next_task_id = self.ids.alloc_task_id();
                    self.tasks.push(TaskRecord {
                        id: next_task_id,
                        station_id: next_step.station_id,
                        kind: TaskKind::SampleProcess {
                            sample_id,
                            load_ticks: next_step.load_ticks,
                            auto_ticks: next_step.auto_ticks,
                            unload_ticks: next_step.unload_ticks,
                            reagent_cost: next_step.reagent_cost,
                            source_station: Some(station_id),
                            followup: None,
                        },
                        assigned_worker: None,
                        auto_claim: true,
                        status: TaskStatus::Pending,
                        created_tick: now,
                        cancel_requested: false,
                        parent_task_id: Some(done.task_id),
                    });
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "step_unlocked".to_owned(),
                        message: format!(
                            "[{task}] {st_name}({station_id}) 工序完成（{sample_id} 滞留输出位），已解锁下游工序 [{next_task_id}] -> {next_st}",
                            task = done.task_id,
                            next_st = next_step.station_id
                        ),
                    });
                    freed = true;
                } else {
                    if let Some(ti) = t_idx {
                        if cancel_req {
                            self.tasks[ti].status = TaskStatus::Cancelling {
                                stage: "等待卸载并归位样品".to_owned(),
                            };
                        } else {
                            self.tasks[ti].status = TaskStatus::AwaitingUnload {
                                station_id,
                                sample_id,
                                ready_tick: now,
                            };
                        }
                    }
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "sample_ready".to_owned(),
                        message: format!(
                            "[{}] {st_name} 运行结束，{sample_id} 停留输出位等待取回（设备保持占位）",
                            done.task_id
                        ),
                    });
                    freed = true;
                }
                continue;
            }

            // Sampleless S6 autonomous process completes and immediately releases station
            if let Some(task) = self.tasks.iter_mut().find(|t| t.id == done.task_id) {
                task.status = TaskStatus::Completed {
                    worker_id: done.started_by,
                    job_id: done.setup_job_id,
                    completed_tick: now,
                };
            }
            self.completions.push(CompletionRecord {
                job_id: done.setup_job_id,
                task_id: Some(done.task_id),
                worker_id: done.started_by,
                station_id,
                start_tick: done.task_start_tick,
                completed_tick: now,
                walk_ticks: done.walk_ticks,
                duration_ticks: done.setup_ticks,
                auto_ticks: done.total_auto_ticks,
            });
            self.logs.push(SimLogEntry {
                tick: now,
                kind: "auto_complete".to_owned(),
                message: format!(
                    "[{}] {st_name} 自动运行完成并释放（{}->{} tick）",
                    done.task_id, done.auto_start_tick, now
                ),
            });
            freed = true;
        }
        freed
    }
}
