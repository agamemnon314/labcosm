use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

fn validate_static_id(raw: &str, kind: &str) -> Result<String, String> {
    if raw.is_empty() || raw.len() > 64 {
        return Err(format!("{kind} id length must be 1..=64: {raw:?}"));
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
    {
        return Err(format!(
            "{kind} id must contain only ASCII [A-Za-z0-9_.-]: {raw:?}"
        ));
    }
    Ok(raw.to_string())
}

macro_rules! string_id_type {
    ($name:ident, $label:expr) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(raw: impl Into<String>) -> Result<Self, String> {
                validate_static_id(&raw.into(), $label).map(Self)
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let s = String::deserialize(deserializer)?;
                Self::new(s).map_err(serde::de::Error::custom)
            }
        }
    };
}

string_id_type!(WorkerId, "worker");
string_id_type!(StationId, "station");
string_id_type!(MaterialId, "material");
string_id_type!(ToolId, "tool");
string_id_type!(RecipeId, "recipe");

macro_rules! monotonic_id_type {
    ($name:ident, $prefix:expr, $label:expr) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub u64);

        impl $name {
            pub fn parse_str(raw: &str) -> Result<Self, String> {
                let rest = raw.strip_prefix($prefix).ok_or_else(|| {
                    format!(
                        "invalid {} id {:?}: expected prefix {:?}",
                        $label, raw, $prefix
                    )
                })?;
                let num: u64 = rest
                    .parse()
                    .map_err(|_| format!("invalid {} id {:?}: bad number", $label, raw))?;
                if num == 0 {
                    return Err(format!("invalid {} id {:?}: must be >= 1", $label, raw));
                }
                Ok(Self(num))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}{}", $prefix, self.0)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.to_string())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let s = String::deserialize(deserializer)?;
                Self::parse_str(&s).map_err(serde::de::Error::custom)
            }
        }
    };
}

monotonic_id_type!(OrderId, "ord-", "order");
monotonic_id_type!(SampleId, "smp-", "sample");
monotonic_id_type!(WorkRequestId, "req-", "work_request");
monotonic_id_type!(AssignmentId, "asg-", "assignment");
monotonic_id_type!(OperationId, "op-", "operation");
monotonic_id_type!(ReservationTokenId, "res-", "reservation");

/// Monotonic, never-reused ID counters persisted in world state and snapshots.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdCounters {
    pub next_order: u64,
    pub next_sample: u64,
    pub next_work_request: u64,
    pub next_assignment: u64,
    pub next_operation: u64,
    pub next_reservation: u64,
}

impl Default for IdCounters {
    fn default() -> Self {
        Self {
            next_order: 1,
            next_sample: 1,
            next_work_request: 1,
            next_assignment: 1,
            next_operation: 1,
            next_reservation: 1,
        }
    }
}

impl IdCounters {
    pub fn alloc_order(&mut self) -> OrderId {
        let id = OrderId(self.next_order);
        self.next_order += 1;
        id
    }

    pub fn alloc_sample(&mut self) -> SampleId {
        let id = SampleId(self.next_sample);
        self.next_sample += 1;
        id
    }

    pub fn alloc_work_request(&mut self) -> WorkRequestId {
        let id = WorkRequestId(self.next_work_request);
        self.next_work_request += 1;
        id
    }

    pub fn alloc_assignment(&mut self) -> AssignmentId {
        let id = AssignmentId(self.next_assignment);
        self.next_assignment += 1;
        id
    }

    pub fn alloc_operation(&mut self) -> OperationId {
        let id = OperationId(self.next_operation);
        self.next_operation += 1;
        id
    }

    pub fn alloc_reservation(&mut self) -> ReservationTokenId {
        let id = ReservationTokenId(self.next_reservation);
        self.next_reservation += 1;
        id
    }
}
