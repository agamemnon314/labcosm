//! Spectator for one bundled, autonomous exhibition. No conversion to or from
//! external sessions, input stream, fork, save, or arbitrary case loading.
use super::*;

pub(super) const LAB: &str = include_str!("../lab10.json");

pub struct LabTour(pub(super) Session);

impl LabTour {
    pub fn open() -> Result<Self, String> {
        Session::new(LAB).map(Self)
    }
    pub fn finished(&self) -> bool {
        self.0.finished()
    }
    pub fn step(&mut self) -> Result<(), String> {
        let s = &mut self.0;
        if s.finished() {
            return Ok(());
        }
        if s.at_boundary() {
            let t = s.tick();
            s.submit_batch(
                json!({"tick": t, "version": s.goal()["version"], "id": format!("d{t}"),
                "role": s.office.role, "epoch": s.office.epoch, "commands": []}),
            )?;
        }
        s.advance_one();
        Ok(())
    }
    /// The spectator can see the floor of this packaged exhibition only.
    pub fn floor(&self) -> WorldView {
        self.0.w.view()
    }
    /// Only the report for a terminal ticket counts toward a client commitment.
    pub fn deliveries(&self) -> impl Iterator<Item = (&str, u64, u64)> {
        self.0.b.reports.iter().filter_map(|r| {
            let j = self
                .0
                .c
                .jobs
                .iter()
                .find(|j| r["id"] == j.id && j.weight > 0)?;
            (r["ok"] == true).then_some((j.id.as_str(), r["tick"].as_u64()?, j.due))
        })
    }
    pub fn observe(&self) -> Value {
        self.0.observe()
    }
}
