//! Versioned role restrictions. These can only narrow the case's skill and lead sets.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Right {
    Execute,
    Delegate,
    Accept,
    Transfer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Scope {
    #[serde(default)]
    experiments: Set<String>,
    #[serde(default)]
    steps: Set<String>,
    lead: Option<P>,
    executor: Option<P>,
    #[serde(default)]
    restrictions: Vec<Restriction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Effect {
    Deny,
    Petition { approver: Option<P>, delay: u64 },
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Restriction {
    worker: Option<P>,
    right: Right,
    effect: Effect,
}

impl Scope {
    fn covers(&self, e: &Experiment, s: &Step) -> bool {
        (self.experiments.is_empty() || self.experiments.contains(&e.id))
            && (self.steps.is_empty() || self.steps.contains(&s.id))
    }
    fn rules(&self, p: P, right: Right) -> impl Iterator<Item = &Effect> {
        self.restrictions
            .iter()
            .filter(move |r| r.right == right && r.worker.is_none_or(|a| a == p))
            .map(|r| &r.effect)
    }
    pub fn validate(all: &[Self], c: &Case) -> Result<(), String> {
        for scope in all {
            if scope.experiments.iter().any(|id|!c.experiments.iter().any(|e|e.id==*id))
                || scope.steps.iter().any(|id|!c.experiments.iter().any(|e|e.steps.iter().any(|s|s.id==*id && scope.covers(e,s))))
                || scope.lead.is_some() && !scope.steps.is_empty()
                || scope.restrictions.iter().any(|r|r.worker.is_some_and(|p|!c.people.contains_key(&p)) ||
                    matches!(r.effect,Effect::Petition{approver,delay} if delay==0 || delay>c.horizon || r.right==Right::Transfer
                    || approver.is_some_and(|a|!c.people.contains_key(&a)||r.worker==Some(a)))) {
                return Err("invalid organization scope, approver or delay".into())
            }
        }
        if all.is_empty() {
            return Ok(());
        }
        for e in &c.experiments {
            for s in &e.steps {
                let applicable: Vec<_> = all.iter().filter(|a| a.covers(e, s)).collect();
                let leads: Set<_> = applicable.iter().filter_map(|a| a.lead).collect();
                let workers: Set<_> = applicable.iter().filter_map(|a| a.executor).collect();
                if leads.len() > 1
                    || workers.len() > 1
                    || leads
                        .iter()
                        .any(|p| !e.leads.contains(p) || e.owner.is_some_and(|a| a != *p))
                    || workers
                        .iter()
                        .any(|p| !s.choices.iter().any(|a| a.0 == *p) || s.witness.is_some())
                {
                    return Err("conflicting or ineligible responsibility".into());
                }
                for &p in c.people.keys() {
                    for right in [
                        Right::Execute,
                        Right::Accept,
                        Right::Delegate,
                        Right::Transfer,
                    ] {
                        if applicable.iter().flat_map(|a| a.rules(p, right)).count() > 1 {
                            return Err("overlapping permission rules".into());
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Application {
    step: String,
    worker: P,
    right: Right,
    approver: Option<P>,
    ready: u64,
    approved: Option<u64>,
}
#[derive(Serialize, Deserialize, Default)]
pub(super) struct Office {
    applications: Vec<Application>,
    log: Vec<Value>,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Gate {
    Allow,
    Deny,
    Apply(Right),
}
impl Office {
    pub fn empty(&self) -> bool {
        self.log.is_empty() && self.applications.is_empty()
    }
    pub fn report(&self) -> Value {
        json!({"messages":self.log,"applications":self.applications})
    }
}

impl State {
    fn scopes<'a>(&'a self, e: &'a Experiment, s: &'a Step) -> impl Iterator<Item = &'a Scope> {
        self.study
            .iter()
            .flat_map(|st| &st.organization)
            .filter(move |a| a.covers(e, s))
    }
    pub fn role(&self, e: &Experiment, s: &Step) -> (Option<P>, Option<P>) {
        self.scopes(e, s).fold((None, None), |(lead, executor), a| {
            (lead.or(a.lead), executor.or(a.executor))
        })
    }
    pub fn gate(&self, e: &Experiment, s: &Step, p: P, right: Right, t: u64) -> Gate {
        match self.scopes(e, s).flat_map(|a| a.rules(p, right)).next() {
            None => Gate::Allow,
            Some(Effect::Deny) => Gate::Deny,
            Some(Effect::Petition { .. }) => match self
                .office
                .applications
                .iter()
                .find(|a| a.worker == p && a.step == s.id && a.right == right)
            {
                Some(a) if a.approved.is_some_and(|at| at < t) => Gate::Allow,
                Some(_) => Gate::Deny,
                None => Gate::Apply(right),
            },
        }
    }
    pub fn petition(&mut self, t: u64, e: &Experiment, s: &Step, p: P, right: Right) {
        if self.gate(e, s, p, right, t) != Gate::Apply(right) {
            return;
        }
        let Some(Effect::Petition { approver, delay }) = self
            .scopes(e, s)
            .flat_map(|a| a.rules(p, right))
            .next()
            .cloned()
        else {
            return;
        };
        // A roster-wide rule cannot give anyone the right to sign their own request.
        let approver = approver.filter(|a| *a != p);
        let ready = t + delay;
        self.office.applications.push(Application {
            step: s.id.clone(),
            worker: p,
            right,
            approver,
            ready,
            approved: None,
        });
        self.office.log.push(json!({"tick":t,"kind":"petition","step":s.id,"worker":p,"right":right,"approver":approver,"ready":ready}));
    }
    pub fn review(&mut self, c: &Case, w: &World) -> Set<P> {
        let t = w.now_tick().0;
        let mut used = Set::new();
        if self.office.applications.is_empty() {
            return used;
        }
        let open: Set<_> = c
            .experiments
            .iter()
            .filter(|e| !self.orders[&e.id].failed)
            .flat_map(|e| &e.steps)
            .filter(|s| self.steps[&s.id].done.is_none() && self.steps[&s.id].running.is_none())
            .map(|s| s.id.as_str())
            .collect();
        self.office
            .applications
            .retain(|a| open.contains(a.step.as_str()));
        for a in &mut self.office.applications {
            let Some(p) = a.approver else { continue };
            if a.approved.is_some()
                || t < a.ready
                || used.contains(&p)
                || self.away.contains_key(&p)
                || self.wait.contains_key(&p)
                || self.steps.values().any(|x| x.committed_to(p))
            {
                continue;
            }
            let Some(person) = w.observe_person(p) else {
                continue;
            };
            if person.busy || !person.on_duty || person.recovering_fatigue {
                continue;
            }
            used.insert(p);
            a.approved = Some(t);
            self.office.log.push(json!({"tick":t,"kind":"approved","step":a.step,"worker":a.worker,"right":a.right,"approver":p}));
        }
        used
    }
}
