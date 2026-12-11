use super::{Command, CommandOutcome, RejectReason, World, WorldIntervention};
use crate::PhysicalEventKind;
use crate::ids::StationId;

impl World {
    /// Applies an external administrative or environment perturbation without an embodied operator.
    pub fn apply_intervention(&mut self, intervention: WorldIntervention) -> CommandOutcome {
        self.apply_command(Command::ApplyIntervention { intervention })
    }

    pub(in crate::world) fn apply_world_intervention(
        &mut self,
        intervention: WorldIntervention,
    ) -> CommandOutcome {
        match intervention {
            WorldIntervention::FaultStation { station_id } => {
                let Some(i) = self.station_idx(station_id) else {
                    return CommandOutcome::Rejected {
                        reason: RejectReason::UnknownStation { station_id },
                    };
                };
                let station = &mut self.stations[i];
                if !station
                    .equipment
                    .service
                    .is_some_and(|def| station.service_state.inject_fault(def))
                {
                    return CommandOutcome::Rejected {
                        reason: RejectReason::ActionBlocked {
                            reason: crate::ActionBlock::ModeUnavailable,
                        },
                    };
                }
                self.logs.record(
                    self.clock.ticks_game,
                    "station_fault",
                    format!("{station_id} fault"),
                );
                CommandOutcome::EquipmentUpdated { station_id }
            }
            WorldIntervention::SetStationSupply {
                station_id,
                available,
            } => self.set_station_supply(station_id, available),
            WorldIntervention::RestockReagent { amount } => self.restock_reagent(amount),
            WorldIntervention::RestockTypedReagent { reagent_id, amount } => {
                self.restock_typed_reagent(reagent_id, amount)
            }
            WorldIntervention::CancelJob { job_id } => self.cancel_job(job_id),
        }
    }

    fn set_station_supply(&mut self, station_id: StationId, available: bool) -> CommandOutcome {
        let Some(i) = self.station_idx(station_id) else {
            return CommandOutcome::Rejected {
                reason: RejectReason::UnknownStation { station_id },
            };
        };
        let now = self.now_tick();
        self.stations[i].supply_interrupted = !available;
        self.physical_events.push(
            now,
            PhysicalEventKind::SupplyChanged {
                station: station_id,
                available,
            },
        );
        CommandOutcome::EquipmentUpdated { station_id }
    }
}
