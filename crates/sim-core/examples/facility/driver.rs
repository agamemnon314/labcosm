use super::measure::Window;
use sim_core::*;
use std::collections::BTreeSet;
pub(super) const STATIONS: [u32; 7] = [1, 2, 6, 11, 15, 21, 29];
pub(super) fn stock_local_parts(sc: &mut ScenarioDef) {
    let prototype = sc
        .reagents
        .iter()
        .find(|p| p.id == ReagentId(3))
        .unwrap()
        .clone();
    for (i, &id) in STATIONS.iter().enumerate() {
        let st = std::iter::once(&mut sc.station)
            .chain(&mut sc.extra_stations)
            .find(|s| s.id == StationId(id))
            .unwrap();
        let part = ReagentId(100 + i as u32);
        st.equipment.service.as_mut().unwrap().spare = Some(part);
        let mut stock = prototype.clone();
        stock.id = part;
        stock.name = format!("station {id} spares");
        stock.stock_pos = st.interaction_pos;
        stock.interaction_pos = st.interaction_pos;
        stock.initial_stock = 300;
        sc.reagents.push(stock);
    }
}
fn distance(a: GridPos, b: GridPos) -> u32 {
    a.x.abs_diff(b.x) + a.y.abs_diff(b.y)
}
pub(super) struct Lane {
    pub station: StationId,
    index: usize,
    pool: Vec<SampleId>,
    turn: usize,
    actor: Option<WorkerId>,
    room: RoomId,
    loaded: Option<ProcessId>,
    complete: bool,
    taken: bool,
    stopped: bool,
}
impl Lane {
    pub fn new(
        index: usize,
        station: StationId,
        v: &WorldView,
        used: &mut BTreeSet<SampleId>,
    ) -> Self {
        let pos = v
            .stations
            .iter()
            .find(|s| s.id == station)
            .unwrap()
            .interaction_pos;
        let room = v
            .rooms
            .iter()
            .find(|r| r.cells.contains(&pos))
            .expect("workroom");
        let mut slots: Vec<_> = v
            .storage_slots
            .iter()
            .filter_map(|slot| {
                let id = slot.occupant?;
                let s = v.samples.iter().find(|s| s.id == id)?;
                (!used.contains(&id)
                    && s.container == ContainerKind::StandardTube
                    && s.storage_condition == StorageCondition::Ambient)
                    .then_some((
                        !room.cells.contains(&slot.pos),
                        distance(slot.interaction_pos, pos),
                        id,
                    ))
            })
            .collect();
        slots.sort();
        let pool: Vec<_> = slots.into_iter().take(2).map(|(_, _, id)| id).collect();
        assert_eq!(pool.len(), 2);
        used.extend(&pool);
        Self {
            station,
            index,
            pool,
            room: room.id,
            turn: 0,
            actor: None,
            loaded: None,
            complete: false,
            taken: false,
            stopped: false,
        }
    }
    fn sample(&self) -> SampleId {
        self.pool[self.turn % self.pool.len()]
    }
    pub fn observe(&mut self, e: &PhysicalEvent) -> Option<SampleId> {
        let id = self.sample();
        match e.kind {
            PhysicalEventKind::SampleLoaded {
                sample,
                station,
                process,
            } if sample == id && station == self.station => {
                assert!(self.loaded.replace(process).is_none());
            }
            PhysicalEventKind::ProcessPhysicallyCompleted { process, .. }
                if self.loaded == Some(process) =>
            {
                self.complete = true;
            }
            PhysicalEventKind::SampleUnloaded { sample, .. } if sample == id => {
                assert!(self.complete);
                self.taken = true;
            }
            PhysicalEventKind::SamplePlaced { sample, .. } if sample == id && self.taken => {
                self.turn += 1;
                self.loaded = None;
                self.complete = false;
                self.taken = false;
                self.actor = None;
                return Some(id);
            }
            _ => {}
        }
        None
    }
    pub fn drive(
        &mut self,
        w: &mut World,
        v: &WorldView,
        t: u64,
        legacy: bool,
        m: &mut Window,
        served: &mut BTreeSet<WorkerId>,
    ) {
        if self.stopped {
            return;
        }
        let st = v.stations.iter().find(|s| s.id == self.station).unwrap();
        let sample_id = self.sample();
        let sm = v.samples.iter().find(|s| s.id == sample_id).unwrap();
        let slot = v
            .storage_slots
            .iter()
            .find(|s| s.id == sm.home_slot)
            .unwrap();
        if self.actor.is_none() {
            self.actor = v
                .workers
                .iter()
                .filter(|p| (p.id.0 as usize - 1) % 7 == self.index && p.on_duty && !p.busy)
                .min_by_key(|p| {
                    (
                        !self.turn.is_multiple_of(4) || served.contains(&p.id),
                        distance(p.pos, slot.interaction_pos),
                        p.id,
                    )
                })
                .map(|p| p.id);
        }
        let Some(worker_id) = self.actor else { return };
        let wk = v.workers.iter().find(|p| p.id == worker_id).unwrap();
        if wk.busy || !wk.on_duty {
            return;
        }
        let station_id = st.id;
        let Some((dest, cmd)) = self.next_command(v, wk, st, slot, t, legacy) else {
            return;
        };
        let cmd = if wk.pos == dest {
            cmd
        } else {
            Command::SubmitAction {
                action: PhysicalAction::MoveWorker {
                    worker_id,
                    destination: dest,
                },
            }
        };
        match w.apply_command(cmd) {
            CommandOutcome::Rejected { reason } => {
                *m.rejected.entry(format!("{reason:?}")).or_default() += 1;
                assert!(
                    legacy
                        && matches!(
                            reason,
                            RejectReason::ActionBlocked {
                                reason: ActionBlock::WrongProcess
                            }
                        ),
                    "unexpected rejection at t={t}, station {station_id}, worker {worker_id}: {reason:?}"
                );
                self.stopped = true;
            }
            _ => {
                m.accepted += 1;
                served.insert(worker_id);
            }
        }
    }
    fn service_or_unload(
        &self,
        st: &StationView,
        worker_id: WorkerId,
        legacy: bool,
    ) -> Option<(GridPos, Command)> {
        let sample_id = self.sample();
        let station_id = st.id;
        let op = st.interaction_pos;
        Some(if st.service.fault {
            (
                op,
                PhysicalAction::Maintain {
                    station_id,
                    operator: worker_id,
                    generation: st.service.generation,
                }
                .into_command(),
            )
        } else if st.output_sample == Some(sample_id) {
            let a = if legacy {
                PhysicalAction::UnloadChamber {
                    worker_id,
                    station_id,
                    sample_id,
                }
            } else {
                PhysicalAction::TakeFromRun {
                    worker_id,
                    station_id,
                    sample_id,
                    process_id: self.loaded.expect("loaded run"),
                }
            };
            (op, a.into_command())
        } else {
            return None;
        })
    }
    fn next_command(
        &self,
        v: &WorldView,
        wk: &WorkerView,
        st: &StationView,
        slot: &StorageSlotView,
        t: u64,
        legacy: bool,
    ) -> Option<(GridPos, Command)> {
        let worker_id = wk.id;
        let sample_id = self.sample();
        if let Some(command) = self.service_or_unload(st, worker_id, legacy) {
            return Some(command);
        }
        let station_id = st.id;
        let op = st.interaction_pos;
        let room = v.rooms.iter().find(|r| r.id == self.room).unwrap();
        Some(if self.taken && wk.carried_samples.contains(&sample_id) {
            (
                slot.interaction_pos,
                PhysicalAction::PlaceSample {
                    worker_id,
                    sample_id,
                    slot_id: slot.id,
                }
                .into_command(),
            )
        } else if st
            .process
            .as_ref()
            .is_some_and(|r| r.stage == ProcessStage::Running)
        {
            return None;
        } else if room.cleanliness_permille < room.min_cleanliness_permille {
            (
                op,
                PhysicalAction::SanitizeRoom {
                    worker_id,
                    room_id: room.id,
                    duration_ticks: 2,
                }
                .into_command(),
            )
        } else if let Some(r) = &st.process {
            if r.stage != ProcessStage::Loaded || !t.is_multiple_of(16) {
                return None;
            }
            (
                op,
                PhysicalAction::StartRun {
                    operator: worker_id,
                    station_id,
                    process_id: r.id,
                    remote: false,
                }
                .into_command(),
            )
        } else if wk.carried_samples.contains(&sample_id) {
            let Some(OperationDef::Load { version, .. }) = st.operation else {
                panic!("untyped station")
            };
            (
                op,
                Command::LoadSelection {
                    worker_id,
                    station_id,
                    version: version.get(),
                    samples: vec![sample_id],
                },
            )
        } else if slot.occupant == Some(sample_id) {
            (
                slot.interaction_pos,
                PhysicalAction::PickupSample {
                    worker_id,
                    sample_id,
                    slot_id: slot.id,
                }
                .into_command(),
            )
        } else {
            return None;
        })
    }
}
trait IntoCommand {
    fn into_command(self) -> Command;
}
impl IntoCommand for PhysicalAction {
    fn into_command(self) -> Command {
        Command::SubmitAction { action: self }
    }
}
