use super::World;
use crate::catalog::FacilityRole;
use crate::material::Inventory;
use crate::station::batch::BatchController;
use crate::{PhysicalEventKind, SimTick};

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
            if self.stations[i].autonomous_process.is_none() {
                continue;
            }
            let powered = self.stations[i].can_run() && self.monitoring_admits(i);
            let thermal_def = self.stations[i].equipment.thermal_cycle;
            let Some(run) = self.stations[i].autonomous_process.as_mut() else {
                continue;
            };
            let completed = run.tick_run(now, thermal_def, powered);
            if run.stage != crate::ProcessStage::CompletedInChamber {
                continue;
            }
            let done = run.clone();
            if completed {
                for w in &mut self.workers {
                    w.release_supervision(done.id);
                }
                self.physical_events.push(
                    now,
                    PhysicalEventKind::ProcessPhysicallyCompleted {
                        station,
                        process: done.id,
                    },
                );
                self.apply_products(&done.products, now);
                if let crate::EnvironmentImpact::SanitizesRoom(room) = done.environment_impact {
                    self.sanitize_with_receipt(room, &done.products.receipt, now);
                }
                self.record_physical_cycle(i, done.mode.role, done.mode.family_id, now);
                changed = true;
            }
            if let Some(sample) = done.sample_id {
                let hold = self.stations[i].holds_finished_sample(Some(done.mode));
                if hold && !completed {
                    continue;
                }
                if !hold {
                    if !self.eject_finished(i, sample) {
                        continue;
                    }
                    self.stations[i].take_process();
                }
                self.physical_events
                    .push(now, PhysicalEventKind::OutputAvailable { station, sample });
            } else {
                self.stations[i].take_process();
            }
            changed = true;
        }
        changed
    }

    pub(super) fn record_physical_cycle(
        &mut self,
        i: usize,
        role: FacilityRole,
        family_id: Option<crate::FamilyId>,
        now: SimTick,
    ) {
        let st = &mut self.stations[i];
        if role == FacilityRole::CleanInPlace {
            BatchController::complete_cip(&mut st.machine_state);
            self.logs.record(
                now,
                "cip_complete",
                format!("{}({}) CIP 清洗完成，已恢复 CleanReady", st.name, st.id),
            );
        } else if family_id.is_some() || st.batch_spec.max_cycles_before_cip > 0 {
            BatchController::record_cycles_completed(
                st.batch_spec.max_cycles_before_cip,
                &mut st.machine_state,
                family_id,
                1,
            );
        }
    }

    /// A full output buffer defers transfer without advancing the cycle again.
    pub(in crate::world) fn eject_finished(&mut self, i: usize, sample: crate::SampleId) -> bool {
        let station = self.stations[i].id;
        if Inventory::output_samples_of(&self.samples, station).len()
            >= self.stations[i].output_capacity()
        {
            return false;
        }
        Inventory::move_to_station_output(&mut self.samples, sample, station);
        Inventory::record_processing(&mut self.samples, sample, station);
        true
    }
}
