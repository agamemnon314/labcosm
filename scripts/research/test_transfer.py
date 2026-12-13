"""Small Git histories exercise the checker, including attempts to bypass it."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

from check_transfer import git, verify


class History(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.repo = Path(folder.name)
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "user.email", "tests@example.invalid")
        git(self.repo, "config", "user.name", "Test")
        self.base = self.commit({"src/common.py": "old", "test_check.py": "def test_old(): pass"})
        self.change = {"src/common.py": "new", "test_check.py": "def test_regression(): assert actual() == 1"}
        self.before = ".research/choice/before.json"
        self.after = ".research/choice/after.json"
        self.catalog = {"sample": {"commit": "1"*40, "files": {"file.py": "a"*64},
                                   "symbols": {"file.py": {"choose": 4}}}}
        self.plan = dict(author="author", mechanism="A tested local change",
                         counterexample="Drop the actual effect",
                         sources=[dict(project="sample", version="1"*40, path="file.py",
                                       sha256="a"*64, symbol="choose:4-8", expected="predict a change")],
                         review=dict(by="reader", finding="check local fallback"),
                         paths=list(self.change), tests={"test_check.py": "test_regression"})

    def commit(self, files):
        for name, text in files.items():
            path = self.repo/name
            path.parent.mkdir(exist_ok=True, parents=True)
            if text is None:
                path.unlink()
            else:
                path.write_text(text, encoding="utf8")
        git(self.repo, "add", "-A")
        git(self.repo, "commit", "-qm", "change")
        return git(self.repo, "rev-parse", "HEAD").strip()

    def verify(self):
        return verify(self.repo, self.base, catalog=self.catalog)

    def implement(self):
        prepared = self.commit({self.before: json.dumps(self.plan)})
        tested = self.commit(self.change)
        return dict(prepared=prepared, tested=tested, review=dict(by="tester", finding="checked target"),
                    call_path="local to implementation", observed="switch verified",
                    mutation="removal failed", limitations="small sample only")

    def complete(self):
        self.commit({self.after: json.dumps(self.implement())})

    def test_merge_preserves_review(self):
        git(self.repo, "switch", "-qc", "branch")
        self.complete()
        git(self.repo, "switch", "-q", "main")
        git(self.repo, "merge", "-q", "--no-ff", "branch", "-m", "merge")
        self.commit({"docs/research/note.md": "notes"})
        self.assertEqual(self.verify(), 1)

    def anchor_on_branch(self):
        git(self.repo, "switch", "-qc", "branch")
        self.base = self.commit({"docs/anchor.md": "initial research"})

    def test_branch_anchor(self):
        self.anchor_on_branch()
        self.complete()
        git(self.repo, "switch", "-q", "main")
        git(self.repo, "merge", "-q", "--no-ff", "branch", "-m", "merge")
        self.assertEqual(self.verify(), 1)

    def test_branch_anchor_with_extra_change(self):
        self.anchor_on_branch()
        self.complete()
        git(self.repo, "switch", "-q", "main")
        git(self.repo, "merge", "-q", "--no-ff", "--no-commit", "branch")
        self.commit({"src/common.py": "hidden edit"})
        with self.assertRaisesRegex(ValueError, "review combined"):
            self.verify()

    def test_branch_anchor_with_unclosed_review(self):
        self.anchor_on_branch()
        self.implement()
        git(self.repo, "switch", "-q", "main")
        git(self.repo, "merge", "-q", "--no-ff", "branch", "-m", "merge")
        with self.assertRaisesRegex(ValueError, "review combined"):
            self.verify()

    def test_late_research(self):
        self.commit({"src/common.py": "unreviewed"})
        self.complete()
        with self.assertRaisesRegex(ValueError, "no prior"):
            self.verify()

    def test_same_commit(self):
        self.commit({self.before: json.dumps(self.plan), **self.change})
        with self.assertRaisesRegex(ValueError, "separate"):
            self.verify()

    def test_renamed_into_docs(self):
        self.commit({"docs/note.md": "old", "src/common.py": None})
        with self.assertRaisesRegex(ValueError, "no prior"):
            self.verify()

    def test_new_file_no_claim(self):
        self.commit({"docs/unknown.py": "script"})
        with self.assertRaisesRegex(ValueError, "no prior"):
            self.verify()

    def test_changed_check(self):
        self.complete()
        self.commit({"test_check.py": "ignored"})
        with self.assertRaisesRegex(ValueError, "no prior"):
            self.verify()

    def test_stale_result(self):
        record = self.implement()
        self.commit({"src/common.py": "changed after review"})
        self.commit({self.after: json.dumps(record)})
        with self.assertRaisesRegex(ValueError, "actual commits"):
            self.verify()

    def test_empty_review(self):
        self.implement()
        with self.assertRaisesRegex(ValueError, "missing independent"):
            self.verify()

    def test_self_review(self):
        record = self.implement()
        record["review"]["by"] = " Reader "
        self.commit({self.after: json.dumps(record)})
        with self.assertRaisesRegex(ValueError, "independent"):
            self.verify()

    def test_bogus_source(self):
        self.plan["sources"][0]["path"] = "absent"
        self.complete()
        with self.assertRaises(KeyError):
            self.verify()

    def test_fake_method(self):
        self.plan["sources"][0]["symbol"] = "Fictitious:999999-1000000"
        self.complete()
        with self.assertRaisesRegex(ValueError, "unverified method"):
            self.verify()

    def test_drift(self):
        self.complete()
        self.catalog["sample"]["files"]["file.py"] = "b"*64
        with self.assertRaisesRegex(ValueError, "fingerprint"):
            self.verify()

    def test_missing_test(self):
        self.change["test_check.py"] = "pass"
        self.complete()
        with self.assertRaisesRegex(ValueError, "missing test"):
            self.verify()

    def test_commented_test(self):
        self.change["test_check.py"] = "# def test_regression(): assert True"
        self.complete()
        with self.assertRaisesRegex(ValueError, "missing test"):
            self.verify()

    def test_empty_test(self):
        self.change["test_check.py"] = "def test_regression(): pass"
        self.complete()
        with self.assertRaisesRegex(ValueError, "empty test"):
            self.verify()

    def test_rewrite_history(self):
        self.complete()
        self.commit({self.before: "{}"})
        with self.assertRaisesRegex(ValueError, "immutable"):
            self.verify()

    def test_unknown_base(self):
        with self.assertRaises(subprocess.CalledProcessError):
            verify(self.repo, "0"*40, catalog=self.catalog)


if __name__ == "__main__":
    unittest.main()
