"""Exercise the architecture scanner with isolated, in-memory counterexamples."""
import runpy
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
import unittest

GUARDS = runpy.run_path(str(Path(__file__).resolve().parents[1] / "check-architecture.py"))


class GuardCommand(unittest.TestCase):
    def test_operations_authority_and_counterexamples(self):
        check = Path(__file__).resolve().parents[1] / "check-operations.py"
        runpy.run_path(str(check))["main"]()

    def test_enforcement_depends_on_ownership_layering_and_api(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            script = root / "scripts/check-architecture.py"
            script.parent.mkdir()
            shutil.copyfile(GUARDS["__file__"], script)
            worker = root / "crates/sim-core/src/worker/example.rs"
            worker.parent.mkdir(parents=True)
            app = root / "crates/sim-app/src/main.rs"
            app.parent.mkdir(parents=True)
            # Put both valid code and violations well beyond the former cutoff.
            source = "// fixture\n" * 750

            def run_guard():
                return subprocess.run([sys.executable, str(script), "--enforce"],
                                      capture_output=True, text=True)

            worker.write_text(source + "fn ok() {}")
            result = run_guard()
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            worker.write_text(source + "use crate::world::World;\ns.clock.increment_tick();")
            app.write_text("use sim_core::world::World;")
            result = run_guard()
            self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
            for rule in ("R2", "R3", "R4"):
                self.assertIn(f"[{rule}]", result.stdout)


class PhysicalBoundaries(unittest.TestCase):
    def check_violation(self, stage, name, source):
        out = []
        GUARDS[name]("crates/sim-core/src/" + stage, GUARDS["strip_comments_and_strings"](source), out)
        self.assertEqual(len(out), 1)

    def check_clean(self, stage, name, source):
        out = []
        GUARDS[name]("crates/sim-core/src/" + stage, GUARDS["strip_comments_and_strings"](source), out)
        self.assertEqual(out, [])

    def test_physical_projection_cannot_read_dispatch(self):
        self.check_violation("world/projection.rs", "check_r3_layering", "let state = self.dispatch_policy.choose();")
        self.check_violation("world/projection.rs", "check_r3_layering", "self\n  .dispatch_policy.choose();")

    def test_physical_station_cannot_import_tasks(self):
        self.check_violation("station/service.rs", "check_r3_layering", "use crate::task::TaskGraph;")

    def test_material_provenance_has_one_writer(self):
        self.check_violation("world/toil_exec.rs", "check_r2_single_writer", "s.last_process = Some(id);")

    def test_credentials_have_one_writer(self):
        self.check_violation("world/actions/courses.rs", "check_r2_single_writer", "profile.credentials.push(grant);")

    def test_worker_training_cannot_reference_sop_id(self):
        self.check_violation("worker/training.rs", "check_r3_layering", "pub scope: SopId,")

    def test_material_inventory_cannot_reference_task_id(self):
        self.check_violation("material/inventory.rs", "check_r3_layering", "let t: Option<TaskId> = None;")

    def test_world_stations_cannot_read_workflow_runtime(self):
        self.check_violation("world/stations.rs", "check_r3_layering", "let _ = self.workflow_runtime.as_ref();")

    def test_physical_sample_cannot_call_expect_wf(self):
        self.check_violation("world/jobs/physical_sample.rs", "check_r3_layering", "let _ = world.expect_wf();")

    def test_admissibility_cannot_reference_task_block_reason(self):
        self.check_violation("world/actions/admissibility.rs", "check_r3_layering", "let _ = TaskBlockReason::Done;")

    def test_snapshot_cannot_import_world(self):
        self.check_violation("snapshot.rs", "check_r3_layering", "use crate::world::World;")

    def test_unique_ids_have_one_writer(self):
        self.check_violation("world/assembly.rs", "check_r2_single_writer", "self.ids.next_job_id = 99;")

    def test_practice_xp_has_one_writer(self):
        self.check_violation("world/actions/courses.rs", "check_r2_single_writer", "worker.load_practice.xp += 1;")

    def test_service_state_has_one_writer(self):
        self.check_violation("world/actions/service.rs", "check_r2_single_writer", "st.service_state.job = None;")
        self.check_violation("world/actions/service.rs", "check_r2_single_writer", "st.service_state.generation += 1;")

    def test_supply_interrupted_has_one_writer(self):
        self.check_violation("world/stations.rs", "check_r2_single_writer", "st.supply_interrupted = true;")

    def test_door_queue_has_one_writer(self):
        self.check_violation("world/airlocks.rs", "check_r2_single_writer", "d.queue.push((tick, w));")

    def test_reagent_ledger_has_one_writer(self):
        self.check_violation("world/toil_exec.rs", "check_r2_single_writer", "reag.in_stock -= 1;")

    def test_physical_events_log_ownership(self):
        self.check_violation("world/stations.rs", "check_r2_single_writer", "self.physical_events.clear();")
        self.check_violation("station/process.rs", "check_r2_single_writer", "self.physical_events.push(t, k);")

    def test_only_interval_advances_world_clock(self):
        self.check_violation("world/mod.rs", "check_r2_single_writer", "self.clock.increment_tick();")
        self.check_clean("world/physical_step.rs", "check_r2_single_writer", "self.clock.increment_tick();")

    def test_formatted_writes_have_the_same_owner(self):
        rule = "check_r2_single_writer"
        for owner, source in [
            ("world/physical_step.rs", "self.clock\n    .increment_tick();"),
            ("world/physical_step.rs", "self . clock /* clock */ . increment_tick\n();"),
            ("station/batch.rs", "s.machine_state =\n    MachineState::Idle;"),
            ("ids.rs", "self.ids.next_job_id += 1;"),
            ("ids.rs", "self.ids\n    .next_process_id\n    += 1;"),
            ("material/ledger.rs", "ledger.in_stock /* adjustment */\n    -= 2;"),
        ]:
            with self.subTest(source=source):
                self.check_violation("world/mod.rs", rule, source)
                self.check_clean(owner, rule, source)
        self.check_clean("world/mod.rs", rule, "a.status == b.status && id >= self.ids.next_job_id")
        self.check_clean("world/mod.rs", rule, "let x = self.clock; // comment\nother.increment_tick();")

    def test_match_arm_is_not_assignment(self):
        self.check_clean("world/mod.rs", "check_r2_single_writer",
                         "match x { x if x == y.status => true, _ => false }")

    def test_nested_use_tree_keeps_root_boundaries(self):
        rule = "check_r3_layering"
        self.check_violation("world/physical_step.rs", rule, "use crate::{task::AtomicTaskSpec};")
        self.check_violation("station/process.rs", rule,
                             "use crate::{job::{lease::{JobLease}}, world::World};")
        self.check_clean("station/process.rs", rule,
                         "use crate::{job::{lease::{JobLease}, world}, World as task};")

    def test_grouped_module_paths_and_aliases(self):
        for tag, rule, path, root in [
            ("R3", "check_r3_layering", "crates/sim-core/src/worker/example.rs", "crate"),
            ("R4", "check_r4_public_api", "crates/sim-cli/src/main.rs", "sim_core"),
        ]:
            for suffix in ("::world as w", "::{world::World, WorkerId}",
                           "::{WorkerId, other::{a::{b, c}}, r#world as w}",
                           "::{ids::{WorkerId, StationId}, world::World}",
                           "::{\n    WorkerId,\n    world::{World, WorldView},\n}", " :: world :: World"):
                out = []
                source = "// header\nuse " + root + suffix + ";"
                GUARDS[rule](path, GUARDS["strip_comments_and_strings"](source), out)
                self.assertEqual([(v[0], v[2]) for v in out], [(tag, 2)], source)
            out = []
            source = "use " + root + "::{World as world, WorkerId};\nlet x = world::thing();"
            GUARDS[rule](path, GUARDS["strip_comments_and_strings"](source), out)
            self.assertEqual(out, [])

    def test_raw_string_and_char_literal_stripping(self):
        self.check_clean("world/stations.rs", "check_r2_single_writer", 'let doc = r#"reag.in_stock = 0;"#;')
        self.check_violation("world/stations.rs", "check_r2_single_writer", 'let q = \'"\'; reag.in_stock = 0;')
        self.check_violation("world/stations.rs", "check_r2_single_writer", 'let s = r#"ok"#; reag.in_stock = 0;')


if __name__ == "__main__":
    unittest.main()
