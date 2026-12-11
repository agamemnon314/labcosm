use std::fmt;

/// Schema version tag for versioned mid-run snapshots (`S11.1+`: TaskGraph + 4-class GPR + 5D specs).
pub const SNAPSHOT_SCHEMA_V3: &str = "pd-world-snapshot-v3";

/// Execution-owned effects and detached confirmation receipts.
pub const SNAPSHOT_SCHEMA_V8: &str = "pd-world-snapshot-v8";
/// Frozen physical-core-v1.0.0 snapshot.
pub const SNAPSHOT_SCHEMA_V7: &str = "pd-world-snapshot-v7";
/// Historical S17.9–S20.4 schema, rejected when loading V7 snapshots.
pub const SNAPSHOT_SCHEMA_V6: &str = "pd-world-snapshot-v6";
/// Historical S17.8 schema, refused when a complete V6 world is required.
pub const SNAPSHOT_SCHEMA_V5: &str = "pd-world-snapshot-v5";

/// Structured errors returned when parsing or validating a snapshot.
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
            Self::UnsupportedSchema { found, expected } if found == SNAPSHOT_SCHEMA_V7 => {
                write!(
                    f,
                    "snapshot {found} requires physical-core-v1.0.0; this engine expects {expected}"
                )
            }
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
