use crate::assets::work_selection_label_zh;
use sim_core::agent::{AuthorityLevel, CommandDomain};
use sim_core::commands::{Command, CommandLogFile, CommandLogRecord};
use sim_core::time::SimTime;
use sim_core::world::World;

#[derive(Default)]
pub struct AgentReplayController {
    pub active: bool,
    pub label: String,
    pub records: Vec<CommandLogRecord>,
    pub cursor: usize,
    pub last_action_zh: String,
}

fn summarize_cmd_zh(cmd: &Command) -> String {
    match cmd {
        Command::SetStandingPolicies { policies } => format!(
            "配置常驻策略 ({} 项自动补料 / {} 项备机规则)",
            policies.auto_restock.len(),
            policies.backlog_standby.len()
        ),
        Command::NudgeWorker { worker_id } => format!("督促离岗人员 {} 返岗", worker_id),
        Command::RequestWorkerReturn { worker_id } => format!("请求 {} 返岗", worker_id),
        Command::SetWorkSelectionMode { mode } => {
            format!("默认工作方式：{}", work_selection_label_zh(*mode))
        }
        Command::SetWorkerWorkMode { worker_id, mode } => format!(
            "调整 {} 工作方式：{}",
            worker_id,
            mode.map(work_selection_label_zh).unwrap_or("跟随默认")
        ),
        Command::AssignTask { worker_id, .. } => format!("向 {} 指派工作", worker_id),
        Command::ClearWorkerDirective { worker_id } => format!("撤销 {} 的待执行指派", worker_id),
        Command::RestockMaterial {
            material_id,
            quantity,
        } => format!("请购补料 {} ×{}", material_id, quantity),
        Command::EnableStandbyStation { station_id } => format!("启用备用设备 {}", station_id),
        Command::SetStationActive { station_id, active } => {
            format!("{} {}", if *active { "启用" } else { "停接" }, station_id)
        }
        Command::SetWorkerSchedule {
            worker_id, hours, ..
        } => format!("调整 {} {} 个时段排班", worker_id, hours.len()),
        Command::SetOrderPriority { order_id, priority } => {
            format!("调整工单 {} 优先级为 {:?}", order_id, priority)
        }
        Command::AddOrder {
            order_code,
            recipe_id,
            ..
        } => format!(
            "创建委托 {}",
            order_code.as_deref().unwrap_or(recipe_id.as_str())
        ),
        Command::SetGodMode { .. } => "切换开发者模式".to_string(),
        Command::InjectFault { station_id, .. } => format!("注入故障 {}", station_id),
        _ => "策略指令".to_string(),
    }
}

impl AgentReplayController {
    pub fn start(&mut self, mut log: CommandLogFile, label: impl Into<String>) {
        log.records
            .sort_by_key(|r| (r.sim_time_ms, r.command_sequence));
        self.cursor = 0;
        self.active = true;
        self.label = label.into();
        self.last_action_zh = if log.records.is_empty() {
            "轨迹无交互记录".to_string()
        } else {
            "准备下发首条策略决策...".to_string()
        };
        self.records = log.records;
    }

    pub fn stop(&mut self) {
        self.active = false;
    }

    pub fn advance_with_replay(&mut self, world: &mut World, target_ms: SimTime) -> Option<String> {
        if !self.active {
            let _ = world.advance_to(target_ms);
            return None;
        }

        let mut last_banner = None;
        while self.cursor < self.records.len() {
            let rec = self.records[self.cursor].clone();
            if rec.sim_time_ms > target_ms {
                break;
            }
            if rec.sim_time_ms > world.now() {
                let _ = world.advance_to(rec.sim_time_ms);
            }
            let summary = summarize_cmd_zh(&rec.command);
            if !rec.accepted
                || (rec.authority == Some(AuthorityLevel::AgentPolicy)
                    && rec.command.domain() != CommandDomain::Policy)
            {
                self.cursor += 1;
                self.last_action_zh = format!(
                    "{summary} -> 权限拦截 ({})",
                    if rec.reason_code.is_empty() {
                        "DIRECTOR_MODE_REQUIRED"
                    } else {
                        rec.reason_code.as_str()
                    }
                );
                last_banner = Some(format!(
                    "[策略回放 {}/{}] {}",
                    self.cursor,
                    self.records.len(),
                    self.last_action_zh
                ));
                continue;
            }

            let authority = rec.authority.unwrap_or(AuthorityLevel::AgentPolicy);
            self.cursor += 1;
            self.last_action_zh = match world.apply_command_checked(rec.command, authority) {
                Ok(outcome) => format!(
                    "{summary} -> {}",
                    if outcome.accepted {
                        "执行"
                    } else {
                        outcome.reason_code.as_str()
                    }
                ),
                Err(err) => format!("{summary} -> 错误 ({err})"),
            };
            last_banner = Some(format!(
                "[策略回放 {}/{}] {}",
                self.cursor,
                self.records.len(),
                self.last_action_zh
            ));
        }

        if target_ms > world.now() {
            let _ = world.advance_to(target_ms);
        }

        if self.cursor >= self.records.len() && world.view().summary.all_orders_completed {
            self.last_action_zh = "全部决策回放完成，所有委托均已归档！".to_string();
        }
        last_banner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::{AGENT_DEMO_LOG_JSON, builtin_json};
    use sim_core::scenario::Scenario;

    #[test]
    fn replay_blocks_rejected_god_mode_attempts_and_keeps_pure_policy() {
        let sc: Scenario = serde_json::from_str(builtin_json("pd_campus_v3")).unwrap();
        let mut world = World::new(sc).unwrap();
        let log: CommandLogFile = serde_json::from_str(AGENT_DEMO_LOG_JSON).unwrap();
        let mut replay = AgentReplayController::default();
        replay.start(log, "demo");
        replay.advance_with_replay(&mut world, SimTime(2_280_000));
        let view = world.view();
        assert!(!view.god_mode);
        assert!(!view.god_mode_tainted);
        assert!(view.summary.all_orders_completed);
    }
}
