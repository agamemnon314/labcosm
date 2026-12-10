use super::World;
use super::physical_step::PhysicalStepOutcome;
use crate::ids::ReagentId;
use crate::job::{JobCondition, ToilAction, ToilCompleteMode};
use crate::material::Inventory;
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn execute_toil_action(
        &mut self,
        w_idx: usize,
        action: ToilAction,
        now: SimTick,
        out: &mut PhysicalStepOutcome,
    ) -> bool {
        let mut station_freed = false;
        let worker_id = self.workers[w_idx].id;
        match action {
            ToilAction::None | ToilAction::Maintain { .. } => {}
            ToilAction::PickupReagent { reagent_id, amount } => {
                let mut job = self.workers[w_idx].cur_job.take();
                Inventory::pickup_reagent_for(
                    self.reagents.get_mut(&reagent_id),
                    &mut self.workers[w_idx],
                    job.as_mut(),
                    reagent_id,
                    amount,
                );
                self.workers[w_idx].cur_job = job;
                self.logs.record(
                    now,
                    "pickup_reagent",
                    format!("{worker_id} 已领取 {amount} 份试剂进入随身携行量"),
                );
            }
            ToilAction::ReturnReagent { reagent_id, amount } => {
                Inventory::return_reagent_for(
                    self.reagents.get_mut(&reagent_id),
                    &mut self.workers[w_idx],
                    reagent_id,
                    amount,
                );
                self.logs.record(
                    now,
                    "return_reagent",
                    format!("{worker_id} 已安全退回 {amount} 份未投料试剂至库存"),
                );
            }
            ToilAction::ConsumeReagent { reagent_id, amount } => {
                self.commit_reagent_consumption(w_idx, reagent_id, amount, out);
                self.logs.record(
                    now,
                    "reagent_consumed",
                    format!("{worker_id} 投料消耗 {amount} 份 {reagent_id}"),
                );
            }
            ToilAction::PickupSample {
                sample_id,
                from_station_output,
            } => {
                station_freed = self.pickup_sample_toil(w_idx, sample_id, from_station_output, now);
            }
            ToilAction::StageSampleInStation {
                sample_id,
                station_id,
            } => {
                out.loaded_samples.push(sample_id);
                Inventory::load_into_station(&mut self.samples, sample_id, station_id);
            }
            ToilAction::LoadSampleAndStart {
                sample_id,
                station_id,
                reagent_id,
                consume_reagent,
            } => {
                out.loaded_samples.push(sample_id);
                Inventory::load_into_station(&mut self.samples, sample_id, station_id);
                if consume_reagent > 0 {
                    self.commit_reagent_consumption(w_idx, reagent_id, consume_reagent, out);
                    self.logs.record(
                        now,
                        "reagent_consumed",
                        format!("{worker_id} 向 {station_id} 投料消耗 {consume_reagent} 份试剂"),
                    );
                }
            }
            ToilAction::UnloadChamber {
                sample_id,
                station_id,
                process,
            } => {
                if process.is_some_and(|id| self.sample_process(sample_id) != Some(id)) {
                    return false;
                }
                self.unload_chamber(w_idx, station_id, sample_id, now, out);
                station_freed = true;
            }
            ToilAction::UnloadSampleFromOutput {
                sample_id,
                station_id,
            } => {
                self.unload_sample_from_output_toil(w_idx, sample_id, station_id, now);
                station_freed = true;
            }
            ToilAction::PlaceSampleHome { sample_id, slot_id } => {
                self.place_sample_toil(w_idx, sample_id, slot_id, now, out);
            }
        }
        station_freed
    }

    fn place_sample_toil(
        &mut self,
        w_idx: usize,
        sample_id: crate::SampleId,
        slot_id: crate::StorageSlotId,
        now: SimTick,
        out: &mut PhysicalStepOutcome,
    ) {
        let worker_id = self.workers[w_idx].id;
        Inventory::place_sample_home(&mut self.samples, sample_id, slot_id);
        self.physical_events.push(
            now,
            crate::PhysicalEventKind::SamplePlaced {
                sample: sample_id,
                slot: slot_id,
            },
        );
        if let Some(job) = self.workers[w_idx].cur_job.as_ref() {
            out.placements.push((sample_id, worker_id, job.id));
        }
    }

    fn pickup_sample_toil(
        &mut self,
        w_idx: usize,
        sample_id: crate::SampleId,
        from_station_output: Option<crate::StationId>,
        now: SimTick,
    ) -> bool {
        let worker_id = self.workers[w_idx].id;
        let cleared_station = from_station_output.filter(|&src_sid| {
            Inventory::output_samples_of(&self.samples, src_sid).contains(&sample_id)
        });
        Inventory::pickup_sample(&mut self.samples, sample_id, worker_id);
        self.physical_events.push(
            now,
            crate::PhysicalEventKind::SamplePickedUp {
                worker: worker_id,
                sample: sample_id,
                job: self.workers[w_idx].cur_job.as_ref().expect("pickup job").id,
            },
        );
        if let Some(src_sid) = cleared_station {
            self.logs.record(
                now,
                "station_output_cleared",
                format!("{worker_id} 从 {src_sid} 拿取 {sample_id}，{src_sid} 输出位释放"),
            );
        }
        cleared_station.is_some()
    }

    fn unload_sample_from_output_toil(
        &mut self,
        w_idx: usize,
        sample_id: crate::ids::SampleId,
        station_id: crate::ids::StationId,
        now: SimTick,
    ) {
        let worker_id = self.workers[w_idx].id;
        Inventory::unload_from_output(&mut self.samples, sample_id, station_id, worker_id);
        self.physical_events.push(
            now,
            crate::PhysicalEventKind::SampleUnloaded {
                job: self.workers[w_idx].cur_job.as_ref().expect("unload job").id,
                worker: worker_id,
                sample: sample_id,
            },
        );
        if let Some(job_id) = self.workers[w_idx].cur_job.as_ref().map(|j| j.id) {
            self.reservations.release_claimed_by(worker_id, job_id);
        }
        if let Some(job) = self.workers[w_idx].cur_job.as_mut() {
            job.lease.station = None;
        }
        self.logs.record(
            now,
            "sample_unloaded",
            format!("{worker_id} 已从 {station_id} 拿起完成样本 {sample_id}，设备已释放"),
        );
    }

    fn commit_reagent_consumption(
        &mut self,
        w_idx: usize,
        reagent_id: ReagentId,
        amount: u32,
        out: &mut PhysicalStepOutcome,
    ) {
        let job_id = self.workers[w_idx].cur_job.as_ref().map(|j| j.id);
        Inventory::consume_reagent_for(
            self.reagents.get_mut(&reagent_id),
            &mut self.workers[w_idx],
            reagent_id,
            amount,
        );
        if let Some(jid) = job_id {
            out.consumed_reagents.push((jid, reagent_id, amount));
        }
    }

    pub(in crate::world) fn settle_instant_and_zero_walk_toils(
        &mut self,
        w_idx: usize,
        now: SimTick,
    ) -> Option<JobCondition> {
        let mut out = PhysicalStepOutcome::default();
        self.settle_instant_and_zero_walk_toils_with(w_idx, now, &mut out)
    }

    pub(in crate::world) fn settle_instant_and_zero_walk_toils_with(
        &mut self,
        w_idx: usize,
        now: SimTick,
        out: &mut PhysicalStepOutcome,
    ) -> Option<JobCondition> {
        loop {
            let cur_toil = {
                let Some(driver) = self.workers[w_idx].cur_driver.as_ref() else {
                    return Some(JobCondition::Succeeded);
                };
                driver.cur_toil().cloned()
            };
            let Some(toil) = cur_toil else {
                return Some(JobCondition::Succeeded);
            };
            if self.should_hold_return(w_idx) {
                self.workers[w_idx]
                    .cur_driver
                    .as_mut()
                    .expect("return driver")
                    .holding_for_recovery = true;
                return None;
            }
            match toil.complete_mode {
                ToilCompleteMode::Delay => {
                    if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                        driver.toil_started_tick = now;
                    }
                    return None;
                }
                ToilCompleteMode::Instant => {
                    if matches!(toil.action, ToilAction::ConsumeReagent { .. })
                        && let Some(jid) = self.detect_invalid_installation(w_idx, now, false)
                    {
                        out.interrupted_jobs.push((w_idx, jid));
                        return None;
                    }
                    let act = toil.action;
                    let _ = self.execute_toil_action(w_idx, act, now, out);
                    if let Some(driver) = self.workers[w_idx].cur_driver.as_mut()
                        && let Some(cond) = driver.advance_to_next_toil(now)
                    {
                        return Some(cond);
                    }
                }
                ToilCompleteMode::PatherArrival => {
                    let dest = toil.target_pos.unwrap_or_else(|| {
                        let st_id = toil
                            .target_station
                            .expect("PatherArrival without target_pos requires station");
                        self.stations[self.station_idx(st_id).expect("valid station")]
                            .interaction_pos
                    });
                    let pos = self.workers[w_idx].pos;
                    if pos == dest {
                        if let Some(driver) = self.workers[w_idx].cur_driver.as_mut()
                            && let Some(cond) = driver.advance_to_next_toil(now)
                        {
                            return Some(cond);
                        }
                        continue;
                    }
                    let Some(steps) = self.nav.find_path(&mut self.path_ws.0, pos, dest) else {
                        return Some(JobCondition::ErroredPather);
                    };
                    self.workers[w_idx].pather.start_path(dest, steps);
                    self.workers[w_idx].sync_gowning_with_pather();
                    return None;
                }
            }
        }
    }
}
