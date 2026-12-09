"""Compare the previous and current simulation on the historical 24 x 4 trajectories.

Only project source is copied into ignored scratch directories. The working tree, the
historical commit, the raw golden fixture and game reference files remain untouched.
"""
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
BASE = "e79bdb0"
INPUTS = ["Cargo.toml", "Cargo.lock", "crates", "scenarios", ".cargo"]
ARCHIVE = ROOT / "artifacts" / "s20-audit"


def run_case(folder, label):
    tests = folder / "crates/sim-core/tests"
    runner = (tests / "golden_behavior.rs").read_text(encoding="utf8")
    runner = runner.partition('    if std::env::var("PD_BLESS_GOLDEN")')[0]
    runner = runner.replace('    let golden_path = manifest_dir.join("tests/golden/behavior_digests.json");', "")
    for name in ("world", "restored", "cloned"):
        runner = runner.replace(name + ".state_digest()", "semantic(&" + name + ")")
    runner += '    fs::write(std::env::var("PD_AUDIT_OUT").unwrap(), serde_json::to_string_pretty(&current).unwrap()).unwrap();\n}\n'
    runner += (ROOT / "scripts/research/s20-semantic-view.rs.inc").read_text(encoding="utf8")
    (tests / "s20_semantic_audit.rs").write_text(runner, encoding="utf8")
    output = ARCHIVE / (label + ".json")
    env = dict(os.environ, PD_AUDIT_OUT=str(output), CARGO_TARGET_DIR=str(ARCHIVE / "target"))
    args = ["cargo", "test", "--manifest-path", str(folder / "Cargo.toml"), "--locked",
            "-p", "sim-core", "--test", "s20_semantic_audit"]
    if os.name == "nt":
        args.insert(0, str(ROOT / "scripts/dev-run.cmd"))
    subprocess.run(args, env=env, cwd=ROOT, check=True)
    return output.read_bytes()


def main():
    ARCHIVE.mkdir(parents=True, exist_ok=True)
    inputs = [path for path in INPUTS if (ROOT / path).exists()]
    with tempfile.TemporaryDirectory(dir=ARCHIVE) as tmp:
        root = Path(tmp)
        raw = subprocess.check_output(["git", "archive", "--format=zip", BASE, "--", *inputs], cwd=ROOT)
        with zipfile.ZipFile(io.BytesIO(raw)) as z:
            z.extractall(root / "base")
        for name in inputs:
            src = ROOT / name
            dest = root / "current" / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            if src.is_dir():
                shutil.copytree(src, dest)
            else:
                shutil.copy2(src, dest)
        before = run_case(root / "base", "base-semantic")
        after = run_case(root / "current", "current-semantic")
        rows = json.loads(before)["runs"]
        assert len(rows) == 96 and before == after, "History diverged; inspect both JSON reports"
        print(f"{len(rows)} equivalent trajectories; sha256={hashlib.sha256(after).hexdigest()}")


if __name__ == "__main__":
    main()
