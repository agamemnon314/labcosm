use super::SelectedTarget as T;
use sim_core::{PhysicalEvent, PhysicalEventKind as E, WorldView};

// Identifiers stay typed until the caller resolves them against this session.
pub(super) fn event_text(event: &PhysicalEvent, v: &WorldView) -> (String, Vec<T>) {
    let (label, subjects) = match event.kind {
        E::EquipmentFault { station, .. } => ("发生运行故障", vec![T::Station(station)]),
        E::EquipmentServiced { station, .. } => ("维修完成", vec![T::Station(station)]),
        E::SupplyChanged { station, available } => (
            if available {
                "供给恢复"
            } else {
                "供给中断"
            },
            vec![T::Station(station)],
        ),
        E::SampleCompromisedAtRest { sample, location } => (
            "样品暴露超限",
            vec![T::Sample(sample), T::from_location(location)],
        ),
        E::SampleCompromisedInTransit { worker, sample } => (
            "运输期间样品暴露超限",
            vec![T::Sample(sample), T::Worker(worker)],
        ),
        E::AuthorizationExpired { worker, station } => (
            "持续授权已过期",
            vec![T::Worker(worker), T::Station(station)],
        ),
        E::StartAuthorized {
            station, operator, ..
        } => (
            "启动已获授权",
            vec![T::Station(station), T::Worker(operator)],
        ),
        E::SamplePickedUp { worker, sample, .. } => {
            ("已拾取样品", vec![T::Sample(sample), T::Worker(worker)])
        }
        E::SampleLoaded {
            station, sample, ..
        } => (
            "样品已装入设备",
            vec![T::Sample(sample), T::Station(station)],
        ),
        E::ProcessStarted { station, .. } => ("设备过程开始", vec![T::Station(station)]),
        E::ProcessPhysicallyCompleted { station, .. } => {
            ("设备过程完成", vec![T::Station(station)])
        }
        E::OutputAvailable { station, sample } => {
            ("产出可取回", vec![T::Sample(sample), T::Station(station)])
        }
        E::SampleUnloaded { worker, sample, .. } => {
            ("样品已卸载", vec![T::Sample(sample), T::Worker(worker)])
        }
        E::SamplePlaced { sample, slot } => ("样品已归位", vec![T::Sample(sample), T::Slot(slot)]),
        E::SupervisionChanged {
            previous, current, ..
        } => (
            "过程监护已变更",
            previous.into_iter().chain(current).map(T::Worker).collect(),
        ),
        E::BatchLoaded { station, .. } => ("批次已装载", vec![T::Station(station)]),
        E::BatchStarted { station, .. } => ("批次已开始", vec![T::Station(station)]),
        E::BatchMemberCompleted {
            station, sample, ..
        } => (
            "批次成员已完成",
            std::iter::once(T::Station(station))
                .chain(sample.map(T::Sample))
                .collect(),
        ),
        E::BatchCompleted { station, .. } => ("整批已完成", vec![T::Station(station)]),
    };
    let names: Vec<_> = subjects
        .iter()
        .map(|t| t.name(v).unwrap_or_else(|| "已离场对象".into()))
        .collect();
    (
        if names.is_empty() {
            label.to_owned()
        } else {
            format!("{label} · {}", names.join("、"))
        },
        subjects,
    )
}
