import type { WorkerView } from "./world-client.js";

export type GameIconName =
  | "pause"
  | "play"
  | "step"
  | "alt"
  | "legend"
  | "zoom_in"
  | "zoom_out"
  | "center"
  | "inspect"
  | "kit"
  | "order"
  | "sponge"
  | "lock"
  | "unlock"
  | "power"
  | "drain"
  | "wrench"
  | "alert"
  | "timer"
  | "vial"
  | "cancel"
  | "work"
  | "bills"
  | "flow"
  | "save"
  | "log"
  | "plus"
  | "architect"
  | "schedule"
  | "sun"
  | "moon"
  | "coffee"
  | "meal"
  | "restroom"
  | "clock_card"
  | "nudge"
  | "rotate"
  | "demolish"
  | "room_stats"
  | "menu"
  | "policy"
  | "god"
  | "studio"
  | "robot";

export function svgIcon(name: GameIconName, size = 14): string {
  const s = `${size}`;
  const wrap = (body: string, vb = "0 0 16 16"): string =>
    `<svg class="game-ico" width="${s}" height="${s}" viewBox="${vb}" fill="none" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">${body}</svg>`;

  switch (name) {
    case "pause":
      return wrap(
        `<rect x="3.5" y="3" width="3" height="10" fill="currentColor"/><rect x="9.5" y="3" width="3" height="10" fill="currentColor"/>`
      );
    case "play":
      return wrap(`<path d="M4 3L13 8L4 13V3Z" fill="currentColor"/>`);
    case "step":
      return wrap(
        `<path d="M3 3.5L9.5 8L3 12.5V3.5Z" fill="currentColor"/><rect x="10.5" y="3.5" width="2.5" height="9" fill="currentColor"/>`
      );
    case "alt":
      return wrap(
        `<path d="M2 5.5L8 2.5L14 5.5L8 8.5L2 5.5Z" stroke="currentColor" stroke-width="1.3"/><path d="M2.5 8.5L8 11.5L13.5 8.5" stroke="currentColor" stroke-width="1.3"/><path d="M2.5 11L8 14L13.5 11" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "legend":
      return wrap(
        `<rect x="2" y="3" width="3" height="3" fill="#4ade80"/><line x1="7" y1="4.5" x2="14" y2="4.5" stroke="currentColor" stroke-width="1.4"/><rect x="2" y="7" width="3" height="3" fill="#f59e0b"/><line x1="7" y1="8.5" x2="14" y2="8.5" stroke="currentColor" stroke-width="1.4"/><rect x="2" y="11" width="3" height="3" fill="#f87171"/><line x1="7" y1="12.5" x2="14" y2="12.5" stroke="currentColor" stroke-width="1.4"/>`
      );
    case "zoom_in":
      return wrap(
        `<circle cx="7" cy="7" r="4.5" stroke="currentColor" stroke-width="1.4"/><line x1="10.3" y1="10.3" x2="14" y2="14" stroke="currentColor" stroke-width="1.6"/><line x1="5" y1="7" x2="9" y2="7" stroke="currentColor" stroke-width="1.3"/><line x1="7" y1="5" x2="7" y2="9" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "zoom_out":
      return wrap(
        `<circle cx="7" cy="7" r="4.5" stroke="currentColor" stroke-width="1.4"/><line x1="10.3" y1="10.3" x2="14" y2="14" stroke="currentColor" stroke-width="1.6"/><line x1="5" y1="7" x2="9" y2="7" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "center":
      return wrap(
        `<rect x="4" y="4" width="8" height="8" stroke="currentColor" stroke-width="1.3"/><line x1="8" y1="1.5" x2="8" y2="4" stroke="currentColor" stroke-width="1.3"/><line x1="8" y1="12" x2="8" y2="14.5" stroke="currentColor" stroke-width="1.3"/><line x1="1.5" y1="8" x2="4" y2="8" stroke="currentColor" stroke-width="1.3"/><line x1="12" y1="8" x2="14.5" y2="8" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "inspect":
      return wrap(
        `<rect x="2.5" y="2.5" width="11" height="11" stroke="currentColor" stroke-width="1.3"/><line x1="5" y1="6" x2="11" y2="6" stroke="currentColor" stroke-width="1.3"/><line x1="5" y1="9" x2="11" y2="9" stroke="currentColor" stroke-width="1.3"/><line x1="5" y1="11.5" x2="8.5" y2="11.5" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "kit":
      return wrap(
        `<path d="M2.5 5.5L8 2.8L13.5 5.5V11.2L8 13.8L2.5 11.2V5.5Z" stroke="currentColor" stroke-width="1.3" fill="rgba(214,193,144,0.18)"/><line x1="2.5" y1="5.5" x2="8" y2="8.2" stroke="currentColor" stroke-width="1.2"/><line x1="13.5" y1="5.5" x2="8" y2="8.2" stroke="currentColor" stroke-width="1.2"/><line x1="8" y1="8.2" x2="8" y2="13.8" stroke="currentColor" stroke-width="1.2"/>`
      );
    case "order":
      return wrap(
        `<rect x="3" y="2" width="10" height="12" stroke="currentColor" stroke-width="1.3"/><line x1="5" y1="5.5" x2="11" y2="5.5" stroke="currentColor" stroke-width="1.2"/><line x1="5" y1="8" x2="11" y2="8" stroke="currentColor" stroke-width="1.2"/><line x1="5" y1="10.5" x2="9" y2="10.5" stroke="currentColor" stroke-width="1.2"/>`
      );
    case "sponge":
      return wrap(
        `<rect x="2.5" y="6" width="11" height="5.5" rx="1" stroke="currentColor" stroke-width="1.3" fill="rgba(250,204,21,0.22)"/><circle cx="5.5" cy="8.5" r="0.8" fill="currentColor"/><circle cx="8.5" cy="9.2" r="0.8" fill="currentColor"/><circle cx="10.8" cy="8" r="0.8" fill="currentColor"/>`
      );
    case "lock":
      return wrap(
        `<rect x="3.5" y="7" width="9" height="6.5" stroke="currentColor" stroke-width="1.3"/><path d="M5.5 7V5C5.5 3.6 6.6 2.5 8 2.5C9.4 2.5 10.5 3.6 10.5 5V7" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "unlock":
      return wrap(
        `<rect x="3.5" y="7" width="9" height="6.5" stroke="currentColor" stroke-width="1.3"/><path d="M5.5 7V5C5.5 3.6 6.6 2.5 8 2.5C9.2 2.5 10.1 3.3 10.4 4.3" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "power":
      return wrap(
        `<path d="M9 1.8L4.2 8.6H8L7 14.2L11.8 7.4H8L9 1.8Z" stroke="currentColor" stroke-width="1.2" fill="rgba(245,196,81,0.25)"/>`
      );
    case "drain":
      return wrap(
        `<rect x="3" y="3" width="10" height="10" stroke="currentColor" stroke-width="1.3"/><line x1="6" y1="5.5" x2="6" y2="10.5" stroke="currentColor" stroke-width="1.6"/><line x1="10" y1="5.5" x2="10" y2="10.5" stroke="currentColor" stroke-width="1.6"/>`
      );
    case "wrench":
      return wrap(
        `<path d="M10.8 2.4C9.1 2.7 7.8 4.2 8 5.9L3.2 10.7C2.6 11.3 2.6 12.2 3.2 12.8C3.8 13.4 4.7 13.4 5.3 12.8L10.1 8C11.8 8.2 13.3 6.9 13.6 5.2L11.5 6.4L9.6 4.5L10.8 2.4Z" stroke="currentColor" stroke-width="1.25" fill="rgba(148,163,184,0.22)"/>`
      );
    case "alert":
      return wrap(
        `<path d="M8 2.2L14.2 13H1.8L8 2.2Z" stroke="currentColor" stroke-width="1.3" fill="rgba(248,113,113,0.18)"/><line x1="8" y1="6.2" x2="8" y2="9.6" stroke="currentColor" stroke-width="1.4"/><rect x="7.3" y="10.6" width="1.4" height="1.4" fill="currentColor"/>`
      );
    case "timer":
      return wrap(
        `<circle cx="8" cy="8.5" r="5" stroke="currentColor" stroke-width="1.3"/><line x1="8" y1="8.5" x2="8" y2="5.5" stroke="currentColor" stroke-width="1.3"/><line x1="8" y1="8.5" x2="10.4" y2="9.7" stroke="currentColor" stroke-width="1.3"/><line x1="6.2" y1="2.2" x2="9.8" y2="2.2" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "vial":
      return wrap(
        `<path d="M6 2.5H10M6.8 2.5V11.2C6.8 12.2 7.3 13 8 13C8.7 13 9.2 12.2 9.2 11.2V2.5" stroke="currentColor" stroke-width="1.3"/><line x1="6.9" y1="8.5" x2="9.1" y2="8.5" stroke="#38bdf8" stroke-width="2"/>`
      );
    case "cancel":
      return wrap(
        `<line x1="3.5" y1="3.5" x2="12.5" y2="12.5" stroke="currentColor" stroke-width="1.6"/><line x1="12.5" y1="3.5" x2="3.5" y2="12.5" stroke="currentColor" stroke-width="1.6"/>`
      );
    case "work":
      return wrap(
        `<rect x="2.5" y="2.5" width="11" height="11" stroke="currentColor" stroke-width="1.2"/><line x1="2.5" y1="6" x2="13.5" y2="6" stroke="currentColor" stroke-width="1.1"/><line x1="6.5" y1="2.5" x2="6.5" y2="13.5" stroke="currentColor" stroke-width="1.1"/><rect x="8.2" y="7.8" width="3.5" height="3.5" fill="currentColor"/>`
      );
    case "bills":
      return wrap(
        `<rect x="3" y="2.5" width="10" height="11" stroke="currentColor" stroke-width="1.2"/><polyline points="4.5,6.5 6,8 8.5,5.2" stroke="currentColor" stroke-width="1.2"/><line x1="9.5" y1="6.5" x2="11.5" y2="6.5" stroke="currentColor" stroke-width="1.2"/><line x1="5" y1="10.2" x2="11.5" y2="10.2" stroke="currentColor" stroke-width="1.2"/>`
      );
    case "flow":
      return wrap(
        `<rect x="2" y="5.5" width="3.5" height="5" stroke="currentColor" stroke-width="1.2"/><rect x="10.5" y="5.5" width="3.5" height="5" stroke="currentColor" stroke-width="1.2"/><path d="M5.5 8H9.5M8.2 6.2L10 8L8.2 9.8" stroke="currentColor" stroke-width="1.2"/>`
      );
    case "save":
      return wrap(
        `<path d="M3 2.5H11L13.5 5V13.5H3V2.5Z" stroke="currentColor" stroke-width="1.2"/><rect x="5" y="2.5" width="5" height="3.5" stroke="currentColor" stroke-width="1.1"/><rect x="5" y="8.5" width="6" height="5" stroke="currentColor" stroke-width="1.1"/>`
      );
    case "log":
      return wrap(
        `<line x1="3" y1="4" x2="13" y2="4" stroke="currentColor" stroke-width="1.3"/><line x1="3" y1="8" x2="13" y2="8" stroke="currentColor" stroke-width="1.3"/><line x1="3" y1="12" x2="10" y2="12" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "plus":
      return wrap(
        `<line x1="8" y1="3" x2="8" y2="13" stroke="currentColor" stroke-width="1.5"/><line x1="3" y1="8" x2="13" y2="8" stroke="currentColor" stroke-width="1.5"/>`
      );
    case "architect":
      return wrap(
        `<path d="M2.5 13.5L6 10L11 5L13.5 7.5L8.5 12.5L2.5 13.5Z" stroke="currentColor" stroke-width="1.25" fill="rgba(244,200,105,0.2)"/><line x1="9" y1="4" x2="12" y2="7" stroke="currentColor" stroke-width="1.2"/><rect x="2.5" y="2.5" width="4.5" height="4.5" stroke="currentColor" stroke-width="1.2"/>`
      );
    case "schedule":
      return wrap(
        `<rect x="2" y="3" width="12" height="10" stroke="currentColor" stroke-width="1.2"/><rect x="3.5" y="6" width="3" height="2.5" fill="#d97706"/><rect x="7" y="6" width="2.5" height="2.5" fill="#22c55e"/><rect x="10" y="6" width="2.5" height="2.5" fill="#38bdf8"/><line x1="2" y1="5" x2="14" y2="5" stroke="currentColor" stroke-width="1"/>`
      );
    case "sun":
      return wrap(
        `<circle cx="8" cy="8" r="3.2" fill="#f5c451" stroke="currentColor" stroke-width="1.1"/><line x1="8" y1="1.8" x2="8" y2="3.4" stroke="currentColor" stroke-width="1.2"/><line x1="8" y1="12.6" x2="8" y2="14.2" stroke="currentColor" stroke-width="1.2"/><line x1="1.8" y1="8" x2="3.4" y2="8" stroke="currentColor" stroke-width="1.2"/><line x1="12.6" y1="8" x2="14.2" y2="8" stroke="currentColor" stroke-width="1.2"/>`
      );
    case "moon":
      return wrap(
        `<path d="M10.8 11.4C7.9 11.4 5.8 9.2 5.8 6.4C5.8 4.9 6.4 3.6 7.4 2.7C4.8 3.2 3 5.5 3 8.2C3 11.2 5.4 13.6 8.4 13.6C10.5 13.6 12.4 12.4 13.2 10.6C12.5 11.1 11.7 11.4 10.8 11.4Z" fill="#93c5fd" stroke="currentColor" stroke-width="1.1"/>`
      );
    case "coffee":
      return wrap(
        `<rect x="3" y="6" width="7.5" height="6" stroke="currentColor" stroke-width="1.25" fill="rgba(217,119,6,0.25)"/><path d="M10.5 7H12.2C12.9 7 13.4 7.5 13.4 8.2V9.2C13.4 9.9 12.9 10.4 12.2 10.4H10.5" stroke="currentColor" stroke-width="1.2"/><line x1="5.2" y1="3" x2="5.2" y2="4.8" stroke="currentColor" stroke-width="1.1"/><line x1="8" y1="2.5" x2="8" y2="4.6" stroke="currentColor" stroke-width="1.1"/>`
      );
    case "meal":
      return wrap(
        `<circle cx="8" cy="8.5" r="4.6" stroke="currentColor" stroke-width="1.25"/><circle cx="8" cy="8.5" r="2.1" stroke="currentColor" stroke-width="1" fill="rgba(250,204,21,0.25)"/>`
      );
    case "restroom":
      return wrap(
        `<rect x="2.8" y="2.5" width="4.4" height="11" stroke="currentColor" stroke-width="1.2"/><rect x="8.8" y="2.5" width="4.4" height="11" stroke="currentColor" stroke-width="1.2"/><circle cx="5" cy="5.5" r="1" fill="#38bdf8"/><circle cx="11" cy="5.5" r="1" fill="#f472b6"/>`
      );
    case "clock_card":
      return wrap(
        `<rect x="3" y="2.2" width="10" height="11.6" stroke="currentColor" stroke-width="1.25"/><rect x="5" y="4" width="6" height="3.2" fill="#22c55e" stroke="currentColor" stroke-width="0.8"/><line x1="5" y1="9.5" x2="11" y2="9.5" stroke="currentColor" stroke-width="1.2"/>`
      );
    case "nudge":
      return wrap(
        `<path d="M8 2.2L13.5 8L11 8V13.8H5V8H2.5L8 2.2Z" stroke="currentColor" stroke-width="1.25" fill="rgba(245,158,11,0.28)"/>`
      );
    case "rotate":
      return wrap(
        `<path d="M12.5 6.5C11.7 4.2 9.6 2.8 7.2 3C4.6 3.2 2.8 5.4 3 8C3.2 10.6 5.4 12.5 8 12.3" stroke="currentColor" stroke-width="1.3"/><path d="M13 3.2V6.8H9.4" stroke="currentColor" stroke-width="1.3"/>`
      );
    case "demolish":
      return wrap(
        `<rect x="3.5" y="4.5" width="9" height="9" stroke="currentColor" stroke-width="1.25"/><line x1="2.2" y1="4.5" x2="13.8" y2="4.5" stroke="currentColor" stroke-width="1.4"/><line x1="6" y1="2.5" x2="10" y2="2.5" stroke="currentColor" stroke-width="1.3"/><line x1="6.3" y1="7" x2="6.3" y2="11.5" stroke="currentColor" stroke-width="1.1"/><line x1="9.7" y1="7" x2="9.7" y2="11.5" stroke="currentColor" stroke-width="1.1"/>`
      );
    case "room_stats":
      return wrap(
        `<rect x="2.2" y="2.5" width="11.6" height="11" stroke="currentColor" stroke-width="1.2"/><line x1="8" y1="2.5" x2="8" y2="13.5" stroke="currentColor" stroke-width="1.1"/><line x1="2.2" y1="8.2" x2="13.8" y2="8.2" stroke="currentColor" stroke-width="1.1"/><rect x="3.5" y="4" width="3" height="2.8" fill="#4ade80"/>`
      );
    case "menu":
      return wrap(
        `<rect x="2.5" y="3.2" width="11" height="1.8" fill="currentColor"/><rect x="2.5" y="7.1" width="11" height="1.8" fill="currentColor"/><rect x="2.5" y="11" width="11" height="1.8" fill="currentColor"/>`
      );
    case "policy":
      return wrap(
        `<rect x="3" y="2.2" width="10" height="11.6" stroke="currentColor" stroke-width="1.2"/><line x1="5" y1="5.2" x2="11" y2="5.2" stroke="currentColor" stroke-width="1.2"/><circle cx="6.2" cy="8.4" r="1.1" fill="#4ade80"/><line x1="8.4" y1="8.4" x2="11" y2="8.4" stroke="currentColor" stroke-width="1.1"/><circle cx="6.2" cy="11.2" r="1.1" fill="#f59e0b"/><line x1="8.4" y1="11.2" x2="11" y2="11.2" stroke="currentColor" stroke-width="1.1"/>`
      );
    case "god":
      return wrap(
        `<path d="M8 1.8L9.8 5.6L14 6.2L11 9.1L11.7 13.3L8 11.3L4.3 13.3L5 9.1L2 6.2L6.2 5.6L8 1.8Z" stroke="currentColor" stroke-width="1.2" fill="rgba(244,200,105,0.28)"/>`
      );
    case "studio":
      return wrap(
        `<rect x="2.4" y="2.6" width="11.2" height="10.8" stroke="currentColor" stroke-width="1.2"/><path d="M5 10.6L10.8 4.8L12 6L6.2 11.8H5V10.6Z" fill="currentColor"/>`
      );
    case "robot":
      return wrap(
        `<rect x="3.2" y="4.2" width="9.6" height="8.6" stroke="currentColor" stroke-width="1.25"/><line x1="8" y1="2" x2="8" y2="4.2" stroke="currentColor" stroke-width="1.2"/><circle cx="6" cy="8" r="1" fill="#38bdf8"/><circle cx="10" cy="8" r="1" fill="#38bdf8"/><line x1="5.6" y1="10.6" x2="10.4" y2="10.6" stroke="currentColor" stroke-width="1.1"/>`
      );
  }
}

interface PortraitPalette {
  collar: string;
  hair: string;
  skin: string;
  hairStyle: "parted" | "tousled" | "bob" | "spiky" | "ponytail";
  glasses?: boolean;
}

function getWorkerPalette(worker: WorkerView): PortraitPalette {
  if (worker.id.includes("lin") || worker.id.endsWith("-1")) {
    return {
      collar: "#38bdf8",
      hair: "#252b34",
      skin: "#f2cfb1",
      hairStyle: "parted"
    };
  }
  if (worker.id.includes("zhou") || worker.id.includes("xu") || worker.id.endsWith("-2")) {
    return {
      collar: "#f59e0b",
      hair: "#5b3b24",
      skin: "#ecc39f",
      hairStyle: "tousled"
    };
  }
  if (worker.id.includes("shen") || worker.id.endsWith("-4")) {
    return {
      collar: "#a78bfa",
      hair: "#312e81",
      skin: "#eec6a4",
      hairStyle: "spiky",
      glasses: true
    };
  }
  if (worker.id.includes("su") || worker.id.endsWith("-5")) {
    return {
      collar: "#f472b6",
      hair: "#4c1d32",
      skin: "#f5d4b9",
      hairStyle: "ponytail"
    };
  }
  return {
    collar: "#34d399",
    hair: "#1e293b",
    skin: "#f4d3b8",
    hairStyle: "bob"
  };
}

export function renderColonistPortraitSvg(worker: WorkerView): string {
  const pal = getWorkerPalette(worker);
  const hairBack =
    pal.hairStyle === "bob"
      ? `<path d="M10 18C10 9.5 15 6 22 6C29 6 34 9.5 34 18V27H30V22H14V27H10V18Z" fill="${pal.hair}" stroke="#12161b" stroke-width="1.4"/>`
      : pal.hairStyle === "ponytail"
        ? `<path d="M11 18C11 10 15.5 6.5 22 6.5C28.5 6.5 33 10 33 18V25H29V20H15V25H11V18Z" fill="${pal.hair}" stroke="#12161b" stroke-width="1.3"/><ellipse cx="34" cy="20" rx="3.2" ry="5.5" fill="${pal.hair}" stroke="#12161b" stroke-width="1.2"/>`
        : "";
  const hairTop =
    pal.hairStyle === "parted"
      ? `<path d="M11 16C11 9.5 16 6.2 22.5 6.2C28.8 6.2 33 10 33 15.8C30 13.5 26 12.2 21.5 13C17.5 13.6 13.8 14.8 11 16Z" fill="${pal.hair}" stroke="#12161b" stroke-width="1.4"/>`
      : pal.hairStyle === "tousled"
        ? `<path d="M11 16.5C11 9.8 15.5 6 22 6C28.5 6 33.2 9.5 33 16.2L29.5 13.6L26 14.8L22 12.5L17.2 14.5L14 13.2L11 16.5Z" fill="${pal.hair}" stroke="#12161b" stroke-width="1.4"/>`
        : pal.hairStyle === "spiky"
          ? `<path d="M11 16L13 8.5L17.5 11L21 5.5L25.5 10.5L30.5 7.5L33 16C29.5 13 25 12.2 22 12.6C18.5 12.2 14.5 13.5 11 16Z" fill="${pal.hair}" stroke="#12161b" stroke-width="1.35"/>`
          : `<path d="M11 15.5C11.5 9.8 16 6.8 22 6.8C28 6.8 32.5 9.8 33 15.5C29 12.8 25.5 12.2 22 12.8C18.5 12.2 15 12.8 11 15.5Z" fill="${pal.hair}" stroke="#12161b" stroke-width="1.4"/>`;

  const glassesOverlay = pal.glasses
    ? `<rect x="15.2" y="16.2" width="5.4" height="3.8" fill="rgba(186,230,253,0.18)" stroke="#1e293b" stroke-width="1"/><rect x="23.4" y="16.2" width="5.4" height="3.8" fill="rgba(186,230,253,0.18)" stroke="#1e293b" stroke-width="1"/><line x1="20.6" y1="17.8" x2="23.4" y2="17.8" stroke="#1e293b" stroke-width="1"/>`
    : "";

  return `<svg class="colonist-portrait-svg" viewBox="0 0 44 44" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
    <rect x="0.5" y="0.5" width="43" height="43" fill="#1b2127"/>
    <path d="M0 32C4 31 8 34 12 32" stroke="rgba(255,255,255,0.04)" stroke-width="1"/>
    ${hairBack}
    <path d="M7 44V35.5C7 31.2 12.8 28.5 22 28.5C31.2 28.5 37 31.2 37 35.5V44H7Z" fill="#dce4ec" stroke="#12161b" stroke-width="1.5"/>
    <path d="M17.5 28.8L22 36.2L26.5 28.8" fill="${pal.collar}" stroke="#12161b" stroke-width="1.3"/>
    <rect x="27" y="34" width="6" height="2.4" fill="${pal.collar}" stroke="#12161b" stroke-width="0.9"/>
    <rect x="19" y="25" width="6" height="4.5" fill="${pal.skin}" stroke="#12161b" stroke-width="1.2"/>
    <circle cx="22" cy="18.2" r="9.4" fill="${pal.skin}" stroke="#12161b" stroke-width="1.5"/>
    <circle cx="18.6" cy="18.4" r="1.15" fill="#171b20"/>
    <circle cx="25.4" cy="18.4" r="1.15" fill="#171b20"/>
    <line x1="20.4" y1="22.4" x2="23.6" y2="22.4" stroke="#855a42" stroke-width="1.1"/>
    ${glassesOverlay}
    ${hairTop}
  </svg>`;
}
