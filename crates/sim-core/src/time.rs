use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// Maximum integer timestamp safely representable in JavaScript `Number` (`2^53 - 1`).
pub const MAX_SAFE_SIM_TIME_MS: u64 = 9_007_199_254_740_991;

/// Non-negative integer simulation clock in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimTime(pub u64);

impl SimTime {
    pub const ZERO: SimTime = SimTime(0);

    pub fn new(ms: u64) -> Result<Self, String> {
        if ms > MAX_SAFE_SIM_TIME_MS {
            return Err(format!(
                "simulation time {ms} exceeds JS safe integer bound {MAX_SAFE_SIM_TIME_MS}"
            ));
        }
        Ok(Self(ms))
    }

    pub const fn as_u64(self) -> u64 {
        self.0
    }

    pub fn checked_add_ms(self, delta_ms: u64) -> Result<Self, String> {
        let sum = self
            .0
            .checked_add(delta_ms)
            .ok_or_else(|| format!("simulation time overflow: {} + {}", self.0, delta_ms))?;
        Self::new(sum)
    }

    pub fn saturating_sub(self, earlier: SimTime) -> u64 {
        self.0.saturating_sub(earlier.0)
    }
}

impl fmt::Display for SimTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}ms", self.0)
    }
}

impl Serialize for SimTime {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0 > MAX_SAFE_SIM_TIME_MS {
            return Err(serde::ser::Error::custom(format!(
                "simulation time {} exceeds JS safe integer bound",
                self.0
            )));
        }
        serializer.serialize_u64(self.0)
    }
}

impl<'de> Deserialize<'de> for SimTime {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = u64::deserialize(deserializer)?;
        SimTime::new(raw).map_err(serde::de::Error::custom)
    }
}
