use super::World;

impl World {
    /// Runs a client-provided command source once before each integer interval.
    /// Unlike a per-frame callback, this does not skip boundaries at high speed.
    pub fn advance_real_time_with(
        &mut self,
        dt_secs: f64,
        speed_multiplier: u32,
        mut before_tick: impl FnMut(&mut Self),
    ) -> u64 {
        let ticks = self.clock.consume_real_time(dt_secs, speed_multiplier);
        for _ in 0..ticks {
            before_tick(self);
            self.step_tick();
        }
        ticks
    }
}
