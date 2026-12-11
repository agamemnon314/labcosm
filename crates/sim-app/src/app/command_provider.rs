use super::SelectedTarget as Target;
use sim_core::{
    ActionBlock, Command, OperationDef, PhysicalAction as Act, ProcessStage, SampleId,
    SampleLocation, StationView, WorkerControl, WorkerId, World, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Draft {
    pub generation: u64,
    pub target: Target,
    pub title: String,
    pub command: Command,
}

impl Draft {
    pub fn check(&self, world: &World, view: &WorldView, generation: u64) -> Result<(), String> {
        if generation != self.generation || self.target.name(view).is_none() {
            return Err("会话或目标已变更，请重新选择".into());
        }
        if let Command::SubmitAction {
            action: Act::MoveWorker { destination, .. },
        } = &self.command
            && self.target.position(view, true) != Some(*destination)
        {
            return Err("目标的操作位已改变，请重新选择".into());
        }
        match &self.command {
            Command::SubmitAction { action } => world.check_action(action).map_err(reason),
            Command::LoadSelection {
                station_id,
                worker_id,
                version,
                samples,
            } => world
                .check_selection(*station_id, *worker_id, *version, samples)
                .map_err(reason),
            Command::WorkerControl {
                worker_id,
                request: WorkerControl::Stop { job_id },
            } => {
                if view
                    .workers
                    .iter()
                    .any(|w| w.id == *worker_id && w.active_job_id == Some(*job_id))
                {
                    Ok(())
                } else {
                    Err("人员正在执行的作业已改变".into())
                }
            }
            _ => Err("当前对象没有这项操作".into()),
        }
    }
}

fn reason(block: ActionBlock) -> String {
    use ActionBlock::*;
    match block {
        WrongPosition => "人员尚未到操作位，请先前往",
        WorkerBusy => "人员正在执行其他作业",
        StationBusy | ActiveBatch => "设备已被占用",
        StillRunning => "过程仍在运行",
        NotLoaded => "尚未装载",
        WrongProcess => "该过程已改变或不属于此设备",
        WrongLocation => "样品已移动，当前位置不符合操作要求",
        SlotOccupied => "目标储位已满",
        TrayFull | ContainerCapacity => "人员或容器容量不足",
        MissingSkill => "人员缺少所需技能",
        InstitutionalCredential => "人员缺少有效授权",
        RoleMismatch => "人员角色不符合要求",
        Unreachable => "目的地不可到达",
        SampleClaimed => "样品已被其他作业占用",
        Compromised => "样品状态不符合要求",
        WorkerUnavailable | InAirlockPassage => "人员当前无法接单",
        OffShiftPolicy => "人员不在班次内",
        FatigueRestPolicy => "人员正在休整",
        AttentionExceeded => "人员注意力不足",
        MissingSupply => "缺少所需供给",
        MachineUnavailable => "设备当前不可用",
        ModeUnavailable => "设备不支持此操作",
        RoomContaminated => "房间洁净条件不足",
        WorkflowBlocked => "工作流尚未放行",
        UnknownSample | UnknownSlot | UnknownWorker | UnknownRoom | UnknownStation => {
            "目标已失效，请重新选择"
        }
        InvalidQuantity | InvalidDuration | IncompatibleBatch => "物料数量、组合或时长不符合要求",
    }
    .into()
}

pub(super) fn options(
    view: &WorldView,
    world: &World,
    generation: u64,
    actor: Option<WorkerId>,
    target: &Target,
) -> Vec<Draft> {
    let mut result = Vec::new();
    if let Some(actor) = actor
        && let Some(draft) = move_option(view, generation, actor, target)
    {
        result.push(draft);
    }
    let mut add = |title: String, command: Command| {
        result.push(Draft {
            generation,
            target: target.clone(),
            title,
            command,
        })
    };
    let physical = |action| Command::SubmitAction { action };
    match target {
        Target::Worker(worker_id) => {
            if actor == Some(*worker_id)
                && let Some(job_id) = view
                    .workers
                    .iter()
                    .find(|w| w.id == *worker_id)
                    .and_then(|w| w.active_job_id)
            {
                add(
                    format!("停止当前作业 {job_id}"),
                    Command::WorkerControl {
                        worker_id: *worker_id,
                        request: WorkerControl::Stop { job_id },
                    },
                );
            }
        }
        Target::Sample(sample_id) => {
            if let Some(s) = view.samples.iter().find(|s| s.id == *sample_id)
                && let (Some(worker_id), SampleLocation::StorageSlot { slot_id }) =
                    (actor, s.location)
            {
                add(
                    format!("拾取 {}", s.name),
                    physical(Act::PickupSample {
                        worker_id,
                        sample_id: *sample_id,
                        slot_id,
                    }),
                );
            }
        }
        Target::Slot(id) => slot_options(view, actor, *id, &mut add),
        Target::Station(id) => {
            if let Some(st) = view.stations.iter().find(|s| s.id == *id) {
                station_options(view, world, actor, st, &mut add);
            }
        }
        Target::Room(room_id) => {
            if let Some(worker_id) = actor {
                add(
                    "清洁房间（3 拍）".into(),
                    physical(Act::SanitizeRoom {
                        worker_id,
                        room_id: *room_id,
                        duration_ticks: 3,
                    }),
                );
            }
        }
        _ => {}
    }
    result
}

pub(super) fn move_option(
    view: &WorldView,
    generation: u64,
    worker_id: WorkerId,
    target: &Target,
) -> Option<Draft> {
    if matches!(
        target,
        Target::Room(_) | Target::Workers(_) | Target::Worker(_)
    ) {
        return None;
    }
    let destination = target.position(view, true)?;
    let title = if matches!(target, Target::Cell(_) | Target::Door(_)) {
        "前往此处"
    } else {
        "前往操作位"
    };
    Some(Draft {
        generation,
        target: target.clone(),
        title: title.into(),
        command: Command::SubmitAction {
            action: Act::MoveWorker {
                worker_id,
                destination,
            },
        },
    })
}

fn sample_name(v: &WorldView, id: SampleId) -> String {
    Target::Sample(id).name(v).unwrap_or_else(|| id.to_string())
}

fn station_options(
    v: &WorldView,
    world: &World,
    actor: Option<WorkerId>,
    s: &StationView,
    add: &mut impl FnMut(String, Command),
) {
    let station_id = s.id;
    let physical = |action| Command::SubmitAction { action };
    if let Some(w) = actor.and_then(|id| v.workers.iter().find(|w| w.id == id)) {
        for &sample_id in &w.carried_samples {
            let cmd = if let Some(OperationDef::Load { version, .. }) = s.operation {
                Command::LoadSelection {
                    station_id,
                    worker_id: w.id,
                    version: version.get(),
                    samples: vec![sample_id],
                }
            } else {
                physical(Act::LoadChamber {
                    worker_id: w.id,
                    sample_id,
                    station_id,
                })
            };
            add(format!("装载 {}", sample_name(v, sample_id)), cmd);
        }
        for sample in &v.samples {
            if matches!(sample.location, SampleLocation::InsideStation{station_id:id}|SampleLocation::StationOutput{station_id:id} if id==station_id)
                && let Some(process_id) = world.sample_process(sample.id)
            {
                add(
                    format!("取回 {} · {process_id}", sample.name),
                    physical(Act::TakeFromRun {
                        worker_id: w.id,
                        station_id,
                        sample_id: sample.id,
                        process_id,
                    }),
                );
            }
        }
        if s.service.fault {
            add(
                "维修设备".into(),
                physical(Act::Maintain {
                    station_id,
                    operator: w.id,
                    generation: s.service.generation,
                }),
            );
        }
    }
    add_start_option(s, actor, add);
    if !s.extra_interaction_pos.is_empty()
        && let Some(operator) = actor
    {
        for trainee in v.workers.iter().filter(|w| w.id != operator) {
            add(
                format!("培训 · {}", trainee.name),
                physical(Act::Train {
                    station_id,
                    mentor: operator,
                    trainee: trainee.id,
                }),
            );
            for course in trainee
                .training
                .courses
                .iter()
                .filter(|c| c.station == station_id && c.assessed.is_none())
            {
                add(
                    format!("考核 · {} · 课程 {}", trainee.name, course.session.0),
                    physical(Act::Assess {
                        station_id,
                        assessor: operator,
                        trainee: trainee.id,
                        session: course.session,
                    }),
                );
            }
        }
    }
}

fn add_start_option(
    s: &StationView,
    actor: Option<WorkerId>,
    add: &mut impl FnMut(String, Command),
) {
    let station_id = s.id;
    let physical = |action| Command::SubmitAction { action };
    let awaiting = s
        .process
        .as_ref()
        .filter(|p| p.stage == ProcessStage::Loaded)
        .map(|p| (p.id, false))
        .or_else(|| {
            s.active_batch
                .as_ref()
                .filter(|b| b.awaiting_start)
                .map(|b| (b.id, true))
        });
    if let Some((process_id, batch)) = awaiting {
        let act = if s.operation.is_some() {
            let Some(operator) = actor else {
                return;
            };
            Act::StartRun {
                station_id,
                process_id,
                operator,
                remote: false,
            }
        } else if batch {
            Act::StartBatchRun {
                station_id,
                process_id,
            }
        } else {
            Act::StartProcess {
                station_id,
                process_id,
            }
        };
        let label = if s.operation.is_some() {
            "现场启动"
        } else {
            "设备启动"
        };
        add(format!("{label} · {process_id}"), physical(act));
    }
}

fn slot_options(
    view: &WorldView,
    actor: Option<WorkerId>,
    slot_id: sim_core::StorageSlotId,
    add: &mut impl FnMut(String, Command),
) {
    let physical = |action| Command::SubmitAction { action };
    if let Some(w) = actor.and_then(|id| view.workers.iter().find(|w| w.id == id)) {
        if let Some(sample_id) = view
            .storage_slots
            .iter()
            .find(|s| s.id == slot_id)
            .and_then(|s| s.occupant)
        {
            add(
                format!("拾取 {}", sample_name(view, sample_id)),
                physical(Act::PickupSample {
                    worker_id: w.id,
                    sample_id,
                    slot_id,
                }),
            );
        }
        for &sample_id in &w.carried_samples {
            add(
                format!("放回 {}", sample_name(view, sample_id)),
                physical(Act::PlaceSample {
                    worker_id: w.id,
                    sample_id,
                    slot_id,
                }),
            );
        }
    }
}
