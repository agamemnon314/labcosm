//! A fault needs a free station and an available operator for maintenance.
//! A reversible loss of supply can resume the existing reservation instead.
use sim_core::{
    Command, CommandOutcome, JobId, PhysicalAction, ScenarioDef, SimTick, SkillMask, StationId,
    WorkerId, World, WorldIntervention,
};

const ROOM: &str = include_str!("../../../scenarios/shifts/pair.json");
const STATION: StationId = StationId(1);
const LEAD: WorkerId = WorkerId(1);

fn room(mounted: bool) -> World {
    let mut scene: ScenarioDef = serde_json::from_str(ROOM).unwrap();
    scene.station.equipment.supply_loss = sim_core::SupplyLossPolicy::Pause;
    if mounted {
        World::new(scene).unwrap()
    } else {
        World::new_physical_only(scene.split().0).unwrap()
    }
}

fn joint() -> PhysicalAction {
    PhysicalAction::JointCheck {
        station_id: STATION,
        operator: LEAD,
        witness: WorkerId(2),
        witness_skill: SkillMask::NONE,
        duration_ticks: 3,
    }
}

fn start(w: &mut World, action: PhysicalAction) -> (JobId, SimTick) {
    w.check_action(&action).unwrap();
    let result = w.apply_command(Command::SubmitAction { action });
    let CommandOutcome::Accepted {
        job_id,
        expected_end_tick,
        ..
    } = result
    else {
        panic!("unexpected result {result:?}")
    };
    (job_id, expected_end_tick)
}

fn interrupt(w: &mut World, change: WorldIntervention) {
    assert_eq!(
        w.apply_intervention(change),
        CommandOutcome::EquipmentUpdated {
            station_id: STATION
        }
    );
}

#[test]
fn a_fault_during_approach_or_joint_work_releases_both_jobs_for_repair_and_retry() {
    for mounted in [false, true] {
        // The operator starts in place. The witness walks two ticks before
        // three ticks of synchronized work. Tick four is the last work interval.
        for fault_at in [1, 4] {
            let mut w = room(mounted);
            let (first, end) = start(&mut w, joint());
            assert_eq!(end, SimTick(5));
            w.advance_to(SimTick(fault_at)).unwrap();
            let ids = w.cooperative_sessions()[0]
                .members
                .iter()
                .map(|m| m.job)
                .collect::<Vec<_>>();
            assert_eq!(ids.len(), 2);
            assert_eq!(ids[0], first);
            interrupt(
                &mut w,
                WorldIntervention::FaultStation {
                    station_id: STATION,
                },
            );
            let mut resumed = World::load_snapshot_json(&w.save_snapshot_json().unwrap()).unwrap();
            w.step_tick();
            resumed.step_tick();
            assert_eq!(w.save_snapshot(), resumed.save_snapshot());
            let view = w.view();
            assert!(w.cooperative_sessions().is_empty());
            assert!(view.reservations.is_empty());
            assert!(view.workers.iter().all(|p| !p.busy));
            assert!(view.completions.is_empty());
            for &id in &ids {
                assert_eq!(
                    view.cancellations
                        .iter()
                        .filter(
                            |r| r.job_id == Some(id) && r.cancelled_tick == SimTick(fault_at + 1)
                        )
                        .count(),
                    1
                );
            }
            assert!(w.check_action(&joint()).is_err());
            let obs = w.observe_worker(LEAD).unwrap();
            let panel = obs
                .stations
                .iter()
                .find(|s| s.station_id == STATION)
                .unwrap();
            assert!(panel.fault && !panel.under_repair);
            let (_, repaired) = start(
                &mut w,
                PhysicalAction::Maintain {
                    operator: LEAD,
                    station_id: STATION,
                    generation: panel.service_generation.unwrap(),
                },
            );
            w.advance_to(repaired).unwrap();
            let (retry, finish) = start(&mut w, joint());
            assert!(!ids.contains(&retry));
            w.advance_to(finish).unwrap();
            let final_view = w.view();
            assert!(final_view.completions.iter().any(|r| r.job_id == retry));
            assert!(
                final_view
                    .completions
                    .iter()
                    .all(|r| !ids.contains(&r.job_id))
            );
            assert!(w.cooperative_sessions().is_empty());
            assert!(final_view.reservations.is_empty());
            w.validate_invariants().unwrap();
        }
    }
}

#[test]
fn a_fault_never_completes_the_affected_manual_check_or_cancels_a_neighbor() {
    for mounted in [false, true] {
        let mut w = room(mounted);
        let manual = |id| PhysicalAction::ManualCheck {
            station_id: StationId(id),
            operator: WorkerId(id),
            duration_ticks: 3,
        };
        let (affected, _) = start(&mut w, manual(1));
        let (neighbor, _) = start(&mut w, manual(2));
        w.advance_to(SimTick(2)).unwrap();
        interrupt(
            &mut w,
            WorldIntervention::FaultStation {
                station_id: STATION,
            },
        );
        w.step_tick();
        let v = w.view();
        assert_eq!(v.cancellations.len(), 1);
        assert_eq!(v.cancellations[0].job_id, Some(affected));
        assert_eq!(v.cancellations[0].cancelled_tick, SimTick(3));
        assert_eq!(v.completions.len(), 1);
        assert_eq!(v.completions[0].job_id, neighbor);
        assert!(v.reservations.is_empty());
        assert!(v.workers.iter().all(|p| !p.busy));
    }
}

#[test]
fn restoring_supply_resumes_the_same_joint_jobs_without_restart() {
    for mounted in [false, true] {
        let mut w = room(mounted);
        let (job, end) = start(&mut w, joint());
        w.advance_to(SimTick(3)).unwrap();
        let supply = |available| WorldIntervention::SetStationSupply {
            station_id: STATION,
            available,
        };
        interrupt(&mut w, supply(false));
        w.advance_to(SimTick(7)).unwrap();
        assert_eq!(w.cooperative_sessions()[0].members[0].job, job);
        assert!(w.view().workers.iter().all(|p| p.busy));
        interrupt(&mut w, supply(true));
        w.advance_to(SimTick(end.0 + 4)).unwrap();
        let v = w.view();
        assert!(v.cancellations.is_empty());
        assert!(
            v.completions
                .iter()
                .any(|r| r.job_id == job && r.completed_tick == w.now_tick())
        );
        assert!(v.reservations.is_empty());
    }
}
