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

function build31x20Map() {
  const width = 31;
  const height = 20;
  const tiles = [];
  const doors = new Set(["5,8", "15,8", "25,8", "5,11", "15,11", "25,11"]);

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const key = `${x},${y}`;
      if (doors.has(key)) {
        tiles.push("door");
      } else if (
        y === 0 ||
        y === height - 1 ||
        x === 0 ||
        x === width - 1 ||
        y === 8 ||
        y === 11 ||
        ((x === 10 || x === 20) && (y <= 7 || y >= 12))
      ) {
        tiles.push("wall");
      } else {
        tiles.push("floor");
      }
    }
  }

  const rooms = [
    { room_id: "materials_room", name_zh: "物料间", x: 1, y: 1, width: 9, height: 7 },
    { room_id: "prep_room", name_zh: "实验准备", x: 11, y: 1, width: 9, height: 7 },
    { room_id: "chrom_room", name_zh: "纯化工艺", x: 21, y: 1, width: 9, height: 7 },
    { room_id: "corridor", name_zh: "共享走廊", x: 1, y: 9, width: 29, height: 2 },
    { room_id: "archive_room", name_zh: "研究员 · 样本归档", x: 1, y: 12, width: 9, height: 7 },
    { room_id: "analytics_room", name_zh: "分析检测", x: 11, y: 12, width: 9, height: 7 },
    { room_id: "cleaning_room", name_zh: "清洗 · 维护", x: 21, y: 12, width: 9, height: 7 }
  ];

  return { width, height, tiles, rooms };
}

function standardStations({ ana1 = "active", ana2 = "standby", cleanMs = 20000 } = {}) {
  return [
    {
      id: "storage-1",
      name_zh: "耗材库",
      kind: "storage",
      footprint: rectFootprint(3, 3, 4, 2),
      entry_pos: { x: 5, y: 5 },
      initial_availability: "active",
      clean_ms: 0
    },
    {
      id: "prep-1",
      name_zh: "准备台 01",
      kind: "prep",
      footprint: rectFootprint(12, 2, 3, 2),
      entry_pos: { x: 13, y: 4 },
      initial_availability: "active",
      clean_ms: cleanMs
    },
    {
      id: "prep-2",
      name_zh: "准备台 02",
      kind: "prep",
      footprint: rectFootprint(16, 5, 3, 2),
      entry_pos: { x: 15, y: 6 },
      initial_availability: "active",
      clean_ms: cleanMs
    },
    {
      id: "chrom-1",
      name_zh: "层析系统 01",
      kind: "chromatography",
      footprint: rectFootprint(22, 2, 3, 2),
      entry_pos: { x: 23, y: 4 },
      initial_availability: "active",
      clean_ms: Math.round(cleanMs * 1.5)
    },
    {
      id: "chrom-2",
      name_zh: "层析系统 02",
      kind: "chromatography",
      footprint: rectFootprint(26, 5, 3, 2),
      entry_pos: { x: 25, y: 6 },
      initial_availability: "active",
      clean_ms: Math.round(cleanMs * 1.5)
    },
    {
      id: "archive-1",
      name_zh: "完成样本架",
      kind: "archive",
      footprint: rectFootprint(3, 14, 4, 2),
      entry_pos: { x: 5, y: 13 },
      initial_availability: "active",
      clean_ms: 0,
      archive_capacity: 64
    },
    {
      id: "ana-1",
      name_zh: "分析仪 01",
      kind: "analytics",
      footprint: rectFootprint(12, 13, 3, 2),
      entry_pos: { x: 13, y: 15 },
      initial_availability: ana1,
      clean_ms: Math.round(cleanMs * 1.25)
    },
    {
      id: "ana-2",
      name_zh: "分析仪 02",
      kind: "analytics",
      footprint: rectFootprint(16, 16, 3, 2),
      entry_pos: { x: 15, y: 16 },
      initial_availability: ana2,
      clean_ms: Math.round(cleanMs * 1.25)
    },
    {
      id: "tool-dock-1",
      name_zh: "共享清洁站",
      kind: "tool_dock",
      footprint: rectFootprint(23, 14, 4, 2),
      entry_pos: { x: 25, y: 13 },
      initial_availability: "active",
      clean_ms: 0
    }
  ];
}

const standardWorkers = [
  {
    id: "w-lin",
    name_zh: "林然",
    start_pos: { x: 5, y: 9 },
    walk_ms_per_tile: 450,
    initially_active: true,
    preferences: { prep: 1, archive: 2, chromatography: 2, analytics: 3, cleaning: 3 }
  },
  {
    id: "w-zhou",
    name_zh: "许言",
    start_pos: { x: 15, y: 9 },
    walk_ms_per_tile: 450,
    initially_active: true,
    preferences: { analytics: 1, cleaning: 1, archive: 1, chromatography: 2, prep: 3 }
  },
  {
    id: "w-chen",
    name_zh: "陈澄",
    start_pos: { x: 25, y: 9 },
    walk_ms_per_tile: 450,
    initially_active: true,
    preferences: { chromatography: 1, prep: 2, archive: 2, cleaning: 2, analytics: 2 }
  }
];

const standardRecipe = {
  id: "rcp-pd-standard",
  name_zh: "标准蛋白纯化与分析工艺",
  stages: [
    {
      name_zh: "样品制备",
      category: "prep",
      station_kind: "prep",
      manual_ms: 30000,
      auto_ms: 60000,
      consumables: { prep_kit: 1 }
    },
    {
      name_zh: "层析纯化",
      category: "chromatography",
      station_kind: "chromatography",
      manual_ms: 25000,
      auto_ms: 180000,
      consumables: {}
    },
    {
      name_zh: "分析检测",
      category: "analytics",
      station_kind: "analytics",
      manual_ms: 20000,
      auto_ms: 240000,
      consumables: {}
    },
    {
      name_zh: "样品归档",
      category: "archive",
      station_kind: "archive",
      manual_ms: 15000,
      consumables: {}
    }
  ]
};

const map = build31x20Map();

function writeScenario(filename, obj) {
  fs.writeFileSync(
    path.join(repoDir, "scenarios", filename),
    JSON.stringify(obj, null, 2)
  );
}

// 1. pd_baseline.json
writeScenario("pd_baseline.json", {
  schema_version: "pd-world-scenario-v1",
  scenario_id: "pd_baseline",
  name_zh: "PD 实验室基线场景（3人6单4份耗材）",
  description_zh:
    "默认演示与缺料恢复基线：3名研究员（林然/许言/陈澄）、6份实验订单、仅4份准备试剂盒、2制备台、2层析系统、1启用+1备用分析仪、1套共享清洁套件。",
  map,
  stations: standardStations({ ana1: "active", ana2: "standby" }),
  materials: [
    { id: "prep_kit", name_zh: "样品准备试剂盒", unit_zh: "份", initial_stock: 4 }
  ],
  tools: [
    {
      id: "tool-clean-1",
      name_zh: "共享清洁套件",
      dock_station_id: "tool-dock-1",
      initially_accepting: true
    }
  ],
  workers: standardWorkers,
  recipes: [standardRecipe],
  initial_orders: [
    { order_code: "ORD-PD-1", recipe_id: "rcp-pd-standard", priority: "high" },
    { order_code: "ORD-PD-2", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-PD-3", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-PD-4", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-PD-5", recipe_id: "rcp-pd-standard", priority: "low" },
    { order_code: "ORD-PD-6", recipe_id: "rcp-pd-standard", priority: "low" }
  ]
});

// 2. blocked_analysis.json
writeScenario("blocked_analysis.json", {
  schema_version: "pd-world-scenario-v1",
  scenario_id: "blocked_analysis",
  name_zh: "下游分析全停阻塞场景",
  description_zh:
    "两台分析仪初始均停接新单（Draining），上游制备与层析产出占满单槽输出位并向上游传播阻塞。",
  map,
  stations: standardStations({ ana1: "draining", ana2: "draining" }),
  materials: [
    { id: "prep_kit", name_zh: "样品准备试剂盒", unit_zh: "份", initial_stock: 8 }
  ],
  tools: [
    {
      id: "tool-clean-1",
      name_zh: "共享清洁套件",
      dock_station_id: "tool-dock-1",
      initially_accepting: true
    }
  ],
  workers: standardWorkers,
  recipes: [standardRecipe],
  initial_orders: [
    { order_code: "ORD-BLK-1", recipe_id: "rcp-pd-standard", priority: "high" },
    { order_code: "ORD-BLK-2", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-BLK-3", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-BLK-4", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-BLK-5", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-BLK-6", recipe_id: "rcp-pd-standard", priority: "low" }
  ]
});

// 3. fault_recovery.json
writeScenario("fault_recovery.json", {
  schema_version: "pd-world-scenario-v1",
  scenario_id: "fault_recovery",
  name_zh: "故障注入与恢复验收场景",
  description_zh:
    "配合故障与干预命令日志验证故障暂停、剩余工时核算、generation 失效及修复恢复。",
  map,
  stations: standardStations({ ana1: "active", ana2: "standby" }),
  materials: [
    { id: "prep_kit", name_zh: "样品准备试剂盒", unit_zh: "份", initial_stock: 8 }
  ],
  tools: [
    {
      id: "tool-clean-1",
      name_zh: "共享清洁套件",
      dock_station_id: "tool-dock-1",
      initially_accepting: true
    }
  ],
  workers: standardWorkers,
  recipes: [standardRecipe],
  initial_orders: [
    { order_code: "ORD-FLT-1", recipe_id: "rcp-pd-standard", priority: "high" },
    { order_code: "ORD-FLT-2", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-FLT-3", recipe_id: "rcp-pd-standard", priority: "normal" },
    { order_code: "ORD-FLT-4", recipe_id: "rcp-pd-standard", priority: "normal" }
  ]
});

// 4. analysis_capacity_controlled.json
{
  const stations = standardStations({ ana1: "active", ana2: "standby", cleanMs: 10000 });
  stations.push(
    {
      id: "prep-3",
      name_zh: "准备台 03",
      kind: "prep",
      footprint: rectFootprint(12, 5, 3, 2),
      entry_pos: { x: 13, y: 7 },
      initial_availability: "active",
      clean_ms: 10000
    },
    {
      id: "chrom-3",
      name_zh: "层析系统 03",
      kind: "chromatography",
      footprint: rectFootprint(22, 5, 3, 2),
      entry_pos: { x: 23, y: 7 },
      initial_availability: "active",
      clean_ms: 15000
    }
  );
  writeScenario("analysis_capacity_controlled.json", {
    schema_version: "pd-world-scenario-v1",
    scenario_id: "analysis_capacity_controlled",
    name_zh: "分析容量受控对照场景",
    description_zh:
      "上游制备与层析各 3 台、人员 5 名且耗材充足，分析仪仅 1 启用 + 1 备用，用于验证启用备用分析仪的分支比较效果。",
    map,
    stations,
    materials: [
      { id: "prep_kit", name_zh: "样品准备试剂盒", unit_zh: "份", initial_stock: 16 }
    ],
    tools: [
      { id: "tool-clean-1", name_zh: "清洁工具 1", dock_station_id: "tool-dock-1", initially_accepting: true },
      { id: "tool-clean-2", name_zh: "清洁工具 2", dock_station_id: "tool-dock-1", initially_accepting: true }
    ],
    workers: [
      { id: "w-1", name_zh: "林然", start_pos: { x: 5, y: 9 }, walk_ms_per_tile: 350, initially_active: true, preferences: { prep: 1, chromatography: 1, analytics: 1, archive: 1, cleaning: 2 } },
      { id: "w-2", name_zh: "许言", start_pos: { x: 10, y: 9 }, walk_ms_per_tile: 350, initially_active: true, preferences: { prep: 1, chromatography: 1, analytics: 1, archive: 1, cleaning: 2 } },
      { id: "w-3", name_zh: "陈澄", start_pos: { x: 15, y: 9 }, walk_ms_per_tile: 350, initially_active: true, preferences: { chromatography: 1, analytics: 1, archive: 1, cleaning: 1, prep: 2 } },
      { id: "w-4", name_zh: "沈墨", start_pos: { x: 20, y: 9 }, walk_ms_per_tile: 350, initially_active: true, preferences: { analytics: 1, archive: 1, cleaning: 1, chromatography: 2, prep: 2 } },
      { id: "w-5", name_zh: "苏微", start_pos: { x: 25, y: 9 }, walk_ms_per_tile: 350, initially_active: true, preferences: { analytics: 1, cleaning: 1, archive: 1, prep: 2, chromatography: 2 } }
    ],
    recipes: [
      {
        id: "rcp-ana-ctrl",
        name_zh: "分析瓶颈受控流程",
        stages: [
          { name_zh: "样品制备", category: "prep", station_kind: "prep", manual_ms: 15000, auto_ms: 30000, consumables: { prep_kit: 1 } },
          { name_zh: "层析纯化", category: "chromatography", station_kind: "chromatography", manual_ms: 15000, auto_ms: 45000, consumables: {} },
          { name_zh: "分析检测", category: "analytics", station_kind: "analytics", manual_ms: 20000, auto_ms: 300000, consumables: {} },
          { name_zh: "样品归档", category: "archive", station_kind: "archive", manual_ms: 10000, consumables: {} }
        ]
      }
    ],
    initial_orders: [
      { order_code: "ORD-CTL-1", recipe_id: "rcp-ana-ctrl", priority: "normal" },
      { order_code: "ORD-CTL-2", recipe_id: "rcp-ana-ctrl", priority: "normal" },
      { order_code: "ORD-CTL-3", recipe_id: "rcp-ana-ctrl", priority: "normal" },
      { order_code: "ORD-CTL-4", recipe_id: "rcp-ana-ctrl", priority: "normal" },
      { order_code: "ORD-CTL-5", recipe_id: "rcp-ana-ctrl", priority: "normal" },
      { order_code: "ORD-CTL-6", recipe_id: "rcp-ana-ctrl", priority: "normal" },
      { order_code: "ORD-CTL-7", recipe_id: "rcp-ana-ctrl", priority: "normal" },
      { order_code: "ORD-CTL-8", recipe_id: "rcp-ana-ctrl", priority: "normal" }
    ]
  });
}

// 5. cleaning_contention.json
writeScenario("cleaning_contention.json", {
  schema_version: "pd-world-scenario-v1",
  scenario_id: "cleaning_contention",
  name_zh: "共享清洁工具竞争场景",
  description_zh:
    "多台准备台同时产出待清洁，仅有 1 套共享清洁套件，验证清洁工具的互斥领取与归还后才恢复可用。",
  map,
  stations: [
    {
      id: "storage-1",
      name_zh: "耗材库",
      kind: "storage",
      footprint: rectFootprint(3, 3, 4, 2),
      entry_pos: { x: 5, y: 5 },
      initial_availability: "active",
      clean_ms: 0
    },
    {
      id: "prep-1",
      name_zh: "准备台 01",
      kind: "prep",
      footprint: rectFootprint(12, 2, 3, 2),
      entry_pos: { x: 13, y: 4 },
      initial_availability: "active",
      clean_ms: 15000
    },
    {
      id: "prep-2",
      name_zh: "准备台 02",
      kind: "prep",
      footprint: rectFootprint(16, 5, 3, 2),
      entry_pos: { x: 15, y: 6 },
      initial_availability: "active",
      clean_ms: 15000
    },
    {
      id: "archive-1",
      name_zh: "完成样本架",
      kind: "archive",
      footprint: rectFootprint(3, 14, 4, 2),
      entry_pos: { x: 5, y: 13 },
      initial_availability: "active",
      clean_ms: 0,
      archive_capacity: 16
    },
    {
      id: "tool-dock-1",
      name_zh: "共享清洁站",
      kind: "tool_dock",
      footprint: rectFootprint(23, 14, 4, 2),
      entry_pos: { x: 25, y: 13 },
      initial_availability: "active",
      clean_ms: 0
    }
  ],
  materials: [
    { id: "prep_kit", name_zh: "准备试剂盒", unit_zh: "份", initial_stock: 4 }
  ],
  tools: [
    { id: "tool-clean-1", name_zh: "唯一清洁套件", dock_station_id: "tool-dock-1", initially_accepting: true }
  ],
  workers: [
    { id: "w-1", name_zh: "林然", start_pos: { x: 5, y: 9 }, walk_ms_per_tile: 400, initially_active: true, preferences: { prep: 1, archive: 1, cleaning: 2 } },
    { id: "w-2", name_zh: "许言", start_pos: { x: 15, y: 9 }, walk_ms_per_tile: 400, initially_active: true, preferences: { prep: 1, archive: 1, cleaning: 1 } },
    { id: "w-3", name_zh: "陈澄", start_pos: { x: 25, y: 9 }, walk_ms_per_tile: 400, initially_active: true, preferences: { cleaning: 1, archive: 2, prep: 2 } }
  ],
  recipes: [
    {
      id: "rcp-clean-test",
      name_zh: "快周转制备归档",
      stages: [
        { name_zh: "快速制备", category: "prep", station_kind: "prep", manual_ms: 3000, auto_ms: 5000, consumables: { prep_kit: 1 } },
        { name_zh: "归档", category: "archive", station_kind: "archive", manual_ms: 2000, consumables: {} }
      ]
    }
  ],
  initial_orders: [
    { order_code: "ORD-CLN-1", recipe_id: "rcp-clean-test", priority: "normal" },
    { order_code: "ORD-CLN-2", recipe_id: "rcp-clean-test", priority: "normal" },
    { order_code: "ORD-CLN-3", recipe_id: "rcp-clean-test", priority: "normal" },
    { order_code: "ORD-CLN-4", recipe_id: "rcp-clean-test", priority: "normal" }
  ]
});

console.log("Generated 31x20 6-room scenarios cleanly.");
