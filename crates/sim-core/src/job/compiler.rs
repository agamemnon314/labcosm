use super::{
    TOIL_BATCH_RUN, TOIL_CONSUME_REAGENT, TOIL_GOTO_HOME_SLOT, TOIL_GOTO_INTERACTION,
    TOIL_GOTO_REAGENT, TOIL_GOTO_SAMPLE, TOIL_PICKUP_REAGENT, TOIL_PICKUP_SAMPLE,
    TOIL_PLACE_SAMPLE, TOIL_RETURN_REAGENT, TOIL_STAGE_SAMPLE, Toil, ToilAction, ToilCompleteMode,
};
use crate::GridPos;
use crate::ids::{ReagentId, SampleId, StationId, StorageSlotId};
use crate::material::ReagentAmount;

#[derive(Clone, Debug)]
pub struct BatchSampleLeg {
    pub sample_id: SampleId,
    pub pickup_pos: GridPos,
    pub from_station_output: Option<StationId>,
}

#[derive(Clone, Debug)]
pub struct ReagentPickupLeg {
    pub reagent_id: ReagentId,
    pub amount: u32,
    pub interaction_pos: GridPos,
}

pub struct BatchLoadCompileInput<'a> {
    pub station_id: StationId,
    pub st_inter: GridPos,
    pub setup_ticks: u64,
    pub tray_capacity: u32,
    pub samples: &'a [BatchSampleLeg],
    pub reagents: &'a [ReagentPickupLeg],
    pub consumes: &'a [ReagentAmount],
}

/// Compiles reagent pickups, `CarryTray`-chunked sample sweep toils, reagent consumes, and station setup delay.
#[must_use]
pub fn compile_batch_load_toils(input: &BatchLoadCompileInput<'_>) -> Vec<Toil> {
    let mut toils = Vec::new();
    let station = Some(input.station_id);
    for reg in input.reagents {
        if reg.amount == 0 {
            continue;
        }
        toils.push(Toil {
            debug_name: TOIL_GOTO_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: station,
            target_pos: Some(reg.interaction_pos),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_PICKUP_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station: station,
            target_pos: Some(reg.interaction_pos),
            action: ToilAction::PickupReagent {
                reagent_id: reg.reagent_id,
                amount: reg.amount,
            },
        });
    }

    let chunk_cap = input.tray_capacity.max(1) as usize;
    append_sample_chunks(
        &mut toils,
        input.station_id,
        input.st_inter,
        input.samples,
        chunk_cap,
    );

    toils.push(Toil {
        debug_name: TOIL_GOTO_INTERACTION.to_owned(),
        complete_mode: ToilCompleteMode::PatherArrival,
        default_duration: 0,
        target_station: station,
        target_pos: Some(input.st_inter),
        action: ToilAction::None,
    });
    toils.push(Toil {
        debug_name: TOIL_BATCH_RUN.to_owned(),
        complete_mode: ToilCompleteMode::Delay,
        default_duration: input.setup_ticks,
        target_station: station,
        target_pos: Some(input.st_inter),
        action: ToilAction::None,
    });
    for item in input.consumes {
        if item.amount == 0 {
            continue;
        }
        toils.push(Toil {
            debug_name: TOIL_CONSUME_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station: station,
            target_pos: Some(input.st_inter),
            action: ToilAction::ConsumeReagent {
                reagent_id: item.reagent_id,
                amount: item.amount,
            },
        });
    }
    toils
}

fn append_sample_chunks(
    toils: &mut Vec<Toil>,
    station_id: StationId,
    st_inter: GridPos,
    samples: &[BatchSampleLeg],
    chunk_cap: usize,
) {
    let station = Some(station_id);
    for chunk in samples.chunks(chunk_cap) {
        for leg in chunk {
            toils.push(Toil {
                debug_name: TOIL_GOTO_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::PatherArrival,
                default_duration: 0,
                target_station: station,
                target_pos: Some(leg.pickup_pos),
                action: ToilAction::None,
            });
            toils.push(Toil {
                debug_name: TOIL_PICKUP_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station,
                target_pos: Some(leg.pickup_pos),
                action: ToilAction::PickupSample {
                    sample_id: leg.sample_id,
                    from_station_output: leg.from_station_output,
                },
            });
        }
        toils.push(Toil {
            debug_name: TOIL_GOTO_INTERACTION.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station: station,
            target_pos: Some(st_inter),
            action: ToilAction::None,
        });
        for leg in chunk {
            toils.push(Toil {
                debug_name: TOIL_STAGE_SAMPLE.to_owned(),
                complete_mode: ToilCompleteMode::Instant,
                default_duration: 0,
                target_station: station,
                target_pos: Some(st_inter),
                action: ToilAction::StageSampleInStation {
                    sample_id: leg.sample_id,
                    station_id,
                },
            });
        }
    }
}

/// Compiles a full-tray safe-return sequence delivering all carried samples home, then all carried reagents.
#[must_use]
pub fn compile_safe_return_toils(
    target_station: Option<StationId>,
    samples: &[(SampleId, StorageSlotId, GridPos)],
    reagents: &[(ReagentId, u32, GridPos)],
) -> Vec<Toil> {
    let mut toils = Vec::new();
    for &(sample_id, slot_id, home_pos) in samples {
        toils.push(Toil {
            debug_name: TOIL_GOTO_HOME_SLOT.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station,
            target_pos: Some(home_pos),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_PLACE_SAMPLE.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station,
            target_pos: Some(home_pos),
            action: ToilAction::PlaceSampleHome { sample_id, slot_id },
        });
    }
    for &(reagent_id, amount, r_pos) in reagents {
        if amount == 0 {
            continue;
        }
        toils.push(Toil {
            debug_name: TOIL_GOTO_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::PatherArrival,
            default_duration: 0,
            target_station,
            target_pos: Some(r_pos),
            action: ToilAction::None,
        });
        toils.push(Toil {
            debug_name: TOIL_RETURN_REAGENT.to_owned(),
            complete_mode: ToilCompleteMode::Instant,
            default_duration: 0,
            target_station,
            target_pos: Some(r_pos),
            action: ToilAction::ReturnReagent { reagent_id, amount },
        });
    }
    toils
}
