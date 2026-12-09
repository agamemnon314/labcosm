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

    def test_physical_projection_cannot_read_dispatch(self):
        self.check_violation("world/projection.rs", "check_r3_layering", "let state = self.dispatch_policy.choose();")

    def test_physical_station_cannot_import_tasks(self):
        self.check_violation("station/service.rs", "check_r3_layering", "use crate::task::TaskGraph;")

    def test_material_provenance_has_one_writer(self):
        self.check_violation("world/toil_exec.rs", "check_r2_single_writer", "s.last_process = Some(id);")

    def test_credentials_have_one_writer(self):
        self.check_violation("world/actions/courses.rs", "check_r2_single_writer", "profile.credentials.push(grant);")


if __name__ == "__main__":
    unittest.main()
