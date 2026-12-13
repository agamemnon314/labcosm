//! Limited replies to individually addressed requests. A hint never creates a job.
use super::*;

impl State {
    pub fn accept_request(&mut self, t: u64, e: &Experiment, s: &Step) {
        let x = self.steps.get_mut(&s.id).unwrap();
        if let Some(r) = &mut x.request
            && !r.accepted
        {
            r.accepted = true;
            let data = json!({"generation":x.generation,"from":r.from,"to":r.to});
            self.record(t, "accept", e, Some(s), None, data);
        }
    }

    pub fn promise(&mut self, t: u64, e: &Experiment, s: &Step, p: P, expected: u64) {
        if s.witness.is_some() || self.policy().cooperation == Cooperation::Immediate {
            return;
        }
        let x = &self.steps[&s.id];
        if let Some(r) = &x.request
            && !r.accepted
            && r.to == p
            && expected < r.until
            && !self.steps.values().any(|v| v.committed_to(p))
            && self.gate(e, s, p, Right::Accept, t) == Gate::Allow
            && self.gate(e, s, p, Right::Execute, t) == Gate::Allow
        {
            self.communication.push(
                json!({"tick":t,"kind":"promise","step":s.id,"generation":x.generation,
                "sender":p,"recipient":r.from,"estimate":expected,"until":r.until}),
            );
            self.accept_request(t, e, s);
        }
    }

    /// A busy person's optional status reply exposes only their own estimated
    /// release. One reply per person and tick, at most once per request.
    pub fn reply(&mut self, c: &Case, w: &World) {
        if self.policy().prediction != Prediction::Reply {
            return;
        }
        let mut announced = Map::new();
        for step in c.experiments.iter().flat_map(|e| &e.steps) {
            if let Some(run) = &self.steps[&step.id].running
                && run.process.is_none()
            {
                for (&member, &job) in &run.members {
                    announced.insert(
                        (member, job),
                        run.estimate.saturating_sub(step.auto_ticks.unwrap_or(0)),
                    );
                }
            }
        }
        let mut sent = Set::new();
        let t = w.now_tick().0;
        for e in &c.experiments {
            for s in &e.steps {
                let x = self.steps.get_mut(&s.id).unwrap();
                let Some(r) = &mut x.request else { continue };
                let p = r.to;
                if r.accepted
                    || r.responded
                    || sent.contains(&p)
                    || self.away.contains_key(&p)
                    || self.wait.contains_key(&p)
                {
                    continue;
                }
                let Some(person) = w.observe_person(p) else {
                    continue;
                };
                if !person.busy || !person.on_duty || person.recovering_fatigue {
                    continue;
                }
                let end = person
                    .active_job_id
                    .and_then(|job| announced.get(&(p, job)))
                    .copied()
                    .unwrap_or(t);
                let estimate = end.max(t.saturating_add(person.ticks_remaining.max(1)));
                self.communication.push(
                    json!({"tick":t,"kind":"busy","step":s.id,"generation":x.generation,
                    "sender":p,"recipient":r.from,"estimate":estimate,"until":r.until}),
                );
                r.responded = true;
                sent.insert(p);
                if estimate >= r.until {
                    self.memory
                        .get_mut(&r.from)
                        .unwrap()
                        .retry_peer
                        .entry(s.id.clone())
                        .or_default()
                        .insert(p, estimate);
                    self.revoke(t, e, s, "stale");
                }
            }
        }
    }

    /// Close a future obligation after the final legal commit opportunity.
    /// Recovery may return it earlier on observed loss of a feasible plan.
    pub fn close_promises(&mut self, c: &Case, t: u64, viable: &Set<&str>) {
        let mode = self.policy().cooperation;
        if mode == Cooperation::Immediate {
            return;
        }
        for e in &c.experiments {
            for s in &e.steps {
                let x = &self.steps[&s.id];
                let Some(r) = &x.request else { continue };
                if x.running.is_some() || !r.accepted {
                    continue;
                }
                if t + 1 >= r.until
                    || mode == Cooperation::Recover && !viable.contains(s.id.as_str())
                {
                    self.memory
                        .get_mut(&r.from)
                        .unwrap()
                        .retry_peer
                        .entry(s.id.clone())
                        .or_default()
                        .insert(r.to, r.until);
                    self.revoke(t, e, s, "stale");
                }
            }
        }
    }
}
