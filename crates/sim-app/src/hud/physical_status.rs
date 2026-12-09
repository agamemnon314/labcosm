use eframe::egui::Ui;
use sim_core::{GatePhase, StationView, WorkerView, WorldView};
pub(super) fn station(ui: &mut Ui, world: &WorldView, station: &StationView) {
    if let Some(op) = station.operation {
        ui.label(format!(
            "操作版本 {} · 已运行 {} 拍",
            op.version(),
            station.service.worked
        ));
    }
    if station.service.fault || station.service.job.is_some() {
        ui.label(if station.service.job.is_some() {
            "维修中"
        } else {
            "设备故障，等待维修"
        });
    }
    if let Some(job) = station.service.job
        && let Some(w) = world.workers.iter().find(|w| w.active_job_id == Some(job))
    {
        ui.label(format!(
            "维修人员 {} · 还需 {} 拍",
            w.name, w.ticks_remaining
        ));
    }
    if station
        .process
        .as_ref()
        .is_some_and(|p| p.stage == sim_core::ProcessStage::CompletedInChamber)
        || station.active_batch.as_ref().is_some_and(|b| {
            b.members
                .iter()
                .any(|m| !m.released && m.ticks_remaining == 0)
        })
    {
        ui.label(format!(
            "腔内有已完工件 · 出口已占 {} 位",
            station.output_samples.len()
        ));
    }
    for (worker, phase, reason) in &station.action_refusals {
        let stage = match phase {
            sim_core::ActionPhase::Start => "启动预检",
            sim_core::ActionPhase::Ongoing => "执行中",
            sim_core::ActionPhase::Commit => "提交预检",
        };
        ui.label(format!(
            "{worker} · {stage} · {:?} / {reason:?}",
            reason.category()
        ));
    }
    if let Some(b) = &station.active_batch {
        ui.label(format!("批次 {} · {} 个成员", b.id, b.members.len()));
    }
    for r in &world.room_capabilities {
        ui.label(format!(
            "{} · {} · 储备 {} 拍",
            r.room,
            if r.under_repair {
                "保护机组维修中"
            } else if r.fault {
                "保护机组故障"
            } else if r.supply_interrupted {
                "已断供"
            } else {
                "已供给"
            },
            r.reserve_left
        ));
    }
    for (door, lock) in &world.interlocks {
        let phase = match lock.phase {
            GatePhase::Idle => "两门关闭",
            GatePhase::Approaching => "由避让位返回入口",
            GatePhase::Entering => "入口开放",
            GatePhase::Dwelling => "舱内停留",
            GatePhase::Exiting => "出口开放",
            GatePhase::ExitBlocked => "出口受阻",
            GatePhase::NoSupply => "断供保持关闭",
        };
        let occupant = lock
            .occupant
            .map_or_else(|| "空舱".into(), |w| format!("{w} 在舱"));
        let front = lock
            .first_waiter
            .map_or_else(String::new, |w| format!("，队首 {w}"));
        ui.label(format!(
            "{door} · {phase} · {occupant} · {} 人等待{front}",
            lock.queue_len
        ));
    }
}
pub(super) fn worker(ui: &mut Ui, w: &WorkerView, now: sim_core::SimTick) {
    for (label, skill) in [
        ("装载", w.training.load_practice),
        ("核对", w.training.check_practice),
    ] {
        if let Some(p) = skill {
            ui.label(format!("{}经验 {} · 升档门槛 {}", label, p.xp, p.threshold));
        }
    }
    for c in &w.training.courses {
        ui.label(format!(
            "{} 培训 · {}",
            c.station,
            if c.assessed.is_some() {
                "已评审"
            } else {
                "已结业，待评审"
            }
        ));
    }
    for c in &w.training.credentials {
        ui.label(format!(
            "{:?} · {} · 有效至 {:?}",
            c.scope,
            if c.expires_at.is_some_and(|t| now >= t) {
                "授权已过期"
            } else {
                "授权有效"
            },
            c.expires_at
        ));
    }
}
