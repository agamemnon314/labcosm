use super::World;
use crate::job::{JobCondition, ToilAction, ToilCompleteMode};
use crate::material::SampleLocation;
use crate::record::SimLogEntry;
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn execute_toil_action(
        &mut self,
        w_idx: usize,
        action: ToilAction,
        now: SimTick,
    ) -> bool {
        let mut station_freed = false;
        let worker_id = self.workers[w_idx].id;
        match action {
            ToilAction::None => {}
            ToilAction::PickupReagent { amount } => {
                if let Some(reag) = self.reagent.as_mut() {
                    reag.try_pickup_reserved(amount)
                        .expect("valid reagent reservation for pickup");
                }
                if let Some(job) = self.workers[w_idx].cur_job.as_mut() {
                    job.reagent_reserved = job
                        .reagent_reserved
                        .checked_sub(amount)
                        .expect("job reagent_reserved >= pickup amount");
                }
                self.workers[w_idx].carried_reagent = self.workers[w_idx]
                    .carried_reagent
                    .checked_add(amount)
                    .expect("worker carried_reagent overflow");
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "pickup_reagent".to_owned(),
                    message: format!("{worker_id} 已领取 {amount} 份试剂进入随身携行量"),
                });
            }
            ToilAction::ReturnReagent { amount } => {
                self.workers[w_idx].carried_reagent = self.workers[w_idx]
                    .carried_reagent
                    .checked_sub(amount)
                    .expect("worker carried_reagent >= return amount");
                if let Some(reag) = self.reagent.as_mut() {
                    reag.try_return_carried(amount)
                        .expect("valid carried reagent return");
                }
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "return_reagent".to_owned(),
                    message: format!("{worker_id} 已安全退回 {amount} 份未投料试剂至库存"),
                });
            }
            ToilAction::PickupSample {
                sample_id,
                from_station_output,
            } => {
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::CarriedBy { worker_id };
                }
                self.workers[w_idx].carried_sample = Some(sample_id);
                if let Some(src_sid) = from_station_output
                    && let Some(src_idx) = self.station_idx(src_sid)
                    && self.stations[src_idx].output_sample == Some(sample_id)
                {
                    self.stations[src_idx].output_sample = None;
                    station_freed = true;
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "station_output_cleared".to_owned(),
                        message: format!(
                            "{worker_id} 从 {src_sid} 拿取 {sample_id}，{src_sid} 输出位释放"
                        ),
                    });
                }
            }
            ToilAction::LoadSampleAndStart {
                sample_id,
                station_id,
                consume_reagent,
            } => {
                self.workers[w_idx].carried_sample = None;
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::InsideStation { station_id };
                }
                if consume_reagent > 0 {
                    self.workers[w_idx].carried_reagent = self.workers[w_idx]
                        .carried_reagent
                        .checked_sub(consume_reagent)
                        .expect("worker carried_reagent >= consume_reagent");
                    if let Some(reag) = self.reagent.as_mut() {
                        reag.try_consume_carried(consume_reagent)
                            .expect("valid carried reagent consume");
                    }
                    self.logs.push(SimLogEntry {
                        tick: now,
                        kind: "reagent_consumed".to_owned(),
                        message: format!(
                            "{worker_id} 向 {station_id} 投料消耗 {consume_reagent} 份试剂"
                        ),
                    });
                }
            }
            ToilAction::UnloadSampleFromOutput {
                sample_id,
                station_id,
            } => {
                if let Some(st_idx) = self.station_idx(station_id)
                    && self.stations[st_idx].output_sample == Some(sample_id)
                {
                    self.stations[st_idx].output_sample = None;
                }
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::CarriedBy { worker_id };
                }
                self.workers[w_idx].carried_sample = Some(sample_id);
                // Release station reservation IMMEDIATELY upon picking sample off the station output!
                if let Some(job_id) = self.workers[w_idx].cur_job.as_ref().map(|j| j.id) {
                    self.reservations.release_claimed_by(worker_id, job_id);
                }
                station_freed = true;
                self.logs.push(SimLogEntry {
                    tick: now,
                    kind: "sample_unloaded".to_owned(),
                    message: format!(
                        "{worker_id} 已从 {station_id} 拿起完成样本 {sample_id}，设备已释放"
                    ),
                });
            }
            ToilAction::PlaceSampleHome { sample_id, slot_id } => {
                self.workers[w_idx].carried_sample = None;
                if let Some(s_idx) = self.sample_idx(sample_id) {
                    self.samples[s_idx].location = SampleLocation::StorageSlot { slot_id };
                }
            }
        }
        station_freed
    }

    pub(in crate::world) fn settle_instant_and_zero_walk_toils(
        &mut self,
        w_idx: usize,
        now: SimTick,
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
            match toil.complete_mode {
                ToilCompleteMode::Delay => {
                    if let Some(driver) = self.workers[w_idx].cur_driver.as_mut() {
                        driver.toil_started_tick = now;
                    }
                    return None;
                }
                ToilCompleteMode::Instant => {
                    let act = toil.action;
                    let _ = self.execute_toil_action(w_idx, act, now);
                    if let Some(driver) = self.workers[w_idx].cur_driver.as_mut()
                        && let Some(cond) = driver.advance_to_next_toil(now)
                    {
                        return Some(cond);
                    }
                }
                ToilCompleteMode::PatherArrival => {
                    let dest = toil.target_pos.unwrap_or_else(|| {
                        self.stations[self
                            .station_idx(toil.target_station)
                            .expect("valid station")]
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
                    return None;
                }
            }
        }
    }
}
