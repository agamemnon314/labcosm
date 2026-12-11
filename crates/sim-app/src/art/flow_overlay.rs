use super::storage::draw_path_chevron;
use crate::app::selection::SelectedTarget;
use crate::camera::CameraProjection;
use crate::hud::TasksUiState;
use crate::theme::{
    AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, NAMEPLATE_BG, TEXT_PRIMARY, WARN_YELLOW,
    WORK_EMERALD,
};
use eframe::egui::{self, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use sim_core::{
    CompositeStatus, PrecedenceKind, StationId, TaskGraphView, TaskId, TaskKind, TaskNodeView,
    TaskStatus, WorldView,
};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum FlowLinkState {
    Active,
    Blocked,
    Completed,
    Planned,
}

impl FlowLinkState {
    fn rank(self) -> u8 {
        match self {
            Self::Active => 3,
            Self::Blocked => 2,
            Self::Completed => 1,
            Self::Planned => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SpatialFlowLink {
    pub from_station: StationId,
    pub to_station: StationId,
    pub kind: PrecedenceKind,
    pub state: FlowLinkState,
    pub highlighted: bool,
}

pub(crate) fn dag_selected_station(view: &WorldView, tasks_ui: &TasksUiState) -> Option<StationId> {
    let tid = tasks_ui.hovered_task.or(tasks_ui.selected_task)?;
    view.task_graph.nodes.iter().find_map(|n| match n {
        TaskNodeView::Atomic {
            id, bound_station, ..
        } if *id == tid => *bound_station,
        _ => None,
    })
}

pub(crate) fn extract_spatial_flow_links(
    view: &WorldView,
    selected: Option<&SelectedTarget>,
    tasks_ui: &TasksUiState,
) -> Vec<SpatialFlowLink> {
    let node_map: HashMap<TaskId, &TaskNodeView> = view
        .task_graph
        .nodes
        .iter()
        .map(|n| (node_id(n), n))
        .collect();
    let blocked_ids: HashSet<TaskId> = view.task_blocks.iter().map(|b| b.task_id).collect();
    let focus_tid = tasks_ui.hovered_task.or(tasks_ui.selected_task);
    let sel_sid = match selected {
        Some(SelectedTarget::Station(sid)) => Some(*sid),
        _ => None,
    };

    let mut dedup: BTreeMap<(StationId, StationId), SpatialFlowLink> = BTreeMap::new();
    for edge in &view.task_graph.edges {
        let Some(from_st) = resolve_station(&node_map, edge.from, true) else {
            continue;
        };
        let Some(to_st) = resolve_station(&node_map, edge.to, false) else {
            continue;
        };
        if from_st == to_st {
            continue;
        }
        let state = classify_edge_state(&node_map, &blocked_ids, edge.from, edge.to);
        let highlighted = focus_tid == Some(edge.from)
            || focus_tid == Some(edge.to)
            || sel_sid == Some(from_st)
            || sel_sid == Some(to_st);
        upsert_link(
            &mut dedup,
            SpatialFlowLink {
                from_station: from_st,
                to_station: to_st,
                kind: edge.kind,
                state,
                highlighted,
            },
        );
    }

    if dedup.is_empty() {
        for t in &view.tasks {
            if let TaskKind::SampleProcess {
                followup: Some(step),
                ..
            } = &t.kind
                && t.station_id != step.station_id
            {
                let state = match t.status {
                    TaskStatus::InProgress { .. }
                    | TaskStatus::AutonomousRunning { .. }
                    | TaskStatus::HoldingForEndGate { .. }
                    | TaskStatus::AwaitingUnload { .. } => FlowLinkState::Active,
                    TaskStatus::Completed { .. } => FlowLinkState::Completed,
                    _ if blocked_ids.contains(&t.id) => FlowLinkState::Blocked,
                    _ => FlowLinkState::Planned,
                };
                let highlighted = sel_sid == Some(t.station_id)
                    || sel_sid == Some(step.station_id)
                    || focus_tid == Some(t.id);
                upsert_link(
                    &mut dedup,
                    SpatialFlowLink {
                        from_station: t.station_id,
                        to_station: step.station_id,
                        kind: PrecedenceKind::EndToStart,
                        state,
                        highlighted,
                    },
                );
            }
        }
    }

    dedup.into_values().collect()
}

fn upsert_link(
    dedup: &mut BTreeMap<(StationId, StationId), SpatialFlowLink>,
    cand: SpatialFlowLink,
) {
    let key = (cand.from_station, cand.to_station);
    match dedup.get_mut(&key) {
        Some(existing) => {
            if cand.state.rank() > existing.state.rank() {
                existing.state = cand.state;
                existing.kind = cand.kind;
            }
            existing.highlighted |= cand.highlighted;
        }
        None => {
            dedup.insert(key, cand);
        }
    }
}

fn node_id(node: &TaskNodeView) -> TaskId {
    match node {
        TaskNodeView::Atomic { id, .. } | TaskNodeView::Composite { id, .. } => *id,
    }
}

fn resolve_station(
    node_map: &HashMap<TaskId, &TaskNodeView>,
    id: TaskId,
    prefer_last: bool,
) -> Option<StationId> {
    let node = node_map.get(&id)?;
    match node {
        TaskNodeView::Atomic { bound_station, .. } => *bound_station,
        TaskNodeView::Composite { children, .. } => {
            if prefer_last {
                children
                    .iter()
                    .rev()
                    .find_map(|cid| resolve_station(node_map, *cid, true))
            } else {
                children
                    .iter()
                    .find_map(|cid| resolve_station(node_map, *cid, false))
            }
        }
    }
}

fn is_active_node(node: &TaskNodeView) -> bool {
    match node {
        TaskNodeView::Atomic { status, .. } => matches!(
            status,
            TaskStatus::InProgress { .. }
                | TaskStatus::AutonomousRunning { .. }
                | TaskStatus::HoldingForEndGate { .. }
                | TaskStatus::AwaitingUnload { .. }
        ),
        TaskNodeView::Composite { status, .. } => matches!(
            status,
            CompositeStatus::Active { .. } | CompositeStatus::HoldingForEndGate { .. }
        ),
    }
}

fn is_completed_node(node: &TaskNodeView) -> bool {
    match node {
        TaskNodeView::Atomic { status, .. } => matches!(status, TaskStatus::Completed { .. }),
        TaskNodeView::Composite { status, .. } => {
            matches!(status, CompositeStatus::Completed { .. })
        }
    }
}

fn classify_edge_state(
    node_map: &HashMap<TaskId, &TaskNodeView>,
    blocked_ids: &HashSet<TaskId>,
    from: TaskId,
    to: TaskId,
) -> FlowLinkState {
    let from_node = node_map.get(&from).copied();
    let to_node = node_map.get(&to).copied();
    if from_node.is_some_and(is_active_node) || to_node.is_some_and(is_active_node) {
        FlowLinkState::Active
    } else if blocked_ids.contains(&from) || blocked_ids.contains(&to) {
        FlowLinkState::Blocked
    } else if from_node.is_some_and(is_completed_node) && to_node.is_some_and(is_completed_node) {
        FlowLinkState::Completed
    } else {
        FlowLinkState::Planned
    }
}

pub(crate) fn draw_spatial_flow_overlay(
    painter: &egui::Painter,
    view: &WorldView,
    proj: &CameraProjection,
    selected: Option<&SelectedTarget>,
    tasks_ui: &TasksUiState,
    now_secs: f64,
) {
    let links = extract_spatial_flow_links(view, selected, tasks_ui);
    if links.is_empty() {
        return;
    }
    let centers: HashMap<StationId, Pos2> = view
        .stations
        .iter()
        .map(|st| {
            let r = proj.footprint_rect(st.footprint_pos, st.footprint_size);
            (st.id, r.center())
        })
        .collect();

    for pass in 0..=1 {
        for link in &links {
            let is_hi = link.highlighted;
            if (pass == 0 && is_hi) || (pass == 1 && !is_hi) {
                continue;
            }
            let (Some(&a), Some(&b)) = (
                centers.get(&link.from_station),
                centers.get(&link.to_station),
            ) else {
                continue;
            };
            draw_single_flow_arc(painter, a, b, proj.cell_px, link, now_secs);
        }
    }
}

fn draw_single_flow_arc(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    cell: f32,
    link: &SpatialFlowLink,
    now_secs: f64,
) {
    let delta = b - a;
    let dist = delta.length();
    if dist < cell * 0.6_f32 {
        return;
    }
    let dir = delta / dist;
    let trim = (cell * 0.36_f32).min(dist * 0.28_f32);
    let start = a + dir * trim;
    let end = b - dir * trim;
    let perp = Vec2::new(-dir.y, dir.x);
    let ctrl = start.lerp(end, 0.5_f32) + perp * (dist * 0.14_f32).clamp(10.0_f32, 34.0_f32);

    let base_col = match link.state {
        FlowLinkState::Active => AUTO_CYAN,
        FlowLinkState::Blocked => WARN_YELLOW,
        FlowLinkState::Completed => WORK_EMERALD,
        FlowLinkState::Planned => INFO_BLUE,
    };
    let alpha = if link.highlighted { 0.88_f32 } else { 0.34_f32 };
    let width = if link.highlighted { 2.4_f32 } else { 1.5_f32 };

    let mut pts = Vec::with_capacity(13);
    for i in 0..=12 {
        let t = i as f32 / 12.0_f32;
        pts.push(quad_bezier(start, ctrl, end, t));
    }
    for seg in pts.windows(2) {
        painter.line_segment(
            [seg[0], seg[1]],
            Stroke::new(width, base_col.gamma_multiply(alpha)),
        );
    }
    let mid_a = pts[5];
    let mid_b = pts[7];
    draw_path_chevron(painter, mid_a, mid_b, base_col);

    if link.state == FlowLinkState::Active || link.highlighted {
        let pulse_t = ((now_secs * 0.65) as f32).fract();
        let pulse_p = quad_bezier(start, ctrl, end, pulse_t);
        painter.circle_filled(
            pulse_p,
            if link.highlighted { 3.5 } else { 2.5 },
            AMBER_BRIGHT,
        );
    }
    if link.highlighted {
        let mid = quad_bezier(start, ctrl, end, 0.5_f32);
        let pill = Rect::from_center_size(mid, Vec2::new(22.0_f32, 12.0_f32));
        let tag_col = if link.state == FlowLinkState::Blocked {
            DANGER_RED
        } else {
            base_col
        };
        painter.rect_filled(pill, Rounding::same(2.0), NAMEPLATE_BG);
        painter.rect_stroke(pill, Rounding::same(2.0), Stroke::new(0.9_f32, tag_col));
        painter.text(
            pill.center(),
            egui::Align2::CENTER_CENTER,
            link.kind.short_code(),
            FontId::monospace(8.5),
            TEXT_PRIMARY,
        );
    }
}

fn quad_bezier(p0: Pos2, p1: Pos2, p2: Pos2, t: f32) -> Pos2 {
    let u = 1.0_f32 - t;
    Pos2::new(
        u * u * p0.x + 2.0_f32 * u * t * p1.x + t * t * p2.x,
        u * u * p0.y + 2.0_f32 * u * t * p1.y + t * t * p2.y,
    )
}

#[allow(dead_code)]
fn _touch_graph_type(_g: &TaskGraphView) {}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{GridPos, ScenarioDef, StationDef, StationId, TaskId, World};

    #[test]
    fn s13_extracts_exact_station_flow_links_and_highlights_selection() {
        let world = World::new(ScenarioDef::s13_multicell_bioreactor_lab_default()).unwrap();
        let view = world.view();
        let links = extract_spatial_flow_links(
            &view,
            Some(&SelectedTarget::Station(StationId(1))),
            &TasksUiState::default(),
        );
        let pairs: Vec<(StationId, StationId)> = links
            .iter()
            .map(|l| (l.from_station, l.to_station))
            .collect();
        assert_eq!(
            pairs,
            vec![
                (StationId(1), StationId(2)),
                (StationId(1), StationId(3)),
                (StationId(2), StationId(4)),
                (StationId(3), StationId(4)),
            ]
        );
        assert!(links[0].highlighted);
        assert!(links[1].highlighted);
        assert!(!links[2].highlighted);

        let by_task = extract_spatial_flow_links(
            &view,
            Some(&SelectedTarget::Station(StationId(3))),
            &TasksUiState {
                selected_task: Some(TaskId(2)),
                ..TasksUiState::default()
            },
        );
        assert!(by_task[0].highlighted);
        assert!(by_task[1].highlighted);
        assert!(by_task[2].highlighted);
        assert!(by_task[3].highlighted);
    }

    #[test]
    fn two_station_scenario_without_edges_emits_zero_bogus_links() {
        let mut sc = ScenarioDef::s1_default();
        sc.extra_stations.push(StationDef {
            id: StationId(2),
            name: "B".to_owned(),
            footprint_pos: GridPos { x: 0, y: 0 },
            interaction_pos: GridPos { x: 0, y: 1 },
            ..sc.station.clone()
        });
        let world = World::new(sc).unwrap();
        let view = world.view();
        assert_eq!(view.stations.len(), 2);
        let links = extract_spatial_flow_links(
            &view,
            Some(&SelectedTarget::Station(StationId(1))),
            &TasksUiState::default(),
        );
        assert!(links.is_empty());
    }
}
