"""Fixed counterexamples for the local UX execution gate; no repository mutation."""
from copy import deepcopy
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import subprocess
import shutil
import sys
import unittest
from tempfile import TemporaryDirectory

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("ux_guard", Path(__file__).with_name("check-ux-execution.py"))
guard = importlib.util.module_from_spec(spec)
spec.loader.exec_module(guard)
POLICY = json.loads((Path(__file__).resolve().parents[1]/guard.POLICY_PATH).read_bytes())
BASE = "1"*40


def state():
    return {
        "schema_version":1, "plan_version":"1.0.0-proposed","contract_version":"1.0.0-proposed",
        "authorization":{"mode":"bounded_batch","stages":["UX0","UX1"],"review_policy":"independent_review_before_each_successor","source":"external grant"},
        "stages":{k:{"status":"active" if k=="UX0" else "planned"} for k in guard.STAGES},
        "active_stage":"UX0","adopted_policy_commit":None,"temporary_adapters":[],"blockers":[]
    }


class ExecutionTests(unittest.TestCase):
    def states(self,s,stage="UX0",phase="active",grant=("UX0","UX1")):
        guard.check_state(s,stage,phase,set(grant),BASE,True)

    def test_single_authorized_stage(self):
        self.states(state())

    def test_second_active(self):
        s=state();s["stages"]["UX1"]["status"]="active"
        with self.assertRaises(ValueError): self.states(s)

    def test_candidate_cannot_extend_authorization(self):
        s=state();s["authorization"]["stages"].append("UX2")
        with self.assertRaises(ValueError): self.states(s)

    def test_missing_dependency(self):
        s=state();s["stages"]["UX0"]["status"]="planned";s["stages"]["UX1"]["status"]="active"
        with self.assertRaises(ValueError): self.states(s,"UX1")

    def test_policy_cannot_be_nominated_by_candidate(self):
        s=state();s["adopted_policy_commit"]="f"*40
        with self.assertRaises(ValueError): self.states(s)

    def test_due_adapter(self):
        s=state();s["stages"]["UX0"]["status"]="ready_for_review"
        s["temporary_adapters"]=[{"name":"legacy","owner":"UI","purpose":"comparison","introduced_in":"UX0","exit_assertion":"removed","remove_by":"UX0"}]
        with self.assertRaises(ValueError): self.states(s,phase="ready_for_review")

    def test_out_of_scope_and_combined_rule_change(self):
        for invalid in ("crates/sim-core/src/world/mod.rs","docs/ux/CONTRACT.md",".github/workflows/ci.yml"):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                guard.check_scope(["crates/sim-app/src/app/mod.rs",invalid],{invalid},POLICY,"UX1",False)

    def test_architecture_guards_are_protected_during_bootstrap(self):
        with self.assertRaises(ValueError):
            guard.check_scope(["scripts/check-architecture.py"],{"scripts/check-architecture.py"},POLICY,"UX0",True)

    def test_early_verification_or_acceptance(self):
        changed = state()
        changed["verified_code_commit"] = BASE
        with self.assertRaisesRegex(ValueError, "premature"):
            self.states(changed)
        for key in ("accepted_code_commit", "review_receipt"):
            changed = state()
            changed["stages"]["UX7"][key] = "invented"
            with self.assertRaisesRegex(ValueError, "unaccepted"):
                self.states(changed)

    def test_plan_only_cannot_start_work(self):
        changed = state()
        changed["authorization"]["mode"] = "plan_only"
        with self.assertRaisesRegex(ValueError, "invalid authorization"):
            self.states(changed)

    def test_fixed_research_history(self):
        row = {"path":"test.cs", "sha256":"1"*64, "symbols_reviewed":["a"], "stages":["S1"]}
        before = {"evidence_claims":[{"stage":"S1","method":"a"}], "audited_decompiled_files":[row],
                  "audited_official_source_files":[], "audited_xml_defs":[]}
        after = deepcopy(before)
        after["audited_decompiled_files"][0]["stages"].append("UX0")
        after["audited_decompiled_files"][0]["symbols_reviewed"].append("b")
        after["evidence_claims"].append({"stage":"UX0","method":"b"})
        guard.check_research(before, after, "UX0")
        for mutation in ("forget_claim", "change_old_file", "assign_another_stage"):
            broken = deepcopy(after)
            if mutation == "forget_claim":
                broken["evidence_claims"].pop(0)
            elif mutation == "change_old_file":
                broken["audited_decompiled_files"][0]["sha256"] = "2"*64
            else:
                broken["audited_decompiled_files"][0]["stages"].append("UX1")
            with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                guard.check_research(before, broken, "UX0")

    def test_version_bound_evidence(self):
        with TemporaryDirectory() as tmp:
            repo=Path(tmp);path="docs/ux/evidence/UX1/entry.md"
            (repo/path).parent.mkdir(parents=True);(repo/path).write_bytes(b"actual")
            row={"result":"passed","check":"web","path":path,"code_commit":BASE,"sha256":sha256(b"actual").hexdigest()}
            s={"verified_code_commit":BASE,"evidence":[row]}
            guard.check_evidence(s,"UX1",{"web"},repo,BASE)
            for key,value in [("result","skipped"),("code_commit","f"*40),("sha256","0"*64),("path","../other")]:
                changed=deepcopy(s);changed["evidence"][0][key]=value
                with self.subTest(key=key), self.assertRaises(ValueError):
                    guard.check_evidence(changed,"UX1",{"web"},repo,BASE)

    def test_accepted_without_external_receipt(self):
        s=state();s["stages"]["UX0"]["status"]="accepted"
        with self.assertRaises(ValueError): guard.check_receipts(Path("."),s,"UX0",None)


class RepositoryGateTest(unittest.TestCase):
    """Run the complete guard across real Git commits, review acceptance and the next stage."""

    def test_bootstrap_acceptance_successor_and_tampering(self):
        with TemporaryDirectory() as tmp:
            self.repo = Path(tmp)
            self.exercise_repository()

    def write_json(self, name, data):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8", newline="\n")

    def git(self, *args):
        return guard.git(self.repo, *args).decode().strip()

    def commit(self, msg):
        self.git("add", ".")
        self.git("-c", "user.email=fixture@example.invalid", "-c", "user.name=UX test",
                 "-c", "commit.gpgsign=false", "commit", "-qm", msg)
        return self.git("rev-parse", "HEAD")

    def run_gate(self, phase, stage, policy, tip=None, error=None):
        args = [sys.executable, str(self.repo / "scripts/check-ux-execution.py"), "--repo", str(self.repo),
                "--stage", stage, "--phase", phase, "--policy-base", policy,
                "--authorized-stages", "UX0,UX1"]
        if tip:
            args.extend(["--review-tip", tip])
        result = subprocess.run(args, capture_output=True, text=True)
        if error:
            self.assertNotEqual(result.returncode, 0)
            self.assertIn(error, result.stderr)
        else:
            self.assertEqual(result.returncode, 0, result.stderr)

    def exercise_repository(self):
        self.git("init", "-q")
        self.git("config", "core.autocrlf", "false")
        proposal = state()
        proposal["authorization"]["mode"] = "plan_only"
        self.write_json(guard.STATE_PATH, proposal)
        self.write_json("docs/ux/CONTRACT.md", "original fixed text")
        base = self.commit("proposal")
        (self.repo / "scripts").mkdir()
        shutil.copyfile(guard.__file__, self.repo / "scripts/check-ux-execution.py")
        self.write_json(guard.POLICY_PATH, POLICY)
        current = state()
        current.update(stage_base_commit=base, candidate_code_commit=None, verified_code_commit=None,
                       evidence=[], next_stage="UX0")
        self.write_json(guard.STATE_PATH, current)
        self.run_gate("active", "UX0", base)
        candidate = self.commit("guard candidate")
        evidence = []
        for key in POLICY["evidence"]["UX0"]:
            path = f"docs/ux/evidence/UX0/{key}.json"
            self.write_json(path, {"result":key})
            evidence.append({"check":key, "code_commit":candidate, "result":"passed", "path":path,
                             "sha256":sha256((self.repo / path).read_bytes()).hexdigest()})
        current["stages"]["UX0"]["status"] = "ready_for_review"
        current.update(candidate_code_commit=candidate, verified_code_commit=candidate, evidence=evidence)
        self.write_json(guard.STATE_PATH, current)
        self.run_gate("bootstrap", "UX0", base)
        self.write_json("AGENTS.md", "independently adopted")
        policy = self.commit("adopt policy")
        review_path = "docs/ux/reviews/UX0.md"
        self.write_json(review_path, "independent review")
        receipt = "docs/ux/reviews/UX0.json"
        self.write_json(receipt, {"stage":"UX0", "verdict":"accepted", "reviewer":"fixture reviewer",
                        "code_commit":candidate, "policy_commit":policy, "evidence_examined":evidence,
                        "review_sha256":sha256((self.repo/review_path).read_bytes()).hexdigest()})
        current["stages"]["UX0"].update(status="accepted", accepted_code_commit=candidate,
                                        review_receipt=receipt)
        current.update(active_stage=None, next_stage="UX1", adopted_policy_commit=policy)
        self.write_json(guard.STATE_PATH, current)
        tip = self.commit("receipt")
        self.run_gate("accepted", "UX0", policy, tip)
        self.write_json(evidence[0]["path"], "changed after review")
        self.run_gate("accepted", "UX0", policy, tip, "evidence directory changed")
        self.git("restore", "--", evidence[0]["path"])
        current["stages"]["UX1"]["status"] = "active"
        current.update(active_stage="UX1", stage_base_commit=tip, candidate_code_commit=None,
                       verified_code_commit=None, evidence=[])
        self.write_json(guard.STATE_PATH, current)
        self.run_gate("active", "UX1", policy, tip)
        self.write_json("docs/ux/CONTRACT.md", "candidate changed contract")
        self.run_gate("active", "UX1", policy, tip, "externally pinned")


if __name__ == "__main__":
    unittest.main()
