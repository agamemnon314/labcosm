//! Frozen v1 material policy. Only used for legacy cases.
use super::*;
impl Board {
    pub(super) fn start_loaded(&mut self, c: &Input, w: &mut World, view: &WorldView, t: u64) {
        use SampleLocation::*;
        for (i, item) in view.samples.iter().enumerate() {
            let j = &c.jobs[i];
            if let InsideStation { station_id } = item.location {
                let first = *self.cards[i].loaded.get_or_insert(t);
                if let Some(run) = w.process(station_id)
                    && run.stage == ProcessStage::Loaded
                    && t >= first + c.draws[&j.id].setup
                {
                    let action = PhysicalAction::StartProcess {
                        station_id,
                        process_id: run.id,
                    };
                    if w.check_action(&action).is_ok() {
                        w.apply_command(Command::SubmitAction { action });
                    }
                }
            }
        }
    }
    pub(super) fn work(&mut self, c: &Input, w: &mut World, view: &WorldView, t: u64) {
        use SampleLocation::*;
        self.start_loaded(c, w, view, t);
        for worker in &view.workers {
            let p = worker.id;
            if worker.busy || !c.present(p, t) {
                continue;
            }
            let mut actions = vec![];
            for (i, item) in view.samples.iter().enumerate() {
                let job = &c.jobs[i];
                let card = &self.cards[i];
                let Some(at) = card.offered else { continue };
                if card.returned.is_some() || !job.eligible.contains(&p) {
                    continue;
                }
                let sample_id = item.id;
                let worker_id = p;
                let (rank, station, action) = match item.location {
                    CarriedBy { worker_id: who } if who == p => {
                        let Some(station_id) = card.route else {
                            continue;
                        };
                        if card.loaded.is_none() {
                            (
                                0,
                                station_id,
                                PhysicalAction::LoadChamber {
                                    worker_id,
                                    sample_id,
                                    station_id,
                                },
                            )
                        } else {
                            (
                                0,
                                station_id,
                                PhysicalAction::PlaceSample {
                                    worker_id,
                                    sample_id,
                                    slot_id: item.home_slot,
                                },
                            )
                        }
                    }
                    StationOutput { station_id } if worker.carried_sample.is_none() => {
                        let Some(process_id) = w.sample_process(item.id) else {
                            continue;
                        };
                        (
                            1,
                            station_id,
                            PhysicalAction::TakeFromRun {
                                worker_id,
                                sample_id,
                                station_id,
                                process_id,
                            },
                        )
                    }
                    StorageSlot { slot_id }
                        if card.route.is_none() && worker.carried_sample.is_none() =>
                    {
                        let lead = card.lead.unwrap_or(job.owner);
                        if card
                            .promise
                            .map_or(p != lead && t < at + c.lag(at), |(who, _)| who != p)
                        {
                            continue;
                        }
                        // A pickup reserves the delivery destination until the chamber takes the sample.
                        let Some(s) = job.stations.iter().copied().find(|s| {
                            card.promise.is_none_or(|(_, target)| *s == target)
                                && !self
                                    .cards
                                    .iter()
                                    .any(|o| o.route == Some(*s) && o.loaded.is_none())
                        }) else {
                            continue;
                        };
                        (
                            if card.promise.is_some() { 2 } else { 3 },
                            s,
                            PhysicalAction::PickupSample {
                                worker_id,
                                sample_id,
                                slot_id,
                            },
                        )
                    }
                    _ => continue,
                };
                actions.push(((rank, -card.priority, job.due, i), station, action));
            }
            actions.sort_by_key(|a| a.0);
            for ((_, _, _, i), station, mut action) in actions {
                if self.cards[i].walking.is_some_and(|other| other != p) {
                    continue;
                }
                let destination = match action {
                    PhysicalAction::PickupSample { slot_id, .. }
                    | PhysicalAction::PlaceSample { slot_id, .. } => {
                        c.scene
                            .storage_slots
                            .iter()
                            .find(|s| s.id == slot_id)
                            .unwrap()
                            .interaction_pos
                    }
                    _ => {
                        view.stations
                            .iter()
                            .find(|s| s.id == station)
                            .unwrap()
                            .interaction_pos
                    }
                };
                if destination != worker.pos {
                    action = PhysicalAction::MoveWorker {
                        worker_id: p,
                        destination,
                    };
                }
                if w.check_action(&action).is_err() {
                    continue;
                }
                if let CommandOutcome::Accepted { job_id, .. } =
                    w.apply_command(Command::SubmitAction { action })
                {
                    for a in &mut self.cards {
                        if a.walking == Some(p) {
                            a.walking = None
                        }
                    }
                    if matches!(action, PhysicalAction::MoveWorker { .. }) {
                        self.cards[i].walking = Some(p)
                    }
                    if matches!(action, PhysicalAction::PickupSample { .. }) {
                        self.cards[i].route = Some(station);
                    }
                    self.log.push(json!({"tick":t,"job":c.jobs[i].id,"lead":self.cards[i].lead.unwrap_or(c.jobs[i].owner),"physical":job_id,"action":action}));
                    break;
                }
            }
        }
    }
}
