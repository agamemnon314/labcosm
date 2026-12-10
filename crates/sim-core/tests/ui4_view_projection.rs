use serde::Deserialize;
use sim_core::*;

const SC: &str = include_str!("../../../scenarios/demos/s20_facilities.json");
const CMDS: &str = include_str!("../../../scenarios/demos/s20_commands.json");

#[derive(Deserialize)]
struct Input {
    at_tick: u64,
    cmd: Command,
}

#[test]
fn ui4_view_exposes_workflow_presence_room_supplied_and_physical_events() {
    let sc: ScenarioDef = serde_json::from_str(SC).unwrap();
    let mut phys = World::new_physical_only(sc.clone().split().0).unwrap();
    let wf = World::new(sc).unwrap();
    let inputs: Vec<Input> = serde_json::from_str(CMDS).unwrap();
    for _ in 0..=4 {
        for i in inputs
            .iter()
            .filter(|i| i.at_tick == phys.now_tick().0)
            .map(|i| i.cmd.clone())
            .collect::<Vec<_>>()
        {
            let out = phys.apply_command(i);
            assert!(!matches!(out, CommandOutcome::Rejected { .. }));
        }
        phys.step_tick();
    }
    let pv = phys.view();
    assert!(!pv.has_workflow);
    assert!(wf.view().has_workflow);
    assert!(!pv.storage_slots[0].room_supplied);
    assert!(pv.storage_slots[1].room_supplied);
    assert_eq!(pv.physical_events, phys.physical_events());
    assert!(
        pv.physical_events
            .iter()
            .any(|e| matches!(e.kind, PhysicalEventKind::EquipmentFault { .. }))
    );
}
