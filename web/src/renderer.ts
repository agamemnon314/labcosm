import {
  isPlacementLocallyValid,
  stationBlueprintGeometry,
  type ArchitectTool
} from "./architect.js";
import { drawRoomProps } from "./lab-props.js";
import {
  drawBevelWallTile,
  drawNameplate,
  drawSampleVialBadge,
  drawSlidingDoorTile,
  drawStationSprite,
  drawWorkerPawn,
  roundRectPath,
  type Facing
} from "./sprites.js";
import type {
  GridPos,
  Orientation,
  SampleView,
  ScenarioDiagnostic,
  SelectedEntity,
  StationKind,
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
  cold_storage: { a: "#b3c0c9", b: "#aab7c0", en: "COLD STORAGE & PREP" },
  prep_room: { a: "#c0c7c0", b: "#b7beb7", en: "SAMPLE PREP" },
  prep_lab: { a: "#c0c7c0", b: "#b7beb7", en: "SAMPLE PREP" },
  lab_main: { a: "#c0c7c0", b: "#b7beb7", en: "SAMPLE PREP" },
  chrom_room: { a: "#b2bdc4", b: "#a9b4bb", en: "CHROMATOGRAPHY" },
  purification_lab: { a: "#b0bdc6", b: "#a7b4bd", en: "PURIFICATION & TFF" },
  corridor: { a: "#8e9ca7", b: "#86949f", en: "SHARED WORKFLOW" },
  archive_room: { a: "#c5bba8", b: "#bcb29f", en: "PEOPLE & ARCHIVE" },
  analytics_room: { a: "#aebcc6", b: "#a5b3bd", en: "ANALYTICAL" },
  analytics_lab: { a: "#aebcc6", b: "#a5b3bd", en: "QC ANALYTICS" },
  cleaning_room: { a: "#b5c1bb", b: "#acb8b2", en: "CIP & WASH" },
  clean_lab: { a: "#b5c1bb", b: "#acb8b2", en: "CLEANING" },
  cafeteria_room: { a: "#c7bba6", b: "#beb29d", en: "CAFETERIA" },
  lounge_room: { a: "#b9b4c4", b: "#b0abc0", en: "BREAK LOUNGE" },
  restroom: { a: "#a8bfc2", b: "#9fb6b9", en: "RESTROOM" },
  lobby_room: { a: "#b2bac1", b: "#a9b1b8", en: "LOBBY & ATTENDANCE" },
  contaminated_lab: { a: "#c9b1ab", b: "#c0a8a2", en: "CONTAMINATED MIX" },
  unassigned_room: { a: "#b8c0c6", b: "#afb7bd", en: "EXPANDED ROOM" }
};

export class LabRenderer {
  private hitTargets: HitTarget[] = [];
  private shadowCanvas: HTMLCanvasElement;
  public camera: CameraState = { panX: 20, panY: 20, zoom: 1 };
  private hasAutoCentered = false;
  public altOverlay = true;
  public showRoomStats = false;
  public highlightedKind: StationKind | null = null;
  public hoverTile: GridPos | null = null;
  public hoverEntity: SelectedEntity | null = null;
  public architectTool: ArchitectTool | null = null;
  public architectOrientation: Orientation = "south";
  public dragStartTile: GridPos | null = null;
  public blueprintDiagnostics: ScenarioDiagnostic[] = [];

  constructor(private readonly canvas: HTMLCanvasElement) {
    this.shadowCanvas = document.createElement("canvas");
  }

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

  public screenToTile(canvasX: number, canvasY: number, view: WorldView): GridPos | null {
    const wx = (canvasX - this.camera.panX) / this.camera.zoom;
    const wy = (canvasY - this.camera.panY) / this.camera.zoom;
    const tx = Math.floor(wx / TILE_PX);
    const ty = Math.floor(wy / TILE_PX);
    if (tx < 0 || ty < 0 || tx >= view.map.width || ty >= view.map.height) {
      return null;
    }
    return { x: tx, y: ty };
  }

  public hitTest(canvasX: number, canvasY: number): SelectedEntity | null {
    const wx = (canvasX - this.camera.panX) / this.camera.zoom;
    const wy = (canvasY - this.camera.panY) / this.camera.zoom;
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
    ctx.fillStyle = "#121a21";
    ctx.fillRect(0, 0, cssW, cssH);

    ctx.translate(this.camera.panX, this.camera.panY);
    ctx.scale(this.camera.zoom, this.camera.zoom);

    this.drawFloorAndRooms(ctx, view);
    drawRoomProps(ctx, view, TILE_PX, animPhase);
    this.drawStockpileZones(ctx, view);
    this.drawInteractionSpots(ctx, view, selected);
    this.drawWallsAndDoors(ctx, view, displayTimeMs);
    this.drawStations(ctx, view, selected, animPhase);
    this.drawStationWorldOverlays(ctx, view);
    if (this.altOverlay) {
      this.drawAltTelemetryOverlay(ctx, view, displayTimeMs);
    }
    this.drawWorkerPaths(ctx, view, selected, displayTimeMs);
    this.drawWorkers(ctx, view, selected, displayTimeMs, animPhase);
    this.drawSamplesLayer(ctx, view, selected, displayTimeMs);

    if (this.architectTool) {
      this.drawArchitectGhost(ctx, view);
    } else if (this.hoverEntity) {
      this.drawHoverBracket(ctx);
    }

    if (this.blueprintDiagnostics.length > 0) {
      this.drawBlueprintDiagnostics(ctx);
    }

    ctx.restore();

    // Day/Night ambient lighting pass over screen space with indoor room illumination
    if (view.calendar && view.calendar.ambient_light_permille < 980) {
      this.drawDayNightLighting(ctx, cssW, cssH, dpr, view, displayTimeMs);
    }

    // Room stats & cleanliness overlay (drawn crisp above lighting when toggled)
    if (this.showRoomStats) {
      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.translate(this.camera.panX, this.camera.panY);
      ctx.scale(this.camera.zoom, this.camera.zoom);
      this.drawRoomStatsOverlay(ctx, view);
      ctx.restore();
    }
  }

  private drawFloorAndRooms(ctx: CanvasRenderingContext2D, view: WorldView): void {
    const { width, height, tiles, rooms } = view.map;

    ctx.fillStyle = "rgba(0, 0, 0, 0.35)";
    ctx.fillRect(6, 8, width * TILE_PX, height * TILE_PX);

    const roomLookup = new Array<string>(width * height).fill("default");
    for (const r of rooms) {
      if (r.cells && r.cells.length > 0) {
        for (const p of r.cells) {
          if (p.x < width && p.y < height) {
            roomLookup[p.y * width + p.x] = r.role_kind || r.room_id;
          }
        }
      } else {
        for (let ry = r.y; ry < r.y + r.height; ry++) {
          for (let rx = r.x; rx < r.x + r.width; rx++) {
            if (rx < width && ry < height) {
              roomLookup[ry * width + rx] = r.role_kind || r.room_id;
            }
          }
        }
      }
    }

    let outdoorExpansionCount = 0;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const idx = y * width + x;
        const tile = tiles[idx];
        if (tile === "wall") continue;
        const px = x * TILE_PX;
        const py = y * TILE_PX;

        if (tile === "outdoor") {
          if (x >= 34 && y < height - 1) outdoorExpansionCount++;
          // Outdoor industrial yard / expansion concrete & turf checkerboard
          const isWalkway = y === height - 1 || x === 34;
          ctx.fillStyle = isWalkway
            ? (x + y) % 2 === 0
              ? "#505c65"
              : "#4b5760"
            : (x + y) % 2 === 0
              ? "#34463d"
              : "#304138";
          ctx.fillRect(px, py, TILE_PX, TILE_PX);
          ctx.strokeStyle = isWalkway
            ? "rgba(255, 255, 255, 0.06)"
            : "rgba(134, 239, 172, 0.07)";
          ctx.lineWidth = 1;
          ctx.strokeRect(px + 0.5, py + 0.5, TILE_PX - 1, TILE_PX - 1);
          continue;
        }

        const themeId = roomLookup[idx]!;
        const theme = ROOM_THEMES[themeId] ?? { a: "#b4bec6", b: "#abb5bd", en: "" };
        ctx.fillStyle = (x + y) % 2 === 0 ? theme.a : theme.b;
        ctx.fillRect(px, py, TILE_PX, TILE_PX);

        ctx.strokeStyle = "rgba(18, 28, 38, 0.08)";
        ctx.lineWidth = 1;
        ctx.strokeRect(px + 0.5, py + 0.5, TILE_PX - 1, TILE_PX - 1);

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

    if (outdoorExpansionCount >= 16) {
      ctx.save();
      ctx.strokeStyle = "rgba(134, 239, 172, 0.25)";
      ctx.lineWidth = 1.6;
      ctx.setLineDash([8, 6]);
      ctx.strokeRect(
        34 * TILE_PX + 8,
        1 * TILE_PX + 8,
        (width - 34) * TILE_PX - 16,
        (height - 3) * TILE_PX - 16
      );
      ctx.setLineDash([]);
      ctx.fillStyle = "rgba(167, 243, 208, 0.48)";
      ctx.font = "bold 12px sans-serif";
      ctx.fillText("预留扩建区", 34 * TILE_PX + 18, 2 * TILE_PX + 8);
      ctx.font = "bold 9px monospace";
      ctx.fillText("EXPANSION LOT (ARCHITECT)", 34 * TILE_PX + 18, 2 * TILE_PX + 21);
      ctx.restore();
    }

    const corridor = rooms.find(
      (r) => r.room_id === "corridor" || r.role_kind === "corridor"
    );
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

    ctx.save();
    for (const room of rooms) {
      if (room.room_id === "corridor" || room.role_kind === "corridor") continue;
      const anchorCell = room.cells && room.cells.length > 0 ? room.cells[0]! : { x: room.x, y: room.y };
      const rx = anchorCell.x * TILE_PX + 8;
      const ry = anchorCell.y * TILE_PX + 18;
      const theme = ROOM_THEMES[room.role_kind || room.room_id];
      ctx.fillStyle = "rgba(38, 49, 60, 0.82)";
      ctx.font = "bold 12px sans-serif";
      ctx.fillText(room.name_zh, rx, ry);

      if (theme?.en) {
        ctx.fillStyle = "rgba(42, 54, 65, 0.45)";
        ctx.font = "bold 8.5px monospace";
        ctx.fillText(theme.en, rx, ry + 11);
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

      ctx.fillStyle =
        st.kind === "storage"
          ? "rgba(15, 118, 110, 0.78)"
          : "rgba(161, 98, 7, 0.8)";
      const label =
        st.kind === "storage"
          ? `储藏区 · ${prepMat ? `${prepMat.shelf_reservable}/${prepMat.shelf_available_total}` : "-"}`
          : `归档区 · ${st.archived_count}/${st.archive_capacity ?? "-"}`;
      ctx.font = "bold 9.5px sans-serif";
      const tw = ctx.measureText(label).width + 10;
      roundRectPath(ctx, zx + 4, zy - 9, tw, 15, 2);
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
        st.facility_occupants.length > 0 ||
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

      ctx.fillStyle = isActive ? "rgba(250, 204, 21, 0.7)" : "rgba(255, 255, 255, 0.32)";
      ctx.beginPath();
      ctx.arc(cx, cy, 2.2, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  }

  private drawWallsAndDoors(
    ctx: CanvasRenderingContext2D,
    view: WorldView,
    displayTimeMs: number
  ): void {
    const { width, height, tiles } = view.map;
    const activeWorkerPts = view.workers
      .filter((w) => w.attendance !== "off_site")
      .map((w) => this.workerVisualPos(w, displayTimeMs));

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
          const dcx = px + TILE_PX / 2;
          const dcy = py + TILE_PX / 2;
          let minDist = 999;
          for (const wp of activeWorkerPts) {
            const d = Math.hypot((wp.px - dcx) / TILE_PX, (wp.py - dcy) / TILE_PX);
            if (d < minDist) minDist = d;
          }
          const openRatio = minDist <= 1.65 ? Math.min(1, (1.65 - minDist) / 0.85) : 0;
          drawSlidingDoorTile(ctx, px, py, TILE_PX, leftWall, openRatio);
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
      const isKindHl = this.highlightedKind === st.kind;

      drawStationSprite(
        ctx,
        st,
        bx,
        by,
        bw,
        bh,
        isSel,
        isKindHl,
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
      if (
        st.kind !== "buffer_prep" &&
        st.kind !== "prep" &&
        st.kind !== "centrifuge" &&
        st.kind !== "chromatography" &&
        st.kind !== "tff" &&
        st.kind !== "analytics"
      ) {
        continue;
      }
      const b = footprintBounds(st.footprint);
      const bx = b.minX * TILE_PX + 4;
      const by = b.minY * TILE_PX + 4;
      const bw = (b.maxX - b.minX + 1) * TILE_PX - 8;
      const bh = (b.maxY - b.minY + 1) * TILE_PX - 8;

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

    const stageLabels: Partial<Record<StationKind, string>> = {
      buffer_prep: "配液",
      prep: "制备",
      centrifuge: "离心",
      chromatography: "层析",
      tff: "超滤",
      analytics: "分析"
    };
    for (const st of view.stations) {
      const tag = stageLabels[st.kind];
      if (!tag) continue;
      const b = footprintBounds(st.footprint);
      const tx = b.minX * TILE_PX + 24;
      const ty = b.minY * TILE_PX + 10;
      ctx.save();
      ctx.fillStyle = "rgba(15, 23, 42, 0.78)";
      roundRectPath(ctx, tx, ty - 5, 32, 13, 2);
      ctx.fill();
      ctx.fillStyle = "#bae6fd";
      ctx.font = "bold 8.5px sans-serif";
      ctx.fillText(tag, tx + 6, ty + 4.5);
      ctx.restore();
    }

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

    const blockedUpstream = view.stations.filter(
      (s) =>
        s.slot_kind === "output_ready" &&
        (s.kind === "buffer_prep" ||
          s.kind === "prep" ||
          s.kind === "centrifuge" ||
          s.kind === "chromatography" ||
          s.kind === "tff")
    );
    if (blockedUpstream.length > 0) {
      for (const up of blockedUpstream) {
        const targetKind: StationKind =
          up.kind === "buffer_prep"
            ? "prep"
            : up.kind === "prep"
              ? "centrifuge"
              : up.kind === "centrifuge"
                ? "chromatography"
                : up.kind === "chromatography"
                  ? "tff"
                  : "analytics";
        const downStations = view.stations.filter((s) => s.kind === targetKind);
        if (downStations.length === 0) continue;
        const allDownBusyOrClosed = downStations.every(
          (d) =>
            d.availability !== "active" ||
            d.slot_kind !== "empty" ||
            d.cleanliness_kind !== "clean" ||
            d.faulted
        );
        if (!allDownBusyOrClosed) continue;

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

  private workerFacing(w: WorkerView, stationMap: Map<string, StationView>): Facing {
    if (w.motion) {
      const dx = w.motion.to.x - w.motion.from.x;
      const dy = w.motion.to.y - w.motion.from.y;
      if (Math.abs(dx) >= Math.abs(dy) && dx !== 0) {
        return dx > 0 ? "east" : "west";
      }
      if (dy !== 0) {
        return dy > 0 ? "south" : "north";
      }
    }
    if (w.target_station_id) {
      const st = stationMap.get(w.target_station_id);
      if (st) {
        const b = footprintBounds(st.footprint);
        const cx = (b.minX + b.maxX) / 2;
        const cy = (b.minY + b.maxY) / 2;
        const dx = cx - w.pos.x;
        const dy = cy - w.pos.y;
        if (Math.abs(dy) >= Math.abs(dx)) {
          return dy < 0 ? "north" : "south";
        }
        return dx > 0 ? "east" : "west";
      }
    }
    return "south";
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
    displayTimeMs: number,
    animPhase: number
  ): void {
    const stationMap = new Map<string, StationView>(view.stations.map((s) => [s.id, s]));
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
      const facing = this.workerFacing(w, stationMap);

      drawWorkerPawn(ctx, w, cx, cy, facing, isSel, animPhase, bob);
      if (w.attendance !== "off_site") {
        this.hitTargets.push({ kind: "worker", id: w.id, x: cx, y: cy, w: 28, h: 32, radius: 16 });
      }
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

  private drawArchitectGhost(ctx: CanvasRenderingContext2D, view: WorldView): void {
    const tool = this.architectTool;
    const hover = this.hoverTile;
    if (!tool || !hover) return;

    ctx.save();
    if (tool.mode === "tile") {
      const start = this.dragStartTile ?? hover;
      const x0 = Math.min(start.x, hover.x);
      const x1 = Math.max(start.x, hover.x);
      const y0 = Math.min(start.y, hover.y);
      const y1 = Math.max(start.y, hover.y);

      for (let y = y0; y <= y1; y++) {
        for (let x = x0; x <= x1; x++) {
          ctx.fillStyle = "rgba(74, 222, 128, 0.28)";
          ctx.fillRect(x * TILE_PX + 1, y * TILE_PX + 1, TILE_PX - 2, TILE_PX - 2);
          ctx.strokeStyle = "#4ade80";
          ctx.lineWidth = 1.4;
          ctx.strokeRect(x * TILE_PX + 1, y * TILE_PX + 1, TILE_PX - 2, TILE_PX - 2);
        }
      }
    } else if (tool.mode === "station") {
      const { footprint, entryPos } = stationBlueprintGeometry(
        tool.stationKind,
        hover,
        this.architectOrientation
      );
      const ok = isPlacementLocallyValid(
        view,
        tool.stationKind,
        hover,
        this.architectOrientation
      );
      const stroke = ok ? "#4ade80" : "#f87171";
      const fill = ok ? "rgba(74, 222, 128, 0.28)" : "rgba(248, 113, 113, 0.32)";

      for (const p of footprint) {
        ctx.fillStyle = fill;
        ctx.fillRect(p.x * TILE_PX + 2, p.y * TILE_PX + 2, TILE_PX - 4, TILE_PX - 4);
        ctx.strokeStyle = stroke;
        ctx.lineWidth = 1.6;
        ctx.strokeRect(p.x * TILE_PX + 2, p.y * TILE_PX + 2, TILE_PX - 4, TILE_PX - 4);
      }

      // RimWorld white InteractionCell circle + orientation indicator
      const ex = entryPos.x * TILE_PX + TILE_PX / 2;
      const ey = entryPos.y * TILE_PX + TILE_PX / 2;
      ctx.strokeStyle = ok ? "#f8fafc" : "#fca5a5";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(ex, ey, 11, 0, Math.PI * 2);
      ctx.stroke();

      drawNameplate(ctx, ex, ey - 18, `${tool.label} [R旋转]`, ok ? "#14532d" : "#7f1d1d");
    } else if (tool.mode === "demolish") {
      ctx.strokeStyle = "#f87171";
      ctx.lineWidth = 2.2;
      ctx.strokeRect(hover.x * TILE_PX + 3, hover.y * TILE_PX + 3, TILE_PX - 6, TILE_PX - 6);
    }
    ctx.restore();
  }

  private drawBlueprintDiagnostics(ctx: CanvasRenderingContext2D): void {
    ctx.save();
    for (const d of this.blueprintDiagnostics) {
      if (!d.pos) continue;
      const x = d.pos.x * TILE_PX;
      const y = d.pos.y * TILE_PX;
      ctx.fillStyle = "rgba(239, 68, 68, 0.22)";
      ctx.fillRect(x + 2, y + 2, TILE_PX - 4, TILE_PX - 4);
      ctx.strokeStyle = "#ef4444";
      ctx.lineWidth = 2.2;
      ctx.strokeRect(x + 2, y + 2, TILE_PX - 4, TILE_PX - 4);
      ctx.beginPath();
      ctx.moveTo(x + 8, y + 8);
      ctx.lineTo(x + TILE_PX - 8, y + TILE_PX - 8);
      ctx.moveTo(x + TILE_PX - 8, y + 8);
      ctx.lineTo(x + 8, y + TILE_PX - 8);
      ctx.stroke();
    }
    ctx.restore();
  }

  private drawHoverBracket(ctx: CanvasRenderingContext2D): void {
    const ent = this.hoverEntity;
    if (!ent) return;
    const target = this.hitTargets.find((t) => t.kind === ent.kind && t.id === ent.id);
    if (!target) return;

    const x = target.radius !== undefined ? target.x - target.radius : target.x;
    const y = target.radius !== undefined ? target.y - target.radius : target.y;
    const w = target.radius !== undefined ? target.radius * 2 : target.w;
    const h = target.radius !== undefined ? target.radius * 2 : target.h;
    const seg = Math.min(8, w * 0.28, h * 0.28);

    ctx.save();
    ctx.strokeStyle = "rgba(248, 250, 252, 0.85)";
    ctx.lineWidth = 1.8;
    ctx.beginPath();
    // Top-left
    ctx.moveTo(x, y + seg);
    ctx.lineTo(x, y);
    ctx.lineTo(x + seg, y);
    // Top-right
    ctx.moveTo(x + w - seg, y);
    ctx.lineTo(x + w, y);
    ctx.lineTo(x + w, y + seg);
    // Bottom-right
    ctx.moveTo(x + w, y + h - seg);
    ctx.lineTo(x + w, y + h);
    ctx.lineTo(x + w - seg, y + h);
    // Bottom-left
    ctx.moveTo(x + seg, y + h);
    ctx.lineTo(x, y + h);
    ctx.lineTo(x, y + h - seg);
    ctx.stroke();
    ctx.restore();
  }

  private drawDayNightLighting(
    ctx: CanvasRenderingContext2D,
    cssW: number,
    cssH: number,
    dpr: number,
    view: WorldView,
    displayTimeMs: number
  ): void {
    const cal = view.calendar;
    if (!cal) return;
    const darkness = Math.max(0, Math.min(0.45, ((1000 - cal.ambient_light_permille) / 1000) * 0.65));
    if (darkness <= 0.02) return;

    const pxW = Math.max(1, Math.floor(cssW * dpr));
    const pxH = Math.max(1, Math.floor(cssH * dpr));
    if (this.shadowCanvas.width !== pxW || this.shadowCanvas.height !== pxH) {
      this.shadowCanvas.width = pxW;
      this.shadowCanvas.height = pxH;
    }
    const sctx = this.shadowCanvas.getContext("2d");
    if (!sctx) return;

    sctx.save();
    sctx.globalCompositeOperation = "source-over";
    sctx.clearRect(0, 0, pxW, pxH);
    sctx.fillStyle = `rgba(9, 17, 34, ${darkness.toFixed(3)})`;
    sctx.fillRect(0, 0, pxW, pxH);

    sctx.scale(dpr, dpr);
    sctx.translate(this.camera.panX, this.camera.panY);
    sctx.scale(this.camera.zoom, this.camera.zoom);
    sctx.globalCompositeOperation = "destination-out";

    // Carve out crisp light for every enclosed room containing an active worker or running machine
    const activeWorkerPts = view.workers
      .filter((w) => w.attendance !== "off_site")
      .map((w) => this.workerVisualPos(w, displayTimeMs));

    for (const room of view.map.rooms) {
      const rx = room.x * TILE_PX;
      const ry = room.y * TILE_PX;
      const rw = room.width * TILE_PX;
      const rh = room.height * TILE_PX;

      const hasMachineLight = view.stations.some(
        (st) =>
          st.room_id === room.room_id &&
          (st.slot_kind === "auto_running" ||
            st.slot_kind === "manual_loading" ||
            st.kind === "timeclock" ||
            st.kind === "storage" ||
            st.kind === "archive")
      );
      const hasWorkerInside = activeWorkerPts.some((wp) => {
        const tx = Math.floor(wp.px / TILE_PX);
        const ty = Math.floor(wp.py / TILE_PX);
        return (
          tx >= room.x &&
          tx < room.x + room.width &&
          ty >= room.y &&
          ty < room.y + room.height
        );
      });

      if (hasMachineLight || hasWorkerInside || room.room_id === "corridor") {
        sctx.fillStyle =
          hasMachineLight || hasWorkerInside
            ? "rgba(0,0,0,0.88)"
            : "rgba(0,0,0,0.52)";
        if (room.cells && room.cells.length > 0) {
          for (const c of room.cells) {
            sctx.fillRect(c.x * TILE_PX, c.y * TILE_PX, TILE_PX, TILE_PX);
          }
        } else {
          sctx.fillRect(rx, ry, rw, rh);
        }
      }
    }

    // Worker personal flashlight halo when walking outdoors/unlit areas
    for (const wp of activeWorkerPts) {
      const grad = sctx.createRadialGradient(wp.px, wp.py, 8, wp.px, wp.py, TILE_PX * 1.9);
      grad.addColorStop(0, "rgba(0,0,0,0.95)");
      grad.addColorStop(1, "rgba(0,0,0,0)");
      sctx.fillStyle = grad;
      sctx.beginPath();
      sctx.arc(wp.px, wp.py, TILE_PX * 1.9, 0, Math.PI * 2);
      sctx.fill();
    }

    sctx.restore();

    ctx.save();
    ctx.drawImage(this.shadowCanvas, 0, 0);
    ctx.restore();
  }

  private drawRoomStatsOverlay(ctx: CanvasRenderingContext2D, view: WorldView): void {
    ctx.save();
    for (const r of view.map.rooms) {
      if (r.cleanliness_score === undefined || r.cleanliness_score === null) continue;
      const cx = (r.x + r.width / 2) * TILE_PX;
      const cy = (r.y + 0.7) * TILE_PX;
      const clean = r.cleanliness_score;
      const spd = ((r.work_speed_permille ?? 1000) / 1000).toFixed(2);
      const txt = `${r.name_zh} · 洁净 ${clean >= 0 ? `+${clean}` : clean} · 工速 ×${spd}`;
      const bg =
        (r.work_speed_permille ?? 1000) < 1000
          ? "rgba(127, 29, 29, 0.9)"
          : (r.work_speed_permille ?? 1000) > 1000
            ? "rgba(20, 83, 45, 0.88)"
            : "rgba(30, 41, 59, 0.85)";
      drawNameplate(ctx, cx, cy, txt, bg);
    }
    ctx.restore();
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
  roundRectPath(ctx, cx - w / 2, cy - 8, w, 15, 2);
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
