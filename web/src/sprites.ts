import type { Orientation, StationView, ToolView, WorkerView } from "./world-client.js";

export type Facing = Orientation;

export function roundRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const rad = Math.min(r, w / 2, h / 2);
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.arcTo(x + w, y, x + w, y + h, rad);
  ctx.arcTo(x + w, y + h, x, y + h, rad);
  ctx.arcTo(x, y + h, x, y, rad);
  ctx.arcTo(x, y, x + w, y, rad);
  ctx.closePath();
}

export function drawBevelWallTile(
  ctx: CanvasRenderingContext2D,
  px: number,
  py: number,
  size: number,
  wallBelow: boolean
): void {
  ctx.fillStyle = "#8d9aa4";
  ctx.fillRect(px, py, size, size);

  ctx.fillStyle = "#acb7c0";
  ctx.fillRect(px, py, size, 3);
  ctx.fillRect(px, py, 3, size);

  ctx.fillStyle = "#6c7983";
  ctx.fillRect(px + size - 3, py, 3, size);

  const skirtH = wallBelow ? 4 : Math.max(8, Math.round(size * 0.24));
  ctx.fillStyle = wallBelow ? "#74818c" : "#56636e";
  ctx.fillRect(px, py + size - skirtH, size, skirtH);

  ctx.strokeStyle = "#46525c";
  ctx.lineWidth = 1;
  ctx.strokeRect(px + 0.5, py + 0.5, size - 1, size - 1);
}

export function drawSlidingDoorTile(
  ctx: CanvasRenderingContext2D,
  px: number,
  py: number,
  size: number,
  horizontalWall: boolean,
  openRatio = 0
): void {
  // Recessed threshold floor + stainless sensor plate
  ctx.fillStyle = "#95a3ad";
  ctx.fillRect(px, py, size, size);
  ctx.strokeStyle = "rgba(30, 41, 59, 0.28)";
  ctx.strokeRect(px + 0.5, py + 0.5, size - 1, size - 1);

  const clamped = Math.max(0, Math.min(1, openRatio));

  if (horizontalWall) {
    // Threshold rail
    ctx.fillStyle = "#64748b";
    ctx.fillRect(px + 4, py + size * 0.46, size - 8, 3);

    // Side jambs
    ctx.fillStyle = "#4b5863";
    ctx.fillRect(px, py + 4, 5, size - 8);
    ctx.fillRect(px + size - 5, py + 4, 5, size - 8);

    // Dual sliding glass leaves
    const fullSpan = size - 10;
    const leafW = Math.max(3, (fullSpan / 2) * (1 - clamped * 0.78));
    ctx.fillStyle = "rgba(213, 234, 246, 0.78)";
    ctx.fillRect(px + 5, py + size * 0.32, leafW, size * 0.36);
    ctx.fillRect(px + size - 5 - leafW, py + size * 0.32, leafW, size * 0.36);

    ctx.strokeStyle = "#5b7487";
    ctx.lineWidth = 1.1;
    ctx.strokeRect(px + 5.5, py + size * 0.32, leafW, size * 0.36);
    ctx.strokeRect(px + size - 5.5 - leafW, py + size * 0.32, leafW, size * 0.36);

    // Proximity sensor LED
    ctx.fillStyle = clamped > 0.2 ? "#4ade80" : "#38bdf8";
    ctx.fillRect(px + size / 2 - 2, py + 2, 4, 2.5);
  } else {
    ctx.fillStyle = "#64748b";
    ctx.fillRect(px + size * 0.46, py + 4, 3, size - 8);

    ctx.fillStyle = "#4b5863";
    ctx.fillRect(px + 4, py, size - 8, 5);
    ctx.fillRect(px + 4, py + size - 5, size - 8, 5);

    const fullSpan = size - 10;
    const leafH = Math.max(3, (fullSpan / 2) * (1 - clamped * 0.78));
    ctx.fillStyle = "rgba(213, 234, 246, 0.78)";
    ctx.fillRect(px + size * 0.32, py + 5, size * 0.36, leafH);
    ctx.fillRect(px + size * 0.32, py + size - 5 - leafH, size * 0.36, leafH);

    ctx.strokeStyle = "#5b7487";
    ctx.lineWidth = 1.1;
    ctx.strokeRect(px + size * 0.32, py + 5.5, size * 0.36, leafH);
    ctx.strokeRect(px + size * 0.32, py + size - 5.5 - leafH, size * 0.36, leafH);

    ctx.fillStyle = clamped > 0.2 ? "#4ade80" : "#38bdf8";
    ctx.fillRect(px + 2, py + size / 2 - 2, 2.5, 4);
  }
}

export function drawStationSprite(
  ctx: CanvasRenderingContext2D,
  st: StationView,
  bx: number,
  by: number,
  bw: number,
  bh: number,
  isSelected: boolean,
  isKindHighlighted: boolean,
  shelfRatio: number,
  tools: ToolView[],
  animPhase: number
): void {
  ctx.save();
  if (st.availability === "standby") {
    ctx.globalAlpha = 0.84;
  }

  ctx.fillStyle = "rgba(15, 23, 32, 0.28)";
  roundRectPath(ctx, bx + 2, by + 5, bw, bh, 7);
  ctx.fill();

  const frontLip = Math.max(6, Math.round(bh * 0.14));
  const chassisFill = st.faulted
    ? "#5b3b3d"
    : st.availability === "draining"
      ? "#8e969e"
      : st.kind === "cafeteria" || st.kind === "lounge"
        ? "#d9d2c5"
        : "#cfd8df";
  const frontFill = st.faulted
    ? "#422728"
    : st.availability === "draining"
      ? "#636c74"
      : st.kind === "cafeteria" || st.kind === "lounge"
        ? "#8f8370"
        : "#7b8994";

  ctx.fillStyle = frontFill;
  roundRectPath(ctx, bx, by, bw, bh, 6);
  ctx.fill();

  ctx.fillStyle = chassisFill;
  roundRectPath(ctx, bx + 1, by + 1, bw - 2, bh - frontLip, 5);
  ctx.fill();

  ctx.strokeStyle = isSelected
    ? "#facc15"
    : isKindHighlighted
      ? "#38bdf8"
      : "#56636e";
  ctx.lineWidth = isSelected ? 2.6 : isKindHighlighted ? 2.0 : 1.3;
  if (st.availability === "draining") {
    ctx.setLineDash([5, 3]);
  }
  roundRectPath(ctx, bx, by, bw, bh, 6);
  ctx.stroke();
  ctx.setLineDash([]);

  const innerX = bx + 6;
  const innerY = by + 6;
  const innerW = bw - 12;
  const innerH = bh - frontLip - 10;
  const activeRun =
    st.slot_kind === "manual_loading" || st.slot_kind === "auto_running";

  switch (st.kind) {
    case "storage":
      drawStorageInterior(ctx, innerX, innerY, innerW, innerH, shelfRatio);
      break;
    case "buffer_prep":
      drawBufferPrepInterior(ctx, innerX, innerY, innerW, innerH, activeRun, animPhase);
      break;
    case "prep":
      drawPrepInterior(
        ctx,
        innerX,
        innerY,
        innerW,
        innerH,
        st.slot_kind === "manual_loading",
        activeRun,
        animPhase
      );
      break;
    case "centrifuge":
      drawCentrifugeInterior(ctx, innerX, innerY, innerW, innerH, activeRun, animPhase);
      break;
    case "chromatography":
      drawChromInterior(ctx, innerX, innerY, innerW, innerH, activeRun, animPhase);
      break;
    case "tff":
      drawTffInterior(ctx, innerX, innerY, innerW, innerH, activeRun, animPhase);
      break;
    case "analytics":
      drawAnalyticsInterior(ctx, innerX, innerY, innerW, innerH, activeRun, animPhase);
      break;
    case "archive":
      drawArchiveInterior(ctx, innerX, innerY, innerW, innerH, st.archived_count);
      break;
    case "tool_dock":
      drawCleaningDockInterior(ctx, innerX, innerY, innerW, innerH, tools);
      break;
    case "campus_gate":
      drawCampusGateInterior(ctx, innerX, innerY, innerW, innerH, animPhase);
      break;
    case "timeclock":
      drawTimeclockInterior(ctx, innerX, innerY, innerW, innerH, st.facility_occupants.length > 0, animPhase);
      break;
    case "cafeteria":
      drawCafeteriaInterior(ctx, innerX, innerY, innerW, innerH, st.facility_occupants.length > 0, animPhase);
      break;
    case "lounge":
      drawLoungeInterior(ctx, innerX, innerY, innerW, innerH, st.facility_occupants.length > 0, animPhase);
      break;
    case "restroom":
      drawRestroomInterior(ctx, innerX, innerY, innerW, innerH, st.facility_occupants.length);
      break;
  }

  // Dirty RimWorld-style bio-residue speckles & foam when dirty or cleaning
  if (st.cleanliness_kind === "dirty" || st.cleanliness_kind === "waiting_tool_return") {
    ctx.fillStyle = "rgba(120, 78, 32, 0.44)";
    ctx.beginPath();
    ctx.arc(bx + bw * 0.28, by + bh * 0.42, 6, 0, Math.PI * 2);
    ctx.arc(bx + bw * 0.65, by + bh * 0.56, 4.5, 0, Math.PI * 2);
    ctx.arc(bx + bw * 0.48, by + bh * 0.3, 3.5, 0, Math.PI * 2);
    ctx.fill();
  } else if (st.cleanliness_kind === "cleaning_in_progress") {
    // Animated RimWorld soap suds particles
    ctx.fillStyle = "rgba(224, 242, 254, 0.85)";
    for (let i = 0; i < 4; i++) {
      const ox = bx + bw * (0.25 + i * 0.16) + Math.sin(animPhase * 4 + i) * 3;
      const oy = by + bh * 0.4 + Math.cos(animPhase * 3 + i * 2) * 3;
      ctx.beginPath();
      ctx.arc(ox, oy, 2.8 + (i % 2), 0, Math.PI * 2);
      ctx.fill();
    }
  }

  if (isProcessingKind(st.kind)) {
    drawFactorioLamp(ctx, bx + 11, by + 11, st);
    drawFactorioOutputHopper(ctx, bx + bw - 20, by + bh - frontLip - 20, st);
  }

  if (st.availability === "standby" || st.availability === "draining") {
    const tag = st.availability === "standby" ? "备用" : "停接";
    ctx.fillStyle = "rgba(30, 41, 59, 0.88)";
    roundRectPath(ctx, bx + bw - 34, by - 14, 32, 15, 2);
    ctx.fill();
    ctx.fillStyle = st.availability === "standby" ? "#cbd5e1" : "#fbbf24";
    ctx.font = "bold 9.5px sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(tag, bx + bw - 18, by - 3.5);
    ctx.textAlign = "left";
  }

  ctx.globalAlpha = 1;
  drawNameplate(ctx, bx + bw / 2, by + bh + 12, st.name_zh, isSelected ? "#0369a1" : "#3a4854");

  ctx.restore();
}

function isProcessingKind(k: StationView["kind"]): boolean {
  return (
    k === "buffer_prep" ||
    k === "prep" ||
    k === "centrifuge" ||
    k === "chromatography" ||
    k === "tff" ||
    k === "analytics"
  );
}

function drawStorageInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  shelfRatio: number
): void {
  ctx.fillStyle = "#52606c";
  roundRectPath(ctx, x, y, w, h, 3);
  ctx.fill();

  const colors = ["#d99b52", "#8ec5d6", "#e6c47a", "#78b59a", "#8ec5d6", "#e6c47a", "#d99b52", "#78b59a"];
  const cols = 4;
  const rows = 2;
  const gap = 4;
  const cellW = (w - gap * (cols + 1)) / cols;
  const cellH = (h - gap * (rows + 1)) / rows;
  const litBoxes = Math.max(0, Math.min(8, Math.round(shelfRatio * 8)));

  let idx = 0;
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const cx = x + gap + c * (cellW + gap);
      const cy = y + gap + r * (cellH + gap);
      const hasStock = idx < litBoxes;
      ctx.fillStyle = hasStock ? colors[idx % colors.length]! : "#3e4a54";
      roundRectPath(ctx, cx, cy, cellW, cellH, 2);
      ctx.fill();
      if (hasStock) {
        ctx.fillStyle = "rgba(255,255,255,0.22)";
        ctx.fillRect(cx + 2, cy + 2, cellW - 4, 3);
      }
      idx++;
    }
  }
}

function drawBufferPrepInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  active: boolean,
  animPhase: number
): void {
  // Laminar flow stainless sash + pH meter
  ctx.fillStyle = "#e0f2fe";
  roundRectPath(ctx, x + 2, y + 2, w * 0.56, h - 4, 3);
  ctx.fill();
  ctx.strokeStyle = "#7dd3fc";
  ctx.lineWidth = 1;
  ctx.stroke();

  // Magnetic stirrer plate & spinning stir bar
  const sx = x + w * 0.3;
  const sy = y + h * 0.54;
  ctx.fillStyle = active ? "#bae6fd" : "#cbd5e1";
  ctx.beginPath();
  ctx.arc(sx, sy, Math.min(w, h) * 0.25, 0, Math.PI * 2);
  ctx.fill();

  const ang = active ? animPhase * 8 : 0.4;
  ctx.strokeStyle = "#0369a1";
  ctx.lineWidth = 2.2;
  ctx.beginPath();
  ctx.moveTo(sx - Math.cos(ang) * 5, sy - Math.sin(ang) * 5);
  ctx.lineTo(sx + Math.cos(ang) * 5, sy + Math.sin(ang) * 5);
  ctx.stroke();

  // Buffer salt flasks on right
  ctx.fillStyle = "#202b36";
  roundRectPath(ctx, x + w * 0.64, y + 3, w * 0.33, h * 0.44, 2);
  ctx.fill();
  ctx.fillStyle = "#4ade80";
  ctx.font = "bold 7px monospace";
  ctx.fillText("pH7.4", x + w * 0.66, y + h * 0.32);

  ctx.fillStyle = "#f59e0b";
  ctx.beginPath();
  ctx.arc(x + w * 0.74, y + h * 0.72, 4.5, 0, Math.PI * 2);
  ctx.fill();
  ctx.fillStyle = "#38bdf8";
  ctx.beginPath();
  ctx.arc(x + w * 0.88, y + h * 0.72, 4.5, 0, Math.PI * 2);
  ctx.fill();
}

function drawPrepInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  manualLoading: boolean,
  active: boolean,
  animPhase: number
): void {
  const matW = w * 0.46;
  ctx.fillStyle = "#eef4f7";
  roundRectPath(ctx, x + 2, y + 2, matW, h - 4, 3);
  ctx.fill();
  ctx.strokeStyle = "#b9c7d1";
  ctx.lineWidth = 1;
  ctx.stroke();

  const dishX = x + 2 + matW * 0.5;
  const dishY = y + h * 0.5;
  const dishR = Math.min(matW, h) * 0.28;
  ctx.fillStyle = active ? "#bbf7d0" : "#dbe7ee";
  ctx.beginPath();
  ctx.arc(dishX, dishY, dishR, 0, Math.PI * 2);
  ctx.fill();
  ctx.strokeStyle = "#7c94a6";
  ctx.stroke();

  // Oscillating pipette during manual loading
  const pipShift = manualLoading ? Math.sin(animPhase * 6) * 4 : 0;
  ctx.strokeStyle = "#334155";
  ctx.lineWidth = 2.6;
  ctx.beginPath();
  ctx.moveTo(x + matW + 10 + pipShift, y + 6);
  ctx.lineTo(x + matW + 4 + pipShift * 0.4, y + h - 8);
  ctx.stroke();

  const rackX = x + w * 0.68;
  const rackW = w * 0.28;
  ctx.fillStyle = "#485866";
  roundRectPath(ctx, rackX, y + 4, rackW, h * 0.54, 3);
  ctx.fill();

  const tubeColors = ["#38bdf8", "#f59e0b", "#34d399"];
  const tubeW = Math.max(3, (rackW - 8) / 3);
  for (let i = 0; i < 3; i++) {
    ctx.fillStyle = tubeColors[i]!;
    ctx.fillRect(rackX + 3 + i * (tubeW + 1.5), y + 6, tubeW - 1, h * 0.42);
  }
}

function drawCentrifugeInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  active: boolean,
  animPhase: number
): void {
  // Large circular cryo-centrifuge rotor bay
  const cx = x + w * 0.4;
  const cy = y + h * 0.5;
  const r = Math.min(w * 0.34, h * 0.45);

  ctx.fillStyle = "#334155";
  ctx.beginPath();
  ctx.arc(cx, cy, r + 2, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = active ? "#1e3a5f" : "#475569";
  ctx.beginPath();
  ctx.arc(cx, cy, r - 1, 0, Math.PI * 2);
  ctx.fill();

  const spin = active ? animPhase * 9 : 0;
  for (let i = 0; i < 6; i++) {
    const a = spin + (i * Math.PI) / 3;
    const bx = cx + Math.cos(a) * (r * 0.56);
    const by = cy + Math.sin(a) * (r * 0.56);
    ctx.fillStyle = i % 2 === 0 ? "#38bdf8" : "#e2e8f0";
    ctx.beginPath();
    ctx.arc(bx, by, 2.7, 0, Math.PI * 2);
    ctx.fill();
  }

  // Right RPM control screen
  ctx.fillStyle = "#17212b";
  roundRectPath(ctx, x + w * 0.72, y + 4, w * 0.24, h * 0.48, 2);
  ctx.fill();
  ctx.fillStyle = active ? "#4ade80" : "#94a3b8";
  ctx.font = "bold 7px monospace";
  ctx.fillText(active ? "12k" : "0k", x + w * 0.74, y + h * 0.34);
}

function drawChromInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  active: boolean,
  animPhase: number
): void {
  const monW = w * 0.34;
  ctx.fillStyle = "#202b36";
  roundRectPath(ctx, x + 2, y + 2, monW, h * 0.62, 3);
  ctx.fill();

  ctx.strokeStyle = active ? "#34d399" : "#38bdf8";
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  const plotY = y + h * 0.44;
  ctx.moveTo(x + 5, plotY);
  const peakShift = active ? Math.sin(animPhase * 3) * 3.5 : 0;
  ctx.bezierCurveTo(
    x + monW * 0.35,
    plotY,
    x + monW * 0.45,
    y + 7 + peakShift,
    x + monW * 0.62,
    y + 8 + peakShift
  );
  ctx.bezierCurveTo(
    x + monW * 0.78,
    y + 9 + peakShift,
    x + monW * 0.8,
    plotY,
    x + monW - 3,
    plotY
  );
  ctx.stroke();

  // Twin spinning peristaltic pumps under screen
  for (let i = 0; i < 2; i++) {
    const px = x + 10 + i * 14;
    const py = y + h * 0.8;
    ctx.fillStyle = "#334155";
    ctx.beginPath();
    ctx.arc(px, py, 5, 0, Math.PI * 2);
    ctx.fill();
    const rot = active ? animPhase * 5 + i : 0;
    ctx.strokeStyle = active ? "#4ade80" : "#94a3b8";
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.moveTo(px - Math.cos(rot) * 3.5, py - Math.sin(rot) * 3.5);
    ctx.lineTo(px + Math.cos(rot) * 3.5, py + Math.sin(rot) * 3.5);
    ctx.stroke();
  }

  // Glowing flow line connecting pumps to columns
  ctx.strokeStyle = active ? "#38bdf8" : "#64748b";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.moveTo(x + monW, y + h * 0.75);
  ctx.lineTo(x + monW + 8, y + h * 0.25);
  ctx.stroke();

  // 3 vertical glass columns with migrating protein elution band
  const colsX = x + monW + 8;
  const colsW = w - monW - 12;
  const colW = Math.max(7, (colsW - 10) / 3);
  for (let i = 0; i < 3; i++) {
    const cx = colsX + i * (colW + 5);
    ctx.fillStyle = "#5d7182";
    roundRectPath(ctx, cx, y + 2, colW, h - 4, 2);
    ctx.fill();

    ctx.fillStyle = "#e6f2f8";
    ctx.fillRect(cx + 2, y + 7, colW - 4, h - 14);

    ctx.fillStyle = active ? "#38bdf8" : "#6ea8be";
    const fillH = Math.round((h - 16) * (0.52 + 0.1 * i));
    ctx.fillRect(cx + 2, y + h - 7 - fillH, colW - 4, fillH);

    if (active && i === 1) {
      const bandT = (animPhase * 0.45) % 1;
      const bandY = y + 8 + bandT * (h - 20);
      ctx.fillStyle = "#f472b6";
      ctx.fillRect(cx + 2, bandY, colW - 4, 4);
    }
  }
}

function drawTffInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  active: boolean,
  animPhase: number
): void {
  // Left stainless recirculation reservoir & permeate vessel
  ctx.fillStyle = "#334155";
  roundRectPath(ctx, x + 3, y + 4, w * 0.26, h - 8, 3);
  ctx.fill();
  ctx.fillStyle = active ? "#38bdf8" : "#64748b";
  ctx.fillRect(x + 5, y + h * 0.38, w * 0.26 - 4, h * 0.45);

  // Recirculation loop arrows + hollow fiber membrane cassette in center
  ctx.strokeStyle = active ? "#38bdf8" : "#64748b";
  ctx.lineWidth = 2;
  ctx.strokeRect(x + w * 0.32, y + 7, w * 0.42, h - 14);

  // Hollow fiber / flat-sheet cassette block
  ctx.fillStyle = "#60a5fa";
  ctx.strokeStyle = "#1e3a8a";
  ctx.lineWidth = 1.2;
  roundRectPath(ctx, x + w * 0.36, y + 4, w * 0.28, h - 8, 2);
  ctx.fill();
  ctx.stroke();

  if (active) {
    const pulseX = x + w * 0.32 + ((animPhase * 32) % (w * 0.42));
    ctx.fillStyle = "#fde047";
    ctx.beginPath();
    ctx.arc(pulseX, y + 7, 2.4, 0, Math.PI * 2);
    ctx.fill();
  }

  // Right twin pressure gauges (Feed / Retentate)
  for (let i = 0; i < 2; i++) {
    const gx = x + w * 0.85;
    const gy = y + 11 + i * 16;
    ctx.fillStyle = "#f8fafc";
    ctx.strokeStyle = "#334155";
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.arc(gx, gy, 5.5, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    const ang = active ? -0.4 + Math.sin(animPhase * 3 + i) * 0.3 : -1.2;
    ctx.strokeStyle = "#dc2626";
    ctx.beginPath();
    ctx.moveTo(gx, gy);
    ctx.lineTo(gx + Math.cos(ang) * 4, gy + Math.sin(ang) * 4);
    ctx.stroke();
  }
}

function drawAnalyticsInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  active: boolean,
  animPhase: number
): void {
  const scrW = w * 0.42;
  ctx.fillStyle = "#1d2731";
  roundRectPath(ctx, x + 2, y + 2, scrW, h * 0.66, 3);
  ctx.fill();

  ctx.strokeStyle = active ? "#38bdf8" : "#64748b";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  const base = y + h * 0.44;
  for (let s = 0; s <= 10; s++) {
    const sx = x + 4 + (s / 10) * (scrW - 8);
    const wave =
      s === 4 || s === 7
        ? -Math.max(4, h * 0.24) + (active ? Math.sin(animPhase * 4 + s) * 2.5 : 0)
        : 0;
    if (s === 0) ctx.moveTo(sx, base + wave);
    else ctx.lineTo(sx, base + wave);
  }
  ctx.stroke();

  ctx.fillStyle = "#51616e";
  for (let i = 0; i < 5; i++) {
    ctx.fillRect(x + 5 + i * 6, y + h * 0.78, 3, 5);
  }

  const trayX = x + scrW + 8;
  const trayW = w - scrW - 10;
  ctx.fillStyle = "#aebbc5";
  roundRectPath(ctx, trayX, y + 2, trayW, h - 4, 3);
  ctx.fill();

  for (let r = 0; r < 2; r++) {
    for (let c = 0; c < 4; c++) {
      const vx = trayX + 6 + c * ((trayW - 12) / 3.4);
      const vy = y + 9 + r * ((h - 18) / 1.4);
      ctx.fillStyle = active && r === 0 && c === 1 ? "#ec4899" : "#64748b";
      ctx.beginPath();
      ctx.arc(vx, vy, 2.8, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  // Robotic autosampler needle bar moving across tray when active
  if (active) {
    const armX = trayX + 6 + ((Math.sin(animPhase * 2) + 1) / 2) * (trayW - 12);
    ctx.strokeStyle = "#0f172a";
    ctx.lineWidth = 1.8;
    ctx.beginPath();
    ctx.moveTo(armX, y + 2);
    ctx.lineTo(armX, y + h - 4);
    ctx.stroke();
  }
}

function drawArchiveInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  archivedCount: number
): void {
  ctx.fillStyle = "#4c5964";
  roundRectPath(ctx, x, y, w, h, 3);
  ctx.fill();

  const palette = ["#5ea8d4", "#d97896", "#64b6ac", "#e0b354", "#5ea8d4", "#64b6ac", "#d97896", "#e0b354"];
  const cols = 4;
  const rows = 2;
  const gap = 4;
  const cellW = (w - gap * (cols + 1)) / cols;
  const cellH = (h - gap * (rows + 1)) / rows;

  let idx = 0;
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const cx = x + gap + c * (cellW + gap);
      const cy = y + gap + r * (cellH + gap);
      const filled = idx < archivedCount;
      ctx.fillStyle = filled ? palette[idx % palette.length]! : "#63727f";
      ctx.globalAlpha = filled ? 1 : 0.45;
      roundRectPath(ctx, cx, cy, cellW, cellH, 2);
      ctx.fill();
      ctx.globalAlpha = 1;
      idx++;
    }
  }
}

function drawCleaningDockInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  tools: ToolView[]
): void {
  const sinkW = w * 0.34;
  const sinkH = h * 0.68;
  for (let i = 0; i < 2; i++) {
    const sx = x + 6 + i * (sinkW + 8);
    const sy = y + h * 0.22;
    ctx.fillStyle = "#4b5a66";
    roundRectPath(ctx, sx, sy, sinkW, sinkH, 4);
    ctx.fill();
    ctx.fillStyle = "#323f49";
    roundRectPath(ctx, sx + 3, sy + 3, sinkW - 6, sinkH - 6, 3);
    ctx.fill();

    ctx.strokeStyle = "#f1f5f9";
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.arc(sx + sinkW / 2, sy - 1, 5, Math.PI, 0);
    ctx.stroke();
  }

  const toolX = x + w * 0.81;
  const toolY = y + h * 0.28;
  const dockedTool = tools.find((t) => t.state_kind === "docked");
  if (dockedTool) {
    ctx.fillStyle = dockedTool.accepting_reservations ? "#22c55e" : "#94a3b8";
    roundRectPath(ctx, toolX, toolY, 13, 18, 3);
    ctx.fill();
    ctx.fillStyle = "#dcfce7";
    ctx.fillRect(toolX + 3, toolY - 3, 7, 4);
  } else {
    ctx.strokeStyle = "#94a3b8";
    ctx.setLineDash([3, 2]);
    roundRectPath(ctx, toolX, toolY, 13, 18, 3);
    ctx.stroke();
    ctx.setLineDash([]);
  }
}

function drawCampusGateInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  animPhase: number
): void {
  ctx.fillStyle = "#1f2937";
  roundRectPath(ctx, x, y, w, h, 2);
  ctx.fill();
  ctx.fillStyle = "#38bdf8";
  ctx.fillRect(x + 4, y + h * 0.35, w - 8, 3);
  ctx.fillStyle = Math.sin(animPhase * 2) > 0 ? "#4ade80" : "#0284c7";
  ctx.beginPath();
  ctx.arc(x + w - 7, y + h / 2, 2.5, 0, Math.PI * 2);
  ctx.fill();
}

function drawTimeclockInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  occupied: boolean,
  animPhase: number
): void {
  ctx.fillStyle = "#16202a";
  roundRectPath(ctx, x, y, w, h, 2);
  ctx.fill();
  ctx.fillStyle = occupied ? "#4ade80" : Math.sin(animPhase * 2) > 0 ? "#38bdf8" : "#0284c7";
  ctx.fillRect(x + 3, y + 3, Math.max(4, w - 6), Math.max(4, h * 0.45));
}

function drawCafeteriaInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  occupied: boolean,
  animPhase: number
): void {
  // Warm serving counter + meal trays
  ctx.fillStyle = "#78716c";
  roundRectPath(ctx, x, y, w, h, 3);
  ctx.fill();

  const trayCols = ["#fef08a", "#fdba74", "#86efac"];
  const trayW = Math.max(10, (w - 16) / 3);
  for (let i = 0; i < 3; i++) {
    const tx = x + 4 + i * (trayW + 4);
    ctx.fillStyle = "#e7e5e4";
    roundRectPath(ctx, tx, y + 4, trayW, h - 8, 2);
    ctx.fill();
    ctx.fillStyle = trayCols[i]!;
    ctx.beginPath();
    ctx.arc(tx + trayW / 2, y + h / 2, Math.min(trayW, h) * 0.25, 0, Math.PI * 2);
    ctx.fill();
  }

  if (occupied && Math.sin(animPhase * 4) > 0) {
    ctx.fillStyle = "rgba(255,255,255,0.4)";
    ctx.beginPath();
    ctx.arc(x + w * 0.5, y + 4, 3, 0, Math.PI * 2);
    ctx.fill();
  }
}

function drawLoungeInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  occupied: boolean,
  animPhase: number
): void {
  // Upholstered sofa + espresso bar
  ctx.fillStyle = "#334155";
  roundRectPath(ctx, x + 2, y + 2, w * 0.56, h - 4, 4);
  ctx.fill();
  ctx.fillStyle = "#475569";
  ctx.fillRect(x + 6, y + 6, w * 0.56 - 8, h - 12);

  // Espresso bar
  ctx.fillStyle = "#1c1917";
  roundRectPath(ctx, x + w * 0.65, y + 3, w * 0.32, h - 6, 3);
  ctx.fill();
  ctx.fillStyle = occupied && Math.sin(animPhase * 4) > 0 ? "#f59e0b" : "#b45309";
  ctx.beginPath();
  ctx.arc(x + w * 0.81, y + h * 0.35, 3.5, 0, Math.PI * 2);
  ctx.fill();
}

function drawRestroomInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  occupants: number
): void {
  const stallW = (w - 6) / 2;
  for (let i = 0; i < 2; i++) {
    const sx = x + 2 + i * (stallW + 2);
    const inUse = i < occupants;
    ctx.fillStyle = "#94a3b8";
    roundRectPath(ctx, sx, y + 2, stallW, h - 4, 2);
    ctx.fill();
    ctx.fillStyle = "#f8fafc";
    ctx.beginPath();
    ctx.arc(sx + stallW / 2, y + h * 0.55, Math.min(stallW, h) * 0.24, 0, Math.PI * 2);
    ctx.fill();

    // Red (Occupied) / Green (Vacant) LED
    ctx.fillStyle = inUse ? "#ef4444" : "#22c55e";
    ctx.fillRect(sx + stallW / 2 - 3, y + 4, 6, 3);
  }
}

function drawFactorioLamp(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  st: StationView
): void {
  let color = "#64748b";
  let glow = "rgba(100, 116, 139, 0.25)";
  if (st.faulted) {
    color = "#ef4444";
    glow = "rgba(239, 68, 68, 0.55)";
  } else if (st.availability !== "active") {
    color = "#64748b";
    glow = "rgba(100, 116, 139, 0.2)";
  } else if (
    st.slot_kind === "manual_loading" ||
    st.slot_kind === "auto_running" ||
    st.cleanliness_kind === "cleaning_in_progress"
  ) {
    color = "#22c55e";
    glow = "rgba(34, 197, 94, 0.55)";
  } else if (
    st.slot_kind === "output_ready" ||
    st.cleanliness_kind === "dirty" ||
    st.cleanliness_kind === "waiting_tool_return"
  ) {
    color = "#f59e0b";
    glow = "rgba(245, 158, 11, 0.55)";
  } else if (st.reserved_by) {
    color = "#38bdf8";
    glow = "rgba(56, 189, 248, 0.55)";
  }

  ctx.save();
  ctx.fillStyle = glow;
  ctx.beginPath();
  ctx.arc(cx, cy, 7.5, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = color;
  ctx.strokeStyle = "#0f172a";
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.arc(cx, cy, 4.3, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();
  ctx.restore();
}

function drawFactorioOutputHopper(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  st: StationView
): void {
  const full = st.slot_kind === "output_ready";
  ctx.save();
  ctx.fillStyle = full ? "#f59e0b" : "#25323e";
  ctx.strokeStyle = full ? "#fef08a" : "#475569";
  ctx.lineWidth = 1.3;
  roundRectPath(ctx, x, y, 16, 14, 2);
  ctx.fill();
  ctx.stroke();

  ctx.fillStyle = full ? "#1c1917" : "#94a3b8";
  ctx.font = "bold 8px monospace";
  ctx.textAlign = "center";
  ctx.fillText(full ? "1/1" : "0/1", x + 8, y + 10);
  ctx.textAlign = "left";
  ctx.restore();
}

function workerColors(w: WorkerView): { badge: string; hair: string } {
  if (w.id.includes("lin") || w.id.endsWith("-1")) return { badge: "#0ea5e9", hair: "#1e293b" };
  if (w.id.includes("zhou") || w.id.includes("xu") || w.id.endsWith("-2")) {
    return { badge: "#f59e0b", hair: "#78350f" };
  }
  if (w.id.includes("shen") || w.id.endsWith("-4")) return { badge: "#8b5cf6", hair: "#312e81" };
  if (w.id.includes("su") || w.id.endsWith("-5")) return { badge: "#ec4899", hair: "#4c1d32" };
  return { badge: "#10b981", hair: "#334155" };
}

export function drawWorkerPawn(
  ctx: CanvasRenderingContext2D,
  w: WorkerView,
  cx: number,
  cy: number,
  facing: Facing,
  isSelected: boolean,
  animPhase: number,
  bobOffset: number
): void {
  if (w.attendance === "off_site") {
    // Draw subtle dimmed off-site badge near gate if selected, otherwise keep campus clear
    if (!isSelected) return;
    ctx.save();
    ctx.globalAlpha = 0.45;
  } else {
    ctx.save();
  }

  const py = cy + bobOffset;

  ctx.fillStyle = "rgba(15, 23, 32, 0.34)";
  ctx.beginPath();
  ctx.ellipse(cx, cy + 12, 11, 5, 0, 0, Math.PI * 2);
  ctx.fill();

  if (isSelected) {
    ctx.strokeStyle = "#fde047";
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.arc(cx, cy + 2, 16, 0, Math.PI * 2);
    ctx.stroke();
  }

  const { badge, hair } = workerColors(w);
  const workingShift =
    w.step_kind === "performing_manual_stage" || w.step_kind === "performing_clean"
      ? Math.sin(animPhase * 8) * 1.4
      : 0;

  // White lab coat torso
  ctx.fillStyle = w.active ? "#f8fafc" : "#cbd5e1";
  ctx.strokeStyle = "#1e293b";
  ctx.lineWidth = 1.5;
  const torsoW = facing === "east" || facing === "west" ? 15 : 19;
  roundRectPath(ctx, cx - torsoW / 2, py - 1 + workingShift * 0.4, torsoW, 14, 5);
  ctx.fill();
  ctx.stroke();

  if (facing === "south") {
    ctx.fillStyle = badge;
    ctx.beginPath();
    ctx.moveTo(cx - 3.5, py);
    ctx.lineTo(cx + 3.5, py);
    ctx.lineTo(cx, py + 7);
    ctx.closePath();
    ctx.fill();
  } else if (facing === "north") {
    // Coat back seam & belt strap
    ctx.strokeStyle = "#94a3b8";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(cx, py + 2);
    ctx.lineTo(cx, py + 12);
    ctx.stroke();
  } else {
    // Side lapel stripe
    const sx = facing === "east" ? cx + 3 : cx - 4;
    ctx.fillStyle = badge;
    ctx.fillRect(sx, py + 1, 2.5, 6);
  }

  // Head
  ctx.fillStyle = "#f1c29b";
  ctx.strokeStyle = "#1e293b";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.arc(cx, py - 6.5 + workingShift * 0.3, 6.8, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();

  if (facing === "north") {
    // Back of head covered with hair
    ctx.fillStyle = hair;
    ctx.beginPath();
    ctx.arc(cx, py - 7 + workingShift * 0.3, 6.7, 0, Math.PI * 2);
    ctx.fill();
  } else {
    // Top hair cap + eyes
    ctx.fillStyle = hair;
    ctx.beginPath();
    ctx.arc(cx, py - 8.2 + workingShift * 0.3, 6.6, Math.PI, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = "#1e293b";
    if (facing === "south") {
      ctx.fillRect(cx - 3, py - 7, 1.4, 1.8);
      ctx.fillRect(cx + 1.6, py - 7, 1.4, 1.8);
    } else if (facing === "east") {
      ctx.fillRect(cx + 2.2, py - 7, 1.5, 1.8);
    } else {
      ctx.fillRect(cx - 3.7, py - 7, 1.5, 1.8);
    }
  }

  // Physical held items
  const matCount = Object.values(w.carried_materials).reduce((a, b) => a + b, 0);
  if (matCount > 0) {
    ctx.fillStyle = "#f59e0b";
    ctx.strokeStyle = "#451a03";
    ctx.lineWidth = 1.2;
    roundRectPath(ctx, cx - 15, py + 1, 8, 8, 2);
    ctx.fill();
    ctx.stroke();
  }
  if (w.carried_tool) {
    ctx.fillStyle = "#22c55e";
    ctx.strokeStyle = "#052e16";
    ctx.lineWidth = 1.2;
    roundRectPath(ctx, cx + 8, py + 1, 8, 10, 2);
    ctx.fill();
    ctx.stroke();
  }
  if (w.step_kind === "performing_eat") {
    ctx.fillStyle = "#fef08a";
    ctx.strokeStyle = "#92400e";
    ctx.lineWidth = 1;
    roundRectPath(ctx, cx - 5, py + 3, 10, 6, 1);
    ctx.fill();
    ctx.stroke();
  } else if (w.step_kind === "performing_rest_coffee") {
    ctx.fillStyle = "#d97706";
    ctx.fillRect(cx + 6, py + 2, 5, 6);
  } else if (w.is_slacking) {
    // Tiny lit phone rectangle + overhead "..." thought tag
    ctx.fillStyle = "#38bdf8";
    ctx.fillRect(cx + 6, py + 2, 4.5, 6);
    drawSlackBubble(ctx, cx + 12, py - 18, animPhase);
  }

  // Overhead circular operation progress ring
  if (w.step_progress_permille !== null && w.step_progress_permille > 0) {
    const prog = Math.min(1, w.step_progress_permille / 1000);
    const arcColor =
      w.step_kind === "performing_clean"
        ? "#fde047"
        : w.is_slacking
          ? "#f59e0b"
          : w.step_kind === "performing_manual_stage"
            ? "#38bdf8"
            : "#4ade80";
    ctx.strokeStyle = "rgba(15,23,42,0.75)";
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.arc(cx - 12, py - 14, 5, 0, Math.PI * 2);
    ctx.stroke();

    ctx.strokeStyle = arcColor;
    ctx.lineWidth = 2.2;
    ctx.beginPath();
    ctx.arc(cx - 12, py - 14, 5, -Math.PI / 2, -Math.PI / 2 + prog * Math.PI * 2);
    ctx.stroke();
  }

  drawNameplate(ctx, cx, cy + 23, w.name_zh, isSelected ? "#0369a1" : "#32404d");

  const statusDot = !w.active
    ? "#ef4444"
    : w.is_slacking
      ? "#f59e0b"
      : w.assignment_id
        ? "#22c55e"
        : "#94a3b8";
  ctx.fillStyle = statusDot;
  ctx.beginPath();
  ctx.arc(cx - 19, cy + 20, 2.8, 0, Math.PI * 2);
  ctx.fill();

  ctx.restore();
}

function drawSlackBubble(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  animPhase: number
): void {
  ctx.save();
  ctx.fillStyle = "rgba(38, 28, 12, 0.92)";
  ctx.strokeStyle = "#f59e0b";
  ctx.lineWidth = 1.1;
  roundRectPath(ctx, x - 11, y - 7, 24, 12, 2);
  ctx.fill();
  ctx.stroke();
  ctx.fillStyle = "#fde68a";
  ctx.font = "bold 8px sans-serif";
  ctx.textAlign = "center";
  const dots = Math.floor(animPhase * 2) % 3 === 0 ? "摸鱼." : "摸鱼..";
  ctx.fillText(dots, x + 1, y + 1.5);
  ctx.textAlign = "left";
  ctx.restore();
}

export function drawSampleVialBadge(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  label: string,
  isSelected: boolean,
  compact = false
): void {
  const r = compact ? 7 : 10.5;
  ctx.save();

  ctx.fillStyle = isSelected ? "rgba(250, 204, 21, 0.38)" : "rgba(236, 72, 153, 0.24)";
  ctx.beginPath();
  ctx.arc(cx, cy, r + 3.5, 0, Math.PI * 2);
  ctx.fill();

  ctx.fillStyle = "#ffffff";
  ctx.strokeStyle = isSelected ? "#facc15" : "#831843";
  ctx.lineWidth = isSelected ? 2.4 : 1.5;
  roundRectPath(ctx, cx - r * 0.55, cy - r * 0.72, r * 1.1, r * 1.5, 3);
  ctx.fill();
  ctx.stroke();

  ctx.fillStyle = "#ec4899";
  ctx.fillRect(cx - r * 0.38, cy - r * 0.05, r * 0.76, r * 0.65);

  ctx.fillStyle = "#0284c7";
  ctx.fillRect(cx - r * 0.45, cy - r * 0.92, r * 0.9, r * 0.34);

  if (!compact) {
    ctx.fillStyle = "#0f172a";
    roundRectPath(ctx, cx + 6, cy + 2, 18, 12, 2);
    ctx.fill();
    ctx.fillStyle = "#fbcfe8";
    ctx.font = "bold 8.5px monospace";
    ctx.textAlign = "center";
    ctx.fillText(label, cx + 15, cy + 10.5);
    ctx.textAlign = "left";
  }
  ctx.restore();
}

export function drawNameplate(
  ctx: CanvasRenderingContext2D,
  cx: number,
  cy: number,
  text: string,
  bgColor: string
): void {
  ctx.save();
  ctx.font = "bold 10.5px sans-serif";
  const w = Math.max(36, ctx.measureText(text).width + 14);
  const h = 16;
  ctx.fillStyle = bgColor;
  ctx.strokeStyle = "rgba(255, 255, 255, 0.22)";
  ctx.lineWidth = 1;
  roundRectPath(ctx, cx - w / 2, cy - h / 2, w, h, 2);
  ctx.fill();
  ctx.stroke();

  ctx.fillStyle = "#f8fafc";
  ctx.textAlign = "center";
  ctx.fillText(text, cx, cy + 3.8);
  ctx.textAlign = "left";
  ctx.restore();
}
