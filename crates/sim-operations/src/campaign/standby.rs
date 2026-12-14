//! Non-productive travel uses a checked physical move. A seat is booked from
//! acceptance until recall. No destination, position or clock lives here.
use super::*;
use sim_core::{FurnitureKind, GridPos, JobId, RoomZoneKind, WorkerControl, WorkerView};

const IDLE_GRACE: u64 = 10;
#[derive(Clone, Copy)]
struct Booking {
    approach: GridPos,
    job: JobId,
}

#[derive(Default)]
pub(super) struct Standby {
    since: Map<P, u64>,
    seats: Map<P, Booking>,
    pub(super) travel_ticks: u64,
}

impl Standby {
    pub(super) fn walking(&self, w: &WorkerView) -> bool {
        self.seats
            .get(&w.id)
            .is_some_and(|b| Some(b.job) == w.active_job_id)
    }
    pub(super) fn seated(&self, w: &WorkerView) -> bool {
        self.seats.get(&w.id).is_some_and(|b| b.approach == w.pos)
            && !w.busy
            && !w.moving
            && w.gown_transition.is_none()
            && w.carried_samples.is_empty()
    }

    // Only the matching lounge walk can be stopped, never a work move.
    // Finish any door and changing-room passage before turning around.
    pub(super) fn recall(
        &mut self,
        world: &mut World,
        v: &WorldView,
        w: &WorkerView,
        log: &mut Vec<Value>,
        t: u64,
    ) {
        self.since.remove(&w.id);
        let Some(&b) = self.seats.get(&w.id) else {
            return;
        };
        if self.walking(w) {
            if w.gown_transition.is_some()
                || w.airlock_ticks_left > 0
                || v.room_at(w.pos)
                    .is_none_or(|r| r.kind == RoomZoneKind::ChangingRoom)
            {
                return;
            }
            if !matches!(
                world.apply_command(Command::WorkerControl {
                    worker_id: w.id,
                    request: WorkerControl::Stop { job_id: b.job },
                }),
                CommandOutcome::Cancelled { .. }
            ) {
                return;
            }
        }
        self.seats.remove(&w.id);
        log.push(json!({"tick":t,"recall":w.id,"seat":b.approach,"job":b.job}));
    }

    pub(super) fn wait(
        &mut self,
        world: &mut World,
        v: &WorldView,
        w: &WorkerView,
        log: &mut Vec<Value>,
        t: u64,
    ) {
        if self.walking(w) || self.seated(w) {
            return;
        }
        self.seats.remove(&w.id);
        if w.busy || w.moving || !w.carried_samples.is_empty() || w.gown_transition.is_some() {
            self.since.remove(&w.id);
            return;
        }
        let since = *self.since.entry(w.id).or_insert(t);
        if t - since < IDLE_GRACE {
            return;
        }
        // Furniture blocks navigation. A lounge chair faces south and has
        // one usable floor cell directly in front of the backrest.
        let mut free: Vec<_> = v
            .rooms
            .iter()
            .filter(|r| r.kind == RoomZoneKind::OfficeRest)
            .flat_map(|r| {
                r.furnishings
                    .iter()
                    .filter(|f| f.kind == FurnitureKind::Chair)
                    .map(|f| GridPos {
                        x: f.pos.x,
                        y: f.pos.y + 1,
                    })
                    .filter(|p| r.cells.contains(p))
            })
            .filter(|p| {
                !self.seats.values().any(|b| b.approach == *p)
                    && !v
                        .workers
                        .iter()
                        .any(|other| other.id != w.id && other.pos == *p)
            })
            .collect();
        free.sort_by_key(|p| (p.x.abs_diff(w.pos.x) + p.y.abs_diff(w.pos.y), p.y, p.x));
        for approach in free {
            let action = PhysicalAction::MoveWorker {
                worker_id: w.id,
                destination: approach,
            };
            if world.check_action(&action).is_err() {
                continue;
            }
            if let CommandOutcome::Accepted { job_id, .. } =
                world.apply_command(Command::SubmitAction { action })
            {
                self.seats.insert(
                    w.id,
                    Booking {
                        approach,
                        job: job_id,
                    },
                );
                log.push(json!({"tick":t,"worker":w.id,"seat":approach,"physical":job_id,"action":action}));
                return;
            }
        }
    }
}

#[test]
fn idle_staff_sit_and_resume_work() {
    let mut g = facility::test_game(0);
    for _ in 0..IDLE_GRACE {
        g.step();
    }
    assert!(g.standby.seats.is_empty());
    for _ in IDLE_GRACE..80 {
        g.step();
    }
    let mut used = Set::new();
    for w in &g.floor().workers {
        assert!(g.seated(w), "{w:?}");
        assert!(used.insert((w.pos.x, w.pos.y)));
        assert_eq!(
            g.floor().room_at(w.pos).unwrap().kind,
            RoomZoneKind::OfficeRest
        );
    }
    assert_eq!(used.len(), 10);
    assert_eq!(g.observe()["cost"], 0);
    assert!(g.standby.travel_ticks > 0);
    for _ in 0..20 {
        g.step();
    }
    assert_eq!(g.desk.log.len(), 10);
    g.submit(
        &json!({"tick":100,"add":[{"id":"wake","project":"P","tasks":[
            {"stations":[3],"station":3,"worker":5,"needs":[],"effort":1}
        ]}]}),
    )
    .unwrap();
    let start = g.floor().workers[4].pos;
    g.step();
    assert!(!g.standby.seats.contains_key(&P(5)));
    let after = g.floor().workers[4].pos;
    assert!(start.x.abs_diff(after.x) + start.y.abs_diff(after.y) <= 1);
    for _ in 0..240 {
        g.step();
        for w in g
            .floor()
            .workers
            .iter()
            .filter(|w| !w.carried_samples.is_empty())
        {
            assert!(!g.standby.seats.contains_key(&w.id));
            assert!(
                g.floor()
                    .room_at(w.pos)
                    .is_none_or(|r| r.kind != RoomZoneKind::OfficeRest)
            );
        }
    }
    assert_eq!(g.desk.receipts.len(), 1);
    assert!(g.seated(&g.floor().workers[4]));
}

#[test]
fn ready_work_recalls_an_in_flight_break() {
    let mut g = facility::test_game(2);
    for _ in 0..20 {
        g.step();
    }
    let w = g
        .floor()
        .workers
        .into_iter()
        .find(|w| g.standby.walking(w))
        .unwrap();
    let job = w.active_job_id.unwrap();
    let station = g.people[&w.id][0];
    g.submit(
        &json!({"tick":20,"add":[{"id":"wake","project":"P","tasks":[
            {"stations":[station],"station":station,"worker":w.id,"needs":[],"effort":1}
        ]}]}),
    )
    .unwrap();
    for _ in 0..190 {
        g.step();
    }
    assert!(
        g.desk
            .log
            .iter()
            .any(|e| e["job"] == job.0 && e["recall"] == w.id.0)
    );
    assert_eq!(g.desk.receipts.len(), 1);
}
