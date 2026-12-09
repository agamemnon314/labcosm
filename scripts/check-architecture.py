#!/usr/bin/env python3
"""Static architecture guardrails for PD World (S10.3+).

Rules enforced:
  R1: Max 600 lines per Rust source file under crates/ (excluding target/).
  R2: Single-writer rules in crates/sim-core/src (outside comments/strings):
      - `.status =` / `.cancel_requested =` / `.accrued_cost` writes only in `crates/sim-core/src/task/graph.rs`
      - `.machine_state =` writes only in `crates/sim-core/src/station/batch.rs`
      - `.location =` / `.claim = / .task_ref =` / `.carried_reagent =` only in crates/sim-core/src/material/inventory.rs
      - `logs.push(` only in crates/sim-core/src/record.rs
      - `JobKind::` only in crates/sim-core/src/job/ and crates/sim-core/src/world/jobs/
  R3: Layering: domain & base modules under crates/sim-core/src must NOT reference `crate::world`.
  R4: Curated public API: external crates, tests, and examples must import from `sim_core::`, not `sim_core::<submodule>::`.

By default prints a report and exits 0. Pass `--enforce` to exit 1 on any violation.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

MAX_FILE_LINES = 600

SIM_CORE_SUBMODULES = (
    "world|job|material|reservation|scenario|spatial|snapshot|task|worker|station|record|ids|time|catalog|environment"
)

RE_STATUS_WRITE = re.compile(r"\.status\s*=[^=]")
RE_CANCEL_REQ_WRITE = re.compile(r"\.cancel_requested\s*=[^=]")
RE_ACCRUED_COST_WRITE = re.compile(r"\.accrued_cost(?:\.[a-z_]+)?\s*(?:=[^=]|\+=)")
RE_WORK_PROGRESS_WRITE = re.compile(r"\.work_progress_ticks\s*(?:=[^=]|\+=)")
RE_MACHINE_STATE_WRITE = re.compile(r"\.machine_state\s*=[^=]")
RE_CLEANLINESS_WRITE = re.compile(r"\.cleanliness_permille\s*(?:=[^=]|\+=|-=)")
RE_LOCATION_WRITE = re.compile(r"\.location\s*=[^=]")
RE_OWNER_TASK_WRITE = re.compile(r"\.(?:owner_task|claim)\s*(?:=[^=]|\.take\()")
RE_PROCESS_STATE_WRITE = re.compile(
    r"\.(?:autonomous_process|stage|auto_start_tick)\s*(?:=[^=]|\.(?:take|replace|insert)\()"
)
RE_THERMAL_EXPOSURE_WRITE = re.compile(
    r"\.(?:ambient_exposure_ticks|thermally_compromised)\s*(?:=[^=]|\+=|-=)"
)
RE_WORKER_ERGO_WRITE = re.compile(
    r"\.(?:fatigue_permille|recovering_fatigue|gowning_ticks_left|gown_transition|gown)\s*(?:=[^=]|\+=|-=)"
)
RE_CARRIED_REAGENT_WRITE = re.compile(
    r"\.carried_reagents?(?:\.(?:insert|remove|clear|entry|get_mut|retain)\(|\s*=[^=])"
)
RE_LOGS_PUSH = re.compile(r"\blogs\.push\(")
RE_JOB_KIND = re.compile(r"\bJobKind::")
RE_CRATE_WORLD = re.compile(r"\bcrate::world\b")
RE_SUBMODULE_IMPORT = re.compile(rf"\bsim_core::(?:{SIM_CORE_SUBMODULES})::")

DOMAIN_OR_BASE_SINGLE_FILES = {
    "crates/sim-core/src/ids.rs",
    "crates/sim-core/src/time.rs",
    "crates/sim-core/src/worker.rs",
    "crates/sim-core/src/record.rs",
    "crates/sim-core/src/scenario.rs",
    "crates/sim-core/src/spatial.rs",
    "crates/sim-core/src/job.rs",
    "crates/sim-core/src/material.rs",
    "crates/sim-core/src/reservation.rs",
}
DOMAIN_OR_BASE_DIRS = (
    "crates/sim-core/src/station/",
    "crates/sim-core/src/worker/",
    "crates/sim-core/src/catalog/",
    "crates/sim-core/src/environment/",
    "crates/sim-core/src/scenario/",
    "crates/sim-core/src/spatial/",
    "crates/sim-core/src/job/",
    "crates/sim-core/src/task/",
    "crates/sim-core/src/material/",
    "crates/sim-core/src/reservation/",
)


def strip_comments_and_strings(text: str) -> list[str]:
    """Replace comments and double-quoted string literals with spaces while preserving line breaks."""
    out: list[str] = []
    i = 0
    n = len(text)
    block_depth = 0
    in_line_comment = False
    in_string = False

    while i < n:
        ch = text[i]
        nxt = text[i + 1] if i + 1 < n else ""

        if ch == "\n":
            in_line_comment = False
            out.append("\n")
            i += 1
            continue

        if in_line_comment:
            out.append(" ")
            i += 1
            continue

        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                out.extend((" ", " "))
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                out.extend((" ", " "))
                i += 2
            else:
                out.append(" ")
                i += 1
            continue

        if in_string:
            if ch == "\\" and i + 1 < n:
                out.extend((" ", "\n" if nxt == "\n" else " "))
                i += 2
                continue
            if ch == '"':
                in_string = False
                out.append('"')
                i += 1
                continue
            out.append(" ")
            i += 1
            continue

        if ch == "/" and nxt == "/":
            in_line_comment = True
            out.extend((" ", " "))
            i += 2
            continue
        if ch == "/" and nxt == "*":
            block_depth = 1
            out.extend((" ", " "))
            i += 2
            continue
        if ch == '"':
            in_string = True
            out.append('"')
            i += 1
            continue

        out.append(ch)
        i += 1

    return "".join(out).splitlines()


def iter_rust_files(repo_root: Path) -> list[Path]:
    crates_dir = repo_root / "crates"
    files: list[Path] = []
    for path in sorted(crates_dir.rglob("*.rs")):
        rel = path.relative_to(repo_root).as_posix()
        if "/target/" in f"/{rel}":
            continue
        files.append(path)
    return files


def check_r1_file_size(rel: str, raw_lines: list[str], violations: list[tuple[str, str, int, str]]) -> None:
    if len(raw_lines) > MAX_FILE_LINES:
        violations.append(("R1", rel, len(raw_lines), f"file has {len(raw_lines)} lines (limit {MAX_FILE_LINES})"))


def check_r2_single_writer(
    rel: str, code_lines: list[str], violations: list[tuple[str, str, int, str]]
) -> None:
    if not rel.startswith("crates/sim-core/src/"):
        return

    for lineno, line in enumerate(code_lines, start=1):
        for owner, pattern, field in (
            ("worker/training.rs", r"\.(?:courses|credentials)\s*\.push\(", "training records"),
            ("station/service.rs", r"\.(?:spare_committed|fault|worked)\s*=(?!=)", "maintenance"),
            ("material/inventory.rs", r"\.last_process\s*=(?!=)", "material provenance"),
            ("world/facilities.rs", r"\.reserve_left\s*=(?!=)", "room reserve"),
        ):
            if not rel.endswith("/" + owner) and "/scenario/" not in rel and re.search(pattern,line):
                violations.append(("R2",rel,lineno,f"direct {field} write outside {owner}"))
        if rel != "crates/sim-core/src/task/graph.rs":
            if RE_STATUS_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct `.status =` write outside task/graph.rs"))
            if RE_CANCEL_REQ_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct `.cancel_requested =` write outside task/graph.rs"))
            if RE_ACCRUED_COST_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct `.accrued_cost` write outside task/graph.rs"))
            if RE_WORK_PROGRESS_WRITE.search(line):
                violations.append(
                    ("R2", rel, lineno, "direct `.work_progress_ticks` write outside task/graph.rs")
                )

        if rel in ("crates/sim-core/src/world/stations.rs", "crates/sim-core/src/world/batch_tick.rs", "crates/sim-core/src/station/process.rs", "crates/sim-core/src/station/batch.rs") and re.search(r"\b(eval_end_gates|TaskGraph|TaskStatus|batch_release_gate)\b", line):
            violations.append(("R3", rel, lineno, "equipment release depends on workflow state"))

        if rel != "crates/sim-core/src/station/batch.rs" and RE_MACHINE_STATE_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct `.machine_state =` write outside station/batch.rs"))

        if not rel.startswith("crates/sim-core/src/environment/") and RE_CLEANLINESS_WRITE.search(line):
            violations.append(
                ("R2", rel, lineno, "direct `.cleanliness_permille` write outside environment/")
            )

        if rel != "crates/sim-core/src/station/process.rs" and RE_PROCESS_STATE_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct process state write outside station/process.rs"))

        if rel not in ("crates/sim-core/src/material/inventory.rs", "crates/sim-core/src/station/process.rs") and re.search(r"\.task_ref\s*=[^=]", line):
            violations.append(("R2", rel, lineno, "direct task reference write outside material or process controller"))
        if rel != "crates/sim-core/src/material/inventory.rs":
            if RE_LOCATION_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct `.location =` write outside material/inventory.rs"))
            if RE_OWNER_TASK_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct material claim or task reference write outside material/inventory.rs"))
            if RE_THERMAL_EXPOSURE_WRITE.search(line):
                violations.append(
                    ("R2", rel, lineno, "direct thermal exposure write outside material/inventory.rs")
                )
            if RE_CARRIED_REAGENT_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct `.carried_reagent =` write outside material/inventory.rs"))

        if rel != "crates/sim-core/src/worker.rs" and RE_WORKER_ERGO_WRITE.search(line):
            violations.append(
                ("R2", rel, lineno, "direct worker gown/fatigue write outside worker.rs")
            )

        if rel != "crates/sim-core/src/record.rs" and RE_LOGS_PUSH.search(line):
            violations.append(("R2", rel, lineno, "direct `logs.push(` call outside record.rs"))

        if not (
            rel.startswith("crates/sim-core/src/job/")
            or rel.startswith("crates/sim-core/src/world/jobs/")
        ) and RE_JOB_KIND.search(line):
            violations.append(("R2", rel, lineno, "`JobKind::` reference outside job/ or world/jobs/"))


def check_r3_layering(rel: str, code_lines: list[str], violations: list[tuple[str, str, int, str]]) -> None:
    # These are physical execution owners even where implemented as methods on World.
    pure_world = {"projection.rs", "facilities.rs", "interlocks.rs", "actions/authority.rs",
                  "actions/batches.rs", "actions/courses.rs", "actions/operation.rs", "actions/service.rs"}
    physical = rel.startswith("crates/sim-core/src/station/") or rel.removeprefix("crates/sim-core/src/world/") in pure_world
    if physical:
        forbidden = re.compile(r"\b(?:TaskGraph|TaskBlockReason|DispatchPolicy)\b|crate::task::|\bself\.(?:tasks|workflow|dispatch_policy)\b")
        for lineno, line in enumerate(code_lines, 1):
            if forbidden.search(line):
                violations.append(("R3", rel, lineno, "physical owner depends on workflow policy or optional mount"))

    is_domain_or_base = rel in DOMAIN_OR_BASE_SINGLE_FILES or any(
        rel.startswith(prefix) for prefix in DOMAIN_OR_BASE_DIRS
    )
    if not is_domain_or_base:
        return

    for lineno, line in enumerate(code_lines, start=1):
        if RE_CRATE_WORLD.search(line):
            violations.append(("R3", rel, lineno, "domain/base module references `crate::world`"))


def check_r4_public_api(rel: str, code_lines: list[str], violations: list[tuple[str, str, int, str]]) -> None:
    is_external = (
        rel.startswith("crates/sim-app/")
        or rel.startswith("crates/sim-cli/")
        or rel.startswith("crates/sim-wasm/")
        or rel.startswith("crates/sim-core/tests/")
        or rel.startswith("crates/sim-core/examples/")
    )
    if not is_external:
        return

    for lineno, line in enumerate(code_lines, start=1):
        if RE_SUBMODULE_IMPORT.search(line):
            violations.append(("R4", rel, lineno, "bypasses curated `sim_core::` root export"))


def main() -> int:
    parser = argparse.ArgumentParser(description="PD World architecture guardrails")
    parser.add_argument(
        "--enforce",
        action="store_true",
        help="Exit non-zero if any architecture guardrail violation is detected.",
    )
    args = parser.parse_args()

    repo_root = Path(__file__).resolve().parent.parent
    files = iter_rust_files(repo_root)
    violations: list[tuple[str, str, int, str]] = []

    for path in files:
        rel = path.relative_to(repo_root).as_posix()
        text = path.read_text(encoding="utf-8")
        raw_lines = text.splitlines()
        code_lines = strip_comments_and_strings(text)

        check_r1_file_size(rel, raw_lines, violations)
        check_r2_single_writer(rel, code_lines, violations)
        check_r3_layering(rel, code_lines, violations)
        check_r4_public_api(rel, code_lines, violations)

    counts = {"R1": 0, "R2": 0, "R3": 0, "R4": 0}
    for rule, rel, lineno, msg in violations:
        counts[rule] += 1
        print(f"[{rule}] {rel}:{lineno}: {msg}")

    mode = "ENFORCE" if args.enforce else "REPORT"
    print(
        f"[check-architecture:{mode}] files={len(files)} total_violations={len(violations)} "
        f"(R1={counts['R1']}, R2={counts['R2']}, R3={counts['R3']}, R4={counts['R4']})"
    )
    if args.enforce and violations:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
