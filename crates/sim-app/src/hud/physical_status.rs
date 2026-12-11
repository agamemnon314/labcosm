use eframe::egui::Ui;
use sim_core::{
    ActionBlock, ActionCategory, ActionPhase, CredentialScope, GatePhase, StationView, WorkerView,
    WorldView,
};

#[must_use]
pub(super) fn format_action_category_cn(cat: ActionCategory) -> &'static str {
    match cat {
        ActionCategory::Physical => "物理约束",
        ActionCategory::Process => "工艺条件",
        ActionCategory::Credential => "资质授权",
        ActionCategory::Workflow => "策略/流程",
    }
}

#[must_use]
pub(super) fn format_action_block_cn(reason: ActionBlock) -> &'static str {
    match reason {
        ActionBlock::InvalidQuantity => "物料数量无效",
        ActionBlock::ContainerCapacity => "容器容量不足",
        ActionBlock::MissingSkill => "缺少所需专业技能",
        ActionBlock::InstitutionalCredential => "缺少有效资质授权或已过期",
        ActionBlock::RoleMismatch => "操作角色或协同见证人冲突",
        ActionBlock::IncompatibleBatch => "批次工艺或物料族不兼容",
        ActionBlock::MachineUnavailable => "设备故障或处于不可用状态",
        ActionBlock::MissingSupply => "缺少动力/公用工程供给或备件不足",
        ActionBlock::RoomContaminated => "所在洁净室洁净度低于阈值",
        ActionBlock::ActiveBatch => "设备正在执行批处理",
        ActionBlock::WorkflowBlocked => "受工作流排程约束拦截",
        ActionBlock::UnknownWorker => "未知人员编号",
        ActionBlock::UnknownStation => "未知工位编号",
        ActionBlock::UnknownRoom => "未知房间编号",
        ActionBlock::InvalidDuration => "作业时长无效",
        ActionBlock::UnknownSample => "未知样本编号",
        ActionBlock::UnknownSlot => "未知储位编号",
        ActionBlock::WorkerBusy => "人员当前正在执行其他作业",
        ActionBlock::WorkerUnavailable => "人员当前不可用",
        ActionBlock::InAirlockPassage => "人员正在通过互锁气闸/更衣通道",
        ActionBlock::OffShiftPolicy => "受休班排班策略限制",
        ActionBlock::FatigueRestPolicy => "受疲劳休整策略限制",
        ActionBlock::AttentionExceeded => "人员注意力负荷已满",
        ActionBlock::WrongPosition => "人员未站定到对应操作位",
        ActionBlock::Unreachable => "目标操作位或路径不可达",
        ActionBlock::TrayFull => "随身携带托盘已满",
        ActionBlock::SampleClaimed => "样本已被其他作业占用",
        ActionBlock::WrongLocation => "样本当前不处于预期位置",
        ActionBlock::SlotOccupied => "目标储位已被占用",
        ActionBlock::StationBusy => "设备当前被占用或正在运行",
        ActionBlock::ModeUnavailable => "设备未配置对应操作模式或版本不匹配",
        ActionBlock::WrongProcess => "过程编号或维修代数不匹配",
        ActionBlock::NotLoaded => "腔室尚未装载或未进入可启动阶段",
        ActionBlock::StillRunning => "过程仍在运行中，尚未完工",
        ActionBlock::Compromised => "温敏样本已失活，无法入机",
    }
}

#[must_use]
pub(super) fn format_credential_scope_cn(scope: CredentialScope) -> String {
    match scope {
        CredentialScope::Station(sid) => format!("设备 {sid} 专项授权"),
        CredentialScope::Operation(op) => format!("操作域 {op} 专项授权"),
    }
}

fn thermal_status(ui: &mut Ui, station: &StationView) {
    if let Some(t) = station.process.as_ref().and_then(|p| p.thermal) {
        let phase = match t.phase {
            sim_core::ThermalPhase::Heating => "升温",
            sim_core::ThermalPhase::Holding => "保温",
            sim_core::ThermalPhase::Cooling => "冷却",
        };
        ui.label(format!(
            "{phase} · 当前刻度 {} · 连续保温 {} 拍",
            t.level, t.held
        ));
    }
}

pub(super) fn station(ui: &mut Ui, world: &WorldView, station: &StationView) {
    thermal_status(ui, station);
    if let Some(op) = station.operation {
        ui.label(format!(
            "操作版本 v{} · 已运行 {} 拍 · 维修代数 {}",
            op.version(),
            station.service.worked,
            station.service.generation
        ));
    }
    if station.service.fault || station.service.job.is_some() {
        ui.label(if station.service.job.is_some() {
            "维修中"
        } else {
            "设备故障，等待维修"
        });
    }
    if station.supply_interrupted {
        ui.label("供给中断：需恢复工位供电/公用工程后方可启动或继续运行");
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
            ActionPhase::Start => "启动预检",
            ActionPhase::Ongoing => "执行中",
            ActionPhase::Commit => "提交预检",
        };
        ui.label(format!(
            "{worker} · {stage} · {}：{}",
            format_action_category_cn(reason.category()),
            format_action_block_cn(*reason)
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
            if let Some((assessor, tick)) = c.assessed {
                format!("已由 {assessor} 评审通过 (t={})", tick.0)
            } else {
                "已结业，待评审".to_owned()
            }
        ));
    }
    for c in &w.training.credentials {
        let status = if c.expires_at.is_some_and(|t| now >= t) {
            "授权已过期"
        } else {
            "授权有效"
        };
        let expiry = c
            .expires_at
            .map_or_else(|| "长期有效".to_owned(), |t| format!("第 {} 拍前有效", t.0));
        ui.label(format!(
            "{} · {} · {}",
            format_credential_scope_cn(c.scope),
            status,
            expiry
        ));
    }
}
