#!/usr/bin/env python3
"""Verify local RimWorld 1.7.5028 rev893 files and decompiled E1 evidence against research/rimworld-1.7.5028.lock.json."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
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


def check_entries(
    base_dir: Path,
    entries: list[dict],
    label: str,
    check_lines: bool = True,
) -> list[str]:
    errors: list[str] = []
    seen: set[str] = set()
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
            observed = file_metrics(resolved)
        except OSError as exc:
            errors.append(f"{label}:{rel}: {exc}")
            continue

        fields = ("bytes", "sha256", "git_blob_sha1") + (("lines",) if check_lines else ())
        for field in fields:
            if rec.get(field) != observed[field]:
                errors.append(
                    f"{label}:{rel}: {field} differs; expected {rec.get(field)!r}, found {observed[field]!r}"
                )
    return errors


def verify(game_dir: Path, decompiled_dir: Path, lock_path: Path) -> tuple[dict, list[str]]:
    lock = json.loads(lock_path.read_text(encoding="utf-8"))
    if lock.get("schema_version") != 1:
        raise ValueError("unsupported schema_version; expected 1")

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

    errors.extend(check_entries(game_dir, lock.get("assemblies", []), "assembly", check_lines=False))
    errors.extend(
        check_entries(
            decompiled_dir,
            lock.get("audited_decompiled_files", []),
            "decompiled",
            check_lines=True,
        )
    )
    errors.extend(
        check_entries(
            game_dir,
            lock.get("audited_official_source_files", []),
            "official_source",
            check_lines=True,
        )
    )
    errors.extend(
        check_entries(
            game_dir,
            lock.get("audited_xml_defs", []),
            "xml_def",
            check_lines=True,
        )
    )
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
        f"({len(lock.get('assemblies', []))} assembly, "
        f"{len(lock.get('audited_decompiled_files', []))} decompiled .cs, "
        f"{len(lock.get('audited_official_source_files', []))} official Source .cs, "
        f"{len(lock.get('audited_xml_defs', []))} XML Def files)."
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
