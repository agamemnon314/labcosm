//! Synthetic operations-demo-v1 and operations-demo-v2. Only World owns positions, machines and time.
//! The trusted campaign driver owns research and sends no hidden outcomes here.
use super::*;
use SampleLocation::*;
mod facility;
mod standby;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: String,
    pub layout: usize,
    pub environment: u32,
    pub seed: u64,
    pub horizon: u64,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Task {
    stations: Vec<S>,
    needs: Vec<usize>,
    worker: P,
    station: S,
    effort: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    id: String,
    project: String,
    tasks: Vec<Task>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    id: String,
    index: usize,
    worker: P,
    station: S,
    position: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    tick: u64,
    #[serde(default)]
    add: Vec<Package>,
    #[serde(default)]
    edit: Vec<Edit>,
    #[serde(default)]
    cancel: Vec<String>,
}
#[derive(Clone, Serialize)]
struct Line {
    id: String,
    project: String,
    index: usize,
    task: Task,
    carrier: usize,
    started: Option<u64>,
    loaded: Option<u64>,
    taken: bool,
    done: Option<u64>,
    reason: String,
}
#[derive(Clone, Default)]
struct Desk {
    lines: Vec<Line>,
    queues: Map<P, Vec<usize>>,
    // A carrier belongs to one attempt until every member returns.
    leases: Map<String, Vec<usize>>,
    retired: Set<String>,
    receipts: Vec<Value>,
    log: Vec<Value>,
    labour: u64,
    occupied: u64,
    moving: u64,
    spent: u64,
    waits: Map<String, u64>,
}
pub struct Campaign {
    config: Config,
    world: World,
    standby: standby::Standby,
    desk: Desk,
    scene: ScenarioDef,
    people: Map<P, Vec<S>>,
}
fn mix(seed: u64, key: &str) -> u64 {
    key.bytes().fold(seed.wrapping_add(17), |v, b| {
        (v ^ b as u64).wrapping_mul(1099511628211)
    })
}
// scripts/lab10.py paints one outline per desk sharing a window column.
// The north desk at (16, 8) shares the south window's column but has no bin.
// Only retire that outline and the exact old bin positions in this scene copy.
fn retire_tour_windows(scene: &mut ScenarioDef) {
    let shared_column_mark = sim_core::GridPos { x: 16, y: 8 };
    if let Some(aisle) = scene
        .room_zones
        .iter_mut()
        .find(|z| z.id == sim_core::RoomId(1))
    {
        aisle.floor_markings.retain(|m| {
            m.kind != sim_core::FloorMarkingKind::YellowOutline
                || m.size != sim_core::FootprintSize::default()
                || (m.pos != shared_column_mark
                    && !scene.storage_slots.iter().any(|s| s.pos == m.pos))
        });
    }
}

impl Campaign {
    pub fn new(config: Config) -> Result<Self, String> {
        let campus = config.version == "operations-demo-v2";
        if (!campus && config.version != "operations-demo-v1")
            || config.layout > 2
            || !(1..=3).contains(&config.environment)
            || !(20..=10000).contains(&config.horizon)
            || !config.horizon.is_multiple_of(20)
        {
            return Err("invalid configuration".into());
        }
        let mut scene: ScenarioDef = serde_json::from_value(
            serde_json::from_str::<Value>(tour::LAB).unwrap()["scene"].take(),
        )
        .map_err(|e| e.to_string())?;
        retire_tour_windows(&mut scene);
        scene.samples.truncate(8);
        scene.storage_slots.truncate(8);
        // Keep the original aisle projection only for historical v1 runs.
        for (i, (item, slot)) in scene
            .samples
            .iter_mut()
            .zip(&mut scene.storage_slots)
            .enumerate()
        {
            item.name = format!("周转件 {}", i + 1);
            if campus {
                continue;
            }
            slot.name = format!("交接位 {}", i + 1);
            let x = [1, 6, 13, 16, 26, 30, 9, 34][(i + config.layout * 3) % 8];
            slot.pos.x = x;
            slot.interaction_pos.x = x;
            slot.pos.y = if (i + config.layout).is_multiple_of(2) {
                8
            } else {
                12
            };
            slot.interaction_pos.y = if slot.pos.y == 8 { 9 } else { 11 };
        }
        if campus {
            facility::build(&mut scene, config.layout);
        }
        let pairs = [[1, 7], [2, 10], [3, 4], [5, 6], [8, 9]];
        let mut people = Map::new();
        for (i, w) in std::iter::once(&mut scene.worker)
            .chain(&mut scene.extra_workers)
            .enumerate()
        {
            let team = i / 2;
            let name = w.name.split('·').next().unwrap_or("").to_owned();
            w.name = format!(
                "{}·{}",
                name,
                ["仓储", "配液", "上游", "下游", "测试"][team]
            );
            people.insert(w.id, pairs[team].map(S).to_vec());
        }
        for s in std::iter::once(&mut scene.station).chain(&mut scene.extra_stations) {
            s.name = [
                "仓储甲",
                "配液甲",
                "上游甲",
                "上游乙",
                "下游甲",
                "下游乙",
                "仓储乙",
                "测试甲",
                "测试乙",
                "配液乙",
            ][s.id.0 as usize - 1]
                .into();
            if config.environment == 2 && [3, 4, 8, 9].contains(&s.id.0) {
                s.physical_mode.as_mut().unwrap().auto_ticks *= 2;
            }
        }
        let world =
            World::new_physical_only(scene.clone().split().0).map_err(|e| format!("{e:?}"))?;
        Ok(Self {
            config,
            scene,
            world,
            standby: standby::Standby::default(),
            desk: Desk::default(),
            people,
        })
    }
    pub fn floor(&self) -> WorldView {
        self.world.view()
    }
    /// Already accepted and completed events only. The desk owns this history.
    pub fn actions(&self) -> &[Value] {
        &self.desk.log
    }
    pub fn seated(&self, worker: &sim_core::WorkerView) -> bool {
        self.standby.seated(worker)
    }
    pub fn tick(&self) -> u64 {
        self.world.now_tick().0
    }
    fn valid(&self, task: &Task) -> bool {
        self.people
            .get(&task.worker)
            .is_some_and(|s| s.contains(&task.station))
            && task.stations.contains(&task.station)
            && (1..=8).contains(&task.effort)
    }
    fn validate(&self, req: &Value) -> Result<Desk, String> {
        let p: Plan = serde_json::from_value(req.clone()).map_err(|e| e.to_string())?;
        if p.tick != self.tick() || p.tick >= self.config.horizon || !p.tick.is_multiple_of(20) {
            return Err("expired decision".into());
        }
        let mut d = self.desk.clone();
        d.receipts.clear();
        for id in p.cancel {
            if !d.leases.contains_key(&id)
                || d.lines.iter().any(|l| l.id == id && l.started.is_some())
            {
                return Err("cannot cancel committed work".into());
            }
            let mut next = 0;
            let positions: Vec<_> = d
                .lines
                .iter()
                .map(|l| {
                    if l.id == id {
                        None
                    } else {
                        next += 1;
                        Some(next - 1)
                    }
                })
                .collect();
            for q in d.queues.values_mut() {
                *q = q.iter().filter_map(|&i| positions[i]).collect();
            }
            d.lines.retain(|l| l.id != id);
            d.leases.remove(&id);
        }
        for a in p.add {
            if a.id.is_empty()
                || a.id.len() > 96
                || d.leases.contains_key(&a.id)
                || d.retired.contains(&a.id)
                || a.tasks.is_empty()
                || a.tasks.len() > 16
            {
                return Err("invalid attempt".into());
            }
            let mut lanes: Vec<Vec<usize>> = vec![];
            let mut carriers = vec![];
            let mut ancestors: Vec<Set<usize>> = vec![];
            for (i, task) in a.tasks.into_iter().enumerate() {
                if !self.valid(&task) || task.needs.iter().any(|&k| k >= i) {
                    return Err("invalid assignment or dependency".into());
                }
                let mut reach = Set::new();
                for &j in &task.needs {
                    reach.insert(j);
                    reach.extend(&ancestors[j]);
                }
                let lane = lanes
                    .iter()
                    .position(|v| reach.contains(v.last().unwrap()))
                    .unwrap_or(lanes.len());
                if lane == lanes.len() {
                    let token = (0..self.scene.samples.len())
                        .find(|k| {
                            !d.leases
                                .values()
                                .flatten()
                                .chain(carriers.iter())
                                .any(|v| v == k)
                        })
                        .ok_or("inventory exhausted")?;
                    carriers.push(token);
                    lanes.push(vec![]);
                }
                lanes[lane].push(i);
                ancestors.push(reach);
                d.queues.entry(task.worker).or_default().push(d.lines.len());
                d.lines.push(Line {
                    id: a.id.clone(),
                    project: a.project.clone(),
                    index: i,
                    task,
                    carrier: carriers[lane],
                    started: None,
                    loaded: None,
                    taken: false,
                    done: None,
                    reason: "queued".into(),
                });
            }
            d.leases.insert(a.id, carriers);
        }
        for edit in p.edit {
            let i = d
                .lines
                .iter()
                .position(|l| {
                    l.id == edit.id
                        && l.index == edit.index
                        && l.started.is_none()
                        && !d.retired.contains(&l.id)
                })
                .ok_or("unknown or committed")?;
            let task = &mut d.lines[i].task;
            d.queues.get_mut(&task.worker).unwrap().retain(|x| *x != i);
            task.worker = edit.worker;
            task.station = edit.station;
            if !self.valid(task) {
                return Err("credential or station".into());
            }
            let q = d.queues.entry(task.worker).or_default();
            if edit.position > q.len() {
                return Err("queue index".into());
            }
            q.insert(edit.position, i);
        }
        Ok(d)
    }
    pub fn submit(&mut self, req: &Value) -> Result<(), String> {
        self.desk = self.validate(req)?;
        Ok(())
    }
    pub fn observe(&self) -> Value {
        let v = self.floor();
        let d = &self.desk;
        let mut staff:Vec<_>=v.workers.iter().map(|w|json!({"id":w.id,"name":w.name,"stations":self.people[&w.id],"pos":w.pos,"busy":w.busy,"period":160,"break_start":150-13*w.id.0,"break_length":10,"queue":d.queues.get(&w.id).into_iter().flatten().map(|&i|(&d.lines[i].id,d.lines[i].index)).collect::<Vec<_>>()})).collect();
        if self.config.version == "operations-demo-v2" {
            for (row, w) in staff.iter_mut().zip(&v.workers) {
                row["seated"] = self.seated(w).into();
                row["walking_to_seat"] = self.standby.walking(w).into();
                row["changing"] = w.gowning_ticks_left.into();
                row["gown"] = w.gown.short_cn().into();
            }
        }
        let stations:Vec<_>=v.stations.iter().zip(std::iter::once(&self.scene.station).chain(&self.scene.extra_stations)).map(|(s,def)|json!({"id":s.id,"name":s.name,"auto":def.physical_mode.as_ref().map(|m|m.auto_ticks),"busy":s.is_busy,"offline":s.supply_interrupted,"pos":s.interaction_pos})).collect();
        let mut status = json!({"tick":self.tick(),"horizon":self.config.horizon,"staff":staff,"stations":stations,
        "free":self.scene.samples.len()-d.leases.values().map(Vec::len).sum::<usize>(),
        "work":d.lines.iter().filter(|l|d.leases.contains_key(&l.id)).collect::<Vec<_>>(),
        "receipts":d.receipts,"cost":d.spent+d.labour+d.occupied,"stats":{"worker":d.labour,"machine":d.occupied,"move":d.moving,"material":d.spent,"blocked":d.waits}});
        if self.config.version == "operations-demo-v2" {
            status["version"] = self.config.version.clone().into();
            for (station, live) in status["stations"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .zip(&v.stations)
            {
                station["held_by"] = d
                    .lines
                    .iter()
                    .find(|l| l.task.station == live.id && l.started.is_some() && l.done.is_none())
                    .map(|l| json!([l.id, l.index]))
                    .unwrap_or(Value::Null);
            }
            status["leases"] = json!(d.leases);
            status["stores"] =
                json!(v.storage_slots.iter().enumerate().map(|(carrier,slot)| json!({
                "carrier":carrier,"pos":slot.interaction_pos,"occupied":slot.occupant.is_some(),
                "location":v.samples[carrier].location
            })).collect::<Vec<_>>());
            // Static map is emitted once per opening. The host reattaches it to later policy frames.
            if self.tick() == 0 {
                let mut tiles = vec![vec!['.'; v.room.width as usize]; v.room.height as usize];
                let zones: Vec<_> = v
                    .rooms
                    .iter()
                    .enumerate()
                    .map(|(index, room)| {
                        let key = char::from_u32('A' as u32 + index as u32).unwrap();
                        for p in &room.cells {
                            tiles[p.y as usize][p.x as usize] = key;
                        }
                        json!({"key":key,"name":room.name,"kind":room.kind})
                    })
                    .collect();
                for (y, row) in tiles.iter_mut().enumerate() {
                    for (x, ch) in row.iter_mut().enumerate() {
                        let p = sim_core::GridPos {
                            x: x as _,
                            y: y as _,
                        };
                        if !self.world.can_reach(p, p) {
                            *ch = '#';
                        }
                    }
                }
                status["facility"] = json!({"zones":zones,"doors":v.doors,
                    "grid":tiles.into_iter().map(|r|r.into_iter().collect::<String>()).collect::<Vec<_>>()});
            }
            status["stats"]["rest_travel"] = self.standby.travel_ticks.into();
        }
        status
    }
    pub fn step(&mut self) {
        let t = self.tick();
        if t >= self.config.horizon {
            return;
        }
        if self.config.environment == 3 {
            for s in 1..=10 {
                let phase = (t + mix(self.config.seed, &s.to_string()) % 140) % 240;
                if phase == 0 || phase == 36 {
                    self.world
                        .apply_intervention(WorldIntervention::SetStationSupply {
                            station_id: S(s),
                            available: phase != 0,
                        });
                }
            }
        }
        let v = self.floor();
        let d = &mut self.desk;
        let campus = self.config.version == "operations-demo-v2";
        let mut locked = Set::new();
        let mut release = vec![];
        for (i, l) in d.lines.iter_mut().enumerate() {
            if l.started.is_none() || l.done.is_some() {
                continue;
            }
            let token = &v.samples[l.carrier];
            let station = l.task.station;
            match token.location {
                InsideStation { station_id } => {
                    let at = *l.loaded.get_or_insert(t);
                    l.reason = "machine".into();
                    let jitter = mix(self.config.seed, &format!("{}/{}", l.id, l.index))
                        % if self.config.environment == 3 { 22 } else { 5 };
                    if let Some(run) = self.world.process(station_id)
                        && run.stage == ProcessStage::Loaded
                        && t >= at + l.task.effort + jitter
                    {
                        let action = PhysicalAction::StartProcess {
                            station_id,
                            process_id: run.id,
                        };
                        if self.world.check_action(&action).is_ok() {
                            self.world.apply_command(Command::SubmitAction { action });
                        }
                    }
                }
                StorageSlot { slot_id } if l.taken && slot_id == token.home_slot => {
                    l.done = Some(t);
                    l.reason = "delivered".into();
                    d.log
                        .push(json!({"tick":t,"id":l.id,"index":l.index,"returned":token.id}));
                    release.push(l.id.clone());
                    continue;
                }
                StationOutput { .. } => l.reason = "collection".into(),
                _ => {}
            }
            locked.insert(station);
            if l.loaded.is_some() {
                d.queues
                    .entry(l.task.worker)
                    .or_default()
                    .retain(|x| *x != i);
            }
        }
        for id in release {
            if d.leases.contains_key(&id)
                && d.lines
                    .iter()
                    .filter(|l| l.id == id)
                    .all(|l| l.done.is_some())
            {
                let l = d.lines.iter().find(|l| l.id == id).unwrap();
                d.receipts
                    .push(json!({"id":id,"project":l.project,"tick":t}));
                d.leases.remove(&id);
                d.retired.insert(id);
            }
        }
        for worker in &v.workers {
            if worker.busy && !self.standby.walking(worker) {
                continue;
            }
            let worker_id = worker.id;
            // Collecting a released machine is a continuation, not an opportunistic new job.
            let continuation = d.lines.iter().position(|l| {
                l.task.worker == worker_id
                    && l.started.is_some()
                    && l.done.is_none()
                    && matches!(
                        v.samples[l.carrier].location,
                        CarriedBy { .. } | StationOutput { .. }
                    )
                    && (worker.carried_sample.is_none()
                        || worker.carried_sample == Some(v.samples[l.carrier].id))
            });
            let Some(i) = continuation.or_else(|| d.queues.get(&worker_id)?.first().copied())
            else {
                if campus {
                    self.standby
                        .wait(&mut self.world, &v, worker, &mut d.log, t);
                }
                continue;
            };
            let a = &d.lines[i];
            let available = a
                .task
                .needs
                .iter()
                .all(|&j| d.lines[i - a.index + j].done.is_some());
            let l = &mut d.lines[i];
            let item = &v.samples[l.carrier];
            let sample_id = item.id;
            let station_id = l.task.station;
            let s = &v.stations[station_id.0 as usize - 1];
            let home = item.home_slot;
            let rack = self.scene.storage_slots[l.carrier].interaction_pos;
            let blocked = if !available {
                Some("dependency")
            } else if l.started.is_some() {
                None
            } else if (t + u64::from(worker_id.0) * 13) % 160 >= 150 {
                Some("off_shift")
            } else if locked.contains(&station_id) || s.supply_interrupted {
                Some("station")
            } else {
                None
            };
            let mut wait = |why: &str| {
                l.reason = why.to_owned();
                *d.waits.entry(why.to_owned()).or_default() += 1;
            };
            if let Some(why) = blocked {
                wait(why);
                if campus {
                    self.standby
                        .wait(&mut self.world, &v, worker, &mut d.log, t);
                }
                continue;
            }
            if campus {
                self.standby
                    .recall(&mut self.world, &v, worker, &mut d.log, t);
                if worker.busy {
                    continue;
                }
            }
            let (mut action, dest) = match item.location {
                StorageSlot { slot_id } if l.started.is_none() => (
                    PhysicalAction::PickupSample {
                        worker_id,
                        sample_id,
                        slot_id,
                    },
                    rack,
                ),
                CarriedBy { worker_id: p } if p == worker_id && l.taken => (
                    PhysicalAction::PlaceSample {
                        worker_id,
                        sample_id,
                        slot_id: home,
                    },
                    rack,
                ),
                CarriedBy { worker_id: p } if p == worker_id => (
                    PhysicalAction::LoadChamber {
                        worker_id,
                        sample_id,
                        station_id,
                    },
                    s.interaction_pos,
                ),
                StationOutput { .. } => {
                    let Some(process_id) = self.world.sample_process(sample_id) else {
                        continue;
                    };
                    (
                        PhysicalAction::TakeFromRun {
                            worker_id,
                            station_id,
                            sample_id,
                            process_id,
                        },
                        s.interaction_pos,
                    )
                }
                _ => continue,
            };
            if worker.pos != dest {
                action = PhysicalAction::MoveWorker {
                    worker_id,
                    destination: dest,
                };
            }
            if self.world.check_action(&action).is_err() {
                wait("physical");
                continue;
            }
            if let CommandOutcome::Accepted { job_id, .. } =
                self.world.apply_command(Command::SubmitAction { action })
            {
                if matches!(action, PhysicalAction::MoveWorker { .. }) {
                    d.moving += 1;
                }
                if matches!(action, PhysicalAction::PickupSample { .. }) {
                    l.started = Some(t);
                    d.spent += l.task.effort;
                    locked.insert(station_id);
                }
                if matches!(action, PhysicalAction::TakeFromRun { .. }) {
                    l.taken = true;
                }
                l.reason = "handling".into();
                d.log.push(
                    json!({"tick":t,"id":l.id,"index":l.index,"physical":job_id,"action":action}),
                );
            }
        }
        // Bill the interval about to execute, including one-tick moves.
        // Historical v1 recordings sampled just before dispatch.
        let interval = if campus { self.world.view() } else { v };
        for w in &interval.workers {
            if self.standby.walking(w) {
                self.standby.travel_ticks += 1;
            } else if w.busy {
                d.labour += 1;
            }
        }
        d.occupied += interval.stations.iter().filter(|s| s.is_busy).count() as u64;
        advance_physics(&mut self.world);
    }
}

pub fn exchange(game: &mut Option<Campaign>, line: &str) -> Result<Value, String> {
    let q: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    if q["op"] == "open" && game.is_none() {
        *game = Some(Campaign::new(
            serde_json::from_value(q["config"].clone()).map_err(|e| e.to_string())?,
        )?);
    }
    let g = game.as_mut().ok_or("open first")?;
    match q["op"].as_str() {
        Some("open") if g.tick() == 0 => {}
        Some("check") => {
            g.validate(&q["plan"])?;
            return Ok(json!({"ok":true}));
        }
        Some("advance") => {
            g.submit(&q["plan"])?;
            for _ in 0..20 {
                g.step();
            }
        }
        Some("audit") => {
            return Ok(json!({"actions":g.desk.log,"physical":g.world.physical_events()}));
        }
        _ => return Err("invalid operation".into()),
    }
    Ok(g.observe())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn new_handoffs_replace_old_paint_in_every_layout() {
        let mut scene: ScenarioDef = serde_json::from_value(
            serde_json::from_str::<Value>(tour::LAB).unwrap()["scene"].take(),
        )
        .unwrap();
        let aisle = &mut scene.room_zones[0];
        // The old x and y are both in use, but this cell has no window.
        let other = sim_core::FloorMarking {
            pos: sim_core::GridPos { x: 6, y: 12 },
            kind: sim_core::FloorMarkingKind::YellowOutline,
            size: sim_core::FootprintSize::default(),
        };
        let finish = sim_core::FloorMarking {
            pos: sim_core::GridPos { x: 16, y: 8 },
            kind: sim_core::FloorMarkingKind::BlueFloor,
            ..other
        };
        aisle.floor_markings.extend([other, finish]);
        retire_tour_windows(&mut scene);
        assert!(scene.room_zones[0].floor_markings.contains(&other));
        assert!(scene.room_zones[0].floor_markings.contains(&finish));

        for layout in 0..3 {
            let game = Campaign::new(Config {
                version: "operations-demo-v1".into(),
                seed: 71,
                layout,
                environment: 3,
                horizon: 960,
            })
            .unwrap();
            let view = game.floor();
            assert_eq!(view.storage_slots.len(), 8);
            let mut positions = Set::new();
            for slot in &view.storage_slots {
                assert!(positions.insert((slot.pos.x, slot.pos.y)));
                assert!(slot.occupant.is_some());
                assert_eq!(slot.pos.x, slot.interaction_pos.x);
                assert_eq!(slot.pos.y.abs_diff(slot.interaction_pos.y), 1);
            }
            let old_windows = [
                (1, 12),
                (6, 8),
                (13, 8),
                (16, 8),
                (26, 8),
                (9, 12),
                (16, 12),
                (27, 12),
                (34, 12),
            ];
            assert!(
                !view
                    .rooms
                    .iter()
                    .flat_map(|r| &r.floor_markings)
                    .any(|m| m.kind == sim_core::FloorMarkingKind::YellowOutline
                        && m.size == sim_core::FootprintSize::default()
                        && old_windows.contains(&(m.pos.x, m.pos.y)))
            );
        }
    }
    #[test]
    fn parallel_gate_needs_both_returns() {
        let mut g = Campaign::new(Config {
            version: "operations-demo-v1".into(),
            seed: 5,
            layout: 1,
            environment: 1,
            horizon: 960,
        })
        .unwrap();
        let req = json!({"tick":0,"add":[{"id":"pair","project":"p","tasks":[
            {"stations":[1],"station":1,"worker":1,"needs":[],"effort":1},
            {"stations":[3],"station":3,"worker":5,"needs":[],"effort":1},
            {"stations":[5],"station":5,"worker":7,"needs":[0,1],"effort":1}
        ]}]});
        g.submit(&req).unwrap();
        assert_eq!(g.observe()["free"], 6);
        g.world
            .apply_intervention(WorldIntervention::SetStationSupply {
                station_id: S(3),
                available: false,
            });
        for _ in 0..240 {
            g.step();
        }
        assert!(g.desk.lines[0].done.is_some());
        assert!(g.desk.lines[1].done.is_none());
        assert!(
            g.desk.lines[2].started.is_none(),
            "other carrier still outstanding"
        );
        assert!(g.desk.receipts.is_empty());
        g.world
            .apply_intervention(WorldIntervention::SetStationSupply {
                station_id: S(3),
                available: true,
            });
        for _ in 0..400 {
            g.step();
        }
        assert_eq!(g.desk.receipts.len(), 1);
        assert!(g.desk.lines[2].started >= g.desk.lines[1].done);
    }
    #[test]
    fn carrier_must_return_before_join() {
        let mut g = Campaign::new(Config {
            version: "operations-demo-v1".into(),
            seed: 5,
            layout: 0,
            environment: 1,
            horizon: 960,
        })
        .unwrap();
        let mut req = json!({"tick":0,"add":[{"id":"ticket","project":"p","tasks":[
            {"stations":[1],"station":1,"worker":1,"needs":[],"effort":1},
            {"stations":[3],"station":3,"worker":5,"needs":[0],"effort":1}
        ]}]});
        let mut bad = req.clone();
        bad["add"][0]["tasks"][0]["worker"] = 8.into();
        assert!(g.submit(&bad).is_err());
        assert!(g.desk.lines.is_empty());
        g.submit(&req).unwrap();
        assert_eq!(g.observe()["free"], 7);
        for _ in 0..600 {
            g.step();
            if !g.desk.receipts.is_empty() {
                break;
            }
        }
        let a = &g.desk.lines;
        assert!(
            a[0].done.is_some() && a[1].started >= a[0].done,
            "{:?}",
            g.observe()
        );
        assert_eq!(g.desk.receipts.len(), 1);
        assert_eq!(g.observe()["free"], 8);
        assert_eq!(
            g.desk
                .log
                .iter()
                .filter(|e| e.get("returned").is_some())
                .count(),
            2
        );
        req["tick"] = g.tick().into();
        assert!(g.submit(&req).is_err());
    }
    #[test]
    fn campus_discloses_lease_separately() {
        let mut g = Campaign::new(Config {
            version: "operations-demo-v2".into(),
            seed: 71,
            layout: 0,
            environment: 1,
            horizon: 960,
        })
        .unwrap();
        let opening = g.observe();
        assert!(
            opening["facility"]["grid"][0]
                .as_str()
                .unwrap()
                .contains('#')
        );
        assert_eq!(opening["stores"].as_array().unwrap().len(), 8);
        assert!(opening.get("seed").is_none());
        g.submit(&json!({"tick":0,"add":[{"id":"test","project":"p","tasks":[
            {"stations":[1],"station":1,"worker":1,"needs":[],"effort":1}]}]}))
            .unwrap();
        g.step();
        assert!(g.observe()["stations"][0]["held_by"].is_null());
        while g.tick() < 200 && g.desk.lines[0].started.is_none() {
            g.step();
        }
        let f = g.observe();
        assert_eq!(f["stations"][0]["held_by"], json!(["test", 0]));
        assert_eq!(f["stations"][0]["busy"], false);
        while g.tick() < 960 && g.desk.receipts.is_empty() {
            g.step();
        }
        assert_eq!(g.observe()["stations"][0]["held_by"], Value::Null);
        assert_eq!(g.observe()["leases"], json!({}));
    }
}
