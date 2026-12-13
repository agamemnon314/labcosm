//! Study-only admission and accounting. World owns time, the effective duty
//! windows, fatigue and jobs. This ledger never moves a worker or a clock.
use super::*;
use sim_core::{ShiftSchedule, SimTick, WorkerView};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    #[default]
    Strict,
    Budget,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct CalendarPolicy {
    mode: Mode,
    overtime_ticks: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Calendar {
    policy: Option<CalendarPolicy>,
    workers: Map<P, Ledger>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Ledger {
    regular: ShiftSchedule,
    regular_ticks: u64,
    moving_ticks: u64,
    overtime_ticks: u64,
    in_flight_ticks: u64,
    recovery_ticks: u64,
    peak_fatigue_permille: u16,
    intervals: Vec<Interval>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Regular,
    Overtime,
    InFlight,
    Recovery,
}

#[derive(Clone, Serialize, Deserialize)]
struct Interval {
    start: u64,
    end: u64,
    kind: Kind,
    job: Option<JobId>,
    moving_ticks: u64,
    fatigue_permille: u16,
}

impl Calendar {
    pub(super) fn is_disabled(&self) -> bool {
        // Checkpoint replay compares the serialized state. An injected ledger
        // without a policy must stay visible in that comparison.
        self.policy.is_none() && self.workers.is_empty()
    }

    pub(super) fn prepare(
        scene: &mut ScenarioDef,
        policy: &CalendarPolicy,
        _horizon: u64,
    ) -> Result<Self, String> {
        if !scene.schedule_policy.enforce_shift_on_physical_actions
            || !scene
                .schedule_policy
                .enforce_fatigue_rest_on_physical_actions
        {
            return Err("calendar requires physical shift and fatigue enforcement".into());
        }
        match policy.mode {
            Mode::Strict if policy.overtime_ticks != 0 => {
                return Err("strict calendar forbids planned overtime".into());
            }
            Mode::Budget if policy.overtime_ticks == 0 => {
                return Err("budget calendar requires a positive overtime allowance".into());
            }
            _ => {}
        }
        let mut workers = Map::new();
        for person in std::iter::once(&mut scene.worker).chain(&mut scene.extra_workers) {
            let id = person.id;
            let ergo = person
                .ergonomics
                .ok_or_else(|| format!("calendar needs ergonomics for {id}"))?;
            let physical = person
                .shift
                .as_mut()
                .ok_or_else(|| format!("calendar needs a shift for {id}"))?;
            physical.on_duty.sort_by_key(|w| w.start_tick);
            if physical.on_duty.is_empty()
                || physical
                    .on_duty
                    .iter()
                    .any(|w| w.start_tick >= w.end_tick || w.end_tick > physical.cycle_ticks)
                || physical
                    .on_duty
                    .windows(2)
                    .any(|pair| pair[0].end_tick > pair[1].start_tick)
            {
                return Err(format!("invalid calendar windows for {id}"));
            }
            let regular = physical.clone();
            // Only the last window can be extended. Do not bridge a lunch
            // break, shift a later window or borrow from the next cycle.
            let last = physical.on_duty.last_mut().unwrap();
            last.end_tick = last
                .end_tick
                .checked_add(policy.overtime_ticks)
                .filter(|&end| end <= physical.cycle_ticks)
                .ok_or_else(|| format!("calendar overtime crosses cycle for {id}"))?;
            workers.insert(
                id,
                Ledger {
                    regular,
                    regular_ticks: 0,
                    moving_ticks: 0,
                    overtime_ticks: 0,
                    in_flight_ticks: 0,
                    recovery_ticks: 0,
                    peak_fatigue_permille: ergo.initial_fatigue_permille,
                    intervals: vec![],
                },
            );
        }
        Ok(Self {
            policy: Some(policy.clone()),
            workers,
        })
    }

    pub(super) fn available(&self, obs: &WorkerObservation) -> bool {
        obs.worker.on_duty && (self.is_disabled() || !obs.worker.recovering_fatigue)
    }

    /// Wake only for a change in publicly observed duty or recovery.
    pub(super) fn changed(&self, world: &World) -> bool {
        let tick = world.now_tick().0;
        tick > 0
            && self.workers.iter().any(|(&id, row)| {
                let person = world.observe_person(id).expect("validated calendar worker");
                let recovering = row
                    .intervals
                    .last()
                    .is_some_and(|x| x.end == tick && x.kind == Kind::Recovery);
                person.recovering_fatigue != recovering
                    || person
                        .shift
                        .as_ref()
                        .is_some_and(|s| s.is_on_duty(SimTick(tick - 1)) != person.on_duty)
            })
    }

    /// Called only for a visible, currently open option. Joint checks are
    /// evaluated by the host after both participants have consented.
    pub(super) fn admit(&self, world: &World, action: &PhysicalAction) -> Result<(), &'static str> {
        if self.is_disabled() {
            return Ok(());
        }
        world.check_action(action).map_err(|_| "physical_block")?;
        use PhysicalAction::*;
        let (operator, station, witness, automatic) = match *action {
            ManualCheck {
                operator,
                station_id,
                ..
            }
            | Maintain {
                operator,
                station_id,
                ..
            } => (operator, station_id, None, 0),
            JointCheck {
                operator,
                station_id,
                witness,
                ..
            } => (operator, station_id, Some(witness), 0),
            SetupSelfCheck {
                operator,
                station_id,
                auto_ticks,
                ..
            } => (operator, station_id, None, auto_ticks),
            _ => return Err("unsupported_calendar_action"),
        };
        let obs = world.observe_worker(operator).ok_or("missing_operator")?;
        let panel = obs
            .stations
            .iter()
            .find(|s| s.station_id == station)
            .ok_or("unseen")?;
        let mut remaining = window_left(&obs.worker, obs.tick)?;
        let mut at_station = panel.interaction_spots.first() == Some(&obs.worker.pos);
        if let Some(person) = witness {
            let peer = world.observe_person(person).ok_or("missing_witness")?;
            remaining = remaining.min(window_left(&peer, obs.tick)?);
            at_station &= panel.interaction_spots.get(1) == Some(&peer.pos);
        }
        let attended = match *action {
            // These actions need no navigation. Reuse the physical training
            // forecast and the declared maintenance duration.
            Maintain { .. } => world
                .equipment(station)
                .and_then(|e| e.service)
                .ok_or("missing_service")?
                .repair_ticks
                .get(),
            ManualCheck { duration_ticks, .. } if at_station => {
                obs.worker.training.check_duration(duration_ticks)
            }
            SetupSelfCheck { setup_ticks, .. } if at_station => setup_ticks,
            JointCheck { duration_ticks, .. } if at_station => duration_ticks,
            _ => {
                // A distant panel may have a weighted route or a detour. Use
                // the actual launch receipt without advancing or mutating World.
                let CommandOutcome::Accepted {
                    start_tick,
                    expected_end_tick,
                    ..
                } = world
                    .clone()
                    .apply_command(Command::SubmitAction { action: *action })
                else {
                    return Err("physical_block");
                };
                expected_end_tick
                    .0
                    .checked_sub(start_tick.0)
                    .and_then(|ticks| ticks.checked_sub(automatic))
                    .ok_or("invalid_forecast")?
            }
        };
        if attended > remaining {
            return Err("calendar_window");
        }
        Ok(())
    }

    /// Account [t, t+1) after arbitration but before the physical step. A job
    /// that finishes in this interval is still owned at its left boundary.
    pub(super) fn account(&mut self, world: &World) {
        for (&id, ledger) in &mut self.workers {
            let person = world.observe_person(id).expect("validated calendar worker");
            ledger.account(world.now_tick(), &person);
        }
    }

    pub(super) fn extra_ticks(&self) -> u64 {
        self.workers
            .values()
            .map(|x| x.overtime_ticks + x.in_flight_ticks)
            .sum()
    }

    pub(super) fn report(&self, world: &World) -> Value {
        let Some(policy) = &self.policy else {
            return Value::Null;
        };
        let mut workers = json!(self.workers);
        for (&id, ledger) in &self.workers {
            let end = world.observe_person(id).expect("validated calendar worker");
            let row = &mut workers[id.0.to_string()];
            row["final_fatigue_permille"] = json!(end.fatigue_permille);
            row["peak_fatigue_permille"] =
                json!(ledger.peak_fatigue_permille.max(end.fatigue_permille));
        }
        json!({"mode":policy.mode,"overtime_ticks":policy.overtime_ticks,"workers":workers})
    }
}

pub(super) fn window_left(person: &WorkerView, tick: SimTick) -> Result<u64, &'static str> {
    if !person.on_duty || person.recovering_fatigue {
        return Err("calendar_unavailable");
    }
    let shift = person.shift.as_ref().ok_or("missing_shift")?;
    let phase = tick.0 % shift.cycle_ticks;
    let mut end = phase;
    for window in &shift.on_duty {
        if window.start_tick > end {
            break;
        }
        end = end.max(window.end_tick);
    }
    Ok(end - phase)
}

impl Ledger {
    fn account(&mut self, tick: SimTick, person: &WorkerView) {
        self.peak_fatigue_permille = self.peak_fatigue_permille.max(person.fatigue_permille);
        let job = person.active_job_id;
        let moving_ticks = u64::from(job.is_some() && person.moving);
        self.moving_ticks += moving_ticks;
        let kind = if job.is_some() {
            if self.regular.is_on_duty(tick) {
                self.regular_ticks += 1;
                Kind::Regular
            } else if person.on_duty {
                self.overtime_ticks += 1;
                Kind::Overtime
            } else {
                self.in_flight_ticks += 1;
                Kind::InFlight
            }
        } else if person.recovering_fatigue {
            self.recovery_ticks += 1;
            Kind::Recovery
        } else {
            return;
        };
        if let Some(previous) = self.intervals.last_mut()
            && previous.end == tick.0
            && previous.kind == kind
            && previous.job == job
        {
            previous.end += 1;
            previous.moving_ticks += moving_ticks;
        } else {
            self.intervals.push(Interval {
                start: tick.0,
                end: tick.0 + 1,
                kind,
                job,
                moving_ticks,
                fatigue_permille: person.fatigue_permille,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{ShiftWindow, SupplyLossPolicy, WorkerErgonomics};

    #[test]
    fn a_supply_pause_can_extend_the_same_two_physical_jobs_beyond_their_shift() {
        let mut scene: ScenarioDef =
            serde_json::from_str(include_str!("../../../../../scenarios/shifts/pair.json"))
                .unwrap();
        scene.station.equipment.supply_loss = SupplyLossPolicy::Pause;
        scene.schedule_policy.enforce_shift_on_physical_actions = true;
        scene
            .schedule_policy
            .enforce_fatigue_rest_on_physical_actions = true;
        for person in std::iter::once(&mut scene.worker).chain(&mut scene.extra_workers) {
            person.shift = Some(ShiftSchedule {
                cycle_ticks: 20,
                on_duty: vec![ShiftWindow {
                    start_tick: 0,
                    end_tick: 5,
                }],
            });
            person.ergonomics = Some(WorkerErgonomics {
                initial_fatigue_permille: 0,
                work_fatigue_per_tick_permille: 10,
                move_fatigue_per_tick_permille: 5,
                sterile_suit_fatigue_bonus_permille: 0,
                idle_recovery_per_tick_permille: 100,
                rest_room_recovery_per_tick_permille: 100,
                rest_threshold_permille: 800,
                resume_threshold_permille: 400,
                enforce_cleanroom_gown: true,
            });
        }
        let mut calendar = Calendar::prepare(&mut scene, &CalendarPolicy::default(), 10).unwrap();
        let mut w = World::new_physical_only(scene.split().0).unwrap();
        let action = PhysicalAction::JointCheck {
            operator: P(1),
            witness: P(2),
            station_id: S(1),
            duration_ticks: 3,
            witness_skill: SkillMask::NONE,
        };
        calendar.admit(&w, &action).unwrap();
        assert!(matches!(
            w.apply_command(Command::SubmitAction { action }),
            CommandOutcome::Accepted {
                expected_end_tick: SimTick(5),
                ..
            }
        ));
        let members = w.cooperative_sessions()[0].members.clone();
        assert_eq!(members.len(), 2);
        // The witness needs two ticks to arrive. Supply drops after one
        // productive tick and comes back one tick after the shift ends.
        while w.now_tick().0 < 10 {
            let t = w.now_tick().0;
            if matches!(t, 3 | 6) {
                let change = WorldIntervention::SetStationSupply {
                    station_id: S(1),
                    available: t == 6,
                };
                assert!(matches!(
                    w.apply_intervention(change),
                    CommandOutcome::EquipmentUpdated { .. }
                ));
            }
            calendar.account(&w);
            w.step_tick();
        }
        let report = calendar.report(&w);
        let v = w.view();
        assert!(v.cancellations.is_empty());
        assert!(v.reservations.is_empty());
        for member in members {
            assert!(
                v.completions
                    .iter()
                    .any(|r| r.job_id == member.job && r.completed_tick == SimTick(8))
            );
            let row = &report["workers"][member.worker.0.to_string()];
            assert_eq!(row["regular_ticks"], 5);
            assert_eq!(row["overtime_ticks"], 0);
            assert_eq!(row["in_flight_ticks"], 3);
            let intervals = row["intervals"].as_array().unwrap();
            assert_eq!(intervals.len(), 2);
            assert_eq!(intervals[0]["job"], json!(member.job));
            assert_eq!(intervals[1]["job"], json!(member.job));
            assert_eq!(intervals[1]["kind"], "in_flight");
            assert_eq!(intervals[1]["start"], 5);
            assert_eq!(intervals[1]["end"], 8);
        }
    }
}
