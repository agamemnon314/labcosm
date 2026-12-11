use crate::theme::{AMBER_BRIGHT, AUTO_CYAN, DANGER_RED, INFO_BLUE, TEXT_MUTED, WARN_YELLOW};
use eframe::egui;
use sim_core::{PhysicalEvent, PhysicalEventKind};
#[must_use]
pub(crate) fn format_physical_event_cn(ev: &PhysicalEvent) -> (String, egui::Color32) {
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
