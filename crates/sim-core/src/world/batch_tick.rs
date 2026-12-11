use super::World;
use crate::station::batch::BatchController;
use crate::{AvailabilityMode, BatchProcessMode, PhysicalEventKind, SimTick, StationId};

#[derive(Clone, Copy, Debug)]
pub(in crate::world) struct BatchCompletionLog {
    pub station: StationId,
    pub serial: bool,
    pub member_count: usize,
}

impl World {
    pub(in crate::world) fn tick_batch_stations(
        &mut self,
        now: SimTick,
    ) -> (bool, Vec<BatchCompletionLog>) {
        let mut order: Vec<_> = self
            .stations
            .iter()
            .enumerate()
            .filter(|(_, s)| s.active_batch.is_some())
            .map(|(i, s)| (s.id, i))
            .collect();
        order.sort_by_key(|(id, _)| *id);
        let mut changed = false;
        let mut completed = Vec::new();
        for (_, i) in order {
            let (step_changed, log) = self.advance_batch(i, now);
            changed |= step_changed;
            if let Some(entry) = log {
                completed.push(entry);
            }
        }
        (changed, completed)
    }

    pub(in crate::world) fn record_batch_completion_logs(
        &mut self,
        logs: &[BatchCompletionLog],
        now: SimTick,
    ) {
        for entry in logs {
            let Some(i) = self.station_idx(entry.station) else {
                continue;
            };
            let st_name = &self.stations[i].name;
            if entry.serial {
                self.logs.record(
                    now,
                    "sbatch_complete",
                    format!(
                        "{st_name}({station}) s-batch 串行批序列全部完工（t={now}）",
                        station = entry.station
                    ),
                );
            } else {
                let member_count = entry.member_count;
                self.logs.record(
                    now,
                    "pbatch_complete",
                    format!(
                        "{st_name}({station}) p-batch 并行批完工并释放（{member_count} 项，t={now}）",
                        station = entry.station
                    ),
                );
            }
        }
    }

    fn advance_batch(&mut self, i: usize, now: SimTick) -> (bool, Option<BatchCompletionLog>) {
        let mut products = Vec::new();
        let station = self.stations[i].id;
        let monitored = self.monitoring_admits(i);
        let st = &mut self.stations[i];
        let can_run = st.can_run() && monitored;
        let Some(batch) = st.active_batch.as_mut() else {
            return (false, None);
        };
        if batch.awaiting_start || now <= batch.auto_start_tick {
            return (false, None);
        }
        if can_run && batch.ticks_remaining > 0 {
            let serial = matches!(batch.mode, BatchProcessMode::SerialBatch { .. });
            let current = batch.cur_member_idx;
            for (member, m) in batch.members.iter().enumerate() {
                if m.ticks_remaining == 1 && (!serial || current == member) {
                    if !m.products.is_empty() {
                        products.push(m.products.clone());
                    }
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
        for yield_spec in products {
            self.apply_products(&yield_spec, now);
        }
        if !done && !item {
            return (false, None);
        }
        self.release_batch_members(i, now)
    }

    /// Retrying release never advances an equipment clock or records a second cycle.
    pub(in crate::world) fn release_batch_members(
        &mut self,
        i: usize,
        now: SimTick,
    ) -> (bool, Option<BatchCompletionLog>) {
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
            self.stations[i].active_batch = Some(batch);
            return (!ready.is_empty(), None);
        }
        (
            true,
            Some(BatchCompletionLog {
                station,
                serial: matches!(batch.mode, BatchProcessMode::SerialBatch { .. }),
                member_count: batch.members.len(),
            }),
        )
    }
}
