use super::HudAction;
use crate::theme::{self, AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, TEXT_MUTED, WARN_YELLOW};
use eframe::egui;
use sim_core::{
    OperationDef, PhysicalAction, PhysicalEvent, PhysicalEventKind, ProcessStage, SampleLocation,
    StationView, WorkerId, WorkerView, WorldIntervention, WorldView,
};

fn selected_operator(
    ui: &mut egui::Ui,
    view: &WorldView,
    salt: impl std::hash::Hash + Copy,
) -> WorkerId {
    let fallback = view.worker.id;
    let id = ui.id().with(salt);
    let mut chosen = ui.ctx().data_mut(|d| *d.get_temp_mut_or(id, fallback));
    if !view.workers.iter().any(|w| w.id == chosen) {
        chosen = fallback;
    }
    egui::ComboBox::from_id_salt(("op_pick", salt))
        .selected_text(
            view.workers
                .iter()
                .find(|w| w.id == chosen)
                .map_or_else(|| chosen.to_string(), |w| format!("{} {}", w.id, w.name)),
        )
        .width(120.0_f32)
        .show_ui(ui, |ui| {
            for w in &view.workers {
                if ui
                    .selectable_label(chosen == w.id, format!("{} {}", w.id, w.name))
                    .clicked()
                {
                    chosen = w.id;
                }
            }
        });
    ui.ctx().data_mut(|d| d.insert_temp(id, chosen));
    chosen
}

pub(super) fn render_station_physical_controls(
    ui: &mut egui::Ui,
    view: &WorldView,
    st: &StationView,
    actions: &mut Vec<HudAction>,
) {
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("物理控制:").size(10.5).color(AUTO_CYAN));
        let op = selected_operator(ui, view, ("station_op", st.id));
        if ui.small_button("移动至此").clicked() {
            actions.push(HudAction::SubmitPhysicalAction(
                PhysicalAction::MoveWorker {
                    worker_id: op,
                    destination: st.interaction_pos,
                },
            ));
        }
        render_station_process_buttons(ui, view, st, op, actions);
        render_station_service_and_training_buttons(ui, view, st, op, actions);
        let supply_lbl = if st.supply_interrupted {
            "恢复供电"
        } else {
            "注入断供"
        };
        let supply_btn = if st.supply_interrupted {
            theme::seg_button(ui, supply_lbl, true)
        } else {
            theme::danger_button(ui, supply_lbl)
        };
        if supply_btn.clicked() {
            actions.push(HudAction::ApplyIntervention(
                WorldIntervention::SetStationSupply {
                    station_id: st.id,
                    available: st.supply_interrupted,
                },
            ));
        }
    });
}

fn render_station_process_buttons(
    ui: &mut egui::Ui,
    view: &WorldView,
    st: &StationView,
    op: WorkerId,
    actions: &mut Vec<HudAction>,
) {
    let carried = view
        .samples
        .iter()
        .find(|s| s.location == SampleLocation::CarriedBy { worker_id: op })
        .map(|s| s.id);
    if let Some(smp) = carried {
        if let Some(OperationDef::Load { version, .. }) = st.operation {
            if ui.small_button(format!("选装 {smp}")).clicked() {
                actions.push(HudAction::LoadSelection {
                    station_id: st.id,
                    worker_id: op,
                    version: version.get(),
                    samples: vec![smp],
                });
            }
        } else if ui.small_button(format!("装机 {smp}")).clicked() {
            actions.push(HudAction::SubmitPhysicalAction(
                PhysicalAction::LoadChamber {
                    worker_id: op,
                    sample_id: smp,
                    station_id: st.id,
                },
            ));
        }
    }
    if let Some(run) = &st.process
        && run.stage == ProcessStage::Loaded
        && ui.small_button("启动过程").clicked()
    {
        let act = if st.operation.is_some() {
            PhysicalAction::StartRun {
                station_id: st.id,
                process_id: run.id,
                operator: op,
                remote: false,
            }
        } else {
            PhysicalAction::StartProcess {
                station_id: st.id,
                process_id: run.id,
            }
        };
        actions.push(HudAction::SubmitPhysicalAction(act));
    }
    if let Some(batch) = &st.active_batch
        && batch.awaiting_start
        && ui.small_button("启动批次").clicked()
    {
        actions.push(HudAction::SubmitPhysicalAction(
            PhysicalAction::StartBatchRun {
                station_id: st.id,
                process_id: batch.id,
            },
        ));
    }
    if let Some(out_smp) = st.output_sample.or_else(|| {
        st.process
            .as_ref()
            .filter(|p| p.stage == ProcessStage::CompletedInChamber)
            .and_then(|p| p.sample_id)
    }) && ui.small_button(format!("卸载 {out_smp}")).clicked()
    {
        actions.push(HudAction::SubmitPhysicalAction(
            PhysicalAction::UnloadChamber {
                worker_id: op,
                sample_id: out_smp,
                station_id: st.id,
            },
        ));
    }
}

fn render_station_service_and_training_buttons(
    ui: &mut egui::Ui,
    view: &WorldView,
    st: &StationView,
    op: WorkerId,
    actions: &mut Vec<HudAction>,
) {
    if st.service.fault
        && st.service.job.is_none()
        && theme::seg_button(ui, "故障维修", true).clicked()
    {
        actions.push(HudAction::SubmitPhysicalAction(PhysicalAction::Maintain {
            station_id: st.id,
            operator: op,
            generation: st.service.generation,
        }));
    }
    if !st.extra_interaction_pos.is_empty()
        && let Some(trainee) = view.workers.iter().find(|w| w.id != op)
    {
        if ui.small_button(format!("培训 {}", trainee.id)).clicked() {
            actions.push(HudAction::SubmitPhysicalAction(PhysicalAction::Train {
                station_id: st.id,
                mentor: op,
                trainee: trainee.id,
            }));
        }
        if let Some((tw, course)) = view.workers.iter().find_map(|w| {
            (w.id != op)
                .then(|| {
                    w.training
                        .courses
                        .iter()
                        .find(|c| c.station == st.id && c.assessed.is_none())
                        .map(|c| (w.id, c))
                })
                .flatten()
        }) && theme::seg_button(ui, &format!("考核 {tw}"), true).clicked()
        {
            actions.push(HudAction::SubmitPhysicalAction(PhysicalAction::Assess {
                station_id: st.id,
                assessor: op,
                trainee: tw,
                session: course.session,
            }));
        }
    }
}

pub(super) fn render_worker_physical_controls(
    ui: &mut egui::Ui,
    view: &WorldView,
    w: &WorkerView,
    actions: &mut Vec<HudAction>,
) {
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("物理动作:").size(10.5).color(INFO_BLUE));
        for st in view.stations.iter().take(4) {
            if ui.small_button(format!("去 {}", st.id)).clicked() {
                actions.push(HudAction::SubmitPhysicalAction(
                    PhysicalAction::MoveWorker {
                        worker_id: w.id,
                        destination: st.interaction_pos,
                    },
                ));
            }
        }
        for slot in &view.storage_slots {
            if let Some(smp) = slot.occupant
                && ui
                    .small_button(format!("取 {smp}@{slot_id}", slot_id = slot.id))
                    .clicked()
            {
                actions.push(HudAction::SubmitPhysicalAction(
                    PhysicalAction::PickupSample {
                        worker_id: w.id,
                        sample_id: smp,
                        slot_id: slot.id,
                    },
                ));
            }
        }
        for &smp_id in &w.carried_samples {
            if let Some(smp) = view.samples.iter().find(|s| s.id == smp_id)
                && ui
                    .small_button(format!("放回 {smp_id}->{}", smp.home_slot))
                    .clicked()
            {
                actions.push(HudAction::SubmitPhysicalAction(
                    PhysicalAction::PlaceSample {
                        worker_id: w.id,
                        sample_id: smp_id,
                        slot_id: smp.home_slot,
                    },
                ));
            }
        }
        if let Some(jid) = w.active_job_id
            && theme::danger_button(ui, "中断作业").clicked()
        {
            actions.push(HudAction::ApplyIntervention(WorldIntervention::CancelJob {
                job_id: jid,
            }));
        }
    });
}

#[must_use]
pub(super) fn format_physical_event_cn(ev: &PhysicalEvent) -> (String, egui::Color32) {
    match ev.kind {
        PhysicalEventKind::EquipmentFault { station, process } => (
            format!("{station} 发生运行故障（中断 {process}）"),
            DANGER_RED,
        ),
        PhysicalEventKind::EquipmentServiced { station, job } => {
            (format!("{station} 完成维保修复（{job}）"), AMBER_BRIGHT)
        }
        PhysicalEventKind::SupplyChanged { station, available } => (
            format!(
                "{station} 供给状态变更 -> {}",
                if available { "已恢复" } else { "已断供" }
            ),
            if available { AUTO_CYAN } else { DANGER_RED },
        ),
        PhysicalEventKind::SampleCompromisedAtRest { sample, .. } => {
            (format!("{sample} 在储位/工位超时失活"), DANGER_RED)
        }
        PhysicalEventKind::SampleCompromisedInTransit { worker, sample } => {
            (format!("{worker} 携带的 {sample} 暴露超时失活"), DANGER_RED)
        }
        PhysicalEventKind::AuthorizationExpired { worker, station } => {
            (format!("{worker} 对 {station} 的持续授权过期"), WARN_YELLOW)
        }
        PhysicalEventKind::StartAuthorized {
            station,
            process,
            operator,
            remote,
        } => (
            format!(
                "{operator} {}授权启动 {station} ({process})",
                if remote { "远程" } else { "现场" }
            ),
            AUTO_CYAN,
        ),
        PhysicalEventKind::SamplePickedUp {
            worker,
            sample,
            job,
        } => (format!("{worker} 拾取 {sample} ({job})"), INFO_BLUE),
        PhysicalEventKind::SampleLoaded {
            station,
            sample,
            process,
        } => (format!("{sample} 装入 {station} ({process})"), AUTO_CYAN),
        PhysicalEventKind::ProcessStarted { station, process } => {
            (format!("{station} 启动运行 {process}"), AUTO_CYAN)
        }
        PhysicalEventKind::ProcessPhysicallyCompleted { station, process } => {
            (format!("{station} 物理完工 {process}"), AMBER_BRIGHT)
        }
        PhysicalEventKind::OutputAvailable { station, sample } => {
            (format!("{station} 出口待取 {sample}"), WARN_YELLOW)
        }
        PhysicalEventKind::SampleUnloaded {
            worker,
            sample,
            job,
        } => (format!("{worker} 卸载 {sample} ({job})"), INFO_BLUE),
        PhysicalEventKind::SamplePlaced { sample, slot } => {
            (format!("{sample} 归位至储位 {slot}"), INFO_BLUE)
        }
        PhysicalEventKind::SupervisionChanged {
            process,
            current,
            attention_permille,
            ..
        } => (
            format!(
                "{process} 监护变更 -> {} ({attention_permille}‰)",
                current.map_or_else(|| "无人".to_owned(), |w| w.to_string())
            ),
            TEXT_MUTED,
        ),
        PhysicalEventKind::BatchLoaded { station, process } => {
            (format!("{station} 装入批处理 {process}"), AUTO_CYAN)
        }
        PhysicalEventKind::BatchStarted { station, process } => {
            (format!("{station} 启动批处理 {process}"), AUTO_CYAN)
        }
        PhysicalEventKind::BatchMemberCompleted {
            station,
            process,
            member,
            ..
        } => (
            format!("{station} 批成员#{member} 完工 ({process})"),
            INFO_BLUE,
        ),
        PhysicalEventKind::BatchCompleted { station, process } => {
            (format!("{station} 整批完成 ({process})"), AMBER_BRIGHT)
        }
    }
}
