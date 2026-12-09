use super::World;
use crate::material::Inventory;
use crate::task::{BatchController, FacilityRole};
use crate::{CompletionDisposition, PhysicalEventKind, SimTick};

impl World {
    pub(in crate::world) fn tick_autonomous_stations(&mut self, now: SimTick) -> bool {
        let mut order: Vec<_> = self
            .stations
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id, i))
            .collect();
        order.sort_by_key(|(id, _)| *id);
        let mut changed = false;
        for (station, i) in order {
            if !self.stations[i].can_run() {
                continue;
            }
            let Some(run) = self.stations[i].autonomous_process.as_mut() else {
                continue;
            };
            if !run.tick_run(now) {
                continue;
            }
            let event = PhysicalEventKind::ProcessPhysicallyCompleted {
                station,
                process: run.id,
            };
            let (mode, sample, linked) = (run.mode, run.sample_id, run.task_ref.is_some());
            for w in &mut self.workers {
                w.release_supervision(run.id);
            }
            self.physical_events.push(now, event);
            if let Some(sample) = sample {
                self.physical_events
                    .push(now, PhysicalEventKind::OutputAvailable { station, sample });
            }
            self.record_physical_cycle(i, mode, now);
            changed |= if linked {
                self.on_process_completed(i, event, now)
            } else {
                self.release_finished_process(i, false)
            };
        }
        changed
    }

    fn record_physical_cycle(&mut self, i: usize, mode: crate::EquipmentModeSpec, now: SimTick) {
        let st = &mut self.stations[i];
        if mode.role == FacilityRole::CleanInPlace {
            BatchController::complete_cip(&mut st.machine_state);
            self.logs.record(
                now,
                "cip_complete",
                format!("{}({}) CIP 清洗完成，已恢复 CleanReady", st.name, st.id),
            );
        } else if mode.family_id.is_some() || st.batch_spec.max_cycles_before_cip > 0 {
            BatchController::record_cycles_completed(
                st.batch_spec.max_cycles_before_cip,
                &mut st.machine_state,
                mode.family_id,
                1,
            );
        }
    }

    /// Terminal workflow status never deletes contents. Held samples stay accessible by ID.
    pub(in crate::world) fn release_finished_process(&mut self, i: usize, detach: bool) -> bool {
        let Some(p) = self.stations[i].autonomous_process.as_ref() else {
            return false;
        };
        let station = self.stations[i].id;
        if let Some(sample) = p.sample_id {
            if p.mode.completion_disposition == CompletionDisposition::HoldInChamber
                || Inventory::output_samples_of(&self.samples, station).len()
                    >= self.stations[i].output_capacity()
            {
                if detach {
                    self.stations[i].detach_order();
                    Inventory::detach_order(&mut self.samples, sample);
                }
                return false;
            }
            Inventory::move_to_station_output(&mut self.samples, sample, station);
            if detach {
                Inventory::detach_order(&mut self.samples, sample);
            }
        }
        self.stations[i].take_process();
        true
    }
}
