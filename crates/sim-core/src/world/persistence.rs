use super::{Command, SimError, World};
use crate::scenario::{ScenarioDef, ScenarioError};
use crate::snapshot::{SNAPSHOT_SCHEMA_V8, SnapshotError};
use crate::time::SimTick;
use serde::{Deserialize, Serialize};
use std::fmt;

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

impl World {
    pub fn save_snapshot(&self) -> WorldSnapshot {
        WorldSnapshot {
            schema_version: SNAPSHOT_SCHEMA_V8.to_owned(),
            world: self.clone(),
        }
    }

    pub fn save_snapshot_json(&self) -> Result<String, SnapshotError> {
        serde_json::to_string_pretty(&self.save_snapshot())
            .map_err(|e| SnapshotError::Parse(e.to_string()))
    }

    /// Validates schema version and world invariants before returning a restored [`World`].
    pub fn load_snapshot(mut snapshot: WorldSnapshot) -> Result<Self, SnapshotError> {
        if snapshot.schema_version != SNAPSHOT_SCHEMA_V8 {
            return Err(SnapshotError::UnsupportedSchema {
                found: snapshot.schema_version,
                expected: SNAPSHOT_SCHEMA_V8,
            });
        }
        snapshot.world.clock.real_time_accum_secs = 0.0;
        snapshot
            .world
            .validate_invariants()
            .map_err(SnapshotError::InvalidState)?;
        snapshot.world.rebuild_nav_grid();
        snapshot
            .world
            .complete_gate_layout()
            .map_err(SnapshotError::InvalidState)?;
        snapshot
            .world
            .validate_equipment_definitions()
            .map_err(SnapshotError::InvalidState)?;
        Ok(snapshot.world)
    }

    pub fn load_snapshot_json(json: &str) -> Result<Self, SnapshotError> {
        #[derive(serde::Deserialize)]
        struct Header {
            schema_version: String,
        }
        let header: Header =
            serde_json::from_str(json).map_err(|e| SnapshotError::Parse(e.to_string()))?;
        if header.schema_version != SNAPSHOT_SCHEMA_V8 {
            return Err(SnapshotError::UnsupportedSchema {
                found: header.schema_version,
                expected: SNAPSHOT_SCHEMA_V8,
            });
        }
        let snapshot: WorldSnapshot =
            serde_json::from_str(json).map_err(|e| SnapshotError::Parse(e.to_string()))?;
        Self::load_snapshot(snapshot)
    }

    /// Atomically replaces `self` only if the snapshot parses, matches schema, and passes invariant checks.
    pub fn try_replace_from_snapshot_json(&mut self, json: &str) -> Result<(), SnapshotError> {
        let restored = Self::load_snapshot_json(json)?;
        *self = restored;
        Ok(())
    }

    /// Deterministically replays a scenario + ordered command log up to `target_tick`.
    pub fn replay(
        scenario: ScenarioDef,
        commands: &[RecordedCommand],
        target_tick: SimTick,
    ) -> Result<Self, ReplayError> {
        Self::replay_from(
            Self::new(scenario).map_err(ReplayError::Scenario)?,
            commands,
            target_tick,
        )
    }

    pub fn replay_physical(
        scenario: crate::PhysicalScenarioDef,
        commands: &[RecordedCommand],
        target_tick: SimTick,
    ) -> Result<Self, ReplayError> {
        Self::replay_from(
            Self::new_physical_only(scenario).map_err(ReplayError::Scenario)?,
            commands,
            target_tick,
        )
    }

    fn replay_from(
        mut world: Self,
        commands: &[RecordedCommand],
        target_tick: SimTick,
    ) -> Result<Self, ReplayError> {
        let mut last_seq = 0u64;
        for entry in commands {
            if entry.seq <= last_seq || entry.tick < world.now_tick() {
                return Err(ReplayError::UnorderedCommand {
                    seq: entry.seq,
                    command_tick: entry.tick,
                    current_tick: world.now_tick(),
                });
            }
            last_seq = entry.seq;
            world.advance_to(entry.tick).map_err(ReplayError::Sim)?;
            let _ = world.apply_command(entry.command.clone());
        }
        if target_tick > world.now_tick() {
            world.advance_to(target_tick).map_err(ReplayError::Sim)?;
        }
        Ok(world)
    }
}
