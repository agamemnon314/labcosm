import {
  drawBevelWallTile,
  drawNameplate,
  drawSampleVialBadge,
  drawSlidingDoorTile,
  drawStationSprite,
  drawWorkerPawn,
  roundRectPath
} from "./sprites.js";
import type {
  GridPos,
  SampleView,
  SelectedEntity,
  StationView,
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

const TILE_PX = 42;

const ROOM_THEMES: Record<string, { a: string; b: string; en: string }> = {
  materials_room: { a: "#b4bec6", b: "#abb5bd", en: "MATERIALS" },
  storage_room: { a: "#b4bec6", b: "#abb5bd", en: "MATERIALS" },
  prep_room: { a: "#c0c7c0", b: "#b7beb7", en: "SAMPLE PREP" },
  lab_main: { a: "#c0c7c0", b: "#b7beb7", en: "SAMPLE PREP" },
  chrom_room: { a: "#b2bdc4", b: "#a9b4bb", en: "CHROMATOGRAPHY" },
  corridor: { a: "#8e9ca7", b: "#86949f", en: "SHARED WORKFLOW" },
  archive_room: { a: "#c5bba8", b: "#bcb29f", en: "PEOPLE & ARCHIVE" },
  analytics_room: { a: "#aebcc6", b: "#a5b3bd", en: "ANALYTICAL" },
  cleaning_room: { a: "#b5c1bb", b: "#acb8b2", en: "CLEANING" },
  clean_lab: { a: "#b5c1bb", b: "#acb8b2", en: "CLEANING" }
};

export class LabRenderer {
  private hitTargets: HitTarget[] = [];
  public camera: CameraState = { panX: 20, panY: 20, zoom: 1 };
  private hasAutoCentered = false;
  public altOverlay = true;

  constructor(private readonly canvas: HTMLCanvasElement) {}

  public centerMap(view: WorldView): void {
    const rect = this.canvas.getBoundingClientRect();
    const cw = Math.max(300, rect.width || this.canvas.width);
    const ch = Math.max(240, rect.height || this.canvas.height);
    const mapPxW = view.map.width * TILE_PX;
    const mapPxH = view.map.height * TILE_PX;
    const topPad = ch >= 520 ? 94 : 24;
    const bottomPad = ch >= 520 ? 48 : 24;
    const sidePad = 48;
    const fitZoom = Math.min(
      (cw - sidePad) / mapPxW,
      (ch - topPad - bottomPad) / mapPxH,
      1.35
    );
    const zoom = Math.max(0.4, Math.min(2.4, fitZoom));
    this.camera.zoom = zoom;
    this.camera.panX = Math.round((cw - mapPxW * zoom) / 2);
    this.camera.panY = Math.round(topPad + (ch - topPad - bottomPad - mapPxH * zoom) / 2);
    this.hasAutoCentered = true;
  }

  public focusTile(pos: GridPos): void {
    const rect = this.canvas.getBoundingClientRect();
    const cw = Math.max(300, rect.width || this.canvas.width);
    const ch = Math.max(240, rect.height || this.canvas.height);
    const worldX = pos.x * TILE_PX + TILE_PX / 2;
    const worldY = pos.y * TILE_PX + TILE_PX / 2;
    this.camera.panX = Math.round(cw / 2 - worldX * this.camera.zoom);
    this.camera.panY = Math.round(ch / 2 - worldY * this.camera.zoom);
  }

  public zoomBy(factor: number, anchorCanvasX?: number, anchorCanvasY?: number): void {
    const prevZoom = this.camera.zoom;
    const nextZoom = Math.max(0.35, Math.min(3.0, prevZoom * factor));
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
    // Strict priority: sample -> worker -> tool -> station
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
    const animPhase = performance.now() / 1000;

    ctx.save();
    ctx.scale(dpr, dpr);
    ctx.fillStyle = "#1d2730";
    ctx.fillRect(0, 0, cssW, cssH);

    ctx.translate(this.camera.panX, this.camera.panY);
    ctx.scale(this.camera.zoom, this.camera.zoom);

    this.drawFloorAndRooms(ctx, view);
    this.drawStockpileZones(ctx, view);
    this.drawInteractionSpots(ctx, view, selected);
    this.drawWallsAndDoors(ctx, view);
    this.drawStations(ctx, view, selected, animPhase);
    this.drawStationWorldOverlays(ctx, view);
    if (this.altOverlay) {
      this.drawAltTelemetryOverlay(ctx, view, displayTimeMs);
    }
    this.drawWorkerPaths(ctx, view, selected, displayTimeMs);
    this.drawWorkers(ctx, view, selected, displayTimeMs);
    // Samples ALWAYS rendered on top layer strictly above stations.
    this.drawSamplesLayer(ctx, view, selected, displayTimeMs);

    ctx.restore();
  }

  private drawFloorAndRooms(ctx: CanvasRenderingContext2D, view: WorldView): void {
    const { width, height, tiles, rooms } = view.map;

    // Outer frame shadow
    ctx.fillStyle = "rgba(0, 0, 0, 0.35)";
    ctx.fillRect(6, 8, width * TILE_PX, height * TILE_PX);

    // Map each tile to room theme
    const roomLookup = new Array<string>(width * height).fill("default");
    for (const r of rooms) {
      for (let ry = r.y; ry < r.y + r.height; ry++) {
        for (let rx = r.x; rx < r.x + r.width; rx++) {
          if (rx < width && ry < height) {
            roomLookup[ry * width + rx] = r.room_id;
          }
        }
      }
    }

    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const idx = y * width + x;
        const tile = tiles[idx];
        if (tile === "wall") continue;
        const themeId = roomLookup[idx]!;
        const theme = ROOM_THEMES[themeId] ?? { a: "#b4bec6", b: "#abb5bd", en: "" };
        const px = x * TILE_PX;
        const py = y * TILE_PX;
        ctx.fillStyle = (x + y) % 2 === 0 ? theme.a : theme.b;
        ctx.fillRect(px, py, TILE_PX, TILE_PX);

        // Subtle tile grout
        ctx.strokeStyle = "rgba(18, 28, 38, 0.08)";
        ctx.lineWidth = 1;
        ctx.strokeRect(px + 0.5, py + 0.5, TILE_PX - 1, TILE_PX - 1);

        // Soft ambient occlusion shadow cast south & east from adjacent walls
        if (y > 0 && tiles[(y - 1) * width + x] === "wall") {
          ctx.fillStyle = "rgba(15, 23, 32, 0.14)";
          ctx.fillRect(px, py, TILE_PX, 7);
        }
        if (x > 0 && tiles[y * width + (x - 1)] === "wall") {
          ctx.fillStyle = "rgba(15, 23, 32, 0.09)";
          ctx.fillRect(px, py, 5, TILE_PX);
        }
      }
    }

    // Corridor lane dashed divider & watermark
    const corridor = rooms.find((r) => r.room_id === "corridor");
    if (corridor) {
      const cy = (corridor.y + corridor.height / 2) * TILE_PX;
      const cx0 = corridor.x * TILE_PX + 12;
      const cx1 = (corridor.x + corridor.width) * TILE_PX - 12;
      ctx.save();
      ctx.strokeStyle = "rgba(255, 255, 255, 0.28)";
      ctx.lineWidth = 1.6;
      ctx.setLineDash([10, 8]);
      ctx.beginPath();
      ctx.moveTo(cx0, cy);
      ctx.lineTo(cx1, cy);
      ctx.stroke();
      ctx.setLineDash([]);

      ctx.fillStyle = "rgba(255, 255, 255, 0.22)";
      ctx.font = "bold 11px sans-serif";
      ctx.textAlign = "center";
      ctx.fillText("SHARED WORKFLOW CORRIDOR", (cx0 + cx1) / 2, cy + 4);
      ctx.textAlign = "left";
      ctx.restore();
    }

    // Bilingual RimWorld room titles
    ctx.save();
    for (const room of rooms) {
      if (room.room_id === "corridor") continue;
      const rx = room.x * TILE_PX + 10;
      const ry = room.y * TILE_PX + 20;
      const theme = ROOM_THEMES[room.room_id];
      ctx.fillStyle = "rgba(42, 54, 65, 0.78)";
      ctx.font = "bold 13px sans-serif";
      ctx.fillText(room.name_zh, rx, ry);

      if (theme?.en) {
        ctx.fillStyle = "rgba(42, 54, 65, 0.45)";
        ctx.font = "bold 9px monospace";
        ctx.fillText(theme.en, rx, ry + 12);
      }
    }
    ctx.restore();
  }

  private drawStockpileZones(ctx: CanvasRenderingContext2D, view: WorldView): void {
    const prepMat = view.materials[0];
    for (const st of view.stations) {
      if (st.kind !== "storage" && st.kind !== "archive") continue;
      const b = footprintBounds(st.footprint);
      const zx = (b.minX - 0.3) * TILE_PX;
      const zy = (b.minY - 0.3) * TILE_PX;
      const zw = (b.maxX - b.minX + 1.6) * TILE_PX;
      const zh = (b.maxY - b.minY + 1.6) * TILE_PX;

      ctx.save();
      ctx.strokeStyle =
        st.kind === "storage"
          ? "rgba(20, 184, 166, 0.42)"
          : "rgba(234, 179, 8, 0.42)";
      ctx.lineWidth = 1.5;
      ctx.setLineDash([6, 4]);
      ctx.strokeRect(zx, zy, zw, zh);
      ctx.setLineDash([]);

      // Stockpile RimWorld corner tag
      ctx.fillStyle =
        st.kind === "storage"
          ? "rgba(15, 118, 110, 0.75)"
          : "rgba(161, 98, 7, 0.78)";
      const label =
        st.kind === "storage"
          ? `储藏区 · 试剂盒 ${prepMat ? `${prepMat.shelf_reservable}/${prepMat.shelf_available_total}` : "-"}`
          : `归档区 · ${st.archived_count}/${st.archive_capacity ?? "-"}`;
      ctx.font = "bold 9.5px sans-serif";
      const tw = ctx.measureText(label).width + 10;
      roundRectPath(ctx, zx + 4, zy - 9, tw, 15, 3);
      ctx.fill();
      ctx.fillStyle = "#f8fafc";
      ctx.fillText(label, zx + 9, zy + 2);
      ctx.restore();
    }
  }

  private drawInteractionSpots(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null
  ): void {
    for (const st of view.stations) {
      const cx = st.entry_pos.x * TILE_PX + TILE_PX / 2;
      const cy = st.entry_pos.y * TILE_PX + TILE_PX / 2;
      const isActive =
        st.slot_kind === "manual_loading" ||
        st.cleanliness_kind === "cleaning_in_progress" ||
        Boolean(st.reserved_by);
      const isSelected = selected?.kind === "station" && selected.id === st.id;

      ctx.save();
      ctx.strokeStyle = isSelected
        ? "rgba(56, 189, 248, 0.85)"
        : isActive
          ? "rgba(250, 204, 21, 0.55)"
          : "rgba(255, 255, 255, 0.25)";
      ctx.lineWidth = isSelected ? 2 : 1.2;
      ctx.beginPath();
      ctx.arc(cx, cy, 10, 0, Math.PI * 2);
      ctx.stroke();

      // Tiny inner RimWorld interaction cross-dot
      ctx.fillStyle = isActive ? "rgba(250, 204, 21, 0.7)" : "rgba(255, 255, 255, 0.32)";
      ctx.beginPath();
      ctx.arc(cx, cy, 2.2, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }

  private drawWallsAndDoors(ctx: CanvasRenderingContext2D, view: WorldView): void {
    const { width, height, tiles } = view.map;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const tile = tiles[y * width + x];
        const px = x * TILE_PX;
        const py = y * TILE_PX;
        if (tile === "wall") {
          const wallBelow = y + 1 < height && tiles[(y + 1) * width + x] === "wall";
          drawBevelWallTile(ctx, px, py, TILE_PX, wallBelow);
        } else if (tile === "door") {
          const leftWall = x > 0 && tiles[y * width + (x - 1)] === "wall";
          drawSlidingDoorTile(ctx, px, py, TILE_PX, leftWall);
        }
      }
    }
  }

  private drawStations(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null,
    animPhase: number
  ): void {
    const mat = view.materials[0];
    const shelfRatio = mat
      ? mat.total_received > 0
        ? mat.shelf_available_total / Math.max(4, mat.total_received)
        : 0
      : 0;

    for (const st of view.stations) {
      const b = footprintBounds(st.footprint);
      const bx = b.minX * TILE_PX + 4;
      const by = b.minY * TILE_PX + 4;
      const bw = (b.maxX - b.minX + 1) * TILE_PX - 8;
      const bh = (b.maxY - b.minY + 1) * TILE_PX - 8;
      const isSel = selected?.kind === "station" && selected.id === st.id;

      drawStationSprite(
        ctx,
        st,
        bx,
        by,
        bw,
        bh,
        isSel,
        shelfRatio,
        view.tools,
        animPhase
      );

      this.hitTargets.push({ kind: "station", id: st.id, x: bx, y: by, w: bw, h: bh });
      if (st.kind === "tool_dock") {
        for (const t of view.tools) {
          if (t.state_kind === "docked" && t.dock_station_id === st.id) {
            this.hitTargets.push({
              kind: "tool",
              id: t.id,
              x: bx + bw * 0.72,
              y: by + 6,
              w: bw * 0.25,
              h: bh - 12
            });
          }
        }
      }
    }
  }

  private drawStationWorldOverlays(ctx: CanvasRenderingContext2D, view: WorldView): void {
    for (const st of view.stations) {
      if (st.kind !== "prep" && st.kind !== "chromatography" && st.kind !== "analytics") {
        continue;
      }
      const b = footprintBounds(st.footprint);
      const bx = b.minX * TILE_PX + 4;
      const by = b.minY * TILE_PX + 4;
      const bw = (b.maxX - b.minX + 1) * TILE_PX - 8;
      const bh = (b.maxY - b.minY + 1) * TILE_PX - 8;

      // World-space Toil/Auto progress bar
      if (st.operation_total_ms && st.operation_remaining_ms !== null) {
        const ratio = Math.max(0, Math.min(1, 1 - st.operation_remaining_ms / st.operation_total_ms));
        const barW = bw - 14;
        const barX = bx + 7;
        const barY = by + bh - 8;
        ctx.fillStyle = "#0f172a";
        ctx.fillRect(barX, barY, barW, 5);
        ctx.fillStyle =
          st.operation_kind === "cleaning"
            ? "#fde047"
            : st.operation_kind === "auto_stage"
              ? "#22c55e"
              : "#38bdf8";
        ctx.fillRect(barX + 1, barY + 1, Math.max(1, (barW - 2) * ratio), 3);
      }

      // Separate fault repair bar & alert pill
      if (st.faulted) {
        ctx.fillStyle = "#7f1d1d";
        ctx.fillRect(bx + 7, by + bh - 15, bw - 14, 5);
        ctx.fillStyle = "#f87171";
        ctx.fillRect(bx + 8, by + bh - 14, bw - 16, 3);
        drawPillTag(ctx, bx + bw / 2, by - 9, "[故障停机]", "#b91c1c", "#fee2e2");
      } else if (st.slot_kind === "output_ready") {
        drawPillTag(ctx, bx + bw / 2, by - 9, "[满槽 1/1]", "#b45309", "#fef3c7");
      } else if (st.cleanliness_kind === "dirty") {
        drawPillTag(ctx, bx + bw / 2, by - 9, "[待清洁]", "#78350f", "#fde68a");
      } else if (st.cleanliness_kind === "waiting_tool_return") {
        drawPillTag(ctx, bx + bw / 2, by - 9, "归还清洁工具", "#92400e", "#fef3c7");
      }
    }
  }

  private drawAltTelemetryOverlay(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    _displayTimeMs: number
  ): void {
    const stationCenter = new Map<string, { x: number; y: number }>();
    for (const st of view.stations) {
      const b = footprintBounds(st.footprint);
      stationCenter.set(st.id, {
        x: ((b.minX + b.maxX + 1) / 2) * TILE_PX,
        y: ((b.minY + b.maxY + 1) / 2) * TILE_PX
      });
    }
    const workerCenter = new Map<string, { x: number; y: number }>();
    for (const w of view.workers) {
      workerCenter.set(w.id, {
        x: w.pos.x * TILE_PX + TILE_PX / 2,
        y: w.pos.y * TILE_PX + TILE_PX / 2
      });
    }

    // 1. Stage tags on stations (Factorio recipe Alt-overlay)
    for (const st of view.stations) {
      const tag =
        st.kind === "prep"
          ? "S1 制备"
          : st.kind === "chromatography"
            ? "S2 层析"
            : st.kind === "analytics"
              ? "S3 分析"
              : null;
      if (!tag) continue;
      const b = footprintBounds(st.footprint);
      const tx = b.minX * TILE_PX + 24;
      const ty = b.minY * TILE_PX + 10;
      ctx.save();
      ctx.fillStyle = "rgba(15, 23, 42, 0.78)";
      roundRectPath(ctx, tx, ty - 5, 42, 13, 3);
      ctx.fill();
      ctx.fillStyle = "#bae6fd";
      ctx.font = "bold 8.5px sans-serif";
      ctx.fillText(tag, tx + 4, ty + 4.5);
      ctx.restore();
    }

    // 2. RimWorld Pre-Toil Reservation lock arcs from workers to reserved stations/tools
    ctx.save();
    for (const res of view.reservations) {
      if (!res.worker_id) continue;
      if (
        res.target_kind !== "station_capacity" &&
        res.target_kind !== "station_clean" &&
        res.target_kind !== "shared_tool"
      ) {
        continue;
      }
      const from = workerCenter.get(res.worker_id);
      let to = stationCenter.get(res.target_id);
      if (!to && res.target_kind === "shared_tool") {
        const tool = view.tools.find((t) => t.id === res.target_id);
        if (tool) to = stationCenter.get(tool.dock_station_id);
      }
      if (!from || !to) continue;

      ctx.strokeStyle =
        res.target_kind === "station_clean" || res.target_kind === "shared_tool"
          ? "rgba(250, 204, 21, 0.55)"
          : "rgba(56, 189, 248, 0.55)";
      ctx.lineWidth = 1.6;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(from.x, from.y);
      const midX = (from.x + to.x) / 2;
      const midY = (from.y + to.y) / 2 - 22;
      ctx.quadraticCurveTo(midX, midY, to.x, to.y);
      ctx.stroke();
    }
    ctx.setLineDash([]);
    ctx.restore();

    // 3. Factorio Backpressure propagation arrows when upstream OutputReady is blocked on downstream
    const blockedUpstream = view.stations.filter(
      (s) =>
        s.slot_kind === "output_ready" &&
        (s.kind === "prep" || s.kind === "chromatography")
    );
    if (blockedUpstream.length > 0) {
      for (const up of blockedUpstream) {
        const targetKind = up.kind === "prep" ? "chromatography" : "analytics";
        const downStations = view.stations.filter((s) => s.kind === targetKind);
        const allDownBusyOrClosed = downStations.every(
          (d) =>
            d.availability !== "active" ||
            d.slot_kind !== "empty" ||
            d.cleanliness_kind !== "clean" ||
            d.faulted
        );
        if (!allDownBusyOrClosed || downStations.length === 0) continue;

        const from = stationCenter.get(up.id);
        const to = stationCenter.get(downStations[0]!.id);
        if (!from || !to) continue;
        drawArrow(ctx, from.x, from.y, to.x, to.y, "rgba(245, 158, 11, 0.85)");
      }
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

  private drawWorkerPaths(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null,
    displayTimeMs: number
  ): void {
    for (const w of view.workers) {
      if (!w.motion || w.motion.path.length < 2) continue;
      const isSel = selected?.kind === "worker" && selected.id === w.id;
      if (!this.altOverlay && !isSel) continue;

      const cur = this.workerVisualPos(w, displayTimeMs);
      ctx.save();
      ctx.strokeStyle = isSel ? "rgba(250, 204, 21, 0.85)" : "rgba(255, 255, 255, 0.45)";
      ctx.lineWidth = isSel ? 2.4 : 1.5;
      ctx.setLineDash([5, 4]);
      ctx.beginPath();
      ctx.moveTo(cur.px, cur.py);
      for (let i = w.motion.path_index; i < w.motion.path.length; i++) {
        const pt = w.motion.path[i]!;
        ctx.lineTo(pt.x * TILE_PX + TILE_PX / 2, pt.y * TILE_PX + TILE_PX / 2);
      }
      ctx.stroke();
      ctx.setLineDash([]);

      const goal = w.motion.path[w.motion.path.length - 1]!;
      const gx = goal.x * TILE_PX + TILE_PX / 2;
      const gy = goal.y * TILE_PX + TILE_PX / 2;
      ctx.fillStyle = isSel ? "#facc15" : "#e2e8f0";
      ctx.beginPath();
      ctx.arc(gx, gy, 3.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }

  private drawWorkers(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    selected: SelectedEntity | null,
    displayTimeMs: number
  ): void {
    const seen = new Map<string, number>();
    for (const w of view.workers) {
      const base = this.workerVisualPos(w, displayTimeMs);
      const cellKey = `${Math.round(base.px / 10)},${Math.round(base.py / 10)}`;
      const dup = seen.get(cellKey) ?? 0;
      seen.set(cellKey, dup + 1);
      const cx = base.px + (dup % 2 === 0 ? 0 : 12);
      const cy = base.py + (dup > 1 ? 10 : 0);
      const isSel = selected?.kind === "worker" && selected.id === w.id;
      const bob = w.motion ? Math.sin(displayTimeMs / 90) * 1.8 : 0;

      drawWorkerPawn(ctx, w, cx, cy, isSel, bob);
      this.hitTargets.push({ kind: "worker", id: w.id, x: cx, y: cy, w: 28, h: 32, radius: 16 });
      if (w.carried_tool) {
        this.hitTargets.push({
          kind: "tool",
          id: w.carried_tool,
          x: cx + 7,
          y: cy - 2,
          w: 12,
          h: 14
        });
      }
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
        const sx = (b.maxX + 1) * TILE_PX - 14;
        const sy = b.minY * TILE_PX + 10;
        const shortTag = smp.id.replace("smp-", "S");
        drawSampleVialBadge(
          ctx,
          sx,
          sy,
          shortTag,
          selected?.kind === "sample" && selected.id === smp.id,
          false
        );
        this.hitTargets.push({ kind: "sample", id: smp.id, x: sx, y: sy, w: 24, h: 24, radius: 14 });
      } else if (smp.location_kind === "carried") {
        const w = workerMap.get(smp.holder_id);
        if (!w) continue;
        const wp = this.workerVisualPos(w, displayTimeMs);
        const sx = wp.px + 13;
        const sy = wp.py - 10;
        const shortTag = smp.id.replace("smp-", "S");
        drawSampleVialBadge(
          ctx,
          sx,
          sy,
          shortTag,
          selected?.kind === "sample" && selected.id === smp.id,
          false
        );
        this.hitTargets.push({ kind: "sample", id: smp.id, x: sx, y: sy, w: 24, h: 24, radius: 14 });
      }
    }

    // Stored / Archived sample vials on stockpile edges
    for (const [stId, list] of [...storedBuckets.entries(), ...archivedBuckets.entries()]) {
      const st = stationMap.get(stId);
      if (!st) continue;
      const b = footprintBounds(st.footprint);
      list.slice(0, 8).forEach((smp, idx) => {
        const sx = b.minX * TILE_PX + 10 + idx * 18;
        const sy = (b.maxY + 1) * TILE_PX + 2;
        const isSel = selected?.kind === "sample" && selected.id === smp.id;
        drawSampleVialBadge(ctx, sx, sy, smp.id.replace("smp-", "S"), isSel, true);
        this.hitTargets.push({ kind: "sample", id: smp.id, x: sx, y: sy, w: 18, h: 18, radius: 10 });
      });
    }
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

function drawPillTag(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  text: string,
  bg: string,
  fg: string
): void {
  ctx.save();
  ctx.font = "bold 9.5px sans-serif";
  const w = ctx.measureText(text).width + 12;
  roundRectPath(ctx, cx - w / 2, cy - 8, w, 15, 7);
  ctx.fillStyle = bg;
  ctx.fill();
  ctx.fillStyle = fg;
  ctx.textAlign = "center";
  ctx.fillText(text, cx, cy + 3);
  ctx.textAlign = "left";
  ctx.restore();
}

function drawArrow(
  ctx: CanvasRenderingContext2D,
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  color: string
): void {
  ctx.save();
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = 2.2;
  ctx.setLineDash([6, 4]);
  ctx.beginPath();
  ctx.moveTo(x1, y1);
  ctx.lineTo(x2, y2);
  ctx.stroke();
  ctx.setLineDash([]);

  const angle = Math.atan2(y2 - y1, x2 - x1);
  const headLen = 9;
  ctx.beginPath();
  ctx.moveTo(x2, y2);
  ctx.lineTo(x2 - headLen * Math.cos(angle - Math.PI / 6), y2 - headLen * Math.sin(angle - Math.PI / 6));
  ctx.lineTo(x2 - headLen * Math.cos(angle + Math.PI / 6), y2 - headLen * Math.sin(angle + Math.PI / 6));
  ctx.closePath();
  ctx.fill();

  drawNameplate(ctx, (x1 + x2) / 2, (y1 + y2) / 2 - 10, "背压阻塞", "#92400e");
  ctx.restore();
}
