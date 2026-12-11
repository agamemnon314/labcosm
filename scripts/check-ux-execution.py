"""Validate a UX checkpoint against a policy and review tip supplied by the independent reviewer."""
import argparse
from fnmatch import fnmatchcase
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

STAGES = tuple(f"UX{i}" for i in range(8))
OPEN = {"active", "verifying", "ready_for_review", "blocked"}
SHA = re.compile(r"[0-9a-f]{40}")
STATE_PATH = "docs/ux/STATE.json"
POLICY_PATH = "docs/ux/POLICY.json"
RESEARCH_LOCK = "research/rimworld-1.7.5028.lock.json"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])


def full_commit(repo, revision):
    require(isinstance(revision, str) and SHA.fullmatch(revision), "supply full commit SHA")
    require(git(repo, "cat-file", "-t", revision).strip() == b"commit", "expected commit")
    return revision


def ancestor(repo, older, newer):
    require(subprocess.run(["git", "-C", str(repo), "merge-base", "--is-ancestor", older, newer],
                           check=False).returncode == 0, f"{older} is not an ancestor of {newer}")


def path_list(raw):
    return [p.decode("utf-8") for p in raw.split(b"\0") if p]


def safe_path(value):
    path = PurePosixPath(value)
    require(value and not path.is_absolute() and ":" not in value and "\\" not in value
            and ".." not in path.parts and path.as_posix() == value, "invalid evidence path")
    return value


def blob(repo, sha, path):
    return git(repo, "show", f"{sha}:{safe_path(path)}")


def contents(repo, path):
    disk = (repo / safe_path(path)).resolve(strict=True)
    require(disk.is_relative_to(repo.resolve()), "evidence points outside checkout")
    body = disk.read_bytes()
    return body if disk.suffix not in {".py", ".md", ".json", ".txt", ".log", ".cjs"} else body.replace(b"\r\n", b"\n")


def matches(path, patterns):
    return any(fnmatchcase(path, item) for item in patterns)


def check_state(s, stage, phase, authorized, policy_base, bootstrap):
    require(s["schema_version"] == 1 and s["plan_version"] == s["contract_version"]
            == "1.0.0-proposed", "unknown state or contract version")
    require(set(s["stages"]) == set(STAGES), "missing or unknown stage")
    grant = s["authorization"]
    require(grant["mode"] in {"single_stage", "bounded_batch"}
            and (grant["mode"] != "single_stage" or len(authorized) == 1)
            and authorized <= set(STAGES)
            and len(grant["stages"]) == len(authorized), "invalid authorization")
    require(stage in authorized and set(grant["stages"]) == authorized
            and s["authorization"]["review_policy"] == "independent_review_before_each_successor"
            and s["authorization"]["source"], "authorization differs from external selection")
    require(s["adopted_policy_commit"] == (None if bootstrap else policy_base), "policy mismatch")
    mark = "ready_for_review" if phase == "bootstrap" else phase
    statuses = [s["stages"][k]["status"] for k in STAGES]
    index = STAGES.index(stage)
    require(statuses[:index] == ["accepted"] * index and statuses[index] == mark
            and statuses[index + 1:] == ["planned"] * (7-index), "stage order or phase mismatch")
    active = [k for k in STAGES if s["stages"][k]["status"] in OPEN]
    require(active == ([] if mark == "accepted" else [stage]), "multiple active cards")
    require(s["active_stage"] == (active[0] if active else None), "active_stage mismatch")
    for card in s["stages"].values():
        if card["status"] != "accepted":
            require(not card.get("review_receipt") and not card.get("accepted_code_commit"),
                    "unaccepted stage claims a receipt or accepted commit")
    if mark in {"active", "verifying", "blocked"}:
        require(s.get("verified_code_commit") is None, "premature verification")
    if mark == "accepted":
        successor = STAGES[index+1] if index+1 < len(STAGES) else None
        require(s["next_stage"] == successor, "incorrect next stage")
    require(mark not in {"ready_for_review","accepted"} or not s["blockers"], "unresolved blocker")
    if mark == "blocked":
        require(s["blockers"], "blocked stage lacks a blocker")
    for adapter in s["temporary_adapters"]:
        require(all(adapter.get(key) for key in ("name", "owner", "purpose", "introduced_in", "exit_assertion"))
                and STAGES.index(adapter["introduced_in"]) <= index, "adapter ownership or purpose missing")
        require(STAGES.index(adapter["remove_by"]) >= index + (mark in {"ready_for_review","accepted"}),
                "adapter past exit deadline")


def check_scope(paths, existing, policy, stage, bootstrap):
    allowed = [rule.replace("{stage}", stage) for rule in policy["scope"][stage]]
    for path in paths:
        require(matches(path, allowed), f"outside {stage}: {path}")
        exempt = bootstrap and path in {POLICY_PATH, "scripts/check-ux-execution.py",
                                         "scripts/test-ux-execution.py"}
        require(exempt or path not in existing or not matches(path, policy["protected"]),
                f"protected baseline changed: {path}")


def check_research(before, after, stage):
    """Keep every historical claim and file fingerprint; permit only this stage's additions."""
    groups = {"audited_decompiled_files", "audited_official_source_files", "audited_xml_defs"}
    mutable = groups | {"evidence_claims", "verified_on"}
    require(before.keys() == after.keys() and all(before[k] == after[k] for k in before.keys()-mutable),
            "reference version or provenance changed")
    def claim_key(claim):
        return json.dumps(claim, sort_keys=True, ensure_ascii=False)
    old_claims = {claim_key(c) for c in before["evidence_claims"]}
    new_claims = {claim_key(c) for c in after["evidence_claims"]}
    require(old_claims <= new_claims and all(json.loads(c)["stage"] == stage
            for c in new_claims - old_claims), "historical research claim changed")
    for group in groups:
        old = {r["path"]: r for r in before[group]}
        new = {r["path"]: r for r in after[group]}
        require(old.keys() <= new.keys() and len(new) == len(after[group]), "lost reference file")
        for path, record in new.items():
            stages = set(record["stages"])
            if path not in old:
                require(stages == {stage}, "new reference assigned to another stage")
                continue
            prior = old[path]
            if prior == record:
                continue
            stage_fields = {"stages", "symbols_reviewed"}
            require(record.keys()-stage_fields == prior.keys()-stage_fields and
                    all(record[k] == prior[k] for k in prior.keys()-stage_fields)
                    and stage in stages and set(prior["stages"]) <= stages <= set(prior["stages"]) | {stage}
                    and set(prior.get("symbols_reviewed", [])) <= set(record.get("symbols_reviewed", [])),
                    "prior reference fingerprint, symbols or attribution changed")


def check_evidence(s, stage, expected, repo, candidate):
    records = {e["check"]: e for e in s["evidence"]}
    require(len(records) == len(s["evidence"]) and expected <= records.keys(), "missing evidence")
    require(s["verified_code_commit"] == candidate, "stale verification")
    for key in expected:
        e = records[key]
        require(e["result"] == "passed" and e["code_commit"] == candidate, f"stale or skipped {key}")
        path = safe_path(e["path"])
        require(path.startswith(f"docs/ux/evidence/{stage}/"), "wrong evidence directory")
        body = contents(repo, path)
        require(body and hashlib.sha256(body).hexdigest() == e["sha256"], f"invalid evidence {key}")


def check_receipts(repo, s, stage, review_tip):
    for k in STAGES[:STAGES.index(stage)+1]:
        rec = s["stages"][k]
        if rec["status"] != "accepted":
            continue
        full_commit(repo, review_tip)
        directory = f"docs/ux/evidence/{k}/"
        require(not git(repo, "diff", "--name-only", review_tip, "--", directory).strip()
                and not git(repo, "ls-files", "--others", "--exclude-standard", "--", directory).strip(),
                "accepted evidence directory changed after review")
        expected = f"docs/ux/reviews/{k}.json"
        require(rec["review_receipt"] == expected, "missing canonical review receipt")
        frozen = blob(repo, review_tip, expected)
        require(frozen == contents(repo, expected), "review receipt differs from external tip")
        receipt = json.loads(frozen)
        code = full_commit(repo, rec["accepted_code_commit"])
        ancestor(repo, code, review_tip)
        require(receipt["stage"] == k and receipt["verdict"] == "accepted" and receipt["reviewer"]
                and receipt["code_commit"] == code and receipt["evidence_examined"],
                "missing independent acceptance for exact candidate")
        examined = receipt["evidence_examined"]
        require(isinstance(examined, list), "review must pin the evidence records")
        audit = {"verified_code_commit": code, "evidence": examined}
        required_checks = json.loads(blob(repo, s["adopted_policy_commit"], POLICY_PATH))["evidence"][k]
        check_evidence(audit, k, set(required_checks), repo, code)
        review_path = f"docs/ux/reviews/{k}.md"
        review = blob(repo, review_tip, review_path)
        require(review == contents(repo, review_path)
                and receipt["review_sha256"] == hashlib.sha256(review).hexdigest(), "changed review text")
        if k == stage:
            require(examined == s["evidence"], "review covered different evidence")
            require(code == s["verified_code_commit"] == s["candidate_code_commit"], "wrong accepted code")


def check(args):
    repo = args.repo.resolve()
    stage = args.stage
    base = full_commit(repo, args.policy_base)
    s = json.loads((repo/STATE_PATH).read_bytes())
    bootstrap = args.phase == "bootstrap" or (stage == "UX0" and s["adopted_policy_commit"] is None)
    if bootstrap:
        require(stage == "UX0" and args.phase != "accepted", "bootstrap cannot accept a card")
        require(json.loads(blob(repo,base,STATE_PATH))["authorization"]["mode"] == "plan_only",
                "bootstrap requires original imported proposal commit")
        policy = json.loads((repo/POLICY_PATH).read_bytes())
    else:
        policy = json.loads(blob(repo,base,POLICY_PATH))
        require(Path(__file__).read_bytes().replace(b"\r\n", b"\n") == blob(repo,base,"scripts/check-ux-execution.py"),
                "execute the externally pinned checker")
    require(tuple(policy["stages"]) == STAGES, "wrong policy stages")
    check_state(s, stage, args.phase, set(args.authorized_stages.split(",")), base, bootstrap)
    if not bootstrap:
        ancestor(repo, base, "HEAD")
        if args.review_tip:
            ancestor(repo, full_commit(repo, args.review_tip), "HEAD")
    check_receipts(repo, s, stage, args.review_tip)
    idx = STAGES.index(stage)
    start = full_commit(repo, s["stage_base_commit"])
    if idx:
        previous = s["stages"][STAGES[idx-1]]
        ancestor(repo, previous["accepted_code_commit"], start)
        ancestor(repo, start, full_commit(repo,args.review_tip))
        for path in path_list(git(repo,"diff","--name-only","--no-renames","-z",
                                  previous["accepted_code_commit"],start)):
            require(path.startswith(("docs/ux/reviews/","docs/ux/evidence/")) or path==STATE_PATH
                    or (idx==1 and path=="AGENTS.md"), "unreviewed changes before stage base")
    elif bootstrap:
        require(start == base, "wrong bootstrap base")
    elif args.phase == "accepted":
        ancestor(repo, start, base)
    ancestor(repo, start, "HEAD")
    existing = set(path_list(git(repo,"ls-tree","-r","--name-only","-z",base)))
    stage_files = set(path_list(git(repo,"ls-tree","-r","--name-only","-z",start)))
    tracked = set(path_list(git(repo,"diff","--no-renames","--name-only","-z",start)))
    untracked = path_list(git(repo,"ls-files","--others","--exclude-standard","-z"))
    paths = tracked | {p for p in untracked if not p.startswith(".codex-attachments/")}
    if RESEARCH_LOCK in paths:
        check_research(json.loads(blob(repo, start, RESEARCH_LOCK)),
                       json.loads(contents(repo, RESEARCH_LOCK)), stage)
    if not bootstrap:
        prior_protected = {p for p in existing if matches(p,policy["protected"])}
        changed = path_list(git(repo,"diff","--name-only","--no-renames","-z",base))
        require(not prior_protected.intersection(changed), "externally pinned policy or regression changed")
    if stage == "UX0" and args.phase == "accepted":
        # Independent receipt pins both the implementation candidate and the adopted rules.
        receipt=json.loads(blob(repo,args.review_tip,s["stages"][stage]["review_receipt"]))
        require(receipt.get("policy_commit")==base, "reviewer did not pin this policy version")
    else:
        check_scope(paths, existing | stage_files, policy, stage, bootstrap)
    if args.phase in {"ready_for_review","bootstrap","accepted"}:
        candidate = full_commit(repo,s["candidate_code_commit"])
        ancestor(repo,start,candidate)
        ancestor(repo,candidate,"HEAD")
        after = set(path_list(git(repo,"diff","--name-only","--no-renames","-z",candidate)))
        after.update(p for p in untracked if not p.startswith(".codex-attachments/"))
        if stage == "UX0" and args.phase == "accepted" and "AGENTS.md" in after:
            require(blob(repo,base,"AGENTS.md")==contents(repo, "AGENTS.md"),"unreviewed policy adoption")
            after.remove("AGENTS.md")
        require(all(p == STATE_PATH or p.startswith((f"docs/ux/evidence/{stage}/","docs/ux/reviews/"))
                    for p in after), "implementation changed since evidence candidate")
        check_evidence(s,stage,set(policy["evidence"][stage]),repo,candidate)
    print(f"{stage} {args.phase} passed declaration checks against {base}")


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo",type=Path,default=Path("."))
    parser.add_argument("--policy-base",required=True)
    parser.add_argument("--review-tip",help="reviewer's independently provided receipt commit")
    parser.add_argument("--authorized-stages",required=True)
    parser.add_argument("--stage",choices=STAGES,required=True)
    parser.add_argument("--phase",choices=sorted(OPEN|{"accepted","bootstrap"}),required=True)
    try:
        check(parser.parse_args())
    except (OSError,KeyError,TypeError,ValueError,subprocess.CalledProcessError) as err:
        sys.exit(f"UX gate failed: {err}")
