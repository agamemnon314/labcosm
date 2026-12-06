import type { SelectedEntity, WorldView } from "./world-client.js";

export interface RimAlertItem {
  id: string;
  severity: "critical" | "warn" | "info" | "ok";
  title: string;
  detail: string;
  targets: SelectedEntity[];
}

export function deriveAlerts(view: WorldView): RimAlertItem[] {
  const alerts: RimAlertItem[] = [];

  // 1. Faulted stations
  const faulted = view.stations.filter((s) => s.faulted);
  if (faulted.length > 0) {
    alerts.push({
      id: "faulted",
      severity: "critical",
      title: `设备故障停机 (${faulted.length})`,
      detail: faulted.map((s) => s.name_zh).join("、"),
      targets: faulted.map((s) => ({ kind: "station", id: s.id }))
    });
  }

  // 2. Contaminated / dirty speed-penalized lab rooms
  const dirtyRooms = view.map.rooms.filter(
    (r) =>
      r.work_speed_permille !== undefined &&
      r.work_speed_permille !== null &&
      r.work_speed_permille < 1000
  );
  if (dirtyRooms.length > 0) {
    const roomTargets: SelectedEntity[] = [];
    for (const r of dirtyRooms) {
      const st = view.stations.find((s) => s.room_id === r.room_id);
      if (st) roomTargets.push({ kind: "station", id: st.id });
    }
    alerts.push({
      id: "room_dirty",
      severity: "critical",
      title: `实验室洁净度恶化 (${dirtyRooms.length})`,
      detail: dirtyRooms.map((r) => `${r.name_zh}(工速×${((r.work_speed_permille ?? 1000) / 1000).toFixed(2)})`).join("、"),
      targets: roomTargets
    });
  }

  // 3. Researchers slacking (involuntary Joy break during work)
  const slackers = view.workers.filter((w) => w.is_slacking);
  if (slackers.length > 0) {
    alerts.push({
      id: "slacking",
      severity: "warn",
      title: `研究员摸鱼中 (${slackers.length})`,
      detail: `${slackers.map((w) => w.name_zh).join("、")} — 点击定位并可「督促返岗」`,
      targets: slackers.map((w) => ({ kind: "worker", id: w.id }))
    });
  }

  // 4. Upstream output backpressure blocked
  const blockedOut = view.stations.filter(
    (s) =>
      s.slot_kind === "output_ready" &&
      view.waiting_reasons.some(
        (w) => w.kind === "station_output_blocked" && w.resource_id === s.id
      )
  );
  if (blockedOut.length > 0) {
    alerts.push({
      id: "output_blocked",
      severity: "warn",
      title: `输出满槽背压 (${blockedOut.length})`,
      detail: blockedOut.map((s) => s.name_zh).join("、"),
      targets: blockedOut.map((s) => ({ kind: "station", id: s.id }))
    });
  }

  // 5. Missing material shortage
  const missingMats = view.materials.filter(
    (m) =>
      m.shelf_reservable === 0 &&
      view.waiting_reasons.some(
        (w) => w.kind === "missing_material" && w.resource_id === m.material_id
      )
  );
  if (missingMats.length > 0) {
    const storage = view.stations.find((s) => s.kind === "storage");
    alerts.push({
      id: "missing_mat",
      severity: "warn",
      title: `耗材库存短缺 (${missingMats.length})`,
      detail: missingMats.map((m) => m.name_zh).join("、"),
      targets: storage ? [{ kind: "station", id: storage.id }] : []
    });
  }

  // 6. Dirty stations waiting to clean >= 2
  const dirtyStations = view.stations.filter(
    (s) => s.cleanliness_kind === "dirty"
  );
  if (dirtyStations.length >= 2) {
    alerts.push({
      id: "dirty_backlog",
      severity: "info",
      title: `待清洁设备积压 (${dirtyStations.length})`,
      detail: dirtyStations.map((s) => s.name_zh).join("、"),
      targets: dirtyStations.map((s) => ({ kind: "station", id: s.id }))
    });
  }

  // 7. Settled and clean badge
  if (view.summary.lab_settled_and_clean) {
    alerts.push({
      id: "all_settled",
      severity: "ok",
      title: "全部实验委托归档收尾",
      detail: "所有样品已冷链入库且所有工艺设备均已清洁就绪",
      targets: []
    });
  }

  return alerts;
}

const cycleCursor = new Map<string, number>();

export function renderAlertsStack(
  container: HTMLElement,
  view: WorldView,
  onSelectAndFocus: (target: SelectedEntity) => void
): void {
  const alerts = deriveAlerts(view);
  if (alerts.length === 0) {
    container.innerHTML = "";
    return;
  }

  container.innerHTML = alerts
    .map(
      (a) => `<button type="button" class="rw-alert-item rw-alert-${a.severity}" data-alert-id="${a.id}" title="${a.detail.replaceAll('"', "&quot;")}">
        <span class="rw-alert-bar"></span>
        <span class="rw-alert-text">${a.title}</span>
      </button>`
    )
    .join("");

  container.querySelectorAll<HTMLButtonElement>("[data-alert-id]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const alert = alerts.find((x) => x.id === btn.dataset.alertId);
      if (!alert || alert.targets.length === 0) return;
      const cur = cycleCursor.get(alert.id) ?? 0;
      const picked = alert.targets[cur % alert.targets.length]!;
      cycleCursor.set(alert.id, cur + 1);
      onSelectAndFocus(picked);
    });
  });
}
