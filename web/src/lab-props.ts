import { roundRectPath } from "./sprites.js";
import type { GridPos, StationView, WorldView } from "./world-client.js";

function computeBlockedPropTiles(view: WorldView): Set<string> {
  const blocked = new Set<string>();
  const { width, height, tiles } = view.map;

  for (const st of view.stations) {
    for (const p of st.footprint) {
      blocked.add(`${p.x},${p.y}`);
    }
    blocked.add(`${st.entry_pos.x},${st.entry_pos.y}`);
  }

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const t = tiles[y * width + x];
      if (t === "door" || t === "wall" || t === "outdoor") {
        blocked.add(`${x},${y}`);
        if (t === "door") {
          const dirs: ReadonlyArray<[number, number]> = [
            [0, -1],
            [1, 0],
            [0, 1],
            [-1, 0]
          ];
          for (const [dx, dy] of dirs) {
            blocked.add(`${x + dx},${y + dy}`);
          }
        }
      }
    }
  }
  return blocked;
}

function tileFree(blocked: Set<string>, x: number, y: number, w = 1, h = 1): boolean {
  for (let dy = 0; dy < h; dy++) {
    for (let dx = 0; dx < w; dx++) {
      if (blocked.has(`${x + dx},${y + dy}`)) return false;
    }
  }
  return true;
}

export function drawRoomProps(
  ctx: CanvasRenderingContext2D,
  view: WorldView,
  tilePx: number,
  animPhase: number
): void {
  const blocked = computeBlockedPropTiles(view);

  // Also reserve adjacent corridor door approach tiles cleanly
  for (const room of view.map.rooms) {
    const role = room.role_kind || room.room_id;
    const rx = room.x;
    const ry = room.y;
    const rw = room.width;
    const rh = room.height;

    if (role === "materials_room" || role === "cold_storage") {
      // Top-left -80C ULT Freezer (1x1)
      if (tileFree(blocked, rx, ry)) {
        drawUltFreezerProp(ctx, rx * tilePx + 4, ry * tilePx + 4, tilePx - 8, animPhase);
      }
      // Top-right 200L Buffer Carboy (1x1)
      if (tileFree(blocked, rx + rw - 1, ry)) {
        drawBufferTankProp(ctx, (rx + rw - 1) * tilePx + 5, ry * tilePx + 5, tilePx - 10);
      }
      // Bottom-left LN2 Dewar (1x1)
      if (tileFree(blocked, rx, ry + rh - 1)) {
        drawLn2DewarProp(ctx, rx * tilePx + 6, (ry + rh - 1) * tilePx + 6, tilePx - 12);
      }
    } else if (role === "prep_room" || role === "prep_lab") {
      // North-east BSC-II Biosafety Cabinet (2x1) if free, else 1x1 bench centrifuge
      if (rw >= 5 && tileFree(blocked, rx + rw - 2, ry, 2, 1)) {
        drawBiosafetyHoodProp(
          ctx,
          (rx + rw - 2) * tilePx + 3,
          ry * tilePx + 3,
          tilePx * 2 - 6,
          tilePx - 6
        );
      } else if (tileFree(blocked, rx, ry)) {
        drawBenchCentrifugeProp(ctx, rx * tilePx + 6, ry * tilePx + 6, tilePx - 12);
      }
      if (tileFree(blocked, rx, ry + rh - 1)) {
        drawLabStoolProp(ctx, rx * tilePx + 10, (ry + rh - 1) * tilePx + 10, tilePx - 20);
      }
    } else if (role === "chrom_room" || role === "purification_lab") {
      // North-west 4C Mobile Phase bottle rack (1x1)
      if (tileFree(blocked, rx, ry)) {
        drawMobilePhaseRackProp(ctx, rx * tilePx + 4, ry * tilePx + 4, tilePx - 8);
      }
      // North-east Waste Carboy (1x1)
      if (tileFree(blocked, rx + rw - 1, ry)) {
        drawWasteCarboyProp(ctx, (rx + rw - 1) * tilePx + 6, ry * tilePx + 5, tilePx - 12);
      }
    } else if (role === "analytics_room" || role === "analytics_lab") {
      // North-west N2 Gas Generator + CDS Tower
      if (tileFree(blocked, rx, ry)) {
        drawNitrogenTowerProp(ctx, rx * tilePx + 5, ry * tilePx + 4, tilePx - 10, animPhase);
      }
      // South-east ELN Workstation desk
      if (tileFree(blocked, rx + rw - 1, ry + rh - 1)) {
        drawElnDeskProp(ctx, (rx + rw - 1) * tilePx + 4, (ry + rh - 1) * tilePx + 5, tilePx - 8);
      }
    } else if (role === "archive_room") {
      if (tileFree(blocked, rx + rw - 1, ry)) {
        drawElnDeskProp(ctx, (rx + rw - 1) * tilePx + 4, ry * tilePx + 5, tilePx - 8);
      }
      if (tileFree(blocked, rx, ry)) {
        drawLn2DewarProp(ctx, rx * tilePx + 6, ry * tilePx + 6, tilePx - 12);
      }
    } else if (role === "cleaning_room") {
      // South-west Autoclave
      if (tileFree(blocked, rx, ry + rh - 1)) {
        drawAutoclaveProp(ctx, rx * tilePx + 3, (ry + rh - 1) * tilePx + 3, tilePx - 6, animPhase);
      }
      // South-east Milli-Q water skid
      if (tileFree(blocked, rx + rw - 1, ry + rh - 1)) {
        drawMilliQProp(ctx, (rx + rw - 1) * tilePx + 5, (ry + rh - 1) * tilePx + 4, tilePx - 10);
      }
    } else if (role === "cafeteria_room") {
      if (tileFree(blocked, rx, ry)) {
        drawPottedPlantProp(ctx, rx * tilePx + 7, ry * tilePx + 7, tilePx - 14);
      }
      if (tileFree(blocked, rx + rw - 1, ry)) {
        drawWaterCoolerProp(ctx, (rx + rw - 1) * tilePx + 7, ry * tilePx + 5, tilePx - 14);
      }
    } else if (role === "lounge_room") {
      if (tileFree(blocked, rx, ry)) {
        drawBookshelfProp(ctx, rx * tilePx + 4, ry * tilePx + 4, tilePx - 8);
      }
      if (tileFree(blocked, rx + rw - 1, ry)) {
        drawPottedPlantProp(ctx, (rx + rw - 1) * tilePx + 7, ry * tilePx + 7, tilePx - 14);
      }
    } else if (role === "lobby_room") {
      if (tileFree(blocked, rx, ry)) {
        drawPottedPlantProp(ctx, rx * tilePx + 7, ry * tilePx + 7, tilePx - 14);
      }
    } else if (role === "corridor") {
      // Subtle corridor differential pressure badge & workflow chevrons
      const midY = (ry + rh / 2) * tilePx;
      ctx.save();
      ctx.fillStyle = "rgba(15, 23, 32, 0.45)";
      roundRectPath(ctx, (rx + 1) * tilePx, ry * tilePx + 3, 52, 12, 2);
      ctx.fill();
      ctx.fillStyle = "#86efac";
      ctx.font = "bold 8px monospace";
      ctx.fillText("+15 Pa CLEAN", (rx + 1) * tilePx + 4, ry * tilePx + 11.5);

      ctx.fillStyle = "rgba(255, 255, 255, 0.16)";
      ctx.font = "bold 9px monospace";
      ctx.fillText("FLOW >>", (rx + rw - 3) * tilePx + 6, midY + 3);
      ctx.restore();
    }
  }

  // Draw tiny operator stool near each processing station entry if walkable & unoccupied
  for (const st of view.stations) {
    if (!st.kind.includes("prep") && st.kind !== "analytics") continue;
    const sx = st.entry_pos.x * tilePx + tilePx - 12;
    const sy = st.entry_pos.y * tilePx + tilePx - 12;
    drawMiniStoolDot(ctx, sx, sy);
  }
}

function drawUltFreezerProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number,
  animPhase: number
): void {
  ctx.save();
  ctx.fillStyle = "rgba(15,23,32,0.28)";
  roundRectPath(ctx, x + 2, y + 3, s, s, 4);
  ctx.fill();

  ctx.fillStyle = "#d9e2ea";
  ctx.strokeStyle = "#4b5a67";
  ctx.lineWidth = 1.2;
  roundRectPath(ctx, x, y, s, s, 4);
  ctx.fill();
  ctx.stroke();

  // Digital -80C green LED bar
  ctx.fillStyle = "#16202a";
  ctx.fillRect(x + 4, y + 4, s - 8, 7);
  ctx.fillStyle = Math.sin(animPhase * 2) > -0.7 ? "#4ade80" : "#22c55e";
  ctx.font = "bold 6.5px monospace";
  ctx.fillText("-80C", x + 5.5, y + 10);

  // Heavy handle
  ctx.fillStyle = "#64748b";
  ctx.fillRect(x + s - 7, y + 14, 3, s - 19);
  ctx.restore();
}

function drawBufferTankProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  const r = s / 2;
  const cx = x + r;
  const cy = y + r;
  ctx.fillStyle = "rgba(15,23,32,0.26)";
  ctx.beginPath();
  ctx.arc(cx + 2, cy + 3, r, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = "#cbd5e1";
  ctx.strokeStyle = "#475569";
  ctx.lineWidth = 1.3;
  ctx.beginPath();
  ctx.arc(cx, cy, r, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();

  ctx.fillStyle = "#7dd3fc";
  ctx.beginPath();
  ctx.arc(cx, cy, r * 0.56, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = "#1e293b";
  ctx.beginPath();
  ctx.arc(cx, cy, r * 0.2, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawLn2DewarProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  const r = s / 2;
  const cx = x + r;
  const cy = y + r;
  ctx.fillStyle = "#94a3b8";
  ctx.strokeStyle = "#334155";
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.arc(cx, cy, r, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = "#0284c7";
  ctx.beginPath();
  ctx.arc(cx, cy, r * 0.42, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawBiosafetyHoodProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number
): void {
  ctx.save();
  ctx.fillStyle = "rgba(15,23,32,0.28)";
  roundRectPath(ctx, x + 2, y + 3, w, h, 4);
  ctx.fill();

  ctx.fillStyle = "#cbd5e1";
  ctx.strokeStyle = "#475569";
  ctx.lineWidth = 1.2;
  roundRectPath(ctx, x, y, w, h, 4);
  ctx.fill();
  ctx.stroke();

  // Sterile glowing glass deck
  ctx.fillStyle = "#dbeafe";
  roundRectPath(ctx, x + 5, y + 5, w - 10, h - 11, 2);
  ctx.fill();
  ctx.fillStyle = "#38bdf8";
  ctx.fillRect(x + 8, y + 7, w - 16, 2.5);

  ctx.fillStyle = "#1e293b";
  ctx.font = "bold 7px monospace";
  ctx.fillText("BSC-II", x + w * 0.34, y + h - 7);
  ctx.restore();
}

function drawBenchCentrifugeProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#dce4ec";
  ctx.strokeStyle = "#52606c";
  ctx.lineWidth = 1.2;
  roundRectPath(ctx, x, y, s, s, 4);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = "#334155";
  ctx.beginPath();
  ctx.arc(x + s / 2, y + s / 2, s * 0.28, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawMobilePhaseRackProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#64748b";
  roundRectPath(ctx, x, y, s, s, 3);
  ctx.fill();
  const cols = ["#bae6fd", "#fde68a", "#a7f3d0", "#fecdd3"];
  for (let i = 0; i < 4; i++) {
    const bx = x + 4 + (i % 2) * (s * 0.44);
    const by = y + 4 + Math.floor(i / 2) * (s * 0.44);
    ctx.fillStyle = cols[i]!;
    ctx.beginPath();
    ctx.arc(bx + 5, by + 5, 4.5, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = "#1e293b";
    ctx.beginPath();
    ctx.arc(bx + 5, by + 5, 1.8, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.restore();
}

function drawWasteCarboyProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#e2e8f0";
  ctx.strokeStyle = "#b45309";
  ctx.lineWidth = 1.4;
  roundRectPath(ctx, x, y, s, s, 4);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = "#f59e0b";
  ctx.fillRect(x + 4, y + s * 0.48, s - 8, s * 0.36);
  ctx.restore();
}

function drawNitrogenTowerProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number,
  animPhase: number
): void {
  ctx.save();
  ctx.fillStyle = "#475569";
  ctx.strokeStyle = "#1e293b";
  ctx.lineWidth = 1.2;
  roundRectPath(ctx, x, y, s, s, 3);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = Math.sin(animPhase * 3) > 0 ? "#38bdf8" : "#0ea5e9";
  ctx.beginPath();
  ctx.arc(x + s * 0.35, y + s * 0.35, 3, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#e2e8f0";
  ctx.fillRect(x + 4, y + s - 7, s - 8, 3);
  ctx.restore();
}

function drawElnDeskProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#a89f91";
  ctx.strokeStyle = "#57534e";
  ctx.lineWidth = 1.1;
  roundRectPath(ctx, x, y, s, s * 0.72, 2);
  ctx.fill();
  ctx.stroke();

  // Dual dark monitors
  ctx.fillStyle = "#0f172a";
  ctx.fillRect(x + 3, y + 3, s * 0.4, 7);
  ctx.fillRect(x + s * 0.52, y + 3, s * 0.4, 7);
  ctx.fillStyle = "#38bdf8";
  ctx.fillRect(x + 4, y + 5, s * 0.32, 2);
  ctx.fillStyle = "#34d399";
  ctx.fillRect(x + s * 0.56, y + 5, s * 0.32, 2);
  ctx.restore();
}

function drawAutoclaveProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number,
  animPhase: number
): void {
  ctx.save();
  ctx.fillStyle = "#cbd5e1";
  ctx.strokeStyle = "#475569";
  ctx.lineWidth = 1.3;
  roundRectPath(ctx, x, y, s, s, 4);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = "#64748b";
  ctx.beginPath();
  ctx.arc(x + s / 2, y + s / 2, s * 0.3, 0, Math.PI * 2);
  ctx.fill();
  ctx.strokeStyle = "#e2e8f0";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(x + s * 0.3, y + s / 2);
  ctx.lineTo(x + s * 0.7, y + s / 2);
  ctx.stroke();
  ctx.fillStyle = Math.sin(animPhase * 2.5) > 0 ? "#f59e0b" : "#92400e";
  ctx.beginPath();
  ctx.arc(x + 6, y + 6, 2.2, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawMilliQProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#e0f2fe";
  ctx.strokeStyle = "#0369a1";
  ctx.lineWidth = 1.2;
  roundRectPath(ctx, x, y, s, s, 3);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = "#0ea5e9";
  ctx.fillRect(x + 4, y + 4, s - 8, 5);
  ctx.restore();
}

function drawPottedPlantProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  const r = s / 2;
  const cx = x + r;
  const cy = y + r;
  ctx.fillStyle = "#92400e";
  ctx.beginPath();
  ctx.arc(cx, cy, r * 0.78, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#16a34a";
  for (let i = 0; i < 5; i++) {
    const a = (i * Math.PI * 2) / 5;
    ctx.beginPath();
    ctx.arc(cx + Math.cos(a) * r * 0.42, cy + Math.sin(a) * r * 0.42, r * 0.44, 0, Math.PI * 2);
    ctx.fill();
  }
  ctx.fillStyle = "#4ade80";
  ctx.beginPath();
  ctx.arc(cx, cy, r * 0.32, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawWaterCoolerProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#e2e8f0";
  ctx.strokeStyle = "#475569";
  ctx.lineWidth = 1.1;
  roundRectPath(ctx, x, y, s, s, 3);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = "#38bdf8";
  ctx.beginPath();
  ctx.arc(x + s / 2, y + s / 2, s * 0.28, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

function drawBookshelfProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#78350f";
  ctx.strokeStyle = "#451a03";
  ctx.lineWidth = 1.2;
  roundRectPath(ctx, x, y, s, s * 0.75, 2);
  ctx.fill();
  ctx.stroke();
  const spineColors = ["#60a5fa", "#f59e0b", "#34d399", "#f472b6"];
  for (let i = 0; i < 4; i++) {
    ctx.fillStyle = spineColors[i]!;
    ctx.fillRect(x + 3 + i * ((s - 6) / 4), y + 3, 4, s * 0.52);
  }
  ctx.restore();
}

function drawLabStoolProp(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  s: number
): void {
  ctx.save();
  ctx.fillStyle = "#334155";
  ctx.strokeStyle = "#94a3b8";
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.arc(x + s / 2, y + s / 2, s * 0.45, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.restore();
}

function drawMiniStoolDot(ctx: CanvasRenderingContext2D, cx: number, cy: number): void {
  ctx.save();
  ctx.fillStyle = "rgba(51, 65, 85, 0.5)";
  ctx.strokeStyle = "rgba(148, 163, 184, 0.55)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.arc(cx, cy, 4.5, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.restore();
}
