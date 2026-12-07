use sim_core::{
    SampleId, SampleLocation, ScenarioDef, SimTick, StationId, StorageSlotId, TaskBlockReason,
    TaskId, TaskStatus, WorkerId, World,
};

#[test]
fn s10_01_two_station_pipeline_completes_both_samples_a_then_b_and_returns_home() {
    let scenario: ScenarioDef = serde_json::from_str(include_str!(
        "../../../scenarios/s10_two_station_pipeline.json"
    ))
    .expect("s10 pipeline json must parse");
    let mut world = World::new(scenario).unwrap();
    let default_world = World::new(ScenarioDef::s10_pipeline_default()).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    let mut saw_smp1_in_s1 = false;
    let mut saw_smp1_in_s2 = false;
    let mut order_ok = false;

    for _ in 0..45 {
        let v = world.view();
        assert_eq!(v.stations.len(), 2);
        match v.samples[0].location {
            SampleLocation::InsideStation {
                station_id: StationId(1),
            } => saw_smp1_in_s1 = true,
            SampleLocation::InsideStation {
                station_id: StationId(2),
            } if saw_smp1_in_s1 => {
                saw_smp1_in_s2 = true;
                order_ok = true;
            }
            _ => {}
        }
        world.step_tick();
    }

    assert!(saw_smp1_in_s1 && saw_smp1_in_s2 && order_ok);
    let end = world.view();
    assert_eq!(end.completed_count, 4);
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        end.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(!end.stations[0].is_busy && !end.stations[1].is_busy);
}

#[test]
fn s10_02_downstream_busy_creates_upstream_output_backpressure_then_cascades_open() {
    let scenario: ScenarioDef = serde_json::from_str(include_str!(
        "../../../scenarios/s10_downstream_backpressure.json"
    ))
    .expect("s10 backpressure json must parse");
    let mut world = World::new(scenario).unwrap();
    let default_world = World::new(ScenarioDef::s10_backpressure_default()).unwrap();
    assert_eq!(world.state_digest(), default_world.state_digest());

    // t=0..7: W1 takes SMP1 to S1 (4 walk + 1 load + 2 auto = finishes Step A at t=7)
    // Meanwhile W2 runs autonomous check on S2 for 1+10 = [0,11).
    world.advance_to(SimTick(7)).unwrap();
    let v7 = world.view();
    assert_eq!(
        v7.samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert_eq!(v7.stations[0].output_sample, Some(SampleId(1)));
    assert!(v7.stations[0].is_busy);
    assert!(v7.stations[1].is_busy);

    world.advance_to(SimTick(10)).unwrap();
    let v10 = world.view();
    assert_eq!(
        v10.samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert_eq!(
        v10.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(matches!(v10.tasks[2].status, TaskStatus::Pending));
    assert!(matches!(v10.tasks[3].status, TaskStatus::Pending));
    assert!(v10.task_blocks.iter().any(|b| {
        b.task_id == TaskId(4)
            && matches!(
                b.reason,
                TaskBlockReason::DownstreamStationBusy {
                    station_id: StationId(2)
                }
            )
    }));
    assert!(v10.task_blocks.iter().any(|b| {
        b.task_id == TaskId(3)
            && matches!(
                b.reason,
                TaskBlockReason::StationOutputBlocked {
                    station_id: StationId(1),
                    blocking_sample: SampleId(1)
                }
            )
    }));

    world.advance_to(SimTick(11)).unwrap();
    let v11 = world.view();
    assert!(
        v11.workers[0].busy || v11.workers[1].busy,
        "An idle worker must immediately start transferring SMP1 from S1 to S2 at t=11"
    );
    assert!(
        v11.stations[1].is_busy,
        "S2 must be reserved immediately by T4 at t=11"
    );

    world.advance_to(SimTick(45)).unwrap();
    let end = world.view();
    assert_eq!(end.completed_count, 5);
    assert_eq!(
        end.samples[0].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(1)
        }
    );
    assert_eq!(
        end.samples[1].location,
        SampleLocation::StorageSlot {
            slot_id: StorageSlotId(2)
        }
    );
    assert!(end.task_blocks.is_empty());
    assert!(!end.stations[0].is_busy && !end.stations[1].is_busy);
}

#[test]
fn s10_03_save_restore_during_backpressure_matches_continuous_cascade() {
    let mut continuous = World::new(ScenarioDef::s10_backpressure_default()).unwrap();
    continuous.advance_to(SimTick(9)).unwrap();
    let snap = continuous.save_snapshot_json().unwrap();
    continuous.advance_to(SimTick(45)).unwrap();

    let mut restored = World::load_snapshot_json(&snap).unwrap();
    assert_eq!(
        restored.view().samples[0].location,
        SampleLocation::StationOutput {
            station_id: StationId(1)
        }
    );
    assert_eq!(restored.view().workers[1].id, WorkerId(2));
    restored.advance_to(SimTick(45)).unwrap();

    assert_eq!(continuous.state_digest(), restored.state_digest());
    assert_eq!(restored.view().completed_count, 5);
}
