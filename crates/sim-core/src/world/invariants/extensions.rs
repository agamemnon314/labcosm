use super::World;
use std::collections::HashSet;
impl World {
    pub(in crate::world) fn validate_equipment_definitions(&self) -> Result<(), String> {
        for s in &self.stations {
            let cap = s.equipment;
            if cap.thermal_cycle.is_some_and(|d| !d.valid())
                || cap.supervision.is_some_and(|x| x.get() > 1000)
                || (cap.remote_credential.is_some() && cap.remote_console.is_none())
                || cap.remote_console.is_some_and(|p| !self.nav.is_walkable(p))
                || cap
                    .service
                    .and_then(|d| d.spare)
                    .is_some_and(|id| !self.reagents.contains_key(&id))
                || cap.course.is_some_and(|d| {
                    d.assessor == d.mentor
                        || self.worker_idx(d.assessor).is_none()
                        || self.worker_idx(d.mentor).is_none()
                        || s.extra_interaction_pos.is_empty()
                })
            {
                return Err(format!("unavailable equipment definition on {}", s.id));
            }
        }
        Ok(())
    }
    pub(super) fn validate_physical_extensions(&self) -> Result<(), String> {
        for s in &self.stations {
            let svc = s.service_state;
            if let Some(def) = s.equipment.service {
                if (svc.spare_committed && (def.spare.is_none() || svc.worked == 0))
                    || (svc.job.is_some() && def.spare.is_some() && !svc.spare_committed)
                    || svc.worked > def.max_intervals.get()
                    || svc.fault != (svc.worked == def.max_intervals.get())
                {
                    return Err("invalid service interval history".into());
                }
            } else if !svc.is_default() {
                return Err("service state without service definition".into());
            }
            if svc.job.is_some_and(|id| {
                !self.workers.iter().any(|w| {
                    w.cur_job
                        .as_ref()
                        .is_some_and(|j| j.id == id && j.target_station == Some(s.id))
                        && w.cur_driver
                            .as_ref()
                            .and_then(|d| d.cur_toil())
                            .is_some_and(|t| matches!(t.action,crate::ToilAction::Maintain{station_id,generation} if station_id==s.id && generation==svc.generation) && Some(t.default_duration)==s.equipment.service.map(|d|d.repair_ticks.get()))
                })
            }) {
                return Err("invalid service owner".into());
            }
            if s.reserve_left > s.equipment.room_protection.map_or(0, |d| d.reserve_ticks)
                || s.equipment.supervision.is_some_and(|x| x.get() > 1000)
            {
                return Err("invalid equipment capacity".into());
            }
            if let Some(p) = &s.autonomous_process {
                match (p.thermal, s.equipment.thermal_cycle) {
                    (Some(state), Some(def))
                        if state.valid(def)
                            && state.remaining(def) == p.ticks_remaining
                            && p.mode.auto_ticks == crate::ThermalCycle::new().remaining(def) => {}
                    (None, None) => {}
                    _ => return Err("invalid thermal run".into()),
                }
            }
            if s.active_batch
                .as_ref()
                .is_some_and(|b| b.operation != s.equipment.operation)
                || s.autonomous_process
                    .as_ref()
                    .is_some_and(|p| p.operation != s.equipment.operation)
            {
                return Err("admitted operation definition mismatch".into());
            }
        }
        for sample in &self.samples {
            if sample
                .last_process
                .is_some_and(|id| id.0 == 0 || id.0 >= self.ids.next_process_id)
                || matches!(sample.claim, Some(crate::MaterialClaim::Process(id)) if sample.last_process != Some(id))
                || matches!(sample.claim, Some(crate::MaterialClaim::Batch(st)) if self.stations[self.station_idx(st).ok_or("missing batch station")?].active_batch.as_ref().map(|b|b.id) != sample.last_process)
            {
                return Err("invalid material process provenance".into());
            }
        }
        self.validate_training_records()
    }
    fn validate_timed_operator_job(&self, w: &crate::WorkerState) -> Result<(), String> {
        if let Some(crate::ToilAction::Maintain {
            station_id,
            generation,
        }) = w
            .cur_driver
            .as_ref()
            .and_then(|d| d.cur_toil())
            .map(|t| t.action)
        {
            let st = self
                .station_idx(station_id)
                .ok_or("missing service station")?;
            let service = self.stations[st].service_state;
            if service.generation != generation || service.job != w.cur_job.as_ref().map(|j| j.id) {
                return Err("unowned maintenance job".into());
            }
        }
        if let Some(job) = &w.cur_job
            && let Some(driver) = &w.cur_driver
        {
            let installation = job.kind.is_batch_load()
                || driver
                    .toils
                    .iter()
                    .any(|t| matches!(t.action, crate::ToilAction::LoadSampleAndStart { .. }));
            let operation = job
                .target_station
                .and_then(|id| self.equipment(id)?.operation);
            if (installation || driver.admitted_operation.is_some())
                && driver.admitted_operation != operation
            {
                return Err("installed operation differs from timed action".into());
            }
            for t in &driver.toils {
                if let crate::ToilAction::UnloadChamber {
                    sample_id,
                    process: Some(pid),
                    ..
                } = t.action
                    && self.sample_process(sample_id) != Some(pid)
                {
                    return Err("stale unload receipt".into());
                }
            }
        }
        Ok(())
    }
    fn validate_training_records(&self) -> Result<(), String> {
        let mut seen = HashSet::new();
        for w in &self.workers {
            self.validate_timed_operator_job(w)?;
            for cred in &w.training.credentials {
                if let Some(id) = cred.issued_by_session
                    && !w.training.courses.iter().any(|c| {
                        c.session == id
                            && c.assessed.is_some_and(|(_, t)| {
                                self.equipment(c.station)
                                    .and_then(|s| s.course)
                                    .is_some_and(|def| {
                                        def.scope == cred.scope
                                            && cred.expires_at
                                                == Some(crate::SimTick(
                                                    t.0.saturating_add(def.validity.get()),
                                                ))
                                    })
                            })
                    })
                {
                    return Err("credential without matching assessment".into());
                }
            }
            for c in &w.training.courses {
                let def = self
                    .equipment(c.station)
                    .and_then(|st| st.course)
                    .ok_or("missing training definition")?;
                if c.assessed.is_some()
                    && w.training
                        .credentials
                        .iter()
                        .filter(|g| g.issued_by_session == Some(c.session))
                        .count()
                        != 1
                    || c.session.0 == 0
                    || c.session.0 >= self.ids.next_job_id
                    || self.coop_sessions.iter().any(|g| g.id == c.session)
                    || !seen.insert(c.session)
                    || c.finished > self.now_tick()
                    || c.mentor != def.mentor
                    || c.mentor == w.id
                    || c.assessed.is_some_and(|(a, t)| {
                        a != def.assessor
                            || a == w.id
                            || a == c.mentor
                            || t < c.finished
                            || t > self.now_tick()
                    })
                {
                    return Err("invalid training assessment".into());
                }
            }
        }
        for g in &self.coop_sessions {
            if let Some(trainee) = g.trainee
                && (g.members.len() != 2
                    || g.members[1].worker != trainee
                    || !g
                        .station
                        .and_then(|id| self.equipment(id)?.course)
                        .is_some_and(|c| c.mentor == g.members[0].worker))
            {
                return Err("invalid supervised training".into());
            }
        }
        Ok(())
    }
}
