use sim_core::*;
#[path = "support/physical_route.rs"]
pub mod physical_route;
use physical_route::*;
const S2: SampleId = SampleId(2);

fn scene(mode: BatchProcessMode, capacity: u32, lag: i64) -> ScenarioDef {
    let mut sc = gated_scene(PrecedenceKind::EndToEnd, lag, None);
    sc.worker.tray_capacity = 2;
    sc.station.batch_spec.mode = mode;
    sc.station.batch_spec.capacity_units = 2;
    sc.station.batch_spec.max_cycles_before_cip = 5;
    sc.station.equipment.output_capacity = Some(capacity);
    let mut physical = EquipmentModeSpec::immediate(2, 3, 1);
    physical.family_id = Some(FamilyId(1));
    sc.station.physical_mode = Some(physical);
    sc.samples[0].max_ambient_exposure_ticks = None;
    let slot = StorageSlotId(2);
    sc.storage_slots.push(StorageSlotDef {
        id: slot,
        pos: GridPos { x: 0, y: 3 },
        ..sc.storage_slots[0].clone()
    });
    sc.samples.push(SampleDef {
        id: S2,
        home_slot: slot,
        ..sc.samples[0].clone()
    });
    let g = sc.task_graph.as_mut().unwrap();
    let TaskNodeDef::Atomic { spec, .. } = &mut g.nodes[0] else {
        unreachable!()
    };
    spec.facility.family_id = Some(FamilyId(1));
    let mut second = (**spec).clone();
    second.material.sample_flow = SampleFlowSpec::Single {
        sample_id: S2,
        source_station: None,
        followup: None,
    };
    g.nodes.push(node(3, second));
    let mut edge = g.edges[0].clone();
    edge.to = TaskId(3);
    g.edges.push(edge);
    sc
}
fn times(w: &World, predicate: impl Fn(PhysicalEventKind) -> bool) -> Vec<u64> {
    w.physical_events()
        .iter()
        .filter(|e| predicate(e.kind))
        .map(|e| e.tick.0)
        .collect()
}
#[test]
fn paired_batches_keep_physical_timing_with_a_closed_end_window() {
    use PhysicalEventKind::*;
    for mode in [
        BatchProcessMode::ParallelBatch,
        BatchProcessMode::SerialBatch {
            availability: AvailabilityMode::ItemAvailability,
        },
        BatchProcessMode::SerialBatch {
            availability: AvailabilityMode::BatchAvailability,
        },
    ] {
        for capacity in [0, 1] {
            let mut plain = World::new(scene(mode, capacity, 0)).unwrap();
            let mut gated = World::new(scene(mode, capacity, 35)).unwrap();
            for tick in 0..=36 {
                assert_eq!(
                    plain.physical_projection(),
                    gated.physical_projection(),
                    "{mode:?} capacity={capacity} t={tick}"
                );
                assert!(gated.view().station.output_samples.len() <= capacity as usize);
                if (6..=16).contains(&tick) {
                    gated = World::load_snapshot(gated.save_snapshot()).unwrap();
                }
                if tick < 36 {
                    plain.step_tick();
                    gated.step_tick();
                }
            }
            let done = times(&gated, |e| matches!(e, BatchMemberCompleted { .. }));
            let ready = times(&gated, |e| matches!(e, OutputAvailable { .. }));
            let started = times(&gated, |e| matches!(e, BatchStarted { .. }));
            assert_eq!(started.len(), 1);
            let parallel = mode == BatchProcessMode::ParallelBatch;
            let start = started[0];
            assert_eq!(done, vec![start + 3, start + if parallel { 3 } else { 6 }]);
            let end = done[1];
            assert_eq!(
                times(&gated, |e| matches!(e, BatchCompleted { .. })),
                vec![end]
            );
            assert_eq!(ready.len(), 2);
            let item = matches!(
                mode,
                BatchProcessMode::SerialBatch {
                    availability: AvailabilityMode::ItemAvailability
                }
            );
            assert_eq!(ready[0], if capacity > 0 && item { done[0] } else { end });
            if capacity == 0 {
                assert_eq!(ready[1], end);
            } else if ready[0] == end {
                assert!(ready[1] > end);
            }
            for sample in [S, S2] {
                assert_eq!(
                    times(
                        &gated,
                        |e| matches!(e,SampleUnloaded{sample:s,..} if s==sample)
                    )
                    .len(),
                    1
                );
                assert_eq!(
                    gated
                        .view()
                        .samples
                        .iter()
                        .find(|s| s.id == sample)
                        .unwrap()
                        .completed_stations,
                    vec![E]
                );
            }
            assert!(
                matches!(gated.view().station.machine_state,MachineState::Configured{cycles_used,..} if cycles_used==if parallel{1}else{2})
            );
            for task in [T, TaskId(3)] {
                assert_eq!(
                    gated
                        .view()
                        .completions
                        .iter()
                        .find(|c| c.task_id == Some(task))
                        .unwrap()
                        .completed_tick,
                    SimTick(36)
                );
            }
        }
    }
}
