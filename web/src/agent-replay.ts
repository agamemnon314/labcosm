import type { CommandLogFile, CommandLogRecord, SimCommand, WorldClient } from "./world-client.js";

const DIRECTOR_ONLY_KINDS = new Set([
  "set_god_mode",
  "inject_fault",
  "repair_station",
  "paint_tiles",
  "place_station",
  "demolish_station",
  "spawn_worker",
  "remove_worker",
  "director_grant_material"
]);

function summarizeCmdZh(cmd: SimCommand): string {
  switch (cmd.kind) {
    case "set_standing_policies":
      return `配置常驻策略 (${(cmd.policies?.auto_restock ?? []).length} 项自动补料 / ${(cmd.policies?.backlog_standby ?? []).length} 项备机规则)`;
    case "nudge_worker":
      return `督促摸鱼员工 ${cmd.worker_id} 返岗`;
    case "restock_material":
      return `请购补料 ${cmd.material_id} ×${cmd.quantity}`;
    case "enable_standby_station":
      return `启用备用设备 ${cmd.station_id}`;
    case "set_station_active":
      return `${cmd.active ? "启用" : "停接"} ${cmd.station_id}`;
    case "set_worker_schedule":
      return `调整 ${cmd.worker_id} ${cmd.hours.length} 个时段排班`;
    case "set_order_priority":
      return `调整工单 ${cmd.order_id} 为 ${cmd.priority}`;
    case "add_order":
      return `创建委托 ${cmd.order_code ?? cmd.recipe_id}`;
    default:
      return cmd.kind;
  }
}

export class AgentReplayController {
  public active = false;
  public label = "";
  public records: CommandLogRecord[] = [];
  public cursor = 0;
  public lastActionZh = "";

  public start(log: CommandLogFile, label = "AI 智能体运营轨迹"): void {
    this.records = [...log.records].sort(
      (a, b) => a.sim_time_ms - b.sim_time_ms || a.command_sequence - b.command_sequence
    );
    this.cursor = 0;
    this.active = true;
    this.label = label;
    this.lastActionZh = this.records.length > 0 ? "准备下发首条策略决策..." : "轨迹无交互记录";
  }

  public stop(): void {
    this.active = false;
  }

  public advanceWithReplay(
    client: WorldClient,
    targetSimTimeMs: number,
    onAction: (msg: string) => void
  ): void {
    if (!this.active) {
      client.advanceTo(targetSimTimeMs);
      return;
    }

    while (this.cursor < this.records.length) {
      const rec = this.records[this.cursor]!;
      if (rec.sim_time_ms > targetSimTimeMs) break;
      if (rec.sim_time_ms > client.view.now_ms) {
        client.advanceTo(rec.sim_time_ms);
      }
      const summary = summarizeCmdZh(rec.command);
      if (
        rec.accepted === false ||
        (rec.authority === "agent_policy" && DIRECTOR_ONLY_KINDS.has(rec.command.kind))
      ) {
        this.cursor += 1;
        this.lastActionZh = `${summary} -> 权限拦截 (${rec.reason_code || "DIRECTOR_MODE_REQUIRED"})`;
        onAction(`[AI 决策 ${this.cursor}/${this.records.length}] ${this.lastActionZh}`);
        continue;
      }
      const outcome =
        rec.authority != null
          ? client.applyUiCommand(rec.command)
          : client.applyCommand(rec.command);
      this.cursor += 1;
      this.lastActionZh = `${summary} -> ${outcome.accepted ? "执行" : outcome.reason_code}`;
      onAction(`[AI 决策 ${this.cursor}/${this.records.length}] ${this.lastActionZh}`);
    }

    if (targetSimTimeMs > client.view.now_ms) {
      client.advanceTo(targetSimTimeMs);
    }

    if (this.cursor >= this.records.length && client.view.summary.all_orders_completed) {
      this.lastActionZh = "AI 轨迹全部决策已重放完毕，所有委托归档完成！";
    }
  }
}
