use super::HudAction;
use super::TasksUiState;
use super::drawer_tasks::format_task_block_reason;
use crate::app::selection::SelectedTarget;
use crate::theme::{
    self, AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, GIZMO_BG, INFO_BLUE, NAMEPLATE_BG, SLATE_BORDER,
    TEXT_MUTED, TEXT_PRIMARY, WARN_YELLOW, WORK_EMERALD,
};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use sim_core::{
    CompositeStatus, PrecedenceKind, StationId, TaskGraphView, TaskId, TaskNodeView, TaskStatus,
    WorldView,
};
use std::collections::{BTreeMap, HashMap, HashSet};

const CARD_W: f32 = 80.0;
const CARD_H: f32 = 42.0;
const COL_GAP: f32 = 18.0;
const ROW_GAP: f32 = 10.0;
const CANVAS_PAD: f32 = 8.0;

#[derive(Clone, Debug)]
pub(crate) struct DagCard {
    pub id: TaskId,
    pub name: String,
    pub bound_station: Option<StationId>,
    #[cfg(test)]
    pub rank: usize,
    pub rect: Rect,
}

#[derive(Clone, Debug)]
pub(crate) struct DagEdgeLayout {
    pub from: TaskId,
    pub to: TaskId,
    pub kind: PrecedenceKind,
}

#[derive(Clone, Debug)]
pub(crate) struct DagLayout {
    pub cards: Vec<DagCard>,
    pub edges: Vec<DagEdgeLayout>,
    pub canvas_size: Vec2,
}

fn collect_atomic_leaves(
    node_map: &HashMap<TaskId, &TaskNodeView>,
    tid: TaskId,
    out: &mut Vec<TaskId>,
) {
    let Some(node) = node_map.get(&tid) else {
        return;
    };
    match node {
        TaskNodeView::Atomic { id, .. } => out.push(*id),
        TaskNodeView::Composite { children, .. } => {
            for cid in children {
                collect_atomic_leaves(node_map, *cid, out);
            }
        }
    }
}

fn collect_atomic_edges(
    graph: &TaskGraphView,
    node_map: &HashMap<TaskId, &TaskNodeView>,
) -> Vec<DagEdgeLayout> {
    let mut atomic_edges = Vec::new();
    let mut seen_edges = HashSet::new();
    for edge in &graph.edges {
        let mut from_leaves = Vec::new();
        let mut to_leaves = Vec::new();
        collect_atomic_leaves(node_map, edge.from, &mut from_leaves);
        collect_atomic_leaves(node_map, edge.to, &mut to_leaves);
        for f in &from_leaves {
            for t in &to_leaves {
                if f != t && seen_edges.insert((*f, *t, edge.kind)) {
                    atomic_edges.push(DagEdgeLayout {
                        from: *f,
                        to: *t,
                        kind: edge.kind,
                    });
                }
            }
        }
    }
    atomic_edges
}

pub(crate) fn compute_dag_layout(graph: &TaskGraphView) -> DagLayout {
    let node_map: HashMap<TaskId, &TaskNodeView> = graph
        .nodes
        .iter()
        .map(|n| {
            let id = match n {
                TaskNodeView::Atomic { id, .. } | TaskNodeView::Composite { id, .. } => *id,
            };
            (id, n)
        })
        .collect();
    let atomics: Vec<(TaskId, &str, Option<StationId>)> = graph
        .nodes
        .iter()
        .filter_map(|n| match n {
            TaskNodeView::Atomic {
                id,
                name,
                bound_station,
                ..
            } => Some((*id, name.as_str(), *bound_station)),
            TaskNodeView::Composite { .. } => None,
        })
        .collect();
    if atomics.is_empty() {
        return DagLayout {
            cards: Vec::new(),
            edges: Vec::new(),
            canvas_size: Vec2::new(240.0, 80.0),
        };
    }
    let idx_by_id: HashMap<TaskId, usize> = atomics
        .iter()
        .enumerate()
        .map(|(i, (id, ..))| (*id, i))
        .collect();
    let atomic_edges = collect_atomic_edges(graph, &node_map);

    let mut ranks = vec![0usize; atomics.len()];
    for _ in 0..atomics.len() {
        let mut changed = false;
        for e in &atomic_edges {
            if let (Some(&fi), Some(&ti)) = (idx_by_id.get(&e.from), idx_by_id.get(&e.to))
                && ranks[ti] <= ranks[fi]
            {
                ranks[ti] = ranks[fi] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    let mut cols: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &r) in ranks.iter().enumerate() {
        cols.entry(r).or_default().push(i);
    }
    let mut cards = Vec::with_capacity(atomics.len());
    let mut max_rows = 1usize;
    let max_rank = cols.keys().copied().max().unwrap_or(0);
    for (rank, mut indices) in cols {
        indices.sort_by_key(|&i| (atomics[i].2.map_or(u32::MAX, |s| s.0), atomics[i].0.0));
        max_rows = max_rows.max(indices.len());
        for (row, i) in indices.into_iter().enumerate() {
            let x = CANVAS_PAD + rank as f32 * (CARD_W + COL_GAP);
            let y = CANVAS_PAD + row as f32 * (CARD_H + ROW_GAP);
            cards.push(DagCard {
                id: atomics[i].0,
                name: atomics[i].1.to_owned(),
                bound_station: atomics[i].2,
                #[cfg(test)]
                rank,
                rect: Rect::from_min_size(Pos2::new(x, y), Vec2::new(CARD_W, CARD_H)),
            });
        }
    }
    let canvas_w =
        (CANVAS_PAD * 2.0 + (max_rank + 1) as f32 * CARD_W + max_rank as f32 * COL_GAP).max(240.0);
    let canvas_h =
        (CANVAS_PAD * 2.0 + max_rows as f32 * CARD_H + max_rows.saturating_sub(1) as f32 * ROW_GAP)
            .max(96.0);
    DagLayout {
        cards,
        edges: atomic_edges,
        canvas_size: Vec2::new(canvas_w, canvas_h),
    }
}

pub(super) fn render_task_dag(
    ui: &mut egui::Ui,
    view: &WorldView,
    selected: Option<&SelectedTarget>,
    tasks_ui: &mut TasksUiState,
    actions: &mut Vec<HudAction>,
) {
    render_composite_strip(ui, view);
    let layout = compute_dag_layout(&view.task_graph);
    let sel_sid = match selected {
        Some(SelectedTarget::Station(sid)) => Some(*sid),
        _ => None,
    };

    egui::ScrollArea::both()
        .id_salt("task_dag_canvas")
        .max_height(152.0_f32)
        .show(ui, |ui| {
            let (canvas_rect, _) = ui.allocate_exact_size(layout.canvas_size, Sense::hover());
            let painter = ui.painter_at(canvas_rect);
            painter.rect_filled(
                canvas_rect,
                Rounding::same(3.0),
                Color32::from_rgb(16, 22, 30),
            );
            let origin = canvas_rect.min.to_vec2();
            draw_dag_edges(&painter, origin, &layout, tasks_ui, sel_sid);
            draw_dag_cards(
                ui, &painter, origin, view, &layout, sel_sid, tasks_ui, actions,
            );
        });

    ui.add_space(4.0_f32);
    render_selected_task_detail(ui, view, tasks_ui, actions);
}

fn render_composite_strip(ui: &mut egui::Ui, view: &WorldView) {
    let comp = view.task_graph.nodes.iter().find_map(|n| match n {
        TaskNodeView::Composite {
            id,
            name,
            children,
            status,
            accrued_cost,
            ..
        } => Some((id, name, children.len(), status, accrued_cost)),
        TaskNodeView::Atomic { .. } => None,
    });
    if let Some((id, name, count, status, cost)) = comp {
        let (badge, col) = match status {
            CompositeStatus::Pending => ("待启动", TEXT_MUTED),
            CompositeStatus::Active { .. } => ("进行中", WORK_EMERALD),
            CompositeStatus::HoldingForEndGate { .. } => ("终点保持", WARN_YELLOW),
            CompositeStatus::Completed { .. } => ("已完工", INFO_BLUE),
            CompositeStatus::Cancelled { .. } | CompositeStatus::Expired { .. } => {
                ("已中止", DANGER_RED)
            }
            CompositeStatus::Skipped => ("已跳过", TEXT_MUTED),
        };
        let yuan = cost.total_milli() as f64 / 1000.0;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{id} · {name} ({count}步)"))
                    .size(10.5)
                    .color(TEXT_PRIMARY),
            );
            ui.colored_label(col, badge);
            ui.label(
                egui::RichText::new(format!("¥{yuan:.2}"))
                    .size(10.0)
                    .color(AUTO_CYAN),
            );
        });
    }
}

fn draw_dag_edges(
    painter: &egui::Painter,
    origin: Vec2,
    layout: &DagLayout,
    tasks_ui: &TasksUiState,
    sel_sid: Option<StationId>,
) {
    let card_map: HashMap<TaskId, &DagCard> = layout.cards.iter().map(|c| (c.id, c)).collect();
    let focus_tid = tasks_ui.hovered_task.or(tasks_ui.selected_task);
    for pass in 0..=1 {
        for edge in &layout.edges {
            let (Some(a), Some(b)) = (card_map.get(&edge.from), card_map.get(&edge.to)) else {
                continue;
            };
            let hi = focus_tid == Some(edge.from)
                || focus_tid == Some(edge.to)
                || (sel_sid.is_some()
                    && (a.bound_station == sel_sid || b.bound_station == sel_sid));
            if (pass == 0 && hi) || (pass == 1 && !hi) {
                continue;
            }
            let p0 = a.rect.translate(origin).right_center();
            let p1 = b.rect.translate(origin).left_center();
            let mid_x = (p0.x + p1.x) * 0.5_f32;
            let col = if hi {
                AMBER_BRIGHT
            } else {
                Color32::from_rgba_unmultiplied(96, 132, 168, 125)
            };
            let w = if hi { 2.1_f32 } else { 1.2_f32 };
            let pts = [p0, Pos2::new(mid_x, p0.y), Pos2::new(mid_x, p1.y), p1];
            for seg in pts.windows(2) {
                painter.line_segment([seg[0], seg[1]], Stroke::new(w, col));
            }
            painter.circle_filled(Pos2::new(p1.x - 2.0, p1.y), if hi { 2.6 } else { 1.8 }, col);
            if hi {
                let tag_r = Rect::from_center_size(
                    Pos2::new(mid_x, (p0.y + p1.y) * 0.5_f32),
                    Vec2::new(18.0, 11.0),
                );
                painter.rect_filled(tag_r, Rounding::same(2.0), NAMEPLATE_BG);
                painter.text(
                    tag_r.center(),
                    egui::Align2::CENTER_CENTER,
                    edge.kind.short_code(),
                    FontId::monospace(8.0),
                    AMBER_BRIGHT,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_dag_cards(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    origin: Vec2,
    view: &WorldView,
    layout: &DagLayout,
    sel_sid: Option<StationId>,
    tasks_ui: &mut TasksUiState,
    actions: &mut Vec<HudAction>,
) {
    let blocked: HashSet<TaskId> = view.task_blocks.iter().map(|b| b.task_id).collect();
    let node_map: HashMap<TaskId, &TaskNodeView> = view
        .task_graph
        .nodes
        .iter()
        .filter_map(|n| match n {
            TaskNodeView::Atomic { id, .. } => Some((*id, n)),
            TaskNodeView::Composite { .. } => None,
        })
        .collect();

    for card in &layout.cards {
        let r = card.rect.translate(origin);
        let resp = ui.interact(r, ui.id().with(("dag_node", card.id.0)), Sense::click());
        if resp.hovered() {
            tasks_ui.hovered_task = Some(card.id);
        }
        if resp.double_clicked()
            && let Some(sid) = card.bound_station
        {
            tasks_ui.selected_task = Some(card.id);
            actions.push(HudAction::SelectTarget(SelectedTarget::Station(sid)));
            actions.push(HudAction::FocusStation(sid));
        } else if resp.clicked() {
            tasks_ui.selected_task = Some(card.id);
            if let Some(sid) = card.bound_station {
                actions.push(HudAction::SelectTarget(SelectedTarget::Station(sid)));
            }
        }

        let node = node_map.get(&card.id).copied();
        let (st_col, ratio) = node_visual_status(node, blocked.contains(&card.id));
        let is_selected = tasks_ui.selected_task == Some(card.id)
            || (sel_sid.is_some() && card.bound_station == sel_sid);
        painter.rect_filled(r, Rounding::same(3.0), GIZMO_BG);
        painter.rect_stroke(
            r,
            Rounding::same(3.0),
            Stroke::new(
                if is_selected { 1.8_f32 } else { 1.1_f32 },
                if is_selected { AMBER_BRIGHT } else { st_col },
            ),
        );
        if ratio > 0.01 {
            let bar = Rect::from_min_size(
                Pos2::new(r.left() + 2.0, r.bottom() - 4.0),
                Vec2::new((r.width() - 4.0) * ratio, 2.2),
            );
            painter.rect_filled(bar, 1.0, st_col);
        }
        let st_tag = card
            .bound_station
            .map_or_else(|| "游离".to_owned(), |s| s.to_string());
        painter.text(
            Pos2::new(r.left() + 4.0, r.top() + 3.0),
            egui::Align2::LEFT_TOP,
            format!("{}", card.id),
            FontId::monospace(8.5),
            st_col,
        );
        painter.text(
            Pos2::new(r.right() - 4.0, r.top() + 3.0),
            egui::Align2::RIGHT_TOP,
            st_tag,
            FontId::monospace(8.0),
            TEXT_MUTED,
        );
        let short_name: String = card.name.chars().take(6).collect();
        painter.text(
            Pos2::new(r.center().x, r.center().y + 3.5),
            egui::Align2::CENTER_CENTER,
            short_name,
            FontId::proportional(9.5),
            TEXT_PRIMARY,
        );
        if blocked.contains(&card.id) {
            painter.text(
                Pos2::new(r.right() - 4.0, r.bottom() - 6.0),
                egui::Align2::RIGHT_BOTTOM,
                "!",
                FontId::monospace(9.5),
                WARN_YELLOW,
            );
        }
        resp.on_hover_text(format!(
            "{} · {}\n单击关联设备，双击镜头居中",
            card.id, card.name
        ));
    }
}

fn node_visual_status(node: Option<&TaskNodeView>, is_blocked: bool) -> (Color32, f32) {
    let Some(TaskNodeView::Atomic { status, .. }) = node else {
        return (SLATE_BORDER, 0.0);
    };
    match status {
        TaskStatus::Completed { .. } => (INFO_BLUE, 1.0),
        TaskStatus::InProgress { .. } | TaskStatus::HoldingForEndGate { .. } => (WORK_EMERALD, 0.6),
        TaskStatus::AutonomousRunning { .. } | TaskStatus::AwaitingUnload { .. } => {
            (AUTO_CYAN, 0.75)
        }
        TaskStatus::Cancelled { .. } | TaskStatus::Expired { .. } => (DANGER_RED, 0.0),
        _ if is_blocked => (WARN_YELLOW, 0.0),
        _ => (SLATE_BORDER, 0.0),
    }
}

fn render_selected_task_detail(
    ui: &mut egui::Ui,
    view: &WorldView,
    tasks_ui: &TasksUiState,
    actions: &mut Vec<HudAction>,
) {
    let target_id = tasks_ui
        .hovered_task
        .or(tasks_ui.selected_task)
        .or_else(|| view.tasks.first().map(|t| t.id));
    let Some(tid) = target_id else {
        return;
    };
    let name = view
        .task_graph
        .nodes
        .iter()
        .find_map(|n| match n {
            TaskNodeView::Atomic { id, name, .. } if *id == tid => Some(name.as_str()),
            _ => None,
        })
        .unwrap_or("工序");
    let block = view.task_blocks.iter().find(|b| b.task_id == tid);
    let can_cancel = view.tasks.iter().any(|t| {
        t.id == tid
            && !t.cancel_requested
            && !matches!(
                t.status,
                TaskStatus::Completed { .. }
                    | TaskStatus::Cancelled { .. }
                    | TaskStatus::Expired { .. }
                    | TaskStatus::Skipped
            )
    });
    ui.horizontal(|ui| {
        let info = if let Some(b) = block {
            format!("{tid} {name} · {}", format_task_block_reason(&b.reason))
        } else {
            format!("{tid} · {name}")
        };
        ui.label(
            egui::RichText::new(info)
                .size(10.0)
                .color(if block.is_some() {
                    WARN_YELLOW
                } else {
                    TEXT_PRIMARY
                }),
        );
        if can_cancel {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::danger_button(ui, "取消").clicked() {
                    actions.push(HudAction::CancelTask(tid));
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{ScenarioDef, TaskId, World};

    #[test]
    fn s13_dag_layout_places_all_atomics_without_overlap() {
        let world = World::new(ScenarioDef::s13_multicell_bioreactor_lab_default()).unwrap();
        let layout = compute_dag_layout(&world.view().task_graph);
        assert_eq!(layout.cards.len(), 5);
        let rank_of = |id: u64| {
            layout
                .cards
                .iter()
                .find(|c| c.id == TaskId(id))
                .expect("card")
                .rank
        };
        assert!(rank_of(1) < rank_of(2));
        assert!(rank_of(2) < rank_of(4));
        assert!(rank_of(3) < rank_of(4));
        assert!(rank_of(4) < rank_of(5));
        for (i, a) in layout.cards.iter().enumerate() {
            for b in layout.cards.iter().skip(i + 1) {
                assert!(!a.rect.intersects(b.rect));
            }
        }
    }

    #[test]
    fn s11_3_dag_layout_handles_composite_edges_without_overlap() {
        let world = World::new(ScenarioDef::s11_3_bioprocess_flagship_default()).unwrap();
        let view = world.view();
        let layout = compute_dag_layout(&view.task_graph);
        let atomic_count = view
            .task_graph
            .nodes
            .iter()
            .filter(|n| matches!(n, TaskNodeView::Atomic { .. }))
            .count();
        assert_eq!(layout.cards.len(), atomic_count);
        for (i, a) in layout.cards.iter().enumerate() {
            for b in layout.cards.iter().skip(i + 1) {
                assert!(!a.rect.intersects(b.rect));
            }
        }
    }
}
