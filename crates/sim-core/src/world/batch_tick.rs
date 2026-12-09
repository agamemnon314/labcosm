use super::World;
use crate::material::Inventory;
use crate::station::batch::BatchController;
use crate::{AvailabilityMode, BatchProcessMode, PhysicalEventKind, SimTick};

impl World {
    pub(in crate::world) fn tick_batch_stations(&mut self, now: SimTick) -> bool {
        let mut order: Vec<_> = self
            .stations
            .iter()
            .enumerate()
            .filter(|(_, s)| s.active_batch.is_some())
            .map(|(i, s)| (s.id, i))
            .collect();
        order.sort_by_key(|(id, _)| *id);
        let mut changed = false;
        for (_, i) in order {
            changed |= self.advance_batch(i, now);
        }
        changed
    }

    fn advance_batch(&mut self, i: usize, now: SimTick) -> bool {
        let station = self.stations[i].id;
        let st = &mut self.stations[i];
        let can_run = st.can_run();
        let Some(batch) = st.active_batch.as_mut() else {
            return false;
        };
        if batch.awaiting_start || now <= batch.auto_start_tick {
            return false;
        }
        if can_run && batch.ticks_remaining > 0 {
            if batch.tick_cycle() {
                BatchController::record_cycles_completed(
                    st.batch_spec.max_cycles_before_cip,
                    &mut st.machine_state,
                    batch.family_id,
                    1,
                );
            }
            if batch.ticks_remaining == 0 {
                self.physical_events.push(
                    now,
                    PhysicalEventKind::BatchCompleted {
                        station,
                        job: batch.setup_job_id,
                    },
                );
            }
        }
        let done = batch.ticks_remaining == 0;
        let item = matches!(
            batch.mode,
            BatchProcessMode::SerialBatch {
                availability: AvailabilityMode::ItemAvailability
            }
        );
        if !done && !item {
            return false;
        }
        self.release_batch_members(i, now)
    }

    /// Retrying release never advances an equipment clock or records a second cycle.
    pub(in crate::world) fn release_batch_members(&mut self, i: usize, now: SimTick) -> bool {
        let station = self.stations[i].id;
        let mut batch = self.stations[i].active_batch.take().expect("active batch");
        let mut room = self.stations[i]
            .output_capacity()
            .saturating_sub(Inventory::output_samples_of(&self.samples, station).len());
        let hold = self.stations[i].output_capacity() == 0
            || self.stations[i].physical_mode.is_some_and(|mode| {
                mode.completion_disposition == crate::CompletionDisposition::HoldInChamber
            });
        let mut released = false;
        for idx in 0..batch.members.len() {
            let m = &mut batch.members[idx];
            if m.released || m.ticks_remaining > 0 {
                continue;
            }
            let manual = hold || (m.holding_end_gate && room == 0);
            if manual && batch.ticks_remaining != 0 && m.sample_id.is_some() {
                continue;
            }
            if m.task_ref.is_some() {
                match self.batch_release_gate(station, m, now, manual) {
                    super::workflow::BatchRelease::Wait => continue,
                    super::workflow::BatchRelease::Manual => {
                        released = true;
                        continue;
                    }
                    super::workflow::BatchRelease::Transfer => {}
                }
            }
            if m.released {
                released = true;
                continue;
            }
            if let Some(sample) = m.sample_id {
                if room == 0 || hold {
                    continue;
                }
                Inventory::move_to_station_output(&mut self.samples, sample, station);
                self.physical_events
                    .push(now, PhysicalEventKind::OutputAvailable { station, sample });
                room -= 1;
            }
            m.released = true;
            let member = m.clone();
            if member.task_ref.is_some() {
                self.observe_batch_member(station, &batch, member, now);
            }
            released = true;
        }
        if batch.members.iter().any(|m| !m.released) {
            self.stations[i].active_batch = Some(batch);
            return released;
        }
        let st_name = &self.stations[i].name;
        if matches!(batch.mode, BatchProcessMode::SerialBatch { .. }) {
            self.logs.record(
                now,
                "sbatch_complete",
                format!("{st_name}({station}) s-batch 串行批序列全部完工（t={now}）"),
            );
        } else {
            let member_count = batch.members.len();
            self.logs.record(
                now,
                "pbatch_complete",
                format!(
                    "{st_name}({station}) p-batch 并行批完工并释放（{member_count} 项，t={now}）"
                ),
            );
        }
        true
    }
}
