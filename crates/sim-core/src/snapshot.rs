use crate::scenario::ScenarioError;
use crate::time::SimTick;
use crate::world::{Command, SimError, World};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Schema version tag for versioned mid-run snapshots (`S11.1+`: TaskGraph + 4-class GPR + 5D specs).
pub const SNAPSHOT_SCHEMA_V3: &str = "pd-world-snapshot-v3";

/// V6 records physical run identities, training, equipment service and airlock states.
pub const SNAPSHOT_SCHEMA_V6: &str = "pd-world-snapshot-v6";
/// Historical S17.8 schema, refused when a complete V6 world is required.
pub const SNAPSHOT_SCHEMA_V5: &str = "pd-world-snapshot-v5";

/// Authoritative external command entry captured for deterministic command-log replay.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedCommand {
    pub seq: u64,
    pub tick: SimTick,
    pub command: Command,
}

/// Versioned mid-run simulation snapshot (`Verse.GameDataSaveLoader` + `ScribeMetaHeaderUtility` analog).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub schema_version: String,
    pub world: World,
}

/// Structured errors returned when parsing or validating a [`WorldSnapshot`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SnapshotError {
    Parse(String),
    UnsupportedSchema {
        found: String,
        expected: &'static str,
    },
    InvalidState(String),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(msg) => write!(f, "failed to parse snapshot JSON: {msg}"),
            Self::UnsupportedSchema { found, expected } => {
                write!(
                    f,
                    "unsupported snapshot schema '{found}', expected '{expected}'"
                )
            }
            Self::InvalidState(msg) => write!(f, "invalid snapshot invariants: {msg}"),
        }
    }
}

impl std::error::Error for SnapshotError {}

/// Errors returned during [`World::replay`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayError {
    Scenario(ScenarioError),
    Sim(SimError),
    UnorderedCommand {
        seq: u64,
        command_tick: SimTick,
        current_tick: SimTick,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scenario(err) => write!(f, "replay scenario error: {err}"),
            Self::Sim(err) => write!(f, "replay simulation error: {err}"),
            Self::UnorderedCommand {
                seq,
                command_tick,
                current_tick,
            } => write!(
                f,
                "unordered command seq={seq} at tick {command_tick} while world is at {current_tick}"
            ),
        }
    }
}

impl std::error::Error for ReplayError {}
