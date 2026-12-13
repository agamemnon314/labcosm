"""Verify chronological research and review evidence directly from committed trees.

Read only. Never run commands from a packet. CI tests and independent reviewers
must establish behavior. Git alone cannot authenticate a review or prove reading.
"""
import argparse
import ast
import json
from pathlib import Path
import re
import subprocess

BASES = {
    "labcosm": "c64377fd9357e7b45cd8cd946c72acc189ab5d53",
    "pd-agent": "fc44c781a3f8b72025334238c72df77180453b2d",
    "ai4lab-design": "0261ae77d831c4f946572e34348c9501cb8f7535",
}
CATALOG = Path(__file__).resolve().parents[2] / "research/v3/sources.json"
PACKET = re.compile(r"\.research/([a-z0-9][a-z0-9-]*)/(before|after)\.json")


def git(root, *args):
    return subprocess.check_output(["git", "-C", root, *args]).decode("utf-8")


def require(value, message):
    if not value:
        raise ValueError(message)


def changed(root, parent, tip):
    paths = git(root, "diff", "--name-only", "-z", "--no-renames", parent, tip).split("\0")
    return {p for p in paths if p}


def covered(path):
    # Exempt presentation-only content. Unknown files and executable docs stay covered.
    if path in ("README.md", "NOTICE", "LICENSE"):
        return False
    if path.startswith(("docs/", "roadmap/", "research/", "experiments/", "ideas/", "vision/")):
        if path.endswith(".md"):
            return False
    if path.startswith(("assets/", "docs/")) and path.endswith((".png", ".webp", ".jpg")):
        return False
    return True


def note(item, key):
    value = item[key]
    require(isinstance(value, str) and len(value.strip()) >= 12, "missing explanation: "+key)


def review(packet, excluded):
    record = packet["review"]
    note(record, "finding")
    reviewer = record["by"].strip().casefold()
    require(reviewer and reviewer not in excluded, "review must be independent")
    return reviewer


def prior(packet, catalog):
    note(packet, "mechanism")
    note(packet, "counterexample")
    author = packet["author"].strip().casefold()
    require(author, "missing author")
    reviewer = review(packet, {author})
    sources = packet["sources"]
    if not sources:
        require(packet.get("origin") == "independent", "missing sources")
        note(packet, "design_basis")
    for source in sources:
        spec = catalog[source["project"]]
        require(source["version"] == spec.get("commit", spec.get("version")), "source version")
        require(source["sha256"] == spec["files"][source["path"]], "source fingerprint")
        note(source, "expected")
        require(re.fullmatch(r"[\w.]+:[1-9]\d*-[1-9]\d*", source["symbol"]), "method and lines")
        lo, hi = source["symbol"].split(":")[1].split("-")
        hit = spec["symbols"][source["path"]].get(source["symbol"].split(":")[0])
        require(hit and int(lo) <= hit <= int(hi) and int(hi)-int(lo) < 300, "unverified method")
    paths = packet["paths"]
    require(paths and len(set(paths)) == len(paths) and all(covered(p) for p in paths),
            "invalid path set")
    tests = packet["tests"]
    require(tests and set(tests) <= set(paths), "changed regression tests required")
    return {author, reviewer}


def check_regression(root, prepared, tested, file, test):
    require(re.fullmatch(r"\w+", test), "invalid test name")
    prior_text = (git(root, "show", prepared+":"+file)
                  if git(root, "ls-tree", prepared, "--", file) else "")
    current = git(root, "show", tested+":"+file)
    if file.endswith(".py"):
        def bodies(code):
            return [node for node in ast.walk(ast.parse(code))
                    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name == test]
        found = bodies(current)
        require(test.startswith("test_") and len(found) == 1, "missing test "+test)
        require(all(ast.dump(old) != ast.dump(found[0]) for old in bodies(prior_text)),
                "unchanged regression test")
        require(any(isinstance(n, ast.Assert) or
                    (isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and
                     n.func.attr.startswith("assert")) for n in ast.walk(found[0])), "empty test")
    else:
        require(file.endswith(".rs"), "unsupported test language")
        pattern = r"(?m)^[ \t]*#\[test\]\s+(?:pub\s+)?fn\s+"+test+r"\s*\("
        require(re.search(pattern, current) and
                re.search(r"(?m)^\+[^+].*\b(?:assert|assert_eq|assert_ne)!",
                          git(root, "diff", prepared, tested, "--", file)), "missing Rust regression")


def verify(root, base, tip="HEAD", catalog=None):
    if catalog is None:
        catalog = json.loads(CATALOG.read_bytes())
    head = git(root, "rev-parse", "--verify", tip+"^{commit}").strip()
    subprocess.run(["git", "-C", root, "merge-base", "--is-ancestor", base, head], check=True,
                   stderr=subprocess.PIPE)
    history = git(root, "rev-list", "--reverse", "--topo-order", "--parents", base+".."+head)
    states = {base: None}
    closed = 0
    for line in history.splitlines():
        sha, *parents = line.split()
        # The anchor itself can be the first research commit on a topic branch.
        # base..head excludes its ancestors, including the first merge's main parent.
        if len(parents) == 2 and parents[0] not in states and parents[1] in states:
            subprocess.run(["git", "-C", root, "merge-base", "--is-ancestor", parents[0], base],
                           check=True)
            states[parents[0]] = None
        require(parents and all(p in states for p in parents), "history must include research base")
        parent = parents[0]
        pending = states[parent]
        if len(parents) > 1:
            # A normal GitHub merge of a current branch must preserve the reviewed tree.
            require(len(parents) == 2 and all(states[p] is None for p in parents)
                    and git(root, "rev-parse", parents[1]+"^{tree}") == git(root, "rev-parse", sha+"^{tree}"), "rebase and review combined changes")
            subprocess.run(["git", "-C", root, "merge-base", "--is-ancestor", parent, parents[1]],
                           check=True)
            states[sha] = None
            continue
        delta = changed(root, parent, sha)
        evidence = [p for p in delta if p.startswith(".research/")]
        touched = {p for p in delta if covered(p)}
        if evidence:
            require(len(evidence) == 1 and touched == set(evidence), "separate research commit required")
            path = evidence[0]
            match = PACKET.fullmatch(path)
            require(match and not git(root, "ls-tree", parent, "--", path), "immutable research path")
            key, stage = match.groups()
            packet = json.loads(git(root, "show", sha+":"+path))
            if stage == "before":
                require(pending is None, "research already open")
                excluded = prior(packet, catalog)
                pending = (key, sha, packet, excluded, set())
            else:
                require(pending and key == pending[0], "no prior research for "+key)
                _, prepared, plan, excluded, files = pending
                require(packet["prepared"] == prepared and packet["tested"] == parent,
                        "review does not bind actual commits")
                require(files == set(plan["paths"]), "changed files differ from prediction")
                require(files <= changed(root, prepared, parent), "empty or reverted change")
                review(packet, excluded)
                for field in ("call_path", "observed", "mutation", "limitations"):
                    note(packet, field)
                for file, test in plan["tests"].items():
                    check_regression(root, prepared, parent, file, test)
                pending = None
                closed += 1
        elif touched:
            require(pending, "no prior research: "+", ".join(sorted(touched)))
            key, prepared, plan, excluded, files = pending
            extra = touched - set(plan["paths"])
            require(not extra, "uncovered change: "+", ".join(sorted(extra)))
            pending = (key, prepared, plan, excluded, files | touched)
        states[sha] = pending
    require(states[head] is None, "missing independent implementation review")
    return closed


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("name", choices=BASES)
    parser.add_argument("repo", type=Path)
    args = parser.parse_args()
    count = verify(args.repo, BASES[args.name])
    print(f"{args.name}: {count} research and review pairs verified")
