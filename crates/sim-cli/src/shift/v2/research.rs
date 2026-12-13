//! Public capability catalogue, sealed responses and a single live shift.
//! A projection has no reference to the response table or final target.
use super::*;
use std::io::{self, Write};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    version: String,
    lab: Case,
    project: Project,
    truth: Truth,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    targets: Vec<String>,
    prior: Vec<u32>,
    budget: u64,
    deadline: u64,
    caps: Vec<Capability>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Capability {
    id: String,
    group: String,
    requires: Vec<String>,
    cost: u64,
    duration: u64,
    delay: u64,
    station: usize,
    likelihood: Vec<Vec<u32>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Truth {
    target: usize,
    values: Map<String, usize>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum CommandBody {
    Preview {
        tick: u64,
        paths: Vec<Vec<Vec<String>>>,
    },
    Run {
        tick: u64,
        batch: Vec<String>,
    },
    Finish {
        tick: u64,
        target: usize,
    },
}

fn weights(row: &[u32], n: usize) -> bool {
    row.len() == n && row.iter().any(|&v| v > 0) && row.iter().all(|&v| v <= 1_000_000)
}
impl Input {
    fn validate(&self, scene: &ScenarioDef) -> Result<(), String> {
        let p = &self.project;
        let n = p.targets.len();
        if self.version != "research-v1"
            || self.lab.version != "shift-v2"
            || !(2..=6).contains(&n)
            || self.truth.target >= n
            || !weights(&p.prior, n)
            || p.prior.contains(&0)
            || p.targets.iter().any(String::is_empty)
            || p.targets.iter().collect::<Set<_>>().len() != n
            || !(2..=16).contains(&p.budget)
            || !(6..=60).contains(&p.deadline)
            || self.lab.horizon != p.deadline
            || !(2..=10).contains(&p.caps.len())
            || self.lab.experiments.len() != p.caps.len()
            || !self.lab.events.is_empty()
            || !self.lab.boundaries.is_empty()
            || self.truth.values.len() != p.caps.len()
        {
            return Err("invalid research problem".into());
        }
        let stations: Vec<_> = std::iter::once(&scene.station)
            .chain(&scene.extra_stations)
            .map(|s| s.id)
            .collect();
        let mut seen = Set::new();
        for (c, e) in p.caps.iter().zip(&self.lab.experiments) {
            let bins = c.likelihood.first().map_or(0, Vec::len);
            if c.id != e.id
                || c.group.is_empty()
                || e.known != 0
                || e.arrival != 0
                || e.due != p.deadline
                || c.delay != e.confirm
                || c.delay > 6
                || !(1..=6).contains(&c.duration)
                || c.station > 1
                || e.steps
                    .iter()
                    .rev()
                    .skip(1)
                    .any(|step| !e.steps.iter().any(|s| s.after.contains(&step.id)))
                || e.steps.last().is_none_or(|s| {
                    s.choices
                        .iter()
                        .any(|&(_, m, d)| stations.get(c.station) != Some(&m) || d != c.duration)
                })
                || c.requires.iter().any(|a| !seen.contains(a))
                || !seen.insert(c.id.clone())
                || !(1..=p.budget).contains(&c.cost)
                || !(2..=4).contains(&bins)
                || c.likelihood.len() != n
                || c.likelihood.iter().any(|r| !weights(r, bins))
                || self.truth.values.get(&c.id).is_none_or(|&v| v >= bins)
            {
                return Err("invalid capability, recipe or response".into());
            }
        }
        Ok(())
    }
}

struct Lab {
    world: World,
    state: State,
    live: Case,
    remaining: u64,
}
impl Lab {
    fn tick(&self) -> u64 {
        self.world.now_tick().0
    }
    fn pending(&self) -> Vec<&str> {
        self.live
            .experiments
            .iter()
            .filter(|e| !self.state.orders[&e.id].delivered)
            .map(|e| e.id.as_str())
            .collect()
    }
    fn project(&self, templates: &Case) -> Self {
        Self {
            world: self.world.clone(),
            state: self.state.branch(templates, false),
            live: self.live.clone(),
            remaining: self.remaining,
        }
    }
    // Validate the entire batch before charging or activating any recipe.
    fn execute(
        &mut self,
        p: &Project,
        templates: &Case,
        batch: &[String],
    ) -> Result<Vec<String>, String> {
        let now = self.tick();
        let count = self.pending().len() + batch.len();
        if now >= p.deadline
            || !(1..=2).contains(&count)
            || batch.iter().collect::<Set<_>>().len() != batch.len()
        {
            return Err("invalid concurrency, wait or deadline".into());
        }
        let mut left = self.remaining;
        let mut work = vec![];
        for id in batch {
            let k = p
                .caps
                .iter()
                .position(|c| c.id == *id)
                .ok_or("unknown capability")?;
            let c = &p.caps[k];
            if self.live.experiments.iter().any(|e| e.id == *id)
                || c.requires.iter().any(|a| !self.state.orders[a].delivered)
            {
                return Err("duplicate or unavailable input".into());
            }
            left = left.checked_sub(c.cost).ok_or("over budget")?;
            let mut e = templates.experiments[k].clone();
            e.known = now;
            e.arrival = now;
            work.push(e);
        }
        self.live.experiments.extend(work);
        self.remaining = left;
        while self.tick() < p.deadline {
            let start = self.state.facts.len();
            self.state
                .advance(&self.live, &mut self.world, "none", false, None)?;
            let ids: Vec<_> = self.state.facts[start..]
                .iter()
                .filter(|f| f["kind"] == "delivery")
                .map(|f| f["id"].as_str().unwrap().to_owned())
                .collect();
            if !ids.is_empty() {
                return Ok(ids);
            }
        }
        Ok(vec![])
    }
    fn preview(
        &self,
        p: &Project,
        templates: &Case,
        paths: Vec<Vec<Vec<String>>>,
    ) -> Result<Value, String> {
        if !(1..=512).contains(&paths.len()) {
            return Err("preview width".into());
        }
        let mut list = vec![];
        for path in paths {
            if !(1..=3).contains(&path.len()) {
                return Err("preview depth".into());
            }
            let mut branch = self.project(templates);
            let mut steps = vec![];
            for batch in path {
                let ids = branch.execute(p, templates, &batch)?;
                steps.push(json!({"tick":branch.tick(),"published":ids,"pending":branch.pending(),"budget":branch.remaining}));
            }
            list.push(steps);
        }
        Ok(json!({"version":"research-v1","tick":self.tick(),"paths":list}))
    }
}

fn send(value: &Value) -> Result<(), String> {
    println!("{value}");
    io::stdout().flush().map_err(|e| e.to_string())
}

pub(in crate::shift) fn research(args: &[String], raw: &str) -> Result<(), String> {
    if args.len() != 2 {
        return Err("research expects input and trace".into());
    }
    let input: Input = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let p = &input.project;
    let templates = &input.lab;
    let path = Path::new(&args[0]).parent().unwrap().join(&templates.world);
    let scene: ScenarioDef = serde_json::from_str(&read(&path)?).map_err(|e| e.to_string())?;
    input.validate(&scene)?;
    let world = World::new_physical_only(scene.split().0).map_err(|e| e.to_string())?;
    let state = templates.init(&world)?;
    let mut lab = Lab {
        state,
        world,
        live: templates.clone(),
        remaining: p.budget,
    };
    lab.live.experiments.clear();
    let mut frames = vec![];
    let mut evidence = vec![];
    let mut previews = 0;
    let mut query_count = 0;
    let (answer, at) = loop {
        let tick = lab.tick();
        let obs = json!({"version":"research-v1","tick":tick,"project":p,"budget":lab.remaining,
            "evidence":evidence,"pending":lab.pending()});
        send(&obs)?;
        let mut queries = vec![];
        let mut line = String::new();
        let (target, raw) = loop {
            line.clear();
            io::stdin()
                .read_line(&mut line)
                .map_err(|e| e.to_string())?;
            let raw: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
            let command: CommandBody =
                serde_json::from_value(raw.clone()).map_err(|e| e.to_string())?;
            match command {
                CommandBody::Preview { tick: t, paths } if t == tick && queries.len() < 8 => {
                    query_count += paths.len();
                    let reply = lab.preview(p, templates, paths)?;
                    previews += 1;
                    send(&reply)?;
                    queries.push(json!({"request":raw,"response":reply}));
                }
                CommandBody::Run { tick: t, batch } if t == tick => {
                    let ids = lab.execute(p, templates, &batch)?;
                    for id in ids {
                        evidence.push(
                            json!({"id":id,"tick":lab.tick(),"value":input.truth.values[&id]}),
                        );
                    }
                    break (None, raw);
                }
                CommandBody::Finish { tick: t, target }
                    if t == tick && target < p.targets.len() =>
                {
                    break (Some(target), raw);
                }
                _ => return Err("stale, too many queries or invalid conclusion".into()),
            }
        };
        frames.push(json!({"observation":obs,"queries":queries,"command":raw}));
        if let Some(answer) = target {
            break (answer, tick);
        }
    };
    while lab.tick() < p.deadline {
        lab.state
            .advance(&lab.live, &mut lab.world, "none", false, None)?;
    }
    let physical = json!({"version":"shift-v2","case":templates.id,"mode":"none","horizon":p.deadline,
        "observed_until":lab.tick(),"manifest":lab.live,"frames":[],"facts":lab.state.facts,
        "fact_count":lab.state.facts.len(),"decisions":lab.state.decisions,"world_digest":lab.world.state_digest(),
        "receipts":["start","physical","release","delivery","ask","accept","stale","expired","decline","setup_complete","window_failed"]});
    let trace = json!({"version":"research-v1","frames":frames,"answer":answer,"at":at,"spent":p.budget-lab.remaining,
        "success":answer==input.truth.target,"physical":physical,"previews":previews,"paths":query_count});
    fs::write(
        &args[1],
        serde_json::to_vec(&trace).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    send(&json!({"version":"research-v1","end":true}))
}
