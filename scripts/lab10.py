"""Generate a fictional Labcosm service facility. All times and outcomes are game data."""
import argparse
import csv
import json
import random
from pathlib import Path

BUNDLE = Path(__file__).resolve().parents[1] / "crates/sim-operations/lab10.json"
SEED = 2026
# Room extents include usable floor only. Each department has its own window
# on the central aisle. Cabinet bins can share a physical point.
ROOMS = [
    ("配液服务", 0, 7, 0, [4], "cabinet"),
    ("上游项目室", 9, 20, 0, [11, 18], "console"),
    ("下游项目室", 22, 35, 0, [24, 32], "worktable"),
    ("受理与物资", 0, 6, 14, [3], "counter"),
    ("公共保障", 8, 14, 14, [12], "cart"),
    ("分析甲室", 16, 21, 14, [18], "display"),
    ("分析乙室", 23, 28, 14, [25], "cabinet"),
    ("复核与交付", 30, 35, 14, [32], "whiteboard"),
]
# Label, art, footprint origin, virtual occupancy, window x. No lab process parameters.
DESKS = [
    ("受理", "supply_rack", 1, 17, 4, 1),
    ("配液", "mixer_bench", 2, 1, 10, 6),
    ("上游甲", "bioreactor", 10, 1, 19, 13),
    ("上游乙", "pilot_bioreactor", 16, 1, 14, 16),
    ("下游甲", "chromatography_skid", 23, 1, 16, 26),
    ("下游乙", "filtration_skid", 30, 1, 12, 30),
    ("保障", "parts_washer", 9, 17, 7, 9),
    ("分析甲", "qc_analyzer", 17, 17, 18, 16),
    ("分析乙", "analytical_bench", 24, 17, 13, 27),
    ("交付", "report_desk", 31, 17, 6, 34),
]
STAFF = [
    ("林舟", [1, 7]), ("乔宁", [2]), ("宋远", [3, 4]), ("叶青", [4, 3, 2]),
    ("周岚", [5, 6]), ("高阳", [6, 5, 7]), ("江禾", [7, 1, 2]),
    ("许微", [8, 9]), ("陈星", [9]), ("陆白", [10]),
]
SETUP = [1, 2, 3, 5]
DELAY = [2, 5, 8, 12]


def pos(x, y):
    return dict(x=x, y=y)


def slot(i, name, x, y, access):
    return dict(id=i, name=name, pos=pos(x, y), interaction_pos=pos(x, access),
                storage_condition="ambient", transfer_ticks=1)


def facility(jobs, windows):
    walls = {(x, y) for x in range(36) for y in [7, 13]}
    doors, stations, relays, bins, samples, people, profiles = [], [], [], [], [], [], []
    rooms = [dict(id=1, name="共享交接廊", seed_pos=pos(0, 10))]
    for name, left, right, y, gates, furnishing in ROOMS:
        if left:
            walls.update((left-1, row) for row in range(y, y+7))
        for x in gates:
            row = 13 if y else 7
            walls.remove((x, row))
            doors.append(dict(id=len(doors)+1, name=name, pos=pos(x, row),
                              kind="airlock", traversal_ticks=2))
        kind = {"分析甲室": "analytical_lab", "分析乙室": "analytical_lab",
                "复核与交付": "office_rest"}.get(name, "general_lab")
        fixtures = [dict(kind=furnishing, pos=pos(right, y+3)),
                    dict(kind="cabinet", pos=pos(left, y+4 if y else 1), size=dict(width=1, height=2))]
        if not y:
            fixtures.append(dict(kind="worktable", pos=pos(right-1, 1),
                                 size=dict(width=2, height=1)))
            fixtures.append(dict(kind="stool", pos=pos(right, 2)))
        else:
            fixtures.append(dict(kind="bin" if kind != "office_rest" else "chair",
                                 pos=pos(right, y+5)))
        rooms.append(dict(id=len(rooms)+1, name=name, kind=kind, seed_pos=pos(left, y+3),
                          furnishings=fixtures))
    window_x = {DESKS[i-1][5] for i in windows}
    rooms[0]["floor_markings"] = [
        dict(kind="yellow_outline", pos=pos(x, 8 if y == 1 else 12))
        for _, _, _, y, _, x in DESKS if x in window_x]
    for i, (job, window) in enumerate(zip(jobs, windows, strict=True), 1):
        name = job["id"]
        _, _, _, y, _, x = DESKS[window-1]
        bins.append(slot(i, name, x, 8 if y == 1 else 12, 9 if y == 1 else 11))
        samples.append(dict(id=i, name=name, home_slot=i, storage_condition="ambient"))
    for i, (name, art, x, y, occupancy, _) in enumerate(DESKS, 1):
        access = 3 if y == 1 else 16
        stations.append(dict(id=i, name=name, archetype=art, footprint_pos=pos(x, y),
                             footprint_size=dict(width=3, height=2),
                             interaction_pos=pos(x+1, access), default_check_duration_ticks=4,
                             equipment=dict(legacy_device_commands=True, output_capacity=1, supply_loss="pause"),
                             physical_mode=dict(load_ticks=1, auto_ticks=occupancy, unload_ticks=1,
                                                start_trigger="ExplicitStart",
                                                completion_disposition="EjectToOutput")))
        if i in (2, 3, 4, 5, 6, 8, 9):
            bins.append(slot(len(bins)+1, name+"中转", x+3, 2 if y == 1 else 17, access))
            relays.append(dict(station=i, slot=len(bins)))
    for i, (name, zones) in enumerate(STAFF, 1):
        role, _, x, y, _, _ = DESKS[zones[0]-1]
        people.append(dict(id=i, name=name+"·"+role, pos=pos(x+1, 5 if y == 1 else 15)))
        profiles.append(dict(worker=i, zones=zones, preferred=zones[0], shift=(i*17) % 160,
                             duration=139, skill=6))
    scene = dict(schema_version="pd-world-s17-scenario-v1", id="lab10", title="十人实验室",
                 room=dict(width=36, height=21), room_zones=rooms, doors=doors,
                 obstacles=[pos(*p) for p in sorted(walls)], worker=people[0],
                 extra_workers=people[1:], station=stations[0], extra_stations=stations[1:],
                 storage_slots=bins, samples=samples)
    return scene, profiles, relays

def generate(seed=SEED, projects=3):
    if not 1 <= projects <= 8:
        raise ValueError("expected one to eight full commissions")
    rng = random.Random(seed)
    jobs, windows, draws = [], [], {}

    def issue(name, stations, window, arrival, due, needs=(), *, negative=None, p=100, value=0):
        # No dispatch here. The game's local office selects the actual person and station.
        eligible = [i for i, (_, zones) in enumerate(STAFF, 1) if set(stations) <= set(zones)]
        # Ownership follows the primary duty in the roster, never a desk's number.
        leads = [i for i in eligible if STAFF[i-1][1][0] == stations[0]]
        if len(leads) != 1:
            raise ValueError(f"{name} needs one qualified primary lead")
        required = dict.fromkeys(needs, True)
        if negative:
            required[negative] = False
        jobs.append(dict(id=name, arrival=arrival, due=due, p=p, weight=value,
                         owner=leads[0], eligible=eligible, stations=stations, requires=required))
        draws[name] = dict(ok=rng.randrange(100) < p, setup=rng.choice(SETUP), delay=rng.choice(DELAY))
        windows.append(window)
        return name

    common = issue("公共·开班确认", [7], 7, 0, 120)
    for i in range(projects+1):
        external = i == projects
        code = "X" if external else chr(65+i)
        start = 35 if external else i*68
        due = start + (400 if external else 680 + rng.randrange(120))

        def ticket(label, stations, window, needs, **opts):
            return issue(code+"·"+label, stations, window, start, due, needs, **opts)

        entry = ticket("受理", [1], 1, [])
        if external:
            # An unrelated customer wants only a combined report.
            source, window = entry, 1
        else:
            support = ticket("物资核对", [7], 1, [entry, common])
            north = ticket("配液上游单", [2], 2, [entry, common])
            south = ticket("配液下游单", [2], 2, [entry, common])
            # A fictional customer may restrict a ticket to one service desk.
            options = random.Random(seed+i).choice([[3, 4], [4], [3]])
            up = ticket("上游委托", options, 2, [north, support])
            source = ticket("下游委托", [5, 6], 3, [up, south])
            window = 5
        left = ticket("分析甲回执", [8], window, [source])
        right = ticket("分析乙回执", [9], window, [source], p=75)
        # Both possible outcomes wait for *delivered* reports. No missing-as-false.
        review = ticket("汇审", [10], 8, [left, right])
        fix = ticket("补件受理", [1], 9, [left], negative=right)
        amended = ticket("补件复核", [10], 1, [fix])
        ticket("交付", [10], 10, [review], value=1)
        ticket("补件交付", [10], 10, [amended], value=1)

    scene, profiles, relays = facility(jobs, windows)
    rules = dict(profiles=profiles, rights=["priority", "lead", "assign", "negotiate", "zone", "duty"],
                 policy=dict(priority="conditional", arbitration="rotate", persistence="event",
                             fallback=True), pickup_order="ready", cooperation=True,
                 communication=2, rest_after=64, rest_length=7, lease=40, cleanup=2,
                 supply=9, replenish=9, practice=True, relays=relays)
    return dict(version="operations-world-v2", scene=scene, period=160, horizon=1280+160*projects,
                jobs=jobs, draws=draws, rules=rules, private_sensors=True,
                prior=dict(timing=dict(setup=SETUP, delay=DELAY)), channels=["ask", "camera", "panel"],
                away=[[2, 90, 135]], outages=[[9, 180, 230]], handoff=[[0, 5]],
                goals=[dict(at=0, version=1, direction="max", unit="projects", settle="sum",
                            rule=["*", ["*", "ok", "weight"], ["<=", "tick", "due"]])])


def encode(case):
    return json.dumps(case, ensure_ascii=False, indent=2)+"\n"


def export(case, path):
    with path.open("w", newline="", encoding="utf-8-sig") as f:
        out = csv.writer(f)
        out.writerow(["工单", "公布拍", "交期", "负责人", "合格人员", "可用工位", "全部所需回执",
                      "正回执概率%", "按期交付分"])
        for j in case["jobs"]:
            out.writerow([j["id"], j["arrival"], j["due"], STAFF[j["owner"]-1][0],
                          "、".join(STAFF[n-1][0] for n in j["eligible"]),
                          "、".join(DESKS[n-1][0] for n in j["stations"]),
                          "、".join(k+("通过" if v else "未通过") for k, v in j["requires"].items()),
                          j["p"], j["weight"]])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seed", type=int, default=SEED)
    parser.add_argument("--projects", type=int, default=3)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--csv", type=Path)
    args = parser.parse_args()
    manifest = generate(args.seed, args.projects)
    args.output.write_text(encode(manifest), encoding="utf8", newline="\n")
    if args.csv:
        export(manifest, args.csv)
