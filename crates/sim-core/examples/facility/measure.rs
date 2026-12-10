use sim_core::*;
use std::collections::BTreeMap;
#[derive(Default)]
pub(super) struct Window {
    pub finished: u32,
    pub turns: [u32; 7],
    pub accepted: u64,
    pub rejected: BTreeMap<String, u64>,
    pub peak: usize,
    pub machine_ticks: usize,
    active_person_ticks: usize,
}
impl Window {
    pub fn record_workers(&mut self, old: &WorldView, new: &WorldView) {
        self.active_person_ticks += old
            .workers
            .iter()
            .zip(&new.workers)
            .filter(|(a, b)| {
                a.pos != b.pos
                    || (a.active_job_id.is_some()
                        && (a.active_job_id != b.active_job_id
                            || b.ticks_remaining < a.ticks_remaining))
                    || a.carried_samples != b.carried_samples
            })
            .count();
    }
    pub fn finish(&self, end: u64, measured: bool) {
        let total = self.accepted + self.rejected.values().sum::<u64>();
        println!(
            "end={end} measured={measured} turnovers={:?} completed={} accepted={}/{} rejection_reasons={:?} peak={} active_machine_util={:.3} installed_machine_util={:.3} worker_progress_util={:.3}",
            self.turns,
            self.finished,
            self.accepted,
            total,
            self.rejected,
            self.peak,
            self.machine_ticks as f64 / 3500.,
            self.machine_ticks as f64 / 15000.,
            self.active_person_ticks as f64 / 20000.
        );
        if measured {
            assert!(
                self.turns.iter().all(|&v| v > 0) && self.turns.iter().sum::<u32>() >= 35,
                "turnover gate at {end}: {:?}",
                self.turns
            );
            assert!(self.peak >= 4, "concurrency gate at {end}");
            assert!(
                total > 0 && self.accepted * 100 >= 80 * total,
                "acceptance gate at {end}"
            );
        }
    }
}
pub fn latency(label: &str, v: &mut [u64]) {
    v.sort_unstable();
    println!(
        "{label}_ns p50={} p95={} p99={} max={}",
        v[v.len() / 2],
        v[v.len() * 95 / 100],
        v[v.len() * 99 / 100],
        v[v.len() - 1]
    );
}
