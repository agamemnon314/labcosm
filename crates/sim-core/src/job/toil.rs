use crate::ids::{ReagentId, SampleId, StationId, StorageSlotId};
use crate::scenario::GridPos;
use serde::{Deserialize, Serialize};

/// Debug/inspector names for atomic Toils.
pub const TOIL_GOTO_INTERACTION: &str = "goto_interaction";
pub const TOIL_MANUAL_CHECK: &str = "manual_check";
pub const TOIL_UNBOUND_WORK: &str = "unbound_work";
pub const TOIL_AUTONOMOUS_SETUP: &str = "autonomous_setup";
pub const TOIL_GOTO_REAGENT: &str = "goto_reagent_stock";
pub const TOIL_PICKUP_REAGENT: &str = "pickup_reagent";
pub const TOIL_RETURN_REAGENT: &str = "return_reagent";
pub const TOIL_CONSUME_REAGENT: &str = "consume_reagent";
pub const TOIL_GOTO_SAMPLE: &str = "goto_sample";
pub const TOIL_PICKUP_SAMPLE: &str = "pickup_sample";
pub const TOIL_STAGE_SAMPLE: &str = "stage_sample";
pub const TOIL_LOAD_SAMPLE: &str = "load_sample";
pub const TOIL_BATCH_RUN: &str = "batch_load_and_start";
pub const TOIL_UNLOAD_SAMPLE: &str = "unload_sample";
pub const TOIL_GOTO_HOME_SLOT: &str = "goto_home_slot";
pub const TOIL_PLACE_SAMPLE: &str = "place_sample";

/// Completion trigger for a [`Toil`] (mirrors `Verse.AI.ToilCompleteMode`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToilCompleteMode {
    Delay,
    PatherArrival,
    Instant,
}

/// Authoritative world-mutation hook executed when an `Instant` or `Delay` toil finishes.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ToilAction {
    Maintain {
        station_id: StationId,
        generation: u64,
    },
    #[default]
    None,
    PickupReagent {
        #[serde(default)]
        reagent_id: ReagentId,
        amount: u32,
    },
    ReturnReagent {
        #[serde(default)]
        reagent_id: ReagentId,
        amount: u32,
    },
    ConsumeReagent {
        reagent_id: ReagentId,
        amount: u32,
    },
    PickupSample {
        sample_id: SampleId,
        from_station_output: Option<StationId>,
    },
    StageSampleInStation {
        sample_id: SampleId,
        station_id: StationId,
    },
    LoadSampleAndStart {
        sample_id: SampleId,
        station_id: StationId,
        #[serde(default)]
        reagent_id: ReagentId,
        consume_reagent: u32,
    },
    UnloadChamber {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        process: Option<crate::ProcessId>,
        sample_id: SampleId,
        station_id: StationId,
    },
    UnloadSampleFromOutput {
        sample_id: SampleId,
        station_id: StationId,
    },
    PlaceSampleHome {
        sample_id: SampleId,
        slot_id: StorageSlotId,
    },
}

/// One atomic action step inside a [`super::JobDriver`] (mirrors `Verse.AI.Toil`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toil {
    pub debug_name: String,
    pub complete_mode: ToilCompleteMode,
    pub default_duration: u64,
    pub target_station: Option<StationId>,
    #[serde(default)]
    pub target_pos: Option<GridPos>,
    #[serde(default)]
    pub action: ToilAction,
}
