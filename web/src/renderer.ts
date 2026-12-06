import type {
  GridPos,
  SampleView,
  SelectedEntity,
  StationView,
  ToolView,
  WorkerView,
  WorldView
} from "./world-client.js";

export interface CameraState {
  panX: number;
  panY: number;
  zoom: number;
}

interface HitTarget {
  kind: SelectedEntity["kind"];
  id: string;
  x: number;
  y: number;
  w: number;
  h: number;
  radius?: number;
}

const TILE_PX = 48;

export class LabRenderer {
  private hitTargets: HitTarget[] = [];
  public camera: CameraState = { panX: 40, panY: 32, zoom: 1 };
  private hasAutoCentered = false;

  constructor(private readonly canvas: HTMLCanvasElement) {}

  public centerMap(view: WorldView): void {
    const rect = this.canvas.getBoundingClientRect();
    const cw = Math.max(300, rect.width || this.canvas.width);
    const ch = Math.max(240, rect.height || this.canvas.height);
    const mapPxW = view.map.width * TILE_PX;
    const mapPxH = view.map.height * TILE_PX;
    const fitZoom = Math.min((cw - 48) / mapPxW, (ch - 48) / mapPxH, 1.45);
    const zoom = Math.max(0.45, Math.min(2.5, fitZoom));
    this.camera.zoom = zoom;
    this.camera.panX = Math.round((cw - mapPxW * zoom) / 2);
    this.camera.panY = Math.round((ch - mapPxH * zoom) / 2);
    this.hasAutoCentered = true;
  }

  public zoomBy(factor: number, anchorCanvasX?: number, anchorCanvasY?: number): void {
    const prevZoom = this.camera.zoom;
    const nextZoom = Math.max(0.35, Math.min(3.2, prevZoom * factor));
    if (nextZoom === prevZoom) return;
    const ax = anchorCanvasX ?? this.canvas.clientWidth / 2;
    const ay = anchorCanvasY ?? this.canvas.clientHeight / 2;
    const worldX = (ax - this.camera.panX) / prevZoom;
    const worldY = (ay - this.camera.panY) / prevZoom;
    this.camera.zoom = nextZoom;
    this.camera.panX = ax - worldX * nextZoom;
    this.camera.panY = ay - worldY * nextZoom;
  }

  public hitTest(canvasX: number, canvasY: number): SelectedEntity | null {
    const wx = (canvasX - this.camera.panX) / this.camera.zoom;
    const wy = (canvasY - this.camera.panY) / this.camera.zoom;
    // Check in priority order: sample -> worker -> tool -> station
    const order: Array<SelectedEntity["kind"]> = ["sample", "worker", "tool", "station"];
    for (const kind of order) {
      for (let i = this.hitTargets.length - 1; i >= 0; i--) {
        const t = this.hitTargets[i]!;
        if (t.kind !== kind) continue;
        if (t.radius !== undefined) {
          const dx = wx - t.x;
          const dy = wy - t.y;
          if (dx * dx + dy * dy <= t.radius * t.radius) {
            return { kind: t.kind, id: t.id };
          }
        } else if (wx >= t.x && wx <= t.x + t.w && wy >= t.y && wy <= t.y + t.h) {
          return { kind: t.kind, id: t.id };
        }
      }
    }
    return null;
  }

  public render(
    view: WorldView,
    selected: SelectedEntity | null,
    displayTimeMs: number
  ): void {
    const dpr = window.devicePixelRatio || 1;
    const rect = this.canvas.getBoundingClientRect();
    const cssW = Math.max(300, Math.floor(rect.width));
    const cssH = Math.max(240, Math.floor(rect.height));
    if (this.canvas.width !== cssW * dpr || this.canvas.height !== cssH * dpr) {
      this.canvas.width = cssW * dpr;
      this.canvas.height = cssH * dpr;
    }

    if (!this.hasAutoCentered) {
      this.centerMap(view);
    }

    const ctx = this.canvas.getContext("2d");
    if (!ctx) return;

    this.hitTargets = [];

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.fillStyle = "#e4ebf1";
    ctx.fillRect(0, 0, cssW, cssH);

    ctx.translate(this.camera.panX, this.camera.panY);
    ctx.scale(this.camera.zoom, this.camera.zoom);

    this.drawMap(ctx, view);
    this.drawStations(ctx, view, selected);
    this.drawDockedTools(ctx, view, selected);
    this.drawWorkers(ctx, view, selected, displayTimeMs);
    // Samples ALWAYS rendered in top layer strictly above stations so they are visible and clickable.
    this.drawSamplesLayer(ctx, view, selected, displayTimeMs);

    ctx.restore();
  }

  private drawMap(ctx: CanvasRenderingContext2D, view: WorldView): void {
    const { width, height, tiles, rooms } = view.map;

    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const t = tiles[y * width + x];
        const px = x * TILE_PX;
        const py = y * TILE_PX;
        if (t === "wall") {
          ctx.fillStyle = "#2b3a4a";
          ctx.fillRect(px, py, TILE_PX, TILE_PX);
          ctx.strokeStyle = "#1f2b37";
          ctx.strokeRect(px + 0.5, py + 0.5, TILE_PX - 1, TILE_PX - 1);
        } else if (t === "door") {
          ctx.fillStyle = "#d8e6f0";
          ctx.fillRect(px, py, TILE_PX, TILE_PX);
          ctx.fillStyle = "#b08968";
          ctx.fillRect(px + 4, py + TILE_PX * 0.38, TILE_PX - 8, TILE_PX * 0.24);
          ctx.strokeStyle = "#c4d4e0";
          ctx.strokeRect(px, py, TILE_PX, TILE_PX);
        } else {
          ctx.fillStyle = "#f8fafc";
          ctx.fillRect(px, py, TILE_PX, TILE_PX);
          ctx.strokeStyle = "#e2e8f0";
          ctx.strokeRect(px, py, TILE_PX, TILE_PX);
        }
      }
    }

    // Room labels
    ctx.save();
    for (const room of rooms) {
      const rx = room.x * TILE_PX;
      const ry = room.y * TILE_PX;
      const rw = room.width * TILE_PX;
      const rh = room.height * TILE_PX;
      ctx.strokeStyle = "rgba(59, 130, 246, 0.22)";
      ctx.lineWidth = 1.5;
      ctx.strokeRect(rx + 2, ry + 2, rw - 4, rh - 4);
      ctx.fillStyle = "rgba(30, 41, 59, 0.58)";
      ctx.font = "bold 11px sans-serif";
      ctx.fillText(room.name_zh, rx + 6, ry + 14);
    }
    ctx.restore();
  }

  private drawStations(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null
  ): void {
    for (const st of view.stations) {
      const bounds = footprintBounds(st.footprint);
      const bx = bounds.minX * TILE_PX + 4;
      const by = bounds.minY * TILE_PX + 4;
      const bw = (bounds.maxX - bounds.minX + 1) * TILE_PX - 8;
      const bh = (bounds.maxY - bounds.minY + 1) * TILE_PX - 8;

      // Entry position marker
      const ex = st.entry_pos.x * TILE_PX + TILE_PX / 2;
      const ey = st.entry_pos.y * TILE_PX + TILE_PX / 2;
      ctx.save();
      ctx.strokeStyle = "#94a3b8";
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.arc(ex, ey, 10, 0, Math.PI * 2);
      ctx.stroke();
      ctx.restore();

      const fill = stationColor(st);
      const isSelected = selected?.kind === "station" && selected.id === st.id;

      ctx.save();
      ctx.fillStyle = fill;
      ctx.strokeStyle = isSelected ? "#0284c7" : "#1e293b";
      ctx.lineWidth = isSelected ? 3 : 1.5;
      if (st.availability === "draining") {
        ctx.setLineDash([5, 3]);
      }
      roundRect(ctx, bx, by, bw, bh, 6);
      ctx.fill();
      ctx.stroke();
      ctx.restore();

      // Text label
      ctx.save();
      ctx.fillStyle = st.slot_kind === "empty" && st.cleanliness_kind === "clean" && !st.faulted && st.availability === "active"
        ? "#0f172a"
        : "#ffffff";
      ctx.font = "bold 11px sans-serif";
      ctx.fillText(st.name_zh, bx + 5, by + 15, bw - 10);

      ctx.font = "10px sans-serif";
      const statusText = st.faulted
        ? "故障待修"
        : st.availability !== "active"
          ? st.availability_zh
          : st.slot_kind !== "empty"
            ? st.slot_zh
            : st.cleanliness_kind !== "clean"
              ? st.cleanliness_zh
              : st.kind === "archive"
                ? `归档 ${st.archived_count}/${st.archive_capacity ?? "-"}`
                : st.kind === "storage"
                  ? "库房就绪"
                  : st.kind_zh;
      ctx.fillText(statusText, bx + 5, by + 29, bw - 10);

      // Separate progress bars: operation remaining vs fault repair countdown
      let barY = by + bh - 16;
      if (st.operation_total_ms && st.operation_remaining_ms !== null) {
        const ratio = Math.max(0, Math.min(1, 1 - st.operation_remaining_ms / st.operation_total_ms));
        ctx.fillStyle = "rgba(15, 23, 42, 0.55)";
        ctx.fillRect(bx + 5, barY, bw - 10, 5);
        ctx.fillStyle = st.operation_kind === "cleaning" ? "#fde047" : "#4ade80";
        ctx.fillRect(bx + 5, barY, (bw - 10) * ratio, 5);
        barY -= 7;
      }
      if (st.faulted) {
        ctx.fillStyle = "rgba(0, 0, 0, 0.6)";
        ctx.fillRect(bx + 5, barY, bw - 10, 5);
        ctx.fillStyle = "#fca5a5";
        ctx.fillRect(bx + 5, barY, bw - 10, 5);
      }
      ctx.restore();

      this.hitTargets.push({ kind: "station", id: st.id, x: bx, y: by, w: bw, h: bh });
    }
  }

  private drawDockedTools(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null
  ): void {
    const stationMap = new Map<string, StationView>(view.stations.map((s) => [s.id, s]));
    const dockedByDock = new Map<string, ToolView[]>();
    for (const tool of view.tools) {
      if (tool.state_kind === "docked") {
        const list = dockedByDock.get(tool.dock_station_id) ?? [];
        list.push(tool);
        dockedByDock.set(tool.dock_station_id, list);
      }
    }

    for (const [dockId, tools] of dockedByDock) {
      const dock = stationMap.get(dockId);
      if (!dock) continue;
      const b = footprintBounds(dock.footprint);
      tools.forEach((tool, idx) => {
        const tx = b.minX * TILE_PX + 14 + idx * 18;
        const ty = b.maxY * TILE_PX + 2;
        const isSel = selected?.kind === "tool" && selected.id === tool.id;
        ctx.save();
        ctx.fillStyle = tool.accepting_reservations ? "#facc15" : "#94a3b8";
        ctx.strokeStyle = isSel ? "#0284c7" : "#422006";
        ctx.lineWidth = isSel ? 2.5 : 1.5;
        ctx.beginPath();
        ctx.rect(tx - 7, ty - 7, 14, 14);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = "#422006";
        ctx.font = "bold 9px sans-serif";
        ctx.fillText("洁", tx - 4.5, ty + 3);
        ctx.restore();

        this.hitTargets.push({ kind: "tool", id: tool.id, x: tx - 8, y: ty - 8, w: 16, h: 16 });
      });
    }
  }

  private workerVisualPos(w: WorkerView, displayTimeMs: number): { px: number; py: number } {
    if (!w.motion) {
      return {
        px: w.pos.x * TILE_PX + TILE_PX / 2,
        py: w.pos.y * TILE_PX + TILE_PX / 2
      };
    }
    const span = Math.max(1, w.motion.arrives_at_ms - w.motion.starts_at_ms);
    const t = Math.max(0, Math.min(1, (displayTimeMs - w.motion.starts_at_ms) / span));
    const gx = w.motion.from.x + (w.motion.to.x - w.motion.from.x) * t;
    const gy = w.motion.from.y + (w.motion.to.y - w.motion.from.y) * t;
    return {
      px: gx * TILE_PX + TILE_PX / 2,
      py: gy * TILE_PX + TILE_PX / 2
    };
  }

  private drawWorkers(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null,
    displayTimeMs: number
  ): void {
    // Small offset if multiple workers occupy same tile
    const seenCounts = new Map<string, number>();

    for (const w of view.workers) {
      const base = this.workerVisualPos(w, displayTimeMs);
      const cellKey = `${Math.round(base.px / 8)},${Math.round(base.py / 8)}`;
      const dup = seenCounts.get(cellKey) ?? 0;
      seenCounts.set(cellKey, dup + 1);
      const ox = (dup % 2 === 0 ? 0 : 8) * (dup > 0 ? 1 : 0);
      const oy = dup > 1 ? 8 : 0;
      const cx = base.px + ox;
      const cy = base.py + oy;

      // Path line when walking
      if (w.motion && w.motion.path.length > 1) {
        ctx.save();
        ctx.strokeStyle = "rgba(2, 132, 199, 0.35)";
        ctx.lineWidth = 2;
        ctx.setLineDash([4, 3]);
        ctx.beginPath();
        w.motion.path.forEach((pt, idx) => {
          const sx = pt.x * TILE_PX + TILE_PX / 2;
          const sy = pt.y * TILE_PX + TILE_PX / 2;
          if (idx === 0) ctx.moveTo(sx, sy);
          else ctx.lineTo(sx, sy);
        });
        ctx.stroke();
        ctx.restore();
      }

      const isSel = selected?.kind === "worker" && selected.id === w.id;
      ctx.save();
      ctx.fillStyle = w.active ? "#0284c7" : "#64748b";
      ctx.strokeStyle = isSel ? "#facc15" : "#082f49";
      ctx.lineWidth = isSel ? 3 : 2;
      ctx.beginPath();
      ctx.arc(cx, cy, 13, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle = "#ffffff";
      ctx.font = "bold 10px sans-serif";
      const shortName = w.name_zh.slice(0, 2);
      ctx.fillText(shortName, cx - 10, cy + 3.5);

      // Carried tool badge
      if (w.carried_tool) {
        ctx.fillStyle = "#facc15";
        ctx.strokeStyle = "#422006";
        ctx.lineWidth = 1.5;
        ctx.fillRect(cx - 16, cy - 16, 11, 11);
        ctx.strokeRect(cx - 16, cy - 16, 11, 11);
        this.hitTargets.push({
          kind: "tool",
          id: w.carried_tool,
          x: cx - 16,
          y: cy - 16,
          w: 11,
          h: 11
        });
      }

      // Carried material indicator
      const matTotal = Object.values(w.carried_materials).reduce((a, b) => a + b, 0);
      if (matTotal > 0) {
        ctx.fillStyle = "#10b981";
        ctx.beginPath();
        ctx.arc(cx - 11, cy + 10, 5, 0, Math.PI * 2);
        ctx.fill();
      }

      ctx.restore();

      this.hitTargets.push({ kind: "worker", id: w.id, x: cx, y: cy, w: 26, h: 26, radius: 14 });
    }
  }

  private drawSamplesLayer(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null,
    displayTimeMs: number
  ): void {
    const stationMap = new Map<string, StationView>(view.stations.map((s) => [s.id, s]));
    const workerMap = new Map<string, WorkerView>(view.workers.map((w) => [w.id, w]));

    const storedBuckets = new Map<string, SampleView[]>();
    const archivedBuckets = new Map<string, SampleView[]>();

    for (const smp of view.samples) {
      if (smp.location_kind === "stored") {
        const list = storedBuckets.get(smp.holder_id) ?? [];
        list.push(smp);
        storedBuckets.set(smp.holder_id, list);
      } else if (smp.location_kind === "archived") {
        const list = archivedBuckets.get(smp.holder_id) ?? [];
        list.push(smp);
        archivedBuckets.set(smp.holder_id, list);
      } else if (smp.location_kind === "on_station") {
        const st = stationMap.get(smp.holder_id);
        if (!st) continue;
        const b = footprintBounds(st.footprint);
        const sx = b.maxX * TILE_PX + TILE_PX - 12;
        const sy = b.minY * TILE_PX + 12;
        this.drawSampleToken(ctx, smp, sx, sy, selected);
      } else if (smp.location_kind === "carried") {
        const w = workerMap.get(smp.holder_id);
        if (!w) continue;
        const wp = this.workerVisualPos(w, displayTimeMs);
        this.drawSampleToken(ctx, smp, wp.px + 13, wp.py - 11, selected);
      }
    }

    // Draw clickable chips for stored / archived samples at bottom edge of Storage / Archive
    for (const [stId, list] of [...storedBuckets.entries(), ...archivedBuckets.entries()]) {
      const st = stationMap.get(stId);
      if (!st) continue;
      const b = footprintBounds(st.footprint);
      list.slice(0, 6).forEach((smp, idx) => {
        const sx = b.minX * TILE_PX + 12 + idx * 14;
        const sy = (b.maxY + 1) * TILE_PX - 8;
        this.drawSampleToken(ctx, smp, sx, sy, selected, 6.5);
      });
    }
  }

  private drawSampleToken(
    ctx: CanvasRenderingContext2D,
    smp: SampleView,
    cx: number,
    cy: number,
    selected: SelectedEntity | null,
    radius = 8.5
  ): void {
    const isSel = selected?.kind === "sample" && selected.id === smp.id;
    ctx.save();
    ctx.fillStyle = "#ec4899";
    ctx.strokeStyle = isSel ? "#fde047" : "#ffffff";
    ctx.lineWidth = isSel ? 2.8 : 1.8;
    ctx.beginPath();
    ctx.arc(cx, cy, radius, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();

    if (radius >= 8) {
      ctx.fillStyle = "#ffffff";
      ctx.font = "bold 8px sans-serif";
      const num = smp.id.replace("smp-", "");
      ctx.fillText(num, cx - (num.length > 1 ? 4.5 : 2.5), cy + 3);
    }
    ctx.restore();

    this.hitTargets.push({
      kind: "sample",
      id: smp.id,
      x: cx,
      y: cy,
      w: radius * 2,
      h: radius * 2,
      radius: radius + 3
    });
  }
}

function footprintBounds(footprint: GridPos[]): {
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
} {
  let minX = footprint[0]?.x ?? 0;
  let maxX = minX;
  let minY = footprint[0]?.y ?? 0;
  let maxY = minY;
  for (const p of footprint) {
    if (p.x < minX) minX = p.x;
    if (p.x > maxX) maxX = p.x;
    if (p.y < minY) minY = p.y;
    if (p.y > maxY) maxY = p.y;
  }
  return { minX, maxX, minY, maxY };
}

function stationColor(st: StationView): string {
  if (st.faulted) return "#dc2626";
  if (st.availability !== "active") return "#64748b";
  if (st.slot_kind === "manual_loading") return "#4a90e2";
  if (st.slot_kind === "auto_running") return "#22a06b";
  if (st.slot_kind === "output_ready") return "#f59e0b";
  if (st.cleanliness_kind === "dirty") return "#8c6239";
  if (st.cleanliness_kind === "cleaning_in_progress" || st.cleanliness_kind === "waiting_tool_return") {
    return "#b45309";
  }
  return "#e6f2ec";
}

function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}
