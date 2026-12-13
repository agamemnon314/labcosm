"""Source boundary smoke test for the public v2 adapters. Not a Rust parser."""
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def check(core, transport, desk, strategy):
    if len(re.findall(r"\.\s*step_tick\s*\(", core)) != 1:
        raise ValueError("one v2 physical advance required")
    def normalize(s):
        return re.sub(r"\s+", "", re.sub(r"//[^\n]*|/\*.*?\*/", "", s, flags=re.S))
    for source in (transport, desk):
        if re.search(r"\b(?:World|WorldView|PhysicalAction|SubmitAction|apply_command|worker_port|step_tick|rank|arbitrate|choose)\b",
                     re.sub(r"//[^\n]*", "", source)):
            raise ValueError("unauthorized second simulation authority")
        if not all(x in normalize(source) for x in ("Session::new(", ".advance(", ".observe(")):
            raise ValueError("missing shared session")
    if "sim_operations::strategy" not in strategy or ".arbitrate(" not in core or ".focus.select(" not in core:
        raise ValueError("shared personnel policy disconnected")
    if re.search(r"(?:\.|::)trace\(", normalize(desk)):
        raise ValueError("client reads adjudicator state")


def main():
    def read(path):
        return (ROOT / path).read_text(encoding="utf8")
    lib = ROOT / "crates/sim-operations/src"
    core = "\n".join(p.read_text(encoding="utf8") for p in sorted(lib.rglob("*.rs")) if p.name != "tests.rs")
    args = [core, read("crates/sim-cli/src/shift/v2/team.rs"), read("crates/sim-app/src/app/operations.rs"),
            read("crates/sim-cli/src/shift/v2/strategy.rs")]
    check(*args)
    for i, addition in [(0, "w.step_tick()"), (1, "w.worker_port(p)"), (2, "session.trace ()"), (2,"Session::trace(&s)")]:
        bad = args.copy()
        bad[i] += "\n" + addition
        try:
            check(*bad)
        except ValueError:
            continue
        raise AssertionError("lost operations counterexample")
    removed = args[1].replace(".advance(", ".bypass(") + "\n// .advance("
    try:
        check(core, removed, *args[2:])
    except ValueError:
        pass
    else:
        raise AssertionError("missing shared entry")



if __name__ == "__main__":
    main()
    print("Shared operations entry points and counterexamples passed")
