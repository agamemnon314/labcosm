use super::World;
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
        let monitored = self.monitoring_admits(i);
        let st = &mut self.stations[i];
        let can_run = st.can_run() && monitored;
        let Some(batch) = st.active_batch.as_mut() else {
            return false;
        };
        if batch.awaiting_start || now <= batch.auto_start_tick {
            return false;
        }
        if can_run && batch.ticks_remaining > 0 {
            let serial = matches!(batch.mode, BatchProcessMode::SerialBatch { .. });
            let current = batch.cur_member_idx;
            for (member, m) in batch.members.iter().enumerate() {
                if m.ticks_remaining == 1 && (!serial || current == member) {
                    self.physical_events.push(
                        now,
                        PhysicalEventKind::BatchMemberCompleted {
                            station,
                            process: batch.id,
                            member: batch.member_ordinal(member),
                            sample: m.sample_id,
                        },
                    );
                }
            }
            if batch.tick_cycle() {
                BatchController::record_cycles_completed(
                    st.batch_spec.max_cycles_before_cip,
                    &mut st.machine_state,
                    batch.family_id,
                    1,
                );
            }
            if batch.ticks_remaining == 0 {
                for w in &mut self.workers {
                    w.release_supervision(batch.id);
                }
                self.physical_events.push(
                    now,
                    PhysicalEventKind::BatchCompleted {
                        station,
                        process: batch.id,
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
        let hold = self.stations[i].holds_finished_sample(self.stations[i].physical_mode);
        let mut ready = Vec::new();
        for (idx, m) in batch.members.iter_mut().enumerate() {
            if m.released || m.available_in_chamber || m.ticks_remaining > 0 {
                continue;
            }
            if let Some(sample) = m.sample_id {
                if hold {
                    if batch.ticks_remaining > 0
                        && self.stations[i].equipment.legacy_device_commands
                        && self.stations[i].physical_mode.is_some_and(|m| {
                            m.completion_disposition == crate::CompletionDisposition::EjectToOutput
                        })
                    {
                        continue;
                    }
                    m.available_in_chamber = true;
                } else if !self.eject_finished(i, sample) {
                    continue;
                }
                self.physical_events
                    .push(now, PhysicalEventKind::OutputAvailable { station, sample });
            }
            m.released = !m.available_in_chamber;
            ready.push(idx);
        }
        let retained = batch.members.iter().any(|m| !m.released);
        if retained {
            self.stations[i].active_batch = Some(batch.clone());
        }
        for &idx in &ready {
            self.observe_batch_member(station, &batch, idx, now);
        }
        if retained {
            return !ready.is_empty();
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
