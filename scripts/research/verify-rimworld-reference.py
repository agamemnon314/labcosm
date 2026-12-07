#!/usr/bin/env python3
"""Verify an existing local reference checkout without downloading or copying it."""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import subprocess
import sys


DEFAULT_LOCK = Path(__file__).resolve().parents[2] / "research/rimworld-source.lock.json"


def git(source_dir: Path, *arguments: str) -> str:
    result = subprocess.run(
        ["git", "-C", str(source_dir), *arguments],
        check=True,
        capture_output=True,
        text=True,
    )
    return result.stdout.strip()


def verify(source_dir: Path, lock_path: Path) -> tuple[dict, list[str]]:
    lock = json.loads(lock_path.read_text(encoding="utf-8"))
    if lock.get("schema_version") != 1:
        raise ValueError("unsupported source lock schema_version; expected 1")
    expected_head = lock["source"]["commit"]
    files = lock["files"]
    if not isinstance(expected_head, str) or not isinstance(files, list) or not files:
        raise ValueError("source lock must contain a commit and a nonempty files list")

    source_dir = source_dir.resolve(strict=True)
    if Path(git(source_dir, "rev-parse", "--show-toplevel")).resolve() != source_dir:
        raise ValueError("--source-dir must name the root of the reference git checkout")
    actual_head = git(source_dir, "rev-parse", "HEAD")
    errors = []
    if actual_head != expected_head:
        errors.append(f"HEAD differs: expected {expected_head}, found {actual_head}")

    seen = set()
    for record in files:
        relative = PurePosixPath(record["path"])
        if relative.is_absolute() or ".." in relative.parts or not relative.parts:
            raise ValueError(f"invalid relative source path: {record['path']!r}")
        if relative.as_posix() in seen:
            raise ValueError(f"duplicate locked source path: {relative}")
        seen.add(relative.as_posix())
        candidate = source_dir.joinpath(*relative.parts)
        try:
            resolved = candidate.resolve(strict=True)
            if not resolved.is_relative_to(source_dir) or candidate.is_symlink():
                errors.append(f"{relative}: source file is not a regular checkout file")
                continue
            data = candidate.read_bytes()
        except OSError as error:
            errors.append(f"{relative}: {error}")
            continue

        observed = {
            "bytes": len(data),
            "sha256": hashlib.sha256(data).hexdigest(),
            # Git's object ID hashes the type/length header as well as the bytes.
            "git_blob_sha1": hashlib.sha1(
                f"blob {len(data)}\0".encode("ascii") + data
            ).hexdigest(),
        }
        for field, value in observed.items():
            if record.get(field) != value:
                errors.append(
                    f"{relative}: {field} differs; expected {record.get(field)!r}, found {value!r}"
                )
        try:
            tree_blob = git(source_dir, "rev-parse", f"HEAD:{relative.as_posix()}")
            if tree_blob != record["git_blob_sha1"]:
                errors.append(f"{relative}: HEAD tree blob does not match the source lock")
        except subprocess.CalledProcessError:
            errors.append(f"{relative}: not present in the HEAD tree")

    return lock, errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-dir", type=Path, required=True,
                        help="root of the existing pinned reference git checkout")
    parser.add_argument("--lock-file", type=Path, default=DEFAULT_LOCK,
                        help="source lock JSON (defaults to this repository's research lock)")
    args = parser.parse_args()
    try:
        lock, errors = verify(args.source_dir, args.lock_file)
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
        print(f"Reference verification could not run: {error}", file=sys.stderr)
        return 2
    if errors:
        print("Reference verification failed:", file=sys.stderr)
        for error in errors:
            print(f"  {error}", file=sys.stderr)
        return 1
    source = lock["source"]
    print(f"Verified {source['repository']} @ {source['commit']}")
    print(f"{len(lock['files'])} files match their byte counts, SHA-256, Git blob IDs and HEAD tree.")
    print(f"Reference scope: RimWorld {source['declared_game_version']}; no source files were downloaded or copied.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
