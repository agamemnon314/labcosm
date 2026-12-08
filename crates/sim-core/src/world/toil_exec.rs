use super::World;
use crate::job::{JobCondition, ToilAction, ToilCompleteMode};
use crate::material::Inventory;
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
                let mut job = self.workers[w_idx].cur_job.take();
                Inventory::pickup_reagent(
                    self.reagent.as_mut(),
                    &mut self.workers[w_idx],
                    job.as_mut(),
                    amount,
                );
                self.workers[w_idx].cur_job = job;
                self.logs.record(
                    now,
                    "pickup_reagent",
                    format!("{worker_id} 已领取 {amount} 份试剂进入随身携行量"),
                );
            }
            ToilAction::ReturnReagent { amount } => {
                Inventory::return_reagent(self.reagent.as_mut(), &mut self.workers[w_idx], amount);
                self.logs.record(
                    now,
                    "return_reagent",
                    format!("{worker_id} 已安全退回 {amount} 份未投料试剂至库存"),
                );
            }
            ToilAction::PickupSample {
                sample_id,
                from_station_output,
            } => {
                let cleared_station = from_station_output.filter(|&src_sid| {
                    Inventory::output_sample_of(&self.samples, src_sid) == Some(sample_id)
                });
                Inventory::pickup_sample(&mut self.samples, sample_id, worker_id);
                if let Some(src_sid) = cleared_station {
                    station_freed = true;
                    self.logs.record(
                        now,
                        "station_output_cleared",
                        format!("{worker_id} 从 {src_sid} 拿取 {sample_id}，{src_sid} 输出位释放"),
                    );
                }
            }
            ToilAction::LoadSampleAndStart {
                sample_id,
                station_id,
                consume_reagent,
            } => {
                Inventory::load_into_station(&mut self.samples, sample_id, station_id);
                if consume_reagent > 0 {
                    Inventory::consume_reagent(
                        self.reagent.as_mut(),
                        &mut self.workers[w_idx],
                        consume_reagent,
                    );
                    self.logs.record(
                        now,
                        "reagent_consumed",
                        format!("{worker_id} 向 {station_id} 投料消耗 {consume_reagent} 份试剂"),
                    );
                }
            }
            ToilAction::UnloadSampleFromOutput {
                sample_id,
                station_id,
            } => {
                Inventory::unload_from_output(&mut self.samples, sample_id, station_id, worker_id);
                // Release station reservation IMMEDIATELY upon picking sample off the station output!
                if let Some(job_id) = self.workers[w_idx].cur_job.as_ref().map(|j| j.id) {
                    self.reservations.release_claimed_by(worker_id, job_id);
                }
                station_freed = true;
                self.logs.record(
                    now,
                    "sample_unloaded",
                    format!("{worker_id} 已从 {station_id} 拿起完成样本 {sample_id}，设备已释放"),
                );
            }
            ToilAction::PlaceSampleHome { sample_id, slot_id } => {
                Inventory::place_sample_home(&mut self.samples, sample_id, slot_id);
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
