"""Exercise the architecture scanner with isolated, in-memory counterexamples."""
import runpy
from pathlib import Path
import unittest

GUARDS = runpy.run_path(str(Path(__file__).resolve().parents[1] / "check-architecture.py"))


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

    def test_raw_string_and_char_literal_stripping(self):
        self.check_clean("world/stations.rs", "check_r2_single_writer", 'let doc = r#"reag.in_stock = 0;"#;')
        self.check_violation("world/stations.rs", "check_r2_single_writer", 'let q = \'"\'; reag.in_stock = 0;')
        self.check_violation("world/stations.rs", "check_r2_single_writer", 'let s = r#"ok"#; reag.in_stock = 0;')


if __name__ == "__main__":
    unittest.main()
