"""Record the offline campus replay using the existing, reviewed Demo policies.

Run with the agent project's Python environment and SHIFT_CLI pointing at the
built sim-cli. The frozen tool only runs through the agent's isolated runner.
"""
import argparse
import json
import os
from pathlib import Path
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--agent", type=Path, required=True)
    parser.add_argument("--asset", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    out = args.out.resolve()
    root = Path(__file__).resolve().parents[1]
    source = root / "crates/sim-app/campaign.json"
    reviewed = json.loads(source.read_text(encoding="utf8"))[-1]
    asset = json.loads(args.asset.read_text(encoding="utf8"))
    # Carry forward only the already public provenance of this exact tool.
    # Do not copy previous plans, delivered projects, costs or results.
    if (reviewed["label"] != "D2" or reviewed["asset"] != asset["hash"]
            or reviewed["growth"]["selected"] != asset["payload"]["version"]):
        raise ValueError("expected the reviewed frozen Demo tool")
    os.environ["SHIFT_CLI"] = str(Path(os.environ["SHIFT_CLI"]).resolve(strict=True))
    os.chdir(args.agent)
    sys.path.insert(0, os.getcwd())
    from pd_agent.campaign.run import configure
    from pd_agent.campaign.study import recording
    from pd_agent.field.ledger import digest, encode

    if digest(asset["payload"]) != asset["hash"]:
        raise ValueError("frozen payload does not match its digest")

    case = configure(seed=71, environment=3, quality="Q2", goal="count")
    case["config"]["version"] = "operations-demo-v2"
    runs = [recording(case, arm) for arm in "ABC"]
    runs.append(recording(case, "D2", asset))
    runs[-1]["growth"] = reviewed["growth"]
    for lane in runs:
        print(lane["label"], lane["summary"])
    out.write_text(encode(runs), encoding="utf8")


if __name__ == "__main__":
    main()
