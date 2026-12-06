import type { StationView, ToolView, WorkerView } from "./world-client.js";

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
  // Base metal/concrete top face
  ctx.fillStyle = "#8d9aa4";
  ctx.fillRect(px, py, size, size);

  // Top & left highlight bevel
  ctx.fillStyle = "#acb7c0";
  ctx.fillRect(px, py, size, 3);
  ctx.fillRect(px, py, 3, size);

  // Right bevel shadow
  ctx.fillStyle = "#6c7983";
  ctx.fillRect(px + size - 3, py, 3, size);

  // Bottom 2.5D skirt face (deeper when exposed to floor/door below)
  const skirtH = wallBelow ? 4 : Math.max(8, Math.round(size * 0.24));
  ctx.fillStyle = wallBelow ? "#74818c" : "#56636e";
  ctx.fillRect(px, py + size - skirtH, size, skirtH);

  // Modular wall panel seam lines
  ctx.strokeStyle = "#46525c";
  ctx.lineWidth = 1;
  ctx.strokeRect(px + 0.5, py + 0.5, size - 1, size - 1);
}

export function drawSlidingDoorTile(
  ctx: CanvasRenderingContext2D,
  px: number,
  py: number,
  size: number,
  horizontalWall: boolean
): void {
  // Recessed threshold floor
  ctx.fillStyle = "#95a3ad";
  ctx.fillRect(px, py, size, size);
  ctx.strokeStyle = "rgba(30, 41, 59, 0.25)";
  ctx.strokeRect(px + 0.5, py + 0.5, size - 1, size - 1);

  if (horizontalWall) {
    // Side jambs
    ctx.fillStyle = "#4b5863";
    ctx.fillRect(px, py + 4, 5, size - 8);
    ctx.fillRect(px + size - 5, py + 4, 5, size - 8);
    // Frosted glass & aluminum automatic sliding door leaf
    ctx.fillStyle = "rgba(213, 234, 246, 0.72)";
    ctx.fillRect(px + 5, py + size * 0.32, size - 10, size * 0.36);
    ctx.strokeStyle = "#5b7487";
    ctx.lineWidth = 1.2;
    ctx.strokeRect(px + 5.5, py + size * 0.32, size - 11, size * 0.36);
    // Center seam
    ctx.beginPath();
    ctx.moveTo(px + size / 2, py + size * 0.32);
    ctx.lineTo(px + size / 2, py + size * 0.68);
    ctx.stroke();
  } else {
    ctx.fillStyle = "#4b5863";
    ctx.fillRect(px + 4, py, size - 8, 5);
    ctx.fillRect(px + 4, py + size - 5, size - 8, 5);
    ctx.fillStyle = "rgba(213, 234, 246, 0.72)";
    ctx.fillRect(px + size * 0.32, py + 5, size * 0.36, size - 10);
    ctx.strokeStyle = "#5b7487";
    ctx.lineWidth = 1.2;
    ctx.strokeRect(px + size * 0.32, py + 5.5, size * 0.36, size - 11);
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
  shelfRatio: number,
  tools: ToolView[],
  animPhase: number
): void {
  ctx.save();
  if (st.availability === "standby") {
    ctx.globalAlpha = 0.84;
  }

  // Ground drop shadow
  ctx.fillStyle = "rgba(15, 23, 32, 0.28)";
  roundRectPath(ctx, bx + 2, by + 5, bw, bh, 8);
  ctx.fill();

  // Outer chassis (2.5D deck + front lip)
  const frontLip = Math.max(7, Math.round(bh * 0.14));
  const chassisFill = st.faulted
    ? "#5b3b3d"
    : st.availability === "draining"
      ? "#8e969e"
      : "#cfd8df";
  const frontFill = st.faulted
    ? "#422728"
    : st.availability === "draining"
      ? "#636c74"
      : "#7b8994";

  ctx.fillStyle = frontFill;
  roundRectPath(ctx, bx, by, bw, bh, 7);
  ctx.fill();

  ctx.fillStyle = chassisFill;
  roundRectPath(ctx, bx + 1, by + 1, bw - 2, bh - frontLip, 6);
  ctx.fill();

  // Top highlight rim
  ctx.strokeStyle = isSelected ? "#38bdf8" : "#56636e";
  ctx.lineWidth = isSelected ? 2.6 : 1.3;
  if (st.availability === "draining") {
    ctx.setLineDash([5, 3]);
  }
  roundRectPath(ctx, bx, by, bw, bh, 7);
  ctx.stroke();
  ctx.setLineDash([]);

  const innerX = bx + 6;
  const innerY = by + 6;
  const innerW = bw - 12;
  const innerH = bh - frontLip - 10;

  if (st.kind === "storage") {
    drawStorageInterior(ctx, innerX, innerY, innerW, innerH, shelfRatio);
  } else if (st.kind === "prep") {
    drawPrepInterior(ctx, innerX, innerY, innerW, innerH, st.slot_kind !== "empty");
  } else if (st.kind === "chromatography") {
    drawChromInterior(ctx, innerX, innerY, innerW, innerH, st.slot_kind !== "empty", animPhase);
  } else if (st.kind === "analytics") {
    drawAnalyticsInterior(ctx, innerX, innerY, innerW, innerH, st.slot_kind !== "empty", animPhase);
  } else if (st.kind === "archive") {
    drawArchiveInterior(ctx, innerX, innerY, innerW, innerH, st.archived_count);
  } else if (st.kind === "tool_dock") {
    drawCleaningDockInterior(ctx, innerX, innerY, innerW, innerH, tools);
  }

  // Dirty RimWorld-style bio-residue speckles over work surface when dirty
  if (st.cleanliness_kind === "dirty" || st.cleanliness_kind === "waiting_tool_return") {
    ctx.fillStyle = "rgba(120, 78, 32, 0.42)";
    ctx.beginPath();
    ctx.arc(bx + bw * 0.28, by + bh * 0.42, 6, 0, Math.PI * 2);
    ctx.arc(bx + bw * 0.65, by + bh * 0.56, 4.5, 0, Math.PI * 2);
    ctx.arc(bx + bw * 0.48, by + bh * 0.30, 3.5, 0, Math.PI * 2);
    ctx.fill();
  }

  // Factorio 3-color status lamp on processing stations
  if (st.kind === "prep" || st.kind === "chromatography" || st.kind === "analytics") {
    drawFactorioLamp(ctx, bx + 11, by + 11, st);
    drawFactorioOutputHopper(ctx, bx + bw - 20, by + bh - frontLip - 20, st);
  }

  // Standby / Draining corner label (matches reference "备用" tag)
  if (st.availability === "standby" || st.availability === "draining") {
    const tag = st.availability === "standby" ? "备用" : "停接";
    ctx.fillStyle = "rgba(30, 41, 59, 0.85)";
    roundRectPath(ctx, bx + bw - 34, by - 14, 32, 15, 4);
    ctx.fill();
    ctx.fillStyle = st.availability === "standby" ? "#cbd5e1" : "#fbbf24";
    ctx.font = "bold 9.5px sans-serif";
    ctx.textAlign = "center";
    ctx.fillText(tag, bx + bw - 18, by - 3.5);
    ctx.textAlign = "left";
  }

  // RimWorld-style dark nameplate pill centered underneath station
  ctx.globalAlpha = 1;
  drawNameplate(ctx, bx + bw / 2, by + bh + 12, st.name_zh, isSelected ? "#0369a1" : "#3a4854");

  ctx.restore();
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
  roundRectPath(ctx, x, y, w, h, 4);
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
      roundRectPath(ctx, cx, cy, cellW, cellH, 3);
      ctx.fill();
      if (hasStock) {
        ctx.fillStyle = "rgba(255,255,255,0.22)";
        ctx.fillRect(cx + 2, cy + 2, cellW - 4, 3);
      }
      idx++;
    }
  }
}

function drawPrepInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  active: boolean
): void {
  // Left sterile work mat
  const matW = w * 0.46;
  ctx.fillStyle = "#eef4f7";
  roundRectPath(ctx, x + 2, y + 2, matW, h - 4, 3);
  ctx.fill();
  ctx.strokeStyle = "#b9c7d1";
  ctx.lineWidth = 1;
  ctx.stroke();

  // Culture dish on mat
  const dishX = x + 2 + matW * 0.5;
  const dishY = y + h * 0.5;
  const dishR = Math.min(matW, h) * 0.28;
  ctx.fillStyle = active ? "#bbf7d0" : "#dbe7ee";
  ctx.beginPath();
  ctx.arc(dishX, dishY, dishR, 0, Math.PI * 2);
  ctx.fill();
  ctx.strokeStyle = "#7c94a6";
  ctx.stroke();

  // Angled micropipette
  ctx.strokeStyle = "#334155";
  ctx.lineWidth = 2.6;
  ctx.beginPath();
  ctx.moveTo(x + matW + 10, y + 6);
  ctx.lineTo(x + matW + 4, y + h - 8);
  ctx.stroke();

  // Right 3-tube microcentrifuge rack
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

function drawChromInterior(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  active: boolean,
  animPhase: number
): void {
  // Left monitor screen with UV chromatogram curve
  const monW = w * 0.34;
  ctx.fillStyle = "#202b36";
  roundRectPath(ctx, x + 2, y + 2, monW, h * 0.65, 3);
  ctx.fill();

  ctx.strokeStyle = active ? "#34d399" : "#38bdf8";
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  const plotY = y + h * 0.46;
  ctx.moveTo(x + 5, plotY);
  const peakShift = active ? Math.sin(animPhase * 3) * 3 : 0;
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

  // 3 control LEDs under monitor
  for (let i = 0; i < 3; i++) {
    ctx.fillStyle = active && i === 0 ? "#22c55e" : "#475569";
    ctx.beginPath();
    ctx.arc(x + 7 + i * 8, y + h * 0.82, 2.2, 0, Math.PI * 2);
    ctx.fill();
  }

  // Right 3 vertical glass chromatography columns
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

    // Column resin / liquid fill
    ctx.fillStyle = active ? "#38bdf8" : "#6ea8be";
    const fillH = Math.round((h - 16) * (0.52 + 0.1 * i));
    ctx.fillRect(cx + 2, y + h - 7 - fillH, colW - 4, fillH);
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
  // Left waveform display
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

  // Micro vents under screen
  ctx.fillStyle = "#51616e";
  for (let i = 0; i < 5; i++) {
    ctx.fillRect(x + 5 + i * 6, y + h * 0.78, 3, 5);
  }

  // Right 2x4 autosampler vial plate
  const trayX = x + scrW + 8;
  const trayW = w - scrW - 10;
  ctx.fillStyle = "#aebbc5";
  roundRectPath(ctx, trayX, y + 2, trayW, h - 4, 3);
  ctx.fill();

  const cols = 4;
  const rows = 2;
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const vx = trayX + 6 + c * ((trayW - 12) / 3.4);
      const vy = y + 9 + r * ((h - 18) / 1.4);
      ctx.fillStyle = active && r === 0 && c === 1 ? "#ec4899" : "#64748b";
      ctx.beginPath();
      ctx.arc(vx, vy, 2.8, 0, Math.PI * 2);
      ctx.fill();
    }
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
  roundRectPath(ctx, x, y, w, h, 4);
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
      roundRectPath(ctx, cx, cy, cellW, cellH, 3);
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
  // Double stainless sink basins
  const sinkW = w * 0.34;
  const sinkH = h * 0.68;
  for (let i = 0; i < 2; i++) {
    const sx = x + 6 + i * (sinkW + 8);
    const sy = y + h * 0.22;
    ctx.fillStyle = "#4b5a66";
    roundRectPath(ctx, sx, sy, sinkW, sinkH, 5);
    ctx.fill();
    ctx.fillStyle = "#323f49";
    roundRectPath(ctx, sx + 3, sy + 3, sinkW - 6, sinkH - 6, 4);
    ctx.fill();

    // Gooseneck faucet
    ctx.strokeStyle = "#f1f5f9";
    ctx.lineWidth = 2.6;
    ctx.beginPath();
    ctx.arc(sx + sinkW / 2, sy - 1, 5, Math.PI, 0);
    ctx.stroke();
  }

  // Docked sanitizer / cleaning tool caddy slot on right counter
  const toolX = x + w * 0.81;
  const toolY = y + h * 0.28;
  const dockedTool = tools.find((t) => t.state_kind === "docked");
  if (dockedTool) {
    ctx.fillStyle = dockedTool.accepting_reservations ? "#22c55e" : "#94a3b8";
    roundRectPath(ctx, toolX, toolY, 13, 18, 4);
    ctx.fill();
    ctx.fillStyle = "#dcfce7";
    ctx.fillRect(toolX + 3, toolY - 3, 7, 4);
  } else {
    ctx.strokeStyle = "#94a3b8";
    ctx.setLineDash([3, 2]);
    roundRectPath(ctx, toolX, toolY, 13, 18, 4);
    ctx.stroke();
    ctx.setLineDash([]);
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
  } else if (st.slot_kind === "manual_loading" || st.slot_kind === "auto_running" || st.cleanliness_kind === "cleaning_in_progress") {
    color = "#22c55e";
    glow = "rgba(34, 197, 94, 0.55)";
  } else if (st.slot_kind === "output_ready" || st.cleanliness_kind === "dirty" || st.cleanliness_kind === "waiting_tool_return") {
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
  roundRectPath(ctx, x, y, 16, 14, 3);
  ctx.fill();
  ctx.stroke();

  ctx.fillStyle = full ? "#1c1917" : "#94a3b8";
  ctx.font = "bold 8px monospace";
  ctx.textAlign = "center";
  ctx.fillText(full ? "1/1" : "0/1", x + 8, y + 10);
  ctx.textAlign = "left";
  ctx.restore();
}

export function drawWorkerPawn(
  ctx: CanvasRenderingContext2D,
  w: WorkerView,
  cx: number,
  cy: number,
  isSelected: boolean,
  bobOffset: number
): void {
  const py = cy + bobOffset;
  ctx.save();

  // Floor contact shadow
  ctx.fillStyle = "rgba(15, 23, 32, 0.34)";
  ctx.beginPath();
  ctx.ellipse(cx, cy + 12, 11, 5, 0, 0, Math.PI * 2);
  ctx.fill();

  // Selection ring
  if (isSelected) {
    ctx.strokeStyle = "#fde047";
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.arc(cx, cy + 2, 16, 0, Math.PI * 2);
    ctx.stroke();
  }

  // Distinct accent collar color per researcher
  const badgeColor =
    w.id.includes("lin") || w.id.endsWith("-1")
      ? "#0ea5e9"
      : w.id.includes("zhou") || w.id.endsWith("-2")
        ? "#f59e0b"
        : "#10b981";
  const hairColor =
    w.id.includes("lin") || w.id.endsWith("-1")
      ? "#1e293b"
      : w.id.includes("zhou") || w.id.endsWith("-2")
        ? "#78350f"
        : "#334155";

  // White lab coat torso (RimWorld pawn proportions)
  ctx.fillStyle = w.active ? "#f8fafc" : "#cbd5e1";
  ctx.strokeStyle = "#1e293b";
  ctx.lineWidth = 1.5;
  roundRectPath(ctx, cx - 9.5, py - 1, 19, 14, 6);
  ctx.fill();
  ctx.stroke();

  // Colored tie / V-collar
  ctx.fillStyle = badgeColor;
  ctx.beginPath();
  ctx.moveTo(cx - 3.5, py);
  ctx.lineTo(cx + 3.5, py);
  ctx.lineTo(cx, py + 7);
  ctx.closePath();
  ctx.fill();

  // Head
  ctx.fillStyle = "#f1c29b";
  ctx.strokeStyle = "#1e293b";
  ctx.lineWidth = 1.4;
  ctx.beginPath();
  ctx.arc(cx, py - 6.5, 6.8, 0, Math.PI * 2);
  ctx.fill();
  ctx.stroke();

  // Hair cap
  ctx.fillStyle = hairColor;
  ctx.beginPath();
  ctx.arc(cx, py - 8.2, 6.6, Math.PI, Math.PI * 2);
  ctx.fill();

  // Carried physical items in hand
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

  // Nameplate pill + activity status dot underneath
  drawNameplate(ctx, cx, cy + 23, w.name_zh, isSelected ? "#0369a1" : "#32404d");

  const statusDot = !w.active ? "#ef4444" : w.assignment_id ? "#22c55e" : "#94a3b8";
  ctx.fillStyle = statusDot;
  ctx.beginPath();
  ctx.arc(cx - 19, cy + 20, 2.8, 0, Math.PI * 2);
  ctx.fill();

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

  // Halo behind vial for high contrast above machines
  ctx.fillStyle = isSelected ? "rgba(250, 204, 21, 0.38)" : "rgba(236, 72, 153, 0.24)";
  ctx.beginPath();
  ctx.arc(cx, cy, r + 3.5, 0, Math.PI * 2);
  ctx.fill();

  // Glass vial body
  ctx.fillStyle = "#ffffff";
  ctx.strokeStyle = isSelected ? "#facc15" : "#831843";
  ctx.lineWidth = isSelected ? 2.4 : 1.5;
  roundRectPath(ctx, cx - r * 0.55, cy - r * 0.72, r * 1.1, r * 1.5, 3);
  ctx.fill();
  ctx.stroke();

  // Pink/magenta sample reagent liquid inside vial
  ctx.fillStyle = "#ec4899";
  ctx.fillRect(cx - r * 0.38, cy - r * 0.05, r * 0.76, r * 0.65);

  // Vial cap
  ctx.fillStyle = "#0284c7";
  ctx.fillRect(cx - r * 0.45, cy - r * 0.92, r * 0.9, r * 0.34);

  if (!compact) {
    ctx.fillStyle = "#0f172a";
    roundRectPath(ctx, cx + 6, cy + 2, 18, 12, 3);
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
  roundRectPath(ctx, cx - w / 2, cy - h / 2, w, h, 4);
  ctx.fill();
  ctx.stroke();

  ctx.fillStyle = "#f8fafc";
  ctx.textAlign = "center";
  ctx.fillText(text, cx, cy + 3.8);
  ctx.textAlign = "left";
  ctx.restore();
}
