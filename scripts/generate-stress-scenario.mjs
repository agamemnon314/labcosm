import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoDir = path.resolve(__dirname, "..");

const width = 44;
const height = 22;
const tiles = [];
for (let y = 0; y < height; y++) {
  for (let x = 0; x < width; x++) {
    if (y === 0 || y === height - 1 || x === 0 || x === width - 1) {
      tiles.push("wall");
    } else {
      tiles.push("floor");
    }
  }
}

const stations = [
  {
    id: "storage-1",
    name_zh: "主库房",
    kind: "storage",
    footprint: [{ x: 1, y: 1 }],
    entry_pos: { x: 2, y: 1 },
    initial_availability: "active",
    clean_ms: 0
  },
  {
    id: "tool-dock-1",
    name_zh: "总工具架",
    kind: "tool_dock",
    footprint: [{ x: 1, y: 20 }],
    entry_pos: { x: 2, y: 20 },
    initial_availability: "active",
    clean_ms: 0
  },
  {
    id: "archive-1",
    name_zh: "总归档架",
    kind: "archive",
    footprint: [{ x: 42, y: 20 }],
    entry_pos: { x: 41, y: 20 },
    initial_availability: "active",
    clean_ms: 0,
    archive_capacity: 512
  }
];

for (let i = 0; i < 12; i++) {
  const x = 4 + i * 3;
  stations.push({
    id: `prep-${i + 1}`,
    name_zh: `制备台 ${i + 1}`,
    kind: "prep",
    footprint: [{ x, y: 2 }],
    entry_pos: { x, y: 3 },
    initial_availability: "active",
    clean_ms: 8000
  });
  stations.push({
    id: `chrom-${i + 1}`,
    name_zh: `层析 ${i + 1}`,
    kind: "chromatography",
    footprint: [{ x, y: 7 }],
    entry_pos: { x, y: 8 },
    initial_availability: "active",
    clean_ms: 10000
  });
  stations.push({
    id: `ana-${i + 1}`,
    name_zh: `分析仪 ${i + 1}`,
    kind: "analytics",
    footprint: [{ x, y: 13 }],
    entry_pos: { x, y: 14 },
    initial_availability: "active",
    clean_ms: 10000
  });
}

const tools = [];
for (let i = 0; i < 8; i++) {
  tools.push({
    id: `tool-clean-${i + 1}`,
    name_zh: `清洁工具 ${i + 1}`,
    dock_station_id: "tool-dock-1",
    initially_accepting: true
  });
}

const workers = [];
for (let i = 0; i < 50; i++) {
  const x = 2 + (i % 20) * 2;
  const y = 5 + Math.floor(i / 20) * 5;
  workers.push({
    id: `w-${String(i + 1).padStart(2, "0")}`,
    name_zh: `研究员 ${i + 1}`,
    start_pos: { x, y },
    walk_ms_per_tile: 400,
    initially_active: true,
    preferences: {
      prep: (i % 3) + 1,
      chromatography: ((i + 1) % 3) + 1,
      analytics: ((i + 2) % 3) + 1,
      archive: 1,
      cleaning: (i % 4) + 1
    }
  });
}

const initial_orders = [];
for (let i = 0; i < 240; i++) {
  const prios = ["urgent", "high", "normal", "low"];
  initial_orders.push({
    order_code: `ORD-STR-${String(i + 1).padStart(3, "0")}`,
    recipe_id: "rcp-stress",
    priority: prios[i % prios.length]
  });
}

const scenario = {
  schema_version: "pd-world-scenario-v1",
  scenario_id: "stress_synthetic",
  name_zh: "50人240单合成压力场景",
  description_zh: "50 名研究员、240 份订单（每单 4 道工序共 960 个阶段实例）的吞吐与事件队列基准测试场景。",
  map: {
    width,
    height,
    tiles,
    rooms: [
      { room_id: "hall", name_zh: "高通量合成与分析大厅", x: 1, y: 1, width: 42, height: 20 }
    ]
  },
  stations,
  materials: [
    { id: "prep_kit", name_zh: "准备试剂盒", unit_zh: "份", initial_stock: 300 }
  ],
  tools,
  workers,
  recipes: [
    {
      id: "rcp-stress",
      name_zh: "高通量四步工艺",
      stages: [
        { name_zh: "制备", category: "prep", station_kind: "prep", manual_ms: 10000, auto_ms: 20000, consumables: { prep_kit: 1 } },
        { name_zh: "层析", category: "chromatography", station_kind: "chromatography", manual_ms: 10000, auto_ms: 40000, consumables: {} },
        { name_zh: "分析", category: "analytics", station_kind: "analytics", manual_ms: 10000, auto_ms: 50000, consumables: {} },
        { name_zh: "归档", category: "archive", station_kind: "archive", manual_ms: 5000, consumables: {} }
      ]
    }
  ],
  initial_orders
};

fs.writeFileSync(
  path.join(repoDir, "scenarios", "stress_synthetic.json"),
  JSON.stringify(scenario, null, 2)
);
console.log("Generated scenarios/stress_synthetic.json");
