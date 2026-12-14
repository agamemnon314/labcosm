"""Exercise the ten-person facility via the production JSON-lines adapter."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from unittest.mock import patch

from lab10 import BUNDLE, STAFF, encode, generate


def play(case):
    with tempfile.TemporaryDirectory() as tmp:
        fixture, trace = Path(tmp)/"case.json", Path(tmp)/"trace.json"
        fixture.write_text(encode(case), encoding="utf8")
        with subprocess.Popen([os.environ.get("SHIFT_CLI", "sim-cli"), "shift", fixture, trace],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              text=True, encoding="utf8") as cli:
            while True:
                frame = json.loads(cli.stdout.readline())
                if frame.get("end"):
                    break
                t = frame["tick"]
                cmd = dict(id=f"d{t}", tick=t, version=frame["goal"]["version"],
                           epoch=frame["epoch"], role=frame["role"], commands=[])
                print(json.dumps(cmd), file=cli.stdin, flush=True)
            if cli.wait(timeout=20):
                raise RuntimeError("sim-cli shift failed")
        return frame, json.loads(trace.read_bytes())


def verify_join(frame, code):
    offers = {c["id"]: c["offer"] for c in frame["commitments"]}
    reports = {r["id"]: r for r in frame["reports"]}
    left = reports.get(code+"·分析甲回执")
    right = reports.get(code+"·分析乙回执")
    for label, expected in [("汇审", True), ("补件受理", False)]:
        target = None
        if left and right and left["ok"] and right["ok"] == expected:
            target = max(left["tick"], right["tick"])
        if offers.get(code+"·"+label) != target:
            raise ValueError("joint review opened without its exact receipts")


class LabTest(unittest.TestCase):
    def test_join_waits_for_both_reports(self):
        for last in ("甲", "乙"):
            case = generate(projects=1)
            draws = case["draws"]
            for name in ("甲", "乙"):
                draws[f"A·分析{name}回执"].update(ok=True, delay=320 if name == last else 1)
            frame, _ = play(case)
            times = {r["id"]: r["tick"] for r in frame["reports"]}
            self.assertEqual(times[f"A·分析{last}回执"],
                             max(times["A·分析甲回执"], times["A·分析乙回执"]))
            verify_join(frame, "A")
            # Do not derive the expected gate from the manifest under test.
            join = next(j for j in case["jobs"] if j["id"] == "A·汇审")
            del join["requires"][f"A·分析{last}回执"]
            broken, _ = play(case)
            with self.assertRaisesRegex(ValueError, "exact receipts"):
                verify_join(broken, "A")

    def test_negative_and_missing_are_different(self):
        case = generate(projects=1)
        result = case["draws"]["A·分析乙回执"]
        result.update(ok=False, delay=200)
        frame, _ = play(case)
        verify_join(frame, "A")
        self.assertIn("A·补件交付", [r["id"] for r in frame["reports"]])
        result.update(delay=3000)
        frame, _ = play(case)
        self.assertNotIn("A·分析乙回执", [r["id"] for r in frame["reports"]])
        verify_join(frame, "A")

    def test_owner_follows_roster(self):
        roster = list(reversed(STAFF))
        with patch("lab10.STAFF", roster):
            case = generate()
        for job in case["jobs"]:
            self.assertIn(job["owner"], job["eligible"])
            self.assertEqual(roster[job["owner"]-1][1][0], job["stations"][0])

    def test_bundle_and_physical_chain(self):
        case = generate()
        self.assertEqual(BUNDLE.read_text(encoding="utf8"), encode(case))
        self.assertNotEqual(case["draws"], generate(17)["draws"])
        frame, trace = play(case)
        jobs = {j["id"]: j for j in case["jobs"]}
        reports = {r["id"]: r for r in trace["reports"]}
        self.assertEqual(len(reports), len(trace["reports"]))
        offers = {c["id"]: c["offer"] for c in frame["commitments"]}
        self.assertEqual(len(offers), len(frame["commitments"]))
        self.assertEqual(set(offers), set(reports))
        self.assertEqual({name for name in reports if jobs[name]["weight"]},
                         {c+("·交付" if reports[c+"·分析乙回执"]["ok"] else "·补件交付")
                          for c in "ABCX"})
        for code in "ABCX":
            verify_join(frame, code)
        for code in "ABC":
            for key in ["物资核对", "配液上游单", "配液下游单", "上游委托", "下游委托"]:
                self.assertIn(code+"·"+key, reports)
            self.assertGreaterEqual(offers[code+"·上游委托"], reports[code+"·配液上游单"]["tick"])
            self.assertGreaterEqual(offers[code+"·下游委托"], reports[code+"·配液下游单"]["tick"])
        self.assertNotIn("X·上游委托", jobs)
        self.assertEqual(trace["activity"]["issued"], len(offers))
        stations, workers = set(), set()
        profiles = {p["worker"]: p["zones"] for p in case["rules"]["profiles"]}
        for row in trace["log"]:
            if "physical" not in row:
                continue
            job = jobs[row["job"]]
            self.assertGreaterEqual(row["tick"], offers[row["job"]])
            self.assertEqual(row["lead"], job["owner"])
            action = row["action"]
            person = action.get("worker_id")
            station = action.get("station_id")
            if person:
                self.assertIn(person, job["eligible"])
                workers.add(person)
            if station:
                self.assertIn(station, job["stations"])
                stations.add(station)
                if person:
                    self.assertIn(station, profiles[person])
        self.assertEqual(workers, set(range(1, 11)))
        self.assertEqual(stations, set(range(1, 11)))


if __name__ == "__main__":
    unittest.main()
