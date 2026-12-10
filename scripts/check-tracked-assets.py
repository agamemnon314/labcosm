"""Validate the actual Git index without checking out or importing game assets."""
import os
import subprocess
import sys

def main():
    raw = subprocess.check_output(["git", "ls-files", "--cached", "-z"])
    paths = [os.fsdecode(p) for p in raw.split(b"\0") if p]
    bad = [p for p in paths if p.lower().startswith("artifacts/")
           or p.lower().endswith((".dll", ".exe"))]
    if not paths or bad:
        sys.exit(f"invalid tracked assets: count={len(paths)}, forbidden={bad!r}")
    print(f"tracked assets checked: {len(paths)}")

if __name__ == "__main__":
    main()
