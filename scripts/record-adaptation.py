"""Export public game commands from a witnessed adaptation. Never export an author workspace."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import sys


def compact(trace, label, version):
    rows=[]
    for line in trace["timeline"]:
        frame=line["frame"]
        rows.append(dict(tick=frame["tick"],plan=line.get("plan"),projects=frame["projects"],
                         count=sum(p["status"]=="achieved" for p in frame["projects"]),
                         reject=line.get("rejected"),cost=frame["cost"]))
    return dict(label=label,config=trace["config"],goal=trace["goal"],rows=rows,
                summary=trace["summary"],asset=version,profiles=trace["timeline"][0]["frame"]["profiles"])


def first_difference(left,right):
    if (left["config"]!=right["config"] or left["goal"]!=right["goal"]):
        raise ValueError("different games")
    for a,b in zip(left["rows"],right["rows"],strict=True):
        if a["tick"]!=b["tick"] or a["cost"]!=b["cost"] or a["projects"]!=b["projects"]:
            raise ValueError("different prefix before a command change")
        if any((a["plan"] or {}).get(k,[])!=(b["plan"] or {}).get(k,[]) for k in ("add","edit","cancel")):
            return a["tick"]
    return None


def public_diagnostics(story, directory, book, study, public_case, recording, parent, read, digest, anchor):
    """Re-run every author in every previously public case. Two visible examples were chosen post hoc."""
    from concurrent.futures import ThreadPoolExecutor
    assets=[]
    for i in range(1,4):
        base=parent(i-1)
        arm=f"{i}-play"
        asset=read(directory/(arm+".json"))
        review=read(directory/(arm+"-review.json"))
        scope=[study,"development",arm,"author"]
        frozen=[ev["body"] for ev in book.history(scope,"freeze")]
        if (frozen!=[dict(asset=digest(asset["payload"]),review=digest(review))]
                or asset["hash"]!=digest(asset["payload"]) or asset["payload"]["scope"]!=scope
                or review["parent"]!=base["hash"] or len(review["notes"])!=6
                or asset["payload"]["version"]!=review["notes"][-1]["active"]):
            raise ValueError("unverified public author")
        assets.append((base,asset))

    def match(job):
        i,seed=job
        base,asset=assets[i]
        case=public_case(seed)
        pair=anchor[seed] if i==0 else [recording(case,"D2",base),recording(case,"Adapted",asset)]
        if (pair[0]["config"]!=pair[1]["config"] or pair[0]["asset"]!=base["hash"]
                or pair[1]["asset"]!=asset["hash"] or pair[0]["config"]!=case["config"]):
            raise ValueError("mismatched diagnostic")
        return dict(seed=seed,before=pair[0]["summary"],after=pair[1]["summary"],
                    replay=pair if seed in (73,78) else None)

    with ThreadPoolExecutor(max_workers=8) as pool:
        authors=[list(pool.map(match,[(i,j) for j in range(71,84)])) for i in range(3)]
    if [{k:v for k,v in r.items() if k!="replay"} for r in authors[0]]!=story["public_cases"]:
        raise ValueError("public diagnostic changed")
    story["authors"]=authors


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--agent",type=Path,required=True)
    p.add_argument("--study",required=True)
    p.add_argument("--out",type=Path,required=True)
    p.add_argument("--evaluation",type=Path)
    p.add_argument("--preview",action="store_true",help="public cases only, no blind claims")
    args=p.parse_args()
    output=args.out.resolve()
    entry=Path(__file__).resolve().parents[1]/"crates/sim-app/campaign.json"
    public=json.loads(entry.read_bytes())
    results=args.evaluation.resolve() if args.evaluation else None
    if args.preview == bool(results) or not args.study.isalnum():
        raise ValueError("choose preview or an evaluated study")
    os.environ["SHIFT_CLI"]=str(Path(os.environ["SHIFT_CLI"]).resolve(strict=True))
    os.chdir(args.agent)
    sys.path.insert(0,os.getcwd())
    from pd_agent.campaign.adapt import ROOT, STUDY, VERSION, parent, configure, cases
    from pd_agent.campaign.evaluation import cohort, read, passes, checked_report
    from pd_agent.campaign.growth import Frozen
    from pd_agent.campaign.run import play
    from pd_agent.campaign.study import recording
    from pd_agent.field.ledger import Ledger, digest, encode

    directory=ROOT/"campaigns"/args.study
    scope=[args.study,"development","1-play","author"]
    book=Ledger(ROOT/"study.sqlite",STUDY)
    def receipts(kind):
        return [e["body"] for e in book.history(scope,kind)]
    trials=receipts("trial")
    reviews=receipts("review")
    review=reviews[0]
    previous,selected=review["start"],review["selected"]
    old=parent(0)
    if public[-1]["asset"]!=old["hash"] or public[-1]["config"]["version"]!=VERSION:
        raise ValueError("wrong public anchor")
    # This is the inspected, matched experiment, not a search for the highest score.
    prior,new=(read(directory/"1-play"/f"trial-{i}.json") for i in (2,3))
    if (len(reviews)<1 or review["review"]!=1 or prior["forks"]!=new["forks"]
            or prior["version"]!=previous or new["version"]!=selected
            or previous==selected or trials[1]["index"]!=0 or trials[2]["index"]!=0):
        raise ValueError("missing paired full games")
    programs={digest([scope,x]):x for x in receipts("published") if x["kind"]=="tool"}
    if programs[previous]["body"]!=old["payload"]["source"]:
        raise ValueError("not the old tool")
    pair=[]
    for n,trial in enumerate((prior,new),2):
        if digest(trial)!=trials[n-1]["journal"] or trials[n-1]["review"]!=1:
            raise ValueError("invalid trial journal")
        version=trial["version"]
        # Require independent reproduction, including original common draws and all rejections.
        body=dict(source=programs[version]["body"],image=old["payload"]["image"])
        with Frozen(dict(payload=body,hash=digest(body))) as fn:
            rerun=play(cases()[0],fn,practice_draw=dict(trial["forks"]))
        if digest(rerun)!=digest(trial["trace"]):
            raise ValueError("trial not reproduced")
        pair.append(compact(rerun,"Before" if n==2 else "After",version))
    frame=prior["trace"]["timeline"][1]["frame"]
    if (frame["free"]!=1 or len(prior["trace"]["timeline"][0]["plan"]["add"])!=6
            or len(new["trace"]["timeline"][0]["plan"]["add"])!=5):
        raise ValueError("the reviewed account does not describe this episode")
    story=dict(format=1,status="pending",learning=pair,divergence=first_difference(*pair),
               review=1,trials=[2,3],source=digest(review),
               observation="开局接入 6 个方案。第 20 拍只余 1 个周转件，AI 开始查排队记录。",
               change="AI 重写周转件预算和排队估时，改为先接 5 个方案。多项改动共同生效。")
    # Derive a compact public audit trail. Expose neither messages nor program text.
    published=book.history(scope,"published")
    library={digest([scope,e["body"]]):(e["n"],e["body"]["kind"]) for e in published}
    def events_between(kind,start,end):
        return [row["body"] for row in book.history(scope,kind) if start<row["n"]<end]
    steps=[]
    seen={previous}
    for i,done in enumerate(book.history(scope,"review")):
        entry=done["body"]
        start=book.history(scope,"review")[i-1]["n"] if i else library[previous][0]
        end=done["n"]
        activity=events_between("trial",start,end)
        usages=events_between("usage",start,end)
        fetched={key for ev in events_between("retrieval",start,end)
                 for key in ev["versions"] if library[key][0]<start}
        calls=events_between("skill-use",start,end)
        counts=Counter(e["body"]["kind"] for e in published if start<e["n"]<end)
        target=entry["selected"]
        if target not in programs or not activity or activity[0]["version"]!=entry["start"]:
            raise ValueError("incomplete review")
        change="keep" if entry["start"]==target else ("rollback" if target in seen else "change")
        seen.update(t["version"] for t in activity)
        seen.add(target)
        photos=sum(1 for x in events_between("result",start,end)
                   if isinstance(x,dict) and {"sha256","trial","station"}.issubset(x))
        steps.append(dict(review=i+1,goal=cases()[i]["goal"],change=change,version=target,
                   start=entry["start"],trials=len(activity),calls=len(usages),
                   charge=sum(r["charge"] for r in usages),tokens=sum(r["usage"]["total_tokens"] for r in usages),
                   published=dict(counts),retrieved=Counter(library[k][1] for k in fetched),
                   uses=len(calls),photos=photos,account=digest(entry)))
    # Human-readable paraphrases checked against these reviews and the corresponding programs.
    inspected = {
        "23285ed908f7e49be67aa1a40ba5af8f35030890ab11b3b1df80a380f503f972": "给周转件留出余量，重估队列等待",
        "ed76aba6dfd191b37f4d93cc8e5d26a2c1a4d3f72e76a7a0a7275ad7d6502e71": "从历史用时拟合耗时，放宽并发上限",
        "5f4a4f7999e30602d8b83f5d75f37d9543be129bbc2ecd65e9d0ebc486e3aec0": "分开估算人员与设备的占用时间",
        "552d0d80f0ca6b68bcc3ad3707d416fc666eebead28e8cc56533f25842dd04bf": "按地图通行格重新估算行走距离",
        "2038ae8ce503ff927c818bb17cb808043bf0433ddacb317b6d8cd848e1357dda": "加入未开工任务的调整和撤销",
        "35b3a7ff2cc7dcd963792fa5df71197a9020168b2f5310f71b4da472ad8551a2": "设备停机后重新分配未开工任务"
    }
    for step in steps:
        step["caption"]=inspected[step["account"]]
    story["steps"]=steps
    if results:
        spec=read(results/"primary/spec.json")
        exploratory="exploratory" in spec
        tools,reports=cohort(args.study,exploratory)
        verdict=read(results/"verdict.json")
        report=checked_report(results)
        if (verdict["commitment"]!="b5a77d0da98618de543a5cbbd203c82c6b24b8d74ff5ef8f44065be1adcfd710"
                or digest(report)!=verdict["report"] or digest(spec)!=report["seal"]
                or spec["programs"]!={k:t["hash"] for k,t in tools.items()}
                or spec["holdout"]!=verdict["commitment"] or spec["name"]!=args.study
                or report["rows"]!=4320):
            raise ValueError("different evaluation")
        replication=None
        status="unproven"
        if exploratory:
            if verdict["repeat"] is not None or (results/"repeat").exists():
                raise ValueError("unexpected exploratory replication")
            from pd_agent.campaign.adapt import static_restart
            interrupted=static_restart(book,args.study)["interrupted"]
            story["interruption"]={k:interrupted[k] for k in ("calls","tokens","charge")}
            story["development"]={arm:dict(calls=r["calls"],tokens=r["tokens"],charge=r["charge"],
                                      reviews=len(r["notes"]),budget_stop="terminal" in r,
                                      skill_uses=len(r["skill-use"]),trials=len(r["trials"]))
                                  for arm,r in reports.items()}
            status="exploratory"
        elif passes(report,"all"):
            status="overall"
        elif passes(report,"E3"):
            replicate=checked_report(results,True)
            second=read(results/"repeat/spec.json")
            if (digest(replicate)!=verdict["repeat"] or digest(second)!=replicate["seal"]
                    or second["holdout"]!=spec["holdout"] or second["programs"]!=spec["programs"]
                    or replicate["rows"]!=720):
                raise ValueError("unverified conditional result")
            replication={k:replicate["paired"]["count/E3/"+k]["count"] for k in ("old","static")}
            if passes(replicate,"E3"):
                status="E3"
        if status!=verdict["status"]:
            raise ValueError("verdict disagrees")
        summary={}
        for goal in ("count","first"):
            for k in ("A","B","C","old","static","play"):
                arms=[k] if k in ("A","B","C") else [f"{i}-{k}" for i in range(1,4)]
                means=[report["absolute"][goal+"/"+a]["mean"] for a in arms]
                summary[goal+"/"+k]={m:sum(v[m] for v in means)/len(means)
                                     for m in ("first","count","cost")}
        # Only publish game-defined rejection categories, never exception text.
        reasons={"inventory exhausted":"inventory","unknown or committed":"unavailable"}
        rejected=Counter()
        for key,case in spec["cases"]:
            if case["goal"]!="count":
                continue
            for arm in tools:
                game=read(results/"primary"/f"{key}-{arm}.json")
                if game.pop("checksum")!=digest(game) or game["seal"]!=report["seal"] or (game["key"],game["arm"])!=(key,arm):
                    raise ValueError("rejection record mismatch")
                for error in game["failures"]:
                    rejected[arm.split("-")[1]+"/"+reasons.get(error["reason"],"other")]+=1
        for branch in ("old","static","play"):
            total=sum(report["absolute"][f"count/{i}-{branch}"]["mean"]["rejected"]*180 for i in range(1,4))
            if round(total)!=sum(n for k,n in rejected.items() if k.startswith(branch+"/")):
                raise ValueError("inconsistent rejection totals")
        story.update(status=status,
                     blind=dict(replication=replication,rows=report["rows"],means=summary,commitment=verdict["commitment"],rejected=rejected,
                                author_counts={f"{i}-{branch}":report["absolute"][f"count/{i}-{branch}"]["mean"]["count"]
                                               for i in range(1,4) for branch in ("old","static","play")},
                                comparisons={k:v["count"] for k,v in report["paired"].items() if k.startswith("count/")}))
        candidate=tools["1-play"]
        meta=reports["1-play"]
    elif receipts("freeze"):
        candidate=read(directory/"1-play.json")
        meta=read(directory/"1-play-review.json")
        if (receipts("freeze")!=[dict(asset=digest(candidate["payload"]),review=digest(meta))]
                or meta["parent"]!=old["hash"] or candidate["payload"]["version"]!=reviews[-1]["selected"]):
            raise ValueError("unverified freeze")
    else:
        candidate=None
    if candidate:
        if (len(steps)!=6 or sum(row["trials"] for row in steps)!=len(meta["trials"])
                or sum(row["calls"] for row in steps)!=meta["calls"]
                or sum(row["tokens"] for row in steps)!=meta["tokens"]
                or sum(row["charge"] for row in steps)!=meta["charge"]):
            raise ValueError("inconsistent public review totals")
        def public_case(seed):
            return configure(seed,3,"Q2","count",(seed-72)%3 if seed!=71 else 0,version=VERSION)
        case=public_case(71)
        demo=recording(case,"Adapted",candidate)
        control=recording(case,"D2",old)
        if any(public[-1][k]!=control[k] for k in control):
            raise ValueError("old public game changed")
        uses=meta["skill-use"]
        demo["growth"]=dict(calls=meta["calls"],tokens=meta["tokens"],charge=meta["charge"],
            trials=len(meta["trials"]),versions=[n["active"] for n in meta["notes"]],
            published=Counter(x["kind"] for x in candidate["payload"]["assets"].values()),
            selected=candidate["payload"]["version"],uses=len(uses),
            history=[dict(version=r["version"],index=r["index"],
                **{k:r["summary"][k] for k in ("count","first","cost","rejected")}) for r in meta["trials"]])
        story.update(final=demo,comparison=first_difference(control,demo))
        # Cover the entire previously public diagnostic set, with 71 kept as the main duel.
        public_cases=[]
        anchor={}
        for seed in range(71,84):
            current=public_case(seed)
            before,after=(control,demo) if seed==71 else (
                recording(current,"D2",old),recording(current,"Adapted",candidate))
            anchor[seed]=[before,after]
            public_cases.append(dict(seed=seed,before=before["summary"],after=after["summary"]))
            if seed==71:
                continue
            for label,a,b in [("setback",before,after),("gain",after,before)]:
                if label not in story and a["summary"]["count"]>b["summary"]["count"]:
                    story[label]=[before,after]
        story["public_cases"]=public_cases
        if all((directory/f"{i}-play.json").exists() for i in range(1,4)):
            public_diagnostics(story,directory,book,args.study,public_case,recording,parent,read,digest,anchor)
    output.write_text(encode(story),encoding="utf8")
    print(story["status"],len(pair),output.stat().st_size)


if __name__=="__main__":
    main()
