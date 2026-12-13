use super::*;
#[derive(Serialize, Deserialize)]
struct Checkpoint {
    config: Value,
    world: String,
    state: State,
}
impl State {
    fn settle_process(
        &mut self,
        e: &Experiment,
        s: &Step,
        v: &sim_core::WorldView,
        events: &[sim_core::PhysicalEvent],
    ) -> Result<bool, String> {
        use sim_core::PhysicalEventKind as EventKind;
        let t = v.now_tick.0;
        let Some(r) = self.steps[&s.id].running.as_ref() else {
            return Ok(false);
        };
        let j = r.job;
        if let Some(pid) = r.process {
            if let Some(ev)=events.iter().find(|ev|matches!(ev.kind,EventKind::ProcessPhysicallyCompleted{station,process} if process==pid && station==r.station)){
                        let x=self.steps.get_mut(&s.id).unwrap();
                        let run=x.running.take().unwrap();
                        x.done=Some(ev.tick.0);
                        x.request=None;
                        let mem=self.memory.get_mut(&run.person).unwrap();
                        *mem.practice.entry(run.station).or_default()+=1;
                        mem.last=Some(run.station);
                        self.record(t,"physical",e,Some(s),Some(j),json!(ev));
                        self.record(t,"release",e,Some(s),Some(j),json!({"members":run.members,"station":run.station}));
                    } else if !v.stations.iter().any(|st|st.process.as_ref().is_some_and(|p|p.id==pid)){
                        return Err("lost physical process".into())
                    }
            return Ok(true);
        }
        if s.auto_ticks.is_some()
            && let Some(process) = v
                .stations
                .iter()
                .filter_map(|a| a.process.as_ref())
                .find(|p| p.setup_job_id == j)
        {
            if !events.iter().any(|ev|matches!(ev.kind,EventKind::ProcessStarted{station,process:id} if id==process.id && station==r.station)){
                        return Err("missing process start".into())
                    }
            let data = json!({"process":process.id,"station":r.station,"worker":r.person});
            // The physical process retains the station. The operator's accepted
            // assistance ends with setup and must not reserve them for the cycle.
            let step = self.steps.get_mut(&s.id).unwrap();
            step.running.as_mut().unwrap().process = Some(process.id);
            step.request = None;
            self.record(t, "setup_complete", e, Some(s), Some(j), data);
            return Ok(true);
        }
        Ok(false)
    }
    pub fn settle(&mut self, case: &Case, world: &World) -> Result<(), String> {
        let v = world.view();
        let t = v.now_tick.0;
        use sim_core::PhysicalEventKind as EventKind;
        let events = &world.physical_events()[self.physical_cursor..];
        self.physical_cursor += events.len();
        self.wake |= events.iter().any(|ev| {
            matches!(
                ev.kind,
                EventKind::EquipmentServiced { .. } | EventKind::EquipmentFault { .. }
            )
        });
        for e in &case.experiments {
            for s in &e.steps {
                if s.auto_ticks.is_some() && self.settle_process(e, s, &v, events)? {
                    continue;
                }
                let Some(r) = self.steps[&s.id].running.as_ref() else {
                    continue;
                };
                let j = r.job;
                let done = v.completions.iter().find(|c| c.job_id == j);
                let cancelled = v.cancellations.iter().find(|c| c.job_id == Some(j));
                if done.is_none() && cancelled.is_none() {
                    if !v.workers.iter().any(|p| p.active_job_id == Some(j)) {
                        return Err(format!("lost physical job {j:?}"));
                    }
                    continue;
                }
                if done.is_some() && cancelled.is_some()
                    || r.members.is_empty()
                    || v.reservations
                        .iter()
                        .any(|a| r.members.values().any(|m| *m == a.job_id))
                    || v.workers.iter().any(|p| {
                        p.active_job_id
                            .is_some_and(|id| r.members.values().any(|m| *m == id))
                    })
                {
                    return Err("invalid terminal receipt or premature release".into());
                }
                let x = self.steps.get_mut(&s.id).unwrap();
                let r = x.running.take().unwrap();
                x.request = None;
                if let Some(receipt) = done {
                    x.done = Some(receipt.completed_tick.0);
                    let mem = self.memory.get_mut(&r.person).unwrap();
                    *mem.practice.entry(r.station).or_default() += 1;
                    mem.last = Some(r.station);
                    self.record(t, "physical", e, Some(s), Some(j), json!(receipt));
                } else {
                    x.paused = r.stopping;
                    self.record(t, "stopped", e, Some(s), Some(j), json!(cancelled));
                }
                self.record(
                    t,
                    "release",
                    e,
                    Some(s),
                    Some(j),
                    json!({"members":r.members,"station":r.station}),
                );
            }
            let o = self.orders.get_mut(&e.id).unwrap();
            if o.completed.is_none() && e.steps.iter().all(|s| self.steps[&s.id].done.is_some()) {
                o.completed = Some(t);
            }
            if !o.failed
                && !o.withdrawn
                && !o.delivered
                && o.completed.is_some_and(|at| at + e.confirm <= t)
            {
                o.delivered = true;
                self.record(t, "delivery", e, None, None, json!({}));
            }
        }
        Ok(())
    }
    fn events(&mut self, c: &Case, w: &mut World) {
        let t = w.now_tick().0;
        if c.boundaries.contains(&t) {
            self.wake = true;
            self.decisions.push(json!({"tick":t,"boundary":true}));
        }
        for periods in [&mut self.away, &mut self.wait] {
            periods.retain(|_, end| {
                self.wake |= *end == t;
                *end > t
            });
        }
        while let Some(event) = c.events.get(self.cursor).filter(|e| e.tick == t) {
            let outcome = match &event.change {
                Change::Away { worker, until } => {
                    let end = self.away.entry(*worker).or_default();
                    self.wake |= *until > *end;
                    *end = (*end).max(*until);
                    json!({"until":end})
                }
                Change::Fault { station } => {
                    let result = w.apply_intervention(WorldIntervention::FaultStation {
                        station_id: *station,
                    });
                    self.wake |= matches!(result, CommandOutcome::EquipmentUpdated { .. });
                    json!(result)
                }
                Change::Withdraw { id } => {
                    // Only an actual withdrawal creates a public wake via record().
                    // Rejected attempts remain in the trusted trace.
                    let e = c.experiments.iter().find(|e| e.id == *id).unwrap();
                    let o = self.orders.get_mut(id).unwrap();
                    if o.completed.is_some() && !o.withdrawn && !o.delivered {
                        o.withdrawn = true;
                        self.record(t, "withdrawn", e, None, None, json!({}));
                        json!("withdrawn")
                    } else {
                        json!("not_awaiting_confirmation")
                    }
                }
            };
            self.decisions
                .push(json!({"tick":t,"index":self.cursor,"event":event,"outcome":outcome}));
            self.cursor += 1;
        }
        for e in &c.experiments {
            if t < e.known || self.orders[&e.id].completed.is_some() || self.orders[&e.id].failed {
                continue;
            }
            self.wake |= t == e.known || t == e.arrival;
            for s in &e.steps {
                let x = &self.steps[&s.id];
                if x.done.is_some() || x.running.is_some() {
                    continue;
                }
                if let Some((start, end)) = self.window(e, s) {
                    self.wake |= t == start;
                    if end.is_some_and(|max| t > max) {
                        self.orders.get_mut(&e.id).unwrap().failed = true;
                        self.record(t, "window_failed", e, Some(s), None, json!({"end":end}));
                        for step in &e.steps {
                            self.revoke(t, e, step, "stale");
                            self.steps.get_mut(&step.id).unwrap().forced = None;
                        }
                        break;
                    }
                }
                if x.request
                    .as_ref()
                    .is_some_and(|r| !r.accepted && t >= r.until)
                {
                    self.revoke(t, e, s, "expired");
                }
            }
        }
    }
    pub fn revoke(&mut self, t: u64, e: &Experiment, s: &Step, kind: &str) {
        let x = self.steps.get_mut(&s.id).unwrap();
        if let Some(r) = x.request.take() {
            if r.accepted
                && x.running.is_none()
                && self
                    .study
                    .as_ref()
                    .and_then(|s| s.policy)
                    .is_some_and(|p| p.cooperation != Cooperation::Immediate)
            {
                self.communication.push(
                    json!({"tick":t,"kind":"released","step":s.id,"generation":x.generation,
                        "sender":r.to,"recipient":r.from,"until":r.until}),
                );
            }
            let generation = x.generation;
            if self.policy().learning == Learning::Feedback && matches!(kind, "expired" | "decline")
            {
                let cooldown = if self.ablates(Treatment::A05) { 8 } else { 4 };
                self.memory
                    .get_mut(&r.from)
                    .unwrap()
                    .retry_peer
                    .entry(s.id.clone())
                    .or_default()
                    .entry(r.to)
                    .and_modify(|next| *next = (*next).max(t + cooldown))
                    .or_insert(t + cooldown);
            }
            let data = json!({"generation":generation,"from":r.from,"to":r.to});
            self.record(t, kind, e, Some(s), None, data);
        }
    }
    pub(super) fn advance(
        &mut self,
        c: &Case,
        w: &mut World,
        mode: &str,
        profiles: bool,
        replay: Option<&[Value]>,
    ) -> Result<(), String> {
        self.events(c, w);
        let t = w.now_tick().0;
        if mode != "none"
            && (self.wake || self.next.is_some_and(|n| n <= t) || self.calendar.changed(w))
        {
            self.wake = false;
            let reply = if let Some(log) = replay {
                Some(log.get(self.frames.len()).ok_or("missing reply")?)
            } else {
                None
            };
            self.manage(c, w, mode, profiles, reply)?;
        }
        self.progress(c, w)
    }

    pub(super) fn progress(&mut self, c: &Case, w: &mut World) -> Result<(), String> {
        self.decide(c, w);
        self.calendar.account(w);
        w.step_tick();
        self.settle(c, w)
    }
}

pub(in crate::shift) fn run(args: &[String], raw: &str) -> Result<(), String> {
    let base = Path::new(&args[0]);
    let case: Case = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let manifest: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let scene = read(&base.parent().unwrap().join(&case.world))?;
    let mut scenario: ScenarioDef = serde_json::from_str(&scene).map_err(|e| e.to_string())?;
    let super::super::Options {
        mode,
        profiles,
        save,
        resume,
        fork,
        study,
        forecast,
    } = super::super::parse_options(args, true)?;
    let study = study.map(Study::load).transpose()?;
    let mut config = json!({"case":case,"scene":scene,"mode":mode,"profiles":profiles});
    if let Some(s) = &study {
        Scope::validate(&s.organization, &case)?;
        config["study"] = json!(s);
    }
    let calendar = study
        .as_ref()
        .and_then(|s| s.calendar.as_ref())
        .map(|policy| Calendar::prepare(&mut scenario, policy, case.horizon))
        .transpose()?
        .unwrap_or_default();
    let capability = if let Some(kind) = forecast {
        config["forecast"] = json!(kind);
        Some(Forecast::new(kind, &scenario, study.as_ref())?)
    } else {
        None
    };
    let mut initial = World::new_physical_only(scenario.split().0).map_err(|e| e.to_string())?;

    let mut prefix = case.init(&initial)?;
    prefix.study = study.clone();
    prefix.calendar = calendar.clone();
    prefix.forecast = capability.clone();
    let (mut world, mut state) = if let Some(file) = resume {
        let saved: Checkpoint =
            serde_json::from_str(&read(Path::new(file))?).map_err(|e| e.to_string())?;
        let restored = World::load_snapshot_json(&saved.world).map_err(|e| e.to_string())?;
        let at = restored.now_tick().0;
        let prior: Case =
            serde_json::from_value(saved.config["case"].clone()).map_err(|e| e.to_string())?;
        let mut comparable = saved.config.clone();
        let mut expected = config.clone();
        if fork {
            for cfg in [&mut comparable, &mut expected] {
                let value = &mut cfg["case"];
                value["disable_wait"] = Value::Null;
                value["people"] = Value::Null;
                value["events"]
                    .as_array_mut()
                    .ok_or("invalid events")?
                    .retain(|ev| ev["tick"].as_u64().is_none_or(|n| n < at));
            }
        }
        if comparable != expected || at > case.horizon {
            return Err("checkpoint configuration mismatch".into());
        }
        prefix = prior.init(&initial)?;
        prefix.study = study.clone();
        prefix.calendar = calendar;
        prefix.forecast = capability;
        while initial.now_tick().0 < at {
            prefix.advance(
                &prior,
                &mut initial,
                mode,
                profiles,
                Some(&saved.state.frames),
            )?;
        }
        if initial.save_snapshot() != restored.save_snapshot()
            || json!(prefix) != json!(saved.state)
        {
            return Err("checkpoint diverges from replay".into());
        }
        (restored, saved.state)
    } else {
        (initial, prefix)
    };
    if save.is_some_and(|(t, _)| t < world.now_tick().0 || t > case.horizon) {
        return Err("checkpoint tick out of range".into());
    }
    loop {
        let t = world.now_tick().0;
        if let Some((at, file)) = save
            && at == t
        {
            let snap = Checkpoint {
                config: config.clone(),
                world: world.save_snapshot_json().map_err(|e| e.to_string())?,
                state,
            };
            super::super::write(file, &snap)?;
            state = snap.state;
        }
        if t == case.horizon {
            break;
        }
        state.advance(&case, &mut world, mode, profiles, None)?;
    }
    let mut report = json!({"version":"shift-v2","case":case.id,"horizon":case.horizon,"mode":mode,"profiles":profiles,
    "manifest":manifest,"fact_count":state.facts.len(),
    "observed_until":world.now_tick(),"facts":state.facts,"decisions":state.decisions,"frames":state.frames,
    "world_digest":world.state_digest(),"event_cursor":state.cursor,"receipts":["start","physical","setup_complete","release","delivery","stopped","withdrawn","ask","accept","expired","decline","stale","assign","direct","window_failed"]});
    if let Some(s) = &study {
        report["study"] = json!(s);
        if s.policy.is_some() {
            report["communication"] = json!(state.communication);
        }
        if !s.organization.is_empty() {
            report["office"] = state.office.report();
        }
    }
    if let Some(kind) = forecast {
        report["forecast_mode"] = json!(kind);
    }
    if !state.calendar.is_disabled() {
        report["calendar"] = state.calendar.report(&world);
    }
    fs::write(
        &args[1],
        serde_json::to_vec(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if mode != "none" {
        println!(
            "{}",
            json!({"version":"shift-v2","end":true,"tick":case.horizon,"replies":state.replies})
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_cycle_releases_helper_before_releasing_station() {
        let mut case: Case =
            serde_json::from_str(include_str!("../../../../../scenarios/shifts/handoff.json"))
                .unwrap();
        let scene: ScenarioDef =
            serde_json::from_str(include_str!("../../../../../scenarios/shifts/pair.json"))
                .unwrap();
        let mut world = World::new_physical_only(scene.split().0).unwrap();
        let steps = &mut case.experiments[0].steps;
        steps.remove(0);
        steps[0].after.clear();
        steps[0].auto_ticks = Some(4);
        let helper = steps[0].choices[0].0;
        let id = steps[0].id.clone();
        let mut state = case.init(&world).unwrap();
        for _ in 0..3 {
            state
                .advance(&case, &mut world, "none", false, None)
                .unwrap();
        }
        let step = &state.steps[&id];
        assert!(step.running.as_ref().unwrap().process.is_some());
        assert!(!step.committed_to(helper));
        assert!(step.done.is_none());
        assert_eq!(state.facts.last().unwrap()["kind"], "setup_complete");
    }

    #[test]
    fn unpublished_or_rejected_event_has_no_observable_wakeup() {
        let mut case: Case =
            serde_json::from_str(include_str!("../../../../../scenarios/shifts/handoff.json"))
                .unwrap();
        let scene: ScenarioDef =
            serde_json::from_str(include_str!("../../../../../scenarios/shifts/pair.json"))
                .unwrap();
        let mut world = World::new_physical_only(scene.split().0).unwrap();
        let work = &mut case.experiments[0];
        work.id = "later".into();
        work.known = 5;
        work.arrival = 6;
        case.events = serde_json::from_value(json!([
            {"kind":"withdraw","id":"later","tick":1},
            {"kind":"away","worker":2,"tick":2,"until":6},
            {"kind":"away","worker":2,"tick":3,"until":4},
            {"kind":"fault","station":1,"tick":4}
        ]))
        .unwrap();
        let mut state = case.init(&world).unwrap();
        for expected in [true, false, true, false, true, true, true] {
            state.events(&case, &mut world);
            assert_eq!(state.wake, expected, "tick {:?}", world.now_tick());
            state.wake = false;
            world.step_tick();
            state.settle(&case, &world).unwrap();
        }
        assert_eq!(state.cursor, 4);
        assert!(state.facts.is_empty());
    }
}
