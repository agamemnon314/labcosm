//! Trusted native renderer adapter. A WorldView is never a wire observation.
//! Only materialize pixels for a camera receipt delivered in this exact replay.
use super::*;
impl Session {
    pub fn recorded_camera(&self, tick: u64, target: u32) -> Result<WorldView, String> {
        let err = "camera unavailable";
        if !self.c.channels.iter().any(|s| s == "camera")
            || !self.b.messages.iter().any(|m| {
                m["kind"] == "camera"
                    && m["target"] == target
                    && m["tick"] == tick
                    && m["delivered"].as_u64().is_some_and(|d| d <= self.tick())
            })
        {
            return Err(err.into());
        }
        let mut copy = Self::new(&self.raw)?;
        let mut following = None;
        for cmd in &self.journal {
            if cmd.get("resample").is_some() {
                return Err(err.into());
            }
            if cmd.get("handover").is_some() {
                following = None;
            }
            if let Some(q) = cmd.get("observe") {
                following = if q["kind"] == "camera" {
                    q["target"].as_u64()
                } else {
                    None
                };
            }
            if copy.tick() == tick {
                if following != Some(u64::from(target))
                    || copy.office.epoch != self.office.epoch
                    || cmd.get("handover").is_some()
                {
                    return Err(err.into());
                }
                return copy.camera_scene(S(target));
            }
            copy.advance(cmd.clone())?;
        }
        Err(err.into())
    }

    fn camera_scene(&self, station: S) -> Result<WorldView, String> {
        let r = self
            .c
            .rules
            .as_ref()
            .ok_or("camera requires operations rules")?;
        let mut v = self.w.view();
        let mut machine = v
            .stations
            .iter()
            .find(|s| s.id == station)
            .ok_or("no station")?
            .clone();
        let center = machine.footprint_pos;
        let local =
            |p: sim_core::GridPos| p.x.abs_diff(center.x) <= 3 && p.y.abs_diff(center.y) <= 3;
        // Keep only the public building shell, the viewed machine, its dispatch
        // shelf and present local silhouettes. Never draw future inventory.
        v.storage_slots
            .retain(|s| Some(s.id) == r.relay(station) && local(s.pos));
        v.workers
            .retain(|w| self.c.present(w.id, self.tick()) && local(w.pos));
        v.workers
            .sort_by_key(|w| (w.pos.x, w.pos.y, w.carried_sample.is_some()));
        for (i, w) in v.workers.iter_mut().enumerate() {
            w.id = P(i as u32 + 1);
            w.name.clear();
            w.path_remaining.clear();
            w.active_job_id = None;
            w.cur_toil_kind = None;
            w.training = Default::default();
            w.carried_samples.clear();
            w.carried_sample = w.carried_sample.map(|_| SampleId(1));
        }
        // WorldView has two legacy singular aliases. Do not leave a remote
        // employee or a second machine there when drawing a local scene.
        v.worker = if let Some(w) = v.workers.first() {
            w.clone()
        } else {
            let mut placeholder = v.worker.clone();
            placeholder.pos = center;
            placeholder.name.clear();
            placeholder.path_remaining.clear();
            placeholder.carried_sample = None;
            placeholder.carried_samples.clear();
            placeholder.active_job_id = None;
            placeholder
        };
        machine.name = format!("M{}", station.0);
        machine.occupied_by = None;
        v.stations = vec![machine.clone()];
        v.station = machine;
        v.samples.retain(|s|matches!(s.location,SampleLocation::InsideStation {station_id} if station_id==station));
        v.doors.retain(|d| local(d.pos));
        v.rooms.clear();
        v.obstacles.retain(|p| local(*p));
        v.reagent = None;
        v.reagent_catalog.clear();
        v.physical_events.clear();
        v.room_capabilities.clear();
        v.interlocks.clear();
        v.task_blocks.clear();
        v.reservations.clear();
        v.wait_queue.clear();
        v.logs.clear();
        v.completions.clear();
        v.cancellations.clear();
        v.completed_count = 0;
        v.cancelled_count = 0;
        v.quantities = Default::default();
        v.paused = true;
        Ok(v)
    }
}
