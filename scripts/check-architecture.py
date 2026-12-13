#!/usr/bin/env python3
"""Static architecture guardrails for PD World (S10.3+).

Rules enforced:
  R2: Single-writer rules in crates/sim-core/src (outside comments/strings):
      - `.status =` / `.cancel_requested =` / `.accrued_cost` / `.work_progress_ticks` only in `task/graph.rs`
      - `.machine_state =` writes only in `station/batch.rs`
      - `.location =` / `.claim =` / `.carried_reagents` / thermal exposure only in `material/inventory.rs`
      - `ReagentLedger` balances only in `material/ledger.rs`
      - `UniqueIdsManager` counters only in `ids.rs`
      - `Practice.xp` and training grants only in `worker/training.rs`
      - `ServiceState.{generation, job, fault, spare_committed, worked}` only in `station/service.rs`
      - `StationState.supply_interrupted` only in `world/intervention.rs`
      - `DoorState.queue` mutations only in `environment/mod.rs`
      - `logs.push(` and direct `PhysicalEventLog` mutations only in `record.rs` (`.physical_events.push(` only in `world/`)
      - `JobKind::` only in `job/` and `world/jobs/`
  R3: Layering: domain & base modules under crates/sim-core/src must NOT reference `crate::world`,
      and pure physical modules must NOT reference workflow symbols (`TaskId`, `SopId`, `WorkflowRuntime`, etc.).
  R4: Curated public API: external crates, tests, and examples must import from `sim_core::`, not `sim_core::<submodule>::`.

By default prints a report and exits 0. Pass `--enforce` to exit 1 on any violation.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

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
RE_UNIQUE_IDS_WRITE = re.compile(r"\.next_(?:process_id|job_id|task_id|request_id)\s*=(?!=)")
RE_PRACTICE_XP_WRITE = re.compile(r"\.xp\s*(?:=(?!=)|\+=|-=|\.saturating_add\()")
RE_SERVICE_JOB_WRITE = re.compile(r"\.job\s*=(?!=)")
RE_SERVICE_GEN_WRITE = re.compile(r"\.generation\s*(?:=(?!=)|\+=|\.saturating_add\()")
RE_SUPPLY_INT_WRITE = re.compile(r"\.supply_interrupted\s*=(?!=)")
RE_DOOR_QUEUE_WRITE = re.compile(
    r"\.queue\.(?:push|pop|retain|clear|insert|remove|sort_unstable)\(|\.queue\s*=(?!=)"
)
RE_REAGENT_LEDGER_WRITE = re.compile(
    r"\.(?:in_stock|reserved_in_stock|carried_unconsumed|total_consumed|total_received|total_produced)\s*(?:=(?!=)|\+=|-=)"
)
RE_PHYSICAL_EVENTS_DIRECT_MUT = re.compile(
    r"(?<!view)\.physical_events\.(?:0\b|clear\(|truncate\(|pop\(|remove\(|swap_remove\()|(?<!view)\.physical_events\s*=(?!=)"
)
RE_PHYSICAL_EVENTS_PUSH = re.compile(r"\.physical_events\.push\(")
RE_LOGS_PUSH = re.compile(r"\blogs\.push\(")
RE_JOB_KIND = re.compile(r"\bJobKind::")
ROOT_PATH = re.compile(r"\b(crate|sim_core)\s*::\s*(?:r#)?(\w+|\{)")
TREE_TOKEN = re.compile(r"(?:r#)?(\w+)|[{},;]")
ASSIGNMENT = re.compile(r"(?:<<|>>|[+\-*/%&|^])?=(?![=>])")

DOMAIN_OR_BASE_SINGLE_FILES = {
    "crates/sim-core/src/ids.rs",
    "crates/sim-core/src/time.rs",
    "crates/sim-core/src/worker.rs",
    "crates/sim-core/src/record.rs",
    "crates/sim-core/src/scenario.rs",
    "crates/sim-core/src/snapshot.rs",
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


def _is_ident_char(ch: str) -> bool:
    return ch.isalnum() or ch == "_"


def _match_raw_string_prefix(text: str, i: int) -> tuple[int, int] | None:
    """Return `(prefix_len, hashes)` if `text[i:]` starts a Rust raw string literal."""
    n = len(text)
    if i > 0 and _is_ident_char(text[i - 1]):
        return None
    if text[i] == "r":
        start = i + 1
    elif text[i] in ("b", "c") and i + 1 < n and text[i + 1] == "r":
        start = i + 2
    else:
        return None
    hashes = 0
    while start + hashes < n and text[start + hashes] == "#":
        hashes += 1
    if start + hashes < n and text[start + hashes] == '"':
        return (start + hashes + 1 - i, hashes)
    return None


def strip_comments_and_strings(text: str) -> list[str]:
    """Replace comments, char literals, and string/raw-string literals while preserving line breaks."""
    out: list[str] = []
    i = 0
    n = len(text)
    block_depth = 0
    in_line_comment = False
    in_string = False
    raw_hashes: int | None = None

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

        if raw_hashes is not None:
            if ch == '"' and text[i + 1 : i + 1 + raw_hashes] == "#" * raw_hashes:
                out.append('"')
                out.extend([" "] * raw_hashes)
                i += 1 + raw_hashes
                raw_hashes = None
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

        raw_match = _match_raw_string_prefix(text, i)
        if raw_match is not None:
            prefix_len, hashes = raw_match
            out.extend([" "] * (prefix_len - 1))
            out.append('"')
            i += prefix_len
            raw_hashes = hashes
            continue

        if ch == "'":
            if i + 3 < n and nxt == "\\" and text[i + 3] == "'":
                out.extend([" "] * 4)
                i += 4
                continue
            if i + 2 < n and nxt not in ("\\", "'", "\n") and text[i + 2] == "'":
                out.extend([" "] * 3)
                i += 3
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


def member_lines(code_lines: list[str]):
    """Keep member chains and assignments together across Rust formatting breaks."""
    pieces = []
    start = 0
    for lineno, raw in enumerate(code_lines, 1):
        line = raw.strip()
        if not line:
            continue
        if pieces and not (line.startswith((".", "(")) or pieces[-1].endswith(".")
                           or ASSIGNMENT.match(line)):
            yield start, "".join(pieces)
            pieces = []
        if not pieces:
            start = lineno
        pieces.append(re.sub(r"\s*\.\s*", ".", line))
    if pieces:
        yield start, "".join(pieces)


def check_r2_single_writer(
    rel: str, code_lines: list[str], violations: list[tuple[str, str, int, str]]
) -> None:
    if not rel.startswith("crates/sim-core/src/"):
        return

    for lineno, line in member_lines(code_lines):
        # A compound assignment is also a write. Preserve comparisons and match arms.
        line = re.sub(r"(?<=\w)\s+(?=\()", "", line.replace("=>", "  "))
        line = re.sub(r"(?<=\w)\s*" + ASSIGNMENT.pattern, "= ", line)
        if rel != "crates/sim-core/src/world/physical_step.rs" and re.search(r"\.clock\s*\.\s*increment_tick\s*\(", line):
            violations.append(("R2", rel, lineno, "only the physical interval advances the world clock"))
        for owner, pattern, field in (
            ("worker/training.rs", r"\.(?:courses|credentials)\s*\.push\(", "training records"),
            ("station/service.rs", r"\.(?:spare_committed|fault|worked)\s*=(?!=)", "maintenance"),
            ("material/inventory.rs", r"\.last_process\s*=(?!=)", "material provenance"),
            ("world/workflow/work_receipts.rs", r"\.work_receipts\s*\.\s*(?:insert|remove|clear|retain)\(", "completed work receipts"),
            ("world/facilities.rs", r"\.reserve_left\s*=(?!=)", "room reserve"),
        ):
            if not rel.endswith("/" + owner) and "/scenario/" not in rel and re.search(pattern, line):
                violations.append(("R2", rel, lineno, f"direct {field} write outside {owner}"))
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

        if (
            rel
            in (
                "crates/sim-core/src/world/stations.rs",
                "crates/sim-core/src/world/batch_tick.rs",
                "crates/sim-core/src/station/process.rs",
                "crates/sim-core/src/station/batch.rs",
            )
            and re.search(r"\b(eval_end_gates|TaskGraph|TaskStatus|batch_release_gate)\b", line)
        ):
            violations.append(("R3", rel, lineno, "equipment release depends on workflow state"))

        if rel != "crates/sim-core/src/station/batch.rs" and RE_MACHINE_STATE_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct `.machine_state =` write outside station/batch.rs"))

        if not rel.startswith("crates/sim-core/src/environment/") and RE_CLEANLINESS_WRITE.search(line):
            violations.append(
                ("R2", rel, lineno, "direct `.cleanliness_permille` write outside environment/")
            )

        if rel != "crates/sim-core/src/station/process.rs" and RE_PROCESS_STATE_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct process state write outside station/process.rs"))

        if (
            rel not in ("crates/sim-core/src/material/inventory.rs", "crates/sim-core/src/station/process.rs")
            and re.search(r"\.task_ref\s*=[^=]", line)
        ):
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

        if rel != "crates/sim-core/src/material/ledger.rs" and RE_REAGENT_LEDGER_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct ReagentLedger balance write outside material/ledger.rs"))

        if rel != "crates/sim-core/src/ids.rs" and RE_UNIQUE_IDS_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct UniqueIdsManager counter write outside ids.rs"))

        if rel != "crates/sim-core/src/worker/training.rs" and RE_PRACTICE_XP_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct Practice.xp write outside worker/training.rs"))

        if rel != "crates/sim-core/src/station/service.rs":
            if RE_SERVICE_JOB_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct ServiceState.job write outside station/service.rs"))
            if rel != "crates/sim-core/src/spatial/astar.rs" and RE_SERVICE_GEN_WRITE.search(line):
                violations.append(("R2", rel, lineno, "direct ServiceState.generation write outside station/service.rs"))

        if rel != "crates/sim-core/src/world/intervention.rs" and RE_SUPPLY_INT_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct `.supply_interrupted =` write outside world/intervention.rs"))

        if rel != "crates/sim-core/src/environment/mod.rs" and RE_DOOR_QUEUE_WRITE.search(line):
            violations.append(("R2", rel, lineno, "direct DoorState.queue write outside environment/mod.rs"))

        if rel != "crates/sim-core/src/worker.rs" and RE_WORKER_ERGO_WRITE.search(line):
            violations.append(
                ("R2", rel, lineno, "direct worker gown/fatigue write outside worker.rs")
            )

        if rel != "crates/sim-core/src/record.rs":
            if RE_LOGS_PUSH.search(line):
                violations.append(("R2", rel, lineno, "direct `logs.push(` call outside record.rs"))
            if RE_PHYSICAL_EVENTS_DIRECT_MUT.search(line):
                violations.append(("R2", rel, lineno, "direct PhysicalEventLog mutation outside record.rs"))

        if not rel.startswith("crates/sim-core/src/world/") and RE_PHYSICAL_EVENTS_PUSH.search(line):
            violations.append(("R2", rel, lineno, "`physical_events.push(` outside world/"))

        if not (
            rel.startswith("crates/sim-core/src/job/")
            or rel.startswith("crates/sim-core/src/world/jobs/")
        ) and RE_JOB_KIND.search(line):
            violations.append(("R2", rel, lineno, "`JobKind::` reference outside job/ or world/jobs/"))


PURE_PHYSICAL_PREFIXES = (
    "crates/sim-core/src/station/",
    "crates/sim-core/src/material/",
    "crates/sim-core/src/worker/",
    "crates/sim-core/src/environment/",
    "crates/sim-core/src/catalog/",
    "crates/sim-core/src/world/actions/",
    "crates/sim-core/src/world/coop/",
)
PURE_PHYSICAL_FILES = {
    "crates/sim-core/src/world/finish_effect.rs",
    "crates/sim-core/src/worker.rs",
    "crates/sim-core/src/material.rs",
    "crates/sim-core/src/job/driver.rs",
    "crates/sim-core/src/job/lease.rs",
    "crates/sim-core/src/job/compiler.rs",
    "crates/sim-core/src/job/mind.rs",
    "crates/sim-core/src/world/actions.rs",
    "crates/sim-core/src/world/stations.rs",
    "crates/sim-core/src/world/batch_tick.rs",
    "crates/sim-core/src/world/airlocks.rs",
    "crates/sim-core/src/world/facilities.rs",
    "crates/sim-core/src/world/interlocks.rs",
    "crates/sim-core/src/world/projection.rs",
    "crates/sim-core/src/world/projection_types.rs",
    "crates/sim-core/src/world/env_exec.rs",
    "crates/sim-core/src/world/ergo_exec.rs",
    "crates/sim-core/src/world/recovery.rs",
    "crates/sim-core/src/world/toil_exec.rs",
    "crates/sim-core/src/world/physical_step.rs",
    "crates/sim-core/src/world/jobs/physical_sample.rs",
    "crates/sim-core/src/world/jobs/direct_batch.rs",
    "crates/sim-core/src/world/invariants/extensions.rs",
    "crates/sim-core/src/world/invariants/material.rs",
    "crates/sim-core/src/world/invariants/path.rs",
    "crates/sim-core/src/world/invariants/reservation.rs",
    "crates/sim-core/src/world/invariants/structure.rs",
}
RE_WORKFLOW_SYMBOL = re.compile(
    r"\b(?:TaskId|SopId|TaskGraph|TaskBlockReason|DispatchPolicy|WorkflowRuntime|workflow_runtime|expect_wf|expect_wf_mut|Mount)\b"
    r"|\bself\.(?:tasks|workflow|dispatch_policy)\b"
)


def root_paths(code_lines: list[str], root: str):
    """Return direct children of a Rust root path, ignoring aliases and nested children."""
    source = "\n".join(code_lines)
    for match in ROOT_PATH.finditer(source):
        if match[1] != root:
            continue
        lineno = source.count("\n", 0, match.start()) + 1
        if match[2] != "{":
            yield lineno, {match[2]}
            continue
        children = set()
        depth, first = 1, True
        for token in TREE_TOKEN.finditer(source, match.end()):
            if token[0] == ";":
                break
            if token[0] == "{":
                depth += 1
            elif token[0] == "}":
                depth -= 1
                if depth == 0:
                    break
            elif depth == 1:
                if first and token[1]:
                    children.add(token[1])
                first = token[0] == ","
        yield lineno, children


def check_r3_layering(rel: str, code_lines: list[str], violations: list[tuple[str, str, int, str]]) -> None:
    physical = rel in PURE_PHYSICAL_FILES or any(rel.startswith(p) for p in PURE_PHYSICAL_PREFIXES)
    workflow_lines = set()
    if physical:
        for lineno, line in member_lines(code_lines):
            if RE_WORKFLOW_SYMBOL.search(line):
                workflow_lines.add(lineno)

    is_domain_or_base = rel in DOMAIN_OR_BASE_SINGLE_FILES or any(
        rel.startswith(prefix) for prefix in DOMAIN_OR_BASE_DIRS
    )
    if not (physical or is_domain_or_base):
        return

    for lineno, names in root_paths(code_lines, "crate"):
        if physical and "task" in names:
            workflow_lines.add(lineno)
        if is_domain_or_base and "world" in names:
            violations.append(("R3", rel, lineno, "domain/base module references `crate::world`"))
    for lineno in sorted(workflow_lines):
        violations.append(("R3", rel, lineno, "physical owner depends on workflow symbol or runtime"))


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

    for lineno, names in root_paths(code_lines, "sim_core"):
        if names.intersection(SIM_CORE_SUBMODULES.split("|")):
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
        code_lines = strip_comments_and_strings(text)

        check_r2_single_writer(rel, code_lines, violations)
        check_r3_layering(rel, code_lines, violations)
        check_r4_public_api(rel, code_lines, violations)

    counts = {"R2": 0, "R3": 0, "R4": 0}
    for rule, rel, lineno, msg in violations:
        counts[rule] += 1
        print(f"[{rule}] {rel}:{lineno}: {msg}")

    mode = "ENFORCE" if args.enforce else "REPORT"
    print(
        f"[check-architecture:{mode}] files={len(files)} total_violations={len(violations)} "
        f"(R2={counts['R2']}, R3={counts['R3']}, R4={counts['R4']})"
    )
    if args.enforce and violations:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
