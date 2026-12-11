use super::SelectedTarget;
use super::Session;
use sim_core::{BatchOrderDef, BatchOrderId, Command, CommandOutcome, SopId, WorldView};

impl Session {
    pub(super) fn run_command(&mut self, cmd: Command, now_secs: f64) {
        let outcome = self.world.apply_command(cmd);
        let toast = Self::command_toast(outcome);
        self.visuals.push_toast(toast.0, toast.1, now_secs, false);
    }

    pub(super) fn command_toast(outcome: CommandOutcome) -> (String, bool) {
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

    pub(super) fn enqueue_station_check(&mut self, autonomous: bool, now_secs: f64) {
        let Some(SelectedTarget::Station(station_id)) = self.selected else {
            self.visuals
                .push_toast("请选择要检查的设备".into(), true, now_secs, false);
            return;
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
        self.run_command(cmd, now_secs);
    }

    pub(super) fn enqueue_sample_process(
        &mut self,
        view: &WorldView,
        station_id: sim_core::StationId,
        sample_id: sim_core::SampleId,
        next: Option<sim_core::StationId>,
        now_secs: f64,
    ) {
        let Some(st1) = view.stations.iter().find(|s| s.id == station_id) else {
            return;
        };
        let followup = if let Some(id) = next {
            let Some(st) = view.stations.iter().find(|st| st.id == id) else {
                return;
            };
            Some(sim_core::FollowupStep {
                station_id: id,
                load_ticks: st.default_auto_setup_ticks,
                auto_ticks: st.default_auto_run_ticks,
                unload_ticks: 1,
                reagent_cost: 0,
            })
        } else {
            None
        };
        let reagent_cost = u32::from(view.reagent.is_some());
        self.run_command(
            Command::EnqueueSampleProcess {
                station_id: st1.id,
                sample_id,
                assigned_worker: None,
                load_ticks: Some(st1.default_auto_setup_ticks),
                auto_ticks: Some(st1.default_auto_run_ticks),
                unload_ticks: Some(1),
                reagent_cost,
                followup,
            },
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

    pub(super) fn submit_next_batch_order(
        &mut self,
        view: &WorldView,
        sop_id: SopId,
        chosen: Vec<sim_core::SampleId>,
        now_secs: f64,
    ) {
        let Some(sop) = view.sops.iter().find(|s| s.id == sop_id) else {
            self.visuals
                .push_toast(format!("未找到标准工艺 {sop_id}"), true, now_secs, false);
            return;
        };
        if chosen.len() != sop.sample_slots {
            self.visuals.push_toast(
                format!("请选择 {} 份样品", sop.sample_slots),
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
        self.run_command(Command::SubmitBatchOrder { order }, now_secs);
    }
}
