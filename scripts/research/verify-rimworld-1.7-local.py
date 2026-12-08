#!/usr/bin/env python3
"""Verify local RimWorld 1.7.5028 rev893 files and decompiled E1 evidence against research/rimworld-1.7.5028.lock.json."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
from pathlib import Path, PurePosixPath

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_LOCK = REPO_ROOT / "research" / "rimworld-1.7.5028.lock.json"
DEFAULT_GAME_DIR = Path(
    os.environ.get("PD_RW17_GAME_DIR", r"C:\Users\agame\Documents\Codex\projects\RimWorld")
)
DEFAULT_DECOMPILED_DIR = Path(
    os.environ.get(
        "PD_RW17_DECOMPILED_DIR",
        r"C:\Users\agame\Documents\Codex\tools\rimworld-1.7-decompiled\Assembly-CSharp",
    )
)


def file_metrics(path: Path) -> dict[str, object]:
    data = path.read_bytes()
    lines = len(data.decode("utf-8-sig", errors="replace").splitlines())
    return {
        "bytes": len(data),
        "lines": lines,
        "sha256": hashlib.sha256(data).hexdigest(),
        "git_blob_sha1": hashlib.sha1(f"blob {len(data)}\0".encode("ascii") + data).hexdigest(),
    }


def symbol_present_in_text(symbol: str, text: str) -> bool:
    leaf = symbol.split(".")[-1].split("+")[-1].strip()
    if not leaf:
        return False
    return bool(re.search(rf"\b{re.escape(leaf)}\b", text))


def check_entries(
    base_dir: Path,
    entries: list[dict],
    label: str,
    check_lines: bool = True,
    verify_symbols: bool = False,
) -> tuple[list[str], dict[str, tuple[dict, list[str]]]]:
    errors: list[str] = []
    seen: set[str] = set()
    loaded: dict[str, tuple[dict, list[str]]] = {}
    base_resolved = base_dir.resolve(strict=True)
    for rec in entries:
        raw_path = rec.get("path") or rec.get("relative_path")
        if not raw_path:
            errors.append(f"{label}: entry missing path")
            continue
        rel = PurePosixPath(raw_path)
        if rel.is_absolute() or ".." in rel.parts or not rel.parts:
            errors.append(f"{label}: invalid relative path {raw_path!r}")
            continue
        if rel.as_posix() in seen:
            errors.append(f"{label}: duplicate path {rel.as_posix()}")
            continue
        seen.add(rel.as_posix())
        candidate = base_resolved.joinpath(*rel.parts)
        try:
            resolved = candidate.resolve(strict=True)
            if not resolved.is_relative_to(base_resolved) or candidate.is_symlink():
                errors.append(f"{label}:{rel}: not a regular file under {base_resolved}")
                continue
            data = resolved.read_bytes()
            text = data.decode("utf-8-sig", errors="replace")
            file_lines = text.splitlines()
            observed = {
                "bytes": len(data),
                "lines": len(file_lines),
                "sha256": hashlib.sha256(data).hexdigest(),
                "git_blob_sha1": hashlib.sha1(f"blob {len(data)}\0".encode("ascii") + data).hexdigest(),
            }
        except OSError as exc:
            errors.append(f"{label}:{rel}: {exc}")
            continue

        fields = ("bytes", "sha256", "git_blob_sha1") + (("lines",) if check_lines else ())
        for field in fields:
            if rec.get(field) != observed[field]:
                errors.append(
                    f"{label}:{rel}: {field} differs; expected {rec.get(field)!r}, found {observed[field]!r}"
                )
        if verify_symbols:
            for sym in rec.get("symbols_reviewed", []):
                if not symbol_present_in_text(sym, text):
                    errors.append(
                        f"{label}:{rel}: symbol {sym!r} in symbols_reviewed does not exist in file"
                    )
        loaded[rel.as_posix()] = (rec, file_lines)
    return errors, loaded


def verify(game_dir: Path, decompiled_dir: Path, lock_path: Path) -> tuple[dict, list[str]]:
    lock = json.loads(lock_path.read_text(encoding="utf-8"))
    schema_ver = lock.get("schema_version")
    if schema_ver not in (1, 2):
        raise ValueError(f"unsupported schema_version {schema_ver!r}; expected 1 or 2")
    strict_v2 = schema_ver == 2

    errors: list[str] = []
    version_file = game_dir / "Version.txt"
    if not version_file.exists():
        errors.append(f"Missing Version.txt in {game_dir}")
    else:
        actual_ver = version_file.read_text(encoding="utf-8").strip()
        if actual_ver != lock.get("game_version"):
            errors.append(
                f"Version.txt differs; expected {lock.get('game_version')!r}, found {actual_ver!r}"
            )

    e_asm, _ = check_entries(game_dir, lock.get("assemblies", []), "assembly", check_lines=False)
    e_dec, dec_loaded = check_entries(
        decompiled_dir,
        lock.get("audited_decompiled_files", []),
        "decompiled",
        check_lines=True,
        verify_symbols=strict_v2,
    )
    e_off, off_loaded = check_entries(
        game_dir,
        lock.get("audited_official_source_files", []),
        "official_source",
        check_lines=True,
        verify_symbols=strict_v2,
    )
    e_xml, xml_loaded = check_entries(
        game_dir,
        lock.get("audited_xml_defs", []),
        "xml_def",
        check_lines=True,
        verify_symbols=strict_v2,
    )
    errors.extend(e_asm + e_dec + e_off + e_xml)

    if strict_v2:
        claims = lock.get("evidence_claims", [])
        if not isinstance(claims, list) or not claims:
            errors.append("schema_version 2 requires non-empty evidence_claims")
        else:
            buckets = {
                "decompiled": dec_loaded,
                "official_source": off_loaded,
                "xml_def": xml_loaded,
            }
            for idx, claim in enumerate(claims):
                kind = claim.get("kind")
                rel = claim.get("file")
                if kind not in buckets or rel not in buckets[kind]:
                    errors.append(f"evidence_claims[{idx}]: {kind}:{rel} not present in audited files")
                    continue
                rec, file_lines = buckets[kind][rel]
                if claim.get("sha256") != rec.get("sha256"):
                    errors.append(
                        f"evidence_claims[{idx}] ({rel}): sha256 mismatch"
                    )
                line_range = claim.get("lines")
                if (
                    not isinstance(line_range, list)
                    or len(line_range) != 2
                    or not all(isinstance(n, int) for n in line_range)
                ):
                    errors.append(f"evidence_claims[{idx}] ({rel}): invalid lines {line_range!r}")
                    continue
                s_ln, e_ln = line_range
                if s_ln < 1 or e_ln < s_ln or e_ln > len(file_lines):
                    errors.append(
                        f"evidence_claims[{idx}] ({rel}): lines [{s_ln}, {e_ln}] out of bounds (1..={len(file_lines)})"
                    )
                    continue
                method = claim.get("method", "")
                snippet = "\n".join(file_lines[s_ln - 1 : e_ln])
                if not symbol_present_in_text(method, snippet):
                    errors.append(
                        f"evidence_claims[{idx}] ({rel}:{s_ln}-{e_ln}): method {method!r} not found in range"
                    )
                for req_key in ("stage", "observed_behavior", "caller", "failure_path", "pd_design_decision"):
                    val = claim.get(req_key)
                    if not isinstance(val, str) or not val.strip():
                        errors.append(f"evidence_claims[{idx}] ({rel}): missing {req_key}")
    return lock, errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game-dir", type=Path, default=DEFAULT_GAME_DIR)
    parser.add_argument("--decompiled-dir", type=Path, default=DEFAULT_DECOMPILED_DIR)
    parser.add_argument("--lock-file", type=Path, default=DEFAULT_LOCK)
    args = parser.parse_args()

    try:
        lock, errors = verify(args.game_dir, args.decompiled_dir, args.lock_file)
    except (OSError, ValueError, KeyError, TypeError) as exc:
        print(f"Verification could not run: {exc}", file=sys.stderr)
        return 2

    if errors:
        print("RimWorld 1.7.5028 local verification FAILED:", file=sys.stderr)
        for err in errors:
            print(f"  {err}", file=sys.stderr)
        return 1

    print(
        f"Verified local RimWorld {lock['game_version']} "
        f"(schema v{lock.get('schema_version', 1)}: "
        f"{len(lock.get('assemblies', []))} assembly, "
        f"{len(lock.get('audited_decompiled_files', []))} decompiled .cs, "
        f"{len(lock.get('audited_official_source_files', []))} official Source .cs, "
        f"{len(lock.get('audited_xml_defs', []))} XML Def files, "
        f"{len(lock.get('evidence_claims', []))} method claims)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
