"""Prove the CI guard fails on forbidden and empty indexes."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

class IndexGuard(unittest.TestCase):
    def test_isolated_git_index(self):
        guard = Path(__file__).with_name("check-tracked-assets.py").resolve()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            env = dict(os.environ, GIT_INDEX_FILE=str(root / "temp-index"))
            def run(*args):
                return subprocess.run(args, cwd=root, env=env, capture_output=True)
            self.assertEqual(run("git", "init").returncode, 0)
            self.assertNotEqual(run(sys.executable, guard).returncode, 0)
            (root / "ok file.txt").touch()
            self.assertEqual(run("git", "add", "--", "ok file.txt").returncode, 0)
            self.assertEqual(run(sys.executable, guard).returncode, 0)
            for path in ("bad.DLL", "bad.exe", "artifacts/sample.txt"):
                item = root / path
                item.parent.mkdir(exist_ok=True)
                item.touch()
                self.assertEqual(run("git", "add", "-f", "--", path).returncode, 0)
                self.assertNotEqual(run(sys.executable, guard).returncode, 0)
                self.assertEqual(run("git", "rm", "--cached", "--", path).returncode, 0)

if __name__ == "__main__":
    unittest.main()
