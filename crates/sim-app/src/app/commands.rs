use super::PdLabApp;
use crate::tween::SelectedTarget;
use sim_core::{
    BatchOrderDef, BatchOrderId, Command, CommandOutcome, FollowupStep, SopId, TaskStatus,
    WorldView,
};

impl PdLabApp {
    pub(super) fn run_command(&mut self, cmd: Command, unpause_on_accept: bool, now_secs: f64) {
        let outcome = self.world.apply_command(cmd);
        if unpause_on_accept
            && matches!(
                outcome,
                CommandOutcome::Accepted { .. }
                    | CommandOutcome::TaskEnqueued { .. }
                    | CommandOutcome::TaskGraphEnqueued { .. }
            )
        {
            self.world.set_paused(false);
        }
        let toast = Self::command_toast(outcome);
        self.visuals.push_toast(toast.0, toast.1, now_secs, false);
    }

    fn command_toast(outcome: CommandOutcome) -> (String, bool) {
        match outcome {
            CommandOutcome::StopAtSafePoint { job_id } => {
                (format!("{job_id} 正在等待安全停止位置"), false)
            }
            CommandOutcome::RestDestinationSet { worker_id } => {
                (format!("{worker_id} 休息目的地已更新"), false)
            }
            CommandOutcome::EquipmentUpdated { station_id } => {
                (format!("{station_id} 设备状态已更新"), false)
            }
            CommandOutcome::SupervisionTransferred {
                process_id,
                worker_id,
            } => (format!("{worker_id} 已接手 {process_id} 的监护"), false),
            CommandOutcome::Accepted {
                job_id,
                start_tick,
                expected_end_tick,
            } => (
                format!(
                    "已启动作业 {job_id}（t={start_tick} 开始，预计 t={expected_end_tick} 完成）"
                ),
                false,
            ),
            CommandOutcome::TaskEnqueued {
                task_id,
                started_job_id,
            } => {
                let msg = match started_job_id {
                    Some(jid) => format!("已新增待办 {task_id} 并立即开跑 {jid}"),
                    None => format!("已新增待办 {task_id}（排队等待设备/人员空闲）"),
                };
                (msg, false)
            }
            CommandOutcome::RequestSubmitted {
                request_id,
                granted_job_id,
            } => (
                match granted_job_id {
                    Some(jid) => format!("申请 {request_id} 已核准并启动 {jid}"),
                    None => format!("申请 {request_id} 已进入等待队列"),
                },
                false,
            ),
            CommandOutcome::WaitRequestCancelled { request_id } => {
                (format!("已撤销等待请求 {request_id}"), false)
            }
            CommandOutcome::Cancelled {
                task_id,
                job_id,
                cancelled_tick,
            } => {
                let target = task_id
                    .map(|t| t.to_string())
                    .or_else(|| job_id.map(|j| j.to_string()))
                    .unwrap_or_else(|| "任务".to_owned());
                (
                    format!("已于 t={cancelled_tick} 取消 {target} 并统一清场释放"),
                    false,
                )
            }
            CommandOutcome::CancelRequested {
                task_id,
                current_tick,
            } => (
                format!("已于 t={current_tick} 标记 {task_id} 安全撤回/归位（不可中止）"),
                false,
            ),
            CommandOutcome::ReagentRestocked {
                amount,
                in_stock,
                reservable,
            } => (
                format!("已补给试剂 +{amount}（库存 {in_stock} / 可预约 {reservable}）"),
                false,
            ),
            CommandOutcome::TaskGraphEnqueued {
                task_ids,
                started_jobs,
            } => (
                format!(
                    "已提交任务图（{} 个节点，立即启动 {} 个作业）",
                    task_ids.len(),
                    started_jobs.len()
                ),
                false,
            ),
            CommandOutcome::DispatchPolicyUpdated { policy } => {
                (format!("已切换中央调度策略：{policy:?}"), false)
            }
            CommandOutcome::ProcessStarted { process_id } => {
                (format!("过程 {process_id} 已启动"), false)
            }
            CommandOutcome::Rejected { reason } => (format!("命令被拒绝：{reason}"), true),
        }
    }

    pub(super) fn cancel_most_relevant(&mut self, view: &WorldView, now_secs: f64) {
        if let Some(t) = view.tasks.iter().find(|t| {
            !t.cancel_requested
                && matches!(
                    t.status,
                    TaskStatus::InProgress { .. }
                        | TaskStatus::AutonomousRunning { .. }
                        | TaskStatus::HoldingForEndGate { .. }
                        | TaskStatus::AwaitingUnload { .. }
                )
        }) {
            self.run_command(Command::CancelTask { task_id: t.id }, false, now_secs);
            return;
        }
        if let Some(t) = view.tasks.iter().find(|t| {
            !t.cancel_requested
                && matches!(t.status, TaskStatus::Pending | TaskStatus::Suspended { .. })
        }) {
            self.run_command(Command::CancelTask { task_id: t.id }, false, now_secs);
            return;
        }
        if let Some(jid) = view.workers.iter().find_map(|w| w.active_job_id) {
            self.run_command(Command::CancelJob { job_id: jid }, false, now_secs);
            return;
        }
        self.visuals.push_toast(
            "当前无进行中或待办中的可取消任务".to_owned(),
            true,
            now_secs,
            false,
        );
    }

    pub(super) fn reset_world(&mut self, now_secs: f64) {
        self.world = super::physical_demo::assemble(self.preset, self.scenario.clone())
            .expect("valid scenario");
        self.tasks_ui.selected_task = None;
        self.tasks_ui.hovered_task = None;
        let view = self.world.view();
        self.visuals.reset_from_view(&view, now_secs, false);
        self.visuals.push_toast(
            "场景已重置到 t=0 初始状态（已暂停）".to_owned(),
            false,
            now_secs,
            false,
        );
    }

    pub(super) fn enqueue_station_check(
        &mut self,
        view: &WorldView,
        autonomous: bool,
        now_secs: f64,
    ) {
        let station_id = match self.selected {
            SelectedTarget::Station(sid) => sid,
            SelectedTarget::Worker(_) => view.station.id,
        };
        let cmd = if autonomous {
            Command::EnqueueAutonomousSelfCheck {
                station_id,
                setup_ticks: None,
                auto_ticks: None,
                assigned_worker: None,
            }
        } else {
            Command::EnqueueManualCheck {
                station_id,
                duration_ticks: None,
            }
        };
        self.run_command(cmd, true, now_secs);
    }

    pub(super) fn enqueue_sample_process(&mut self, view: &WorldView, now_secs: f64) {
        let chosen = view
            .samples
            .iter()
            .find(|s| s.owner_task.is_none())
            .or_else(|| view.samples.first());
        let Some(smp) = chosen else {
            self.visuals
                .push_toast("当前场景未配置物理样本".to_owned(), true, now_secs, false);
            return;
        };
        let st1 = &view.station;
        let followup = view.stations.get(1).map(|st2| FollowupStep {
            station_id: st2.id,
            load_ticks: st2.default_auto_setup_ticks,
            auto_ticks: st2.default_auto_run_ticks,
            unload_ticks: 1,
            reagent_cost: 0,
        });
        let reagent_cost = u32::from(view.reagent.is_some());
        self.run_command(
            Command::EnqueueSampleProcess {
                station_id: st1.id,
                sample_id: smp.id,
                assigned_worker: None,
                load_ticks: Some(st1.default_auto_setup_ticks),
                auto_ticks: Some(st1.default_auto_run_ticks),
                unload_ticks: Some(1),
                reagent_cost,
                followup,
            },
            true,
            now_secs,
        );
    }

    pub(super) fn quick_save_snapshot(&mut self, view: &WorldView, now_secs: f64) {
        match self.world.save_snapshot_json() {
            Ok(snap_json) => {
                self.saved_snapshot_json = Some(snap_json);
                self.visuals.push_toast(
                    format!("已保存世界状态快照 (t={})", view.now_tick.0),
                    false,
                    now_secs,
                    false,
                );
            }
            Err(e) => {
                self.visuals
                    .push_toast(format!("保存快照失败：{e}"), true, now_secs, false);
            }
        }
    }

    pub(super) fn quick_load_snapshot(&mut self, now_secs: f64) {
        let Some(snap_json) = &self.saved_snapshot_json else {
            return;
        };
        match self.world.try_replace_from_snapshot_json(snap_json) {
            Ok(()) => {
                let restored = self.world.view();
                self.visuals.reset_from_view(&restored, now_secs, false);
                self.visuals.push_toast(
                    format!("已从快照恢复至 t={}", restored.now_tick.0),
                    false,
                    now_secs,
                    false,
                );
            }
            Err(e) => {
                self.visuals.push_toast(
                    format!("快照校验失败（原世界不受影响）：{e}"),
                    true,
                    now_secs,
                    false,
                );
            }
        }
    }

    pub(super) fn submit_next_batch_order(
        &mut self,
        view: &WorldView,
        sop_id: SopId,
        now_secs: f64,
    ) {
        let Some(sop) = view.sops.iter().find(|s| s.id == sop_id) else {
            self.visuals
                .push_toast(format!("未找到标准工艺 {sop_id}"), true, now_secs, false);
            return;
        };
        let mut chosen = Vec::with_capacity(sop.sample_slots);
        for s in &view.samples {
            if !s.thermally_compromised && s.owner_task.is_none() && chosen.len() < sop.sample_slots
            {
                chosen.push(s.id);
            }
        }
        for s in &view.samples {
            if !s.thermally_compromised
                && !chosen.contains(&s.id)
                && chosen.len() < sop.sample_slots
            {
                chosen.push(s.id);
            }
        }
        if chosen.len() < sop.sample_slots {
            self.visuals.push_toast(
                format!(
                    "{} 需要 {} 个未失活样本，当前不足",
                    sop.id, sop.sample_slots
                ),
                true,
                now_secs,
                false,
            );
            return;
        }
        let next_num = view.batch_orders.iter().map(|o| o.id.0).max().unwrap_or(0) + 1;
        let order = BatchOrderDef {
            id: BatchOrderId(next_num),
            name: format!("加急批次-{next_num}"),
            sop_id,
            samples: chosen,
            release_tick: view.now_tick,
            due_tick: None,
            priority_offset: 0,
        };
        self.run_command(Command::SubmitBatchOrder { order }, true, now_secs);
    }
}
