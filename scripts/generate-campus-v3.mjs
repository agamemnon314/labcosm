import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoDir = path.resolve(__dirname, "..");

function rectFootprint(x0, y0, w, h) {
  const out = [];
  for (let y = y0; y < y0 + h; y++) {
    for (let x = x0; x < x0 + w; x++) {
      out.push({ x, y });
    }
  }
  return out;
}

function makeSchedule(ranges) {
  const arr = new Array(24).fill("sleep");
  for (const [h0, h1, kind] of ranges) {
    for (let h = h0; h <= h1; h++) {
      arr[h % 24] = kind;
    }
  }
  return arr;
}

function buildCampus42x24Map() {
  const width = 42;
  const height = 24;
  const tiles = [];

  const doors = new Set([
    "3,10",
    "9,10",
    "15,10",
    "22,10",
    "29,10",
    "3,13",
    "9,13",
    "15,13",
    "22,13",
    "29,13",
    "9,22",
    "33,11",
    "33,12"
  ]);
  const vWalls = new Set([0, 6, 12, 19, 26, 33]);

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const key = `${x},${y}`;
      if (x >= 34 || y === 23) {
        tiles.push("outdoor");
      } else if (doors.has(key)) {
        tiles.push("door");
      } else if (
        y === 0 ||
        y === 10 ||
        y === 13 ||
        y === 22 ||
        (vWalls.has(x) && (y <= 10 || y >= 13 || x === 0 || x === 33))
      ) {
        tiles.push("wall");
      } else {
        tiles.push("floor");
      }
    }
  }

  return {
    width,
    height,
    tiles,
    rooms: [
      { room_id: "cafeteria_room", name_zh: "员工餐厅", x: 1, y: 1, width: 5, height: 9 },
      { room_id: "lounge_room", name_zh: "咖啡休息室", x: 7, y: 1, width: 5, height: 9 },
      { room_id: "cold_storage", name_zh: "冷链与配液室", x: 13, y: 1, width: 6, height: 9 },
      { room_id: "prep_room", name_zh: "制备与离心室", x: 20, y: 1, width: 6, height: 9 },
      { room_id: "chrom_room", name_zh: "纯化与超滤室", x: 27, y: 1, width: 6, height: 9 },
      { room_id: "corridor", name_zh: "共享洁净走廊", x: 1, y: 11, width: 32, height: 2 },
      { room_id: "restroom", name_zh: "独立卫生间", x: 1, y: 14, width: 5, height: 8 },
      { room_id: "lobby_room", name_zh: "门厅考勤大厅", x: 7, y: 14, width: 5, height: 8 },
      { room_id: "archive_room", name_zh: "留样归档室", x: 13, y: 14, width: 6, height: 8 },
      { room_id: "analytics_room", name_zh: "质控分析室", x: 20, y: 14, width: 6, height: 8 },
      { room_id: "cleaning_room", name_zh: "洗消灭菌间", x: 27, y: 14, width: 6, height: 8 }
    ]
  };
}

const dayShiftSchedule = makeSchedule([
  [8, 11, "work"],
  [12, 12, "joy"],
  [13, 14, "work"],
  [15, 15, "anything"],
  [16, 17, "work"]
]);

const overworkedSchedule = makeSchedule([
  [8, 19, "work"]
]);

const swingShiftSchedule = makeSchedule([
  [14, 17, "work"],
  [18, 18, "joy"],
  [19, 21, "work"]
]);

const scenario = {
  schema_version: "pd-world-scenario-v1",
  scenario_id: "pd_campus_v3",
  name_zh: "PD 工艺园区 v0.3（可扩建 · 跨天排班 · 生活与摸鱼）",
  description_zh:
    "完整 42×24 生物制药 PD 园区：含 6 步真实工艺设备、早/晚班排班打卡、餐厅/卫生间/咖啡休息角、东侧预留扩建空地与 RimWorld 需求/摸鱼行为引擎。",
  day_cycle: {
    ms_per_game_hour: 60000,
    start_hour: 8,
    apply_room_speed_effects: true
  },
  map: buildCampus42x24Map(),
  stations: [
    {
      id: "cafe-1",
      name_zh: "员工餐厅餐台",
      kind: "cafeteria",
      footprint: rectFootprint(2, 3, 3, 2),
      entry_pos: { x: 3, y: 5 },
      initial_availability: "active",
      clean_ms: 0,
      facility_capacity: 4
    },
    {
      id: "lounge-1",
      name_zh: "手冲咖啡休息角",
      kind: "lounge",
      footprint: rectFootprint(8, 3, 3, 2),
      entry_pos: { x: 9, y: 5 },
      initial_availability: "active",
      clean_ms: 0,
      facility_capacity: 4
    },
    {
      id: "restroom-1",
      name_zh: "独立卫生间",
      kind: "restroom",
      footprint: rectFootprint(2, 16, 2, 2),
      entry_pos: { x: 3, y: 15 },
      initial_availability: "active",
      clean_ms: 0,
      facility_capacity: 2
    },
    {
      id: "timeclock-1",
      name_zh: "门厅考勤打卡机",
      kind: "timeclock",
      footprint: [{ x: 10, y: 17 }],
      entry_pos: { x: 9, y: 17 },
      initial_availability: "active",
      clean_ms: 0,
      facility_capacity: 4
    },
    {
      id: "gate-1",
      name_zh: "园区大门通道",
      kind: "campus_gate",
      footprint: [{ x: 7, y: 23 }, { x: 8, y: 23 }],
      entry_pos: { x: 9, y: 23 },
      initial_availability: "active",
      clean_ms: 0,
      facility_capacity: 16
    },
    {
      id: "storage-1",
      name_zh: "冷链物料总库",
      kind: "storage",
      footprint: rectFootprint(14, 2, 4, 2),
      entry_pos: { x: 15, y: 4 },
      initial_availability: "active",
      clean_ms: 0
    },
    {
      id: "buf-1",
      name_zh: "配液生物安全柜",
      kind: "buffer_prep",
      footprint: rectFootprint(14, 6, 3, 2),
      entry_pos: { x: 15, y: 8 },
      initial_availability: "active",
      clean_ms: 15000
    },
    {
      id: "prep-1",
      name_zh: "样品制备台 01",
      kind: "prep",
      footprint: rectFootprint(21, 2, 3, 2),
      entry_pos: { x: 22, y: 4 },
      initial_availability: "active",
      clean_ms: 16000
    },
    {
      id: "cent-1",
      name_zh: "高速冷冻离心机",
      kind: "centrifuge",
      footprint: rectFootprint(21, 6, 3, 2),
      entry_pos: { x: 22, y: 8 },
      initial_availability: "active",
      clean_ms: 18000
    },
    {
      id: "chrom-1",
      name_zh: "ÄKTA 层析系统",
      kind: "chromatography",
      footprint: rectFootprint(28, 2, 3, 2),
      entry_pos: { x: 29, y: 4 },
      initial_availability: "active",
      clean_ms: 22000
    },
    {
      id: "tff-1",
      name_zh: "超滤浓缩 TFF",
      kind: "tff",
      footprint: rectFootprint(28, 6, 3, 2),
      entry_pos: { x: 29, y: 8 },
      initial_availability: "active",
      clean_ms: 22000
    },
    {
      id: "archive-1",
      name_zh: "-80℃ 留样归档柜",
      kind: "archive",
      footprint: rectFootprint(14, 16, 4, 2),
      entry_pos: { x: 15, y: 15 },
      initial_availability: "active",
      clean_ms: 0,
      archive_capacity: 64
    },
    {
      id: "ana-1",
      name_zh: "UPLC 分析仪 01",
      kind: "analytics",
      footprint: rectFootprint(21, 15, 3, 2),
      entry_pos: { x: 22, y: 14 },
      initial_availability: "active",
      clean_ms: 20000
    },
    {
      id: "ana-2",
      name_zh: "UPLC 分析仪 02",
      kind: "analytics",
      footprint: rectFootprint(21, 19, 3, 2),
      entry_pos: { x: 22, y: 18 },
      initial_availability: "standby",
      clean_ms: 20000
    },
    {
      id: "tool-dock-1",
      name_zh: "CIP 洗消灭菌站",
      kind: "tool_dock",
      footprint: rectFootprint(28, 16, 4, 2),
      entry_pos: { x: 29, y: 15 },
      initial_availability: "active",
      clean_ms: 0
    }
  ],
  materials: [
    { id: "buffer_salt", name_zh: "纯化缓冲液盐包", unit_zh: "套", initial_stock: 8 },
    { id: "prep_kit", name_zh: "样品制备试剂盒", unit_zh: "份", initial_stock: 6 },
    { id: "filter_cassette", name_zh: "TFF 超滤膜包", unit_zh: "片", initial_stock: 6 }
  ],
  tools: [
    {
      id: "tool-cip-1",
      name_zh: "CIP 清洁套件 01",
      dock_station_id: "tool-dock-1",
      initially_accepting: true
    },
    {
      id: "tool-cip-2",
      name_zh: "CIP 清洁套件 02",
      dock_station_id: "tool-dock-1",
      initially_accepting: true
    }
  ],
  workers: [
    {
      id: "w-lin",
      name_zh: "林然",
      start_pos: { x: 15, y: 11 },
      walk_ms_per_tile: 380,
      initially_active: true,
      preferences: {
        buffer_prep: 1,
        prep: 1,
        centrifuge: 2,
        chromatography: 2,
        tff: 3,
        analytics: 3,
        archive: 2,
        cleaning: 3
      },
      initial_schedule: dayShiftSchedule,
      shift_label_zh: "白班 (08-18)"
    },
    {
      id: "w-xu",
      name_zh: "许言",
      start_pos: { x: 22, y: 11 },
      walk_ms_per_tile: 380,
      initially_active: true,
      preferences: {
        buffer_prep: 2,
        prep: 2,
        centrifuge: 1,
        chromatography: 2,
        tff: 2,
        analytics: 1,
        archive: 1,
        cleaning: 1
      },
      initial_schedule: dayShiftSchedule,
      shift_label_zh: "白班 (08-18)"
    },
    {
      id: "w-chen",
      name_zh: "陈澄",
      start_pos: { x: 29, y: 11 },
      walk_ms_per_tile: 380,
      initially_active: true,
      preferences: {
        buffer_prep: 3,
        prep: 2,
        centrifuge: 2,
        chromatography: 1,
        tff: 1,
        analytics: 2,
        archive: 2,
        cleaning: 2
      },
      initial_schedule: dayShiftSchedule,
      shift_label_zh: "白班 (08-18)"
    },
    {
      id: "w-shen",
      name_zh: "沈墨",
      start_pos: { x: 10, y: 11 },
      walk_ms_per_tile: 380,
      initially_active: true,
      preferences: {
        buffer_prep: 1,
        prep: 1,
        centrifuge: 1,
        chromatography: 1,
        tff: 1,
        analytics: 1,
        archive: 1,
        cleaning: 2
      },
      initial_schedule: overworkedSchedule,
      shift_label_zh: "连轴加班 (易摸鱼)"
    },
    {
      id: "w-su",
      name_zh: "苏微",
      start_pos: { x: 9, y: 23 },
      walk_ms_per_tile: 380,
      initially_active: true,
      preferences: {
        buffer_prep: 2,
        prep: 2,
        centrifuge: 2,
        chromatography: 1,
        tff: 1,
        analytics: 1,
        archive: 1,
        cleaning: 1
      },
      initial_schedule: swingShiftSchedule,
      shift_label_zh: "晚班 (14-22)"
    }
  ],
  recipes: [
    {
      id: "rcp-mab-full",
      name_zh: "单抗全流程纯化工艺 (6步)",
      stages: [
        {
          name_zh: "缓冲液配制",
          category: "buffer_prep",
          station_kind: "buffer_prep",
          manual_ms: 14000,
          auto_ms: 24000,
          consumables: { buffer_salt: 1 }
        },
        {
          name_zh: "样品制备",
          category: "prep",
          station_kind: "prep",
          manual_ms: 12000,
          auto_ms: 28000,
          consumables: { prep_kit: 1 }
        },
        {
          name_zh: "离心澄清",
          category: "centrifuge",
          station_kind: "centrifuge",
          manual_ms: 10000,
          auto_ms: 42000,
          consumables: {}
        },
        {
          name_zh: "蛋白层析纯化",
          category: "chromatography",
          station_kind: "chromatography",
          manual_ms: 14000,
          auto_ms: 95000,
          consumables: {}
        },
        {
          name_zh: "超滤浓缩 TFF",
          category: "tff",
          station_kind: "tff",
          manual_ms: 12000,
          auto_ms: 60000,
          consumables: { filter_cassette: 1 }
        },
        {
          name_zh: "UPLC 纯度分析",
          category: "analytics",
          station_kind: "analytics",
          manual_ms: 10000,
          auto_ms: 75000,
          consumables: {}
        },
        {
          name_zh: "冷链归档入库",
          category: "archive",
          station_kind: "archive",
          manual_ms: 8000,
          consumables: {}
        }
      ]
    },
    {
      id: "rcp-fast-qc",
      name_zh: "中控样品快检工艺",
      stages: [
        {
          name_zh: "样品制备",
          category: "prep",
          station_kind: "prep",
          manual_ms: 10000,
          auto_ms: 22000,
          consumables: { prep_kit: 1 }
        },
        {
          name_zh: "UPLC 快检",
          category: "analytics",
          station_kind: "analytics",
          manual_ms: 9000,
          auto_ms: 48000,
          consumables: {}
        },
        {
          name_zh: "归档入库",
          category: "archive",
          station_kind: "archive",
          manual_ms: 7000,
          consumables: {}
        }
      ]
    }
  ],
  initial_orders: [
    { order_code: "ORD-MAB-01", recipe_id: "rcp-mab-full", priority: "urgent" },
    { order_code: "ORD-MAB-02", recipe_id: "rcp-mab-full", priority: "high" },
    { order_code: "ORD-MAB-03", recipe_id: "rcp-mab-full", priority: "normal" },
    { order_code: "ORD-MAB-04", recipe_id: "rcp-mab-full", priority: "normal" },
    { order_code: "ORD-QC-05", recipe_id: "rcp-fast-qc", priority: "high" },
    { order_code: "ORD-QC-06", recipe_id: "rcp-fast-qc", priority: "normal" },
    { order_code: "ORD-MAB-07", recipe_id: "rcp-mab-full", priority: "low" },
    { order_code: "ORD-MAB-08", recipe_id: "rcp-mab-full", priority: "low" }
  ]
};

fs.writeFileSync(
  path.join(repoDir, "scenarios", "pd_campus_v3.json"),
  JSON.stringify(scenario, null, 2)
);
console.log("Generated scenarios/pd_campus_v3.json cleanly.");

const autonomousScenario = {
  ...scenario,
  scenario_id: "pd_campus_autonomous",
  name_zh: "自治研发园区（自主接活 · 任务指派）",
  description_zh: "研究员按个人分工与路程自主选择实验和清洁任务，生活需求与排班决定接活时机。可在工作面板切换集中派工、自治与等待指派，并在任务面板查看阻塞和安排人员。",
  work_selection_mode: "autonomous"
};
fs.writeFileSync(
  path.join(repoDir, "scenarios", "pd_campus_autonomous.json"),
  JSON.stringify(autonomousScenario, null, 2) + "\n"
);
console.log("Generated scenarios/pd_campus_autonomous.json cleanly.");
