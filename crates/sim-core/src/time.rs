use serde::{Deserialize, Serialize};
use std::fmt;

/// Maximum integer tick safely representable in JavaScript `Number` (`2^53 - 1`).
pub const MAX_SAFE_SIM_TICK: u64 = 9_007_199_254_740_991;

/// Monotonic discrete simulation clock in integer ticks.
#[derive(
    Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct SimTick(pub u64);

impl SimTick {
    /// Creates a new [`SimTick`] validated against [`MAX_SAFE_SIM_TICK`].
    pub fn new(raw: u64) -> Result<Self, &'static str> {
        if raw > MAX_SAFE_SIM_TICK {
            return Err("simulation tick exceeds MAX_SAFE_SIM_TICK (2^53 - 1)");
        }
        Ok(Self(raw))
    }
}

impl fmt::Display for SimTick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Deterministic integer tick clock mirroring `Verse.TickManager`.
///
/// Real-time delta accumulation only occurs when unpaused and strictly decouples
/// frame rate from discrete simulation progress.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TickManager {
    pub ticks_game: SimTick,
    pub paused: bool,
    pub real_time_accum_secs: f64,
    pub seconds_per_tick: f64,
}

impl Default for TickManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TickManager {
    /// Default seconds per tick (`1.0` second/tick) for S1 human-readable hand-checks.
    pub const DEFAULT_SECONDS_PER_TICK: f64 = 1.0;
    const MAX_TICKS_PER_FRAME: u64 = 60;

    #[must_use]
    pub fn new() -> Self {
        Self {
            ticks_game: SimTick(0),
            paused: true,
            real_time_accum_secs: 0.0,
            seconds_per_tick: Self::DEFAULT_SECONDS_PER_TICK,
        }
    }

    /// Advances the global clock by one tick before entities execute (mirrors `DoSingleTick` `ticksGameInt++`).
    pub fn increment_tick(&mut self) -> SimTick {
        self.ticks_game.0 = self.ticks_game.0.saturating_add(1);
        self.ticks_game
    }

    /// Updates pause state, discarding fractional sub-tick lag when paused.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.real_time_accum_secs = 0.0;
        }
    }

    /// Converts elapsed wall-clock seconds into whole ticks to advance while honoring `paused`.
    pub fn consume_real_time(&mut self, dt_secs: f64, speed_multiplier: u32) -> u64 {
        if self.paused || speed_multiplier == 0 || !dt_secs.is_finite() || dt_secs <= 0.0 {
            return 0;
        }
        let step = if self.seconds_per_tick > 0.0 && self.seconds_per_tick.is_finite() {
            self.seconds_per_tick
        } else {
            Self::DEFAULT_SECONDS_PER_TICK
        };
        self.real_time_accum_secs += dt_secs * f64::from(speed_multiplier);
        let mut ticks = (self.real_time_accum_secs / step).floor() as u64;
        if ticks > Self::MAX_TICKS_PER_FRAME {
            ticks = Self::MAX_TICKS_PER_FRAME;
            self.real_time_accum_secs = 0.0;
        } else {
            self.real_time_accum_secs -= (ticks as f64) * step;
        }
        ticks
    }
}
