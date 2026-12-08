#!/usr/bin/env python3
"""Reference Research Harness for local RimWorld 1.7.5028 decompiled C#, official Source/, and Defs XML."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import xml.etree.ElementTree as ET
from datetime import datetime, timezone
from pathlib import Path, PurePosixPath
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_GAME_DIR = Path(
    os.environ.get("PD_RW17_GAME_DIR", r"C:\Users\agame\Documents\Codex\projects\RimWorld")
)
DEFAULT_DECOMPILED_DIR = Path(
    os.environ.get(
        "PD_RW17_DECOMPILED_DIR",
        r"C:\Users\agame\Documents\Codex\tools\rimworld-1.7-decompiled\Assembly-CSharp",
    )
)
DEFAULT_DECOMPILE_META = DEFAULT_DECOMPILED_DIR.parent / "decompile-meta.json"
DEFAULT_INDEX_PATH = REPO_ROOT / "artifacts" / "research" / "rw17_index.json"
DEFAULT_LOCK_PATH = REPO_ROOT / "research" / "rimworld-1.7.5028.lock.json"
DEFAULT_EXPERIMENTS_DIR = REPO_ROOT / "artifacts" / "research" / "experiments"

NAMESPACE_RE = re.compile(r"^\s*namespace\s+([A-Za-z0-9_.]+)")
TYPE_RE = re.compile(
    r"^\s*(?:public|internal|private|protected|static|abstract|sealed|partial|readonly|unsafe|\s)*"
    r"\b(class|struct|interface|enum)\s+([A-Za-z_][A-Za-z0-9_`]*(?:<[^>]+>)?)"
    r"(?:\s*:\s*([^{]+))?"
)
METHOD_RE = re.compile(
    r"^\s*(?:(?:public|private|protected|internal|static|virtual|override|abstract|sealed|extern|async|new|unsafe|partial)\s+)*"
    r"(?:[\w<>\[\],.?()\s]+?\s+)"
    r"([A-Za-z_][A-Za-z0-9_]*)\s*(?:<[^>]+>)?\s*\("
)
CTOR_RE = re.compile(
    r"^\s*(?:public|private|protected|internal|static)\s+([A-Za-z_][A-Za-z0-9_]*)\s*\("
)
NON_METHOD_KEYWORDS = {
    "if",
    "for",
    "foreach",
    "while",
    "switch",
    "catch",
    "using",
    "lock",
    "fixed",
    "return",
    "new",
    "throw",
    "sizeof",
    "typeof",
    "nameof",
}


def compute_file_digest(path: Path) -> dict[str, Any]:
    data = path.read_bytes()
    text = data.decode("utf-8-sig", errors="replace")
    lines = len(text.splitlines())
    sha256 = hashlib.sha256(data).hexdigest()
    git_blob_sha1 = hashlib.sha1(f"blob {len(data)}\0".encode("ascii") + data).hexdigest()
    return {
        "bytes": len(data),
        "lines": lines,
        "sha256": sha256,
        "git_blob_sha1": git_blob_sha1,
    }


def parse_cs_file(path: Path, rel_path: str, source_kind: str) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    data = path.read_bytes()
    text = data.decode("utf-8-sig", errors="replace")
    raw_lines = text.splitlines()
    digest = {
        "bytes": len(data),
        "lines": len(raw_lines),
        "sha256": hashlib.sha256(data).hexdigest(),
        "git_blob_sha1": hashlib.sha1(f"blob {len(data)}\0".encode("ascii") + data).hexdigest(),
    }

    current_ns = ""
    types: list[dict[str, Any]] = []
    type_stack: list[tuple[int, int]] = []  # (brace_depth_after_open, type_index)
    pending_type_idx: int | None = None
    brace_depth = 0

    for idx, line in enumerate(raw_lines, start=1):
        stripped = line.strip()
        if not stripped or stripped.startswith("//"):
            brace_depth += line.count("{") - line.count("}")
            if pending_type_idx is not None and "{" in line:
                type_stack.append((brace_depth, pending_type_idx))
                pending_type_idx = None
            while type_stack and brace_depth < type_stack[-1][0]:
                type_stack.pop()
            continue

        ns_m = NAMESPACE_RE.match(line)
        if ns_m and brace_depth == 0:
            current_ns = ns_m.group(1)

        t_m = TYPE_RE.match(line)
        matched_type = False
        if t_m and "(" not in line.split("{")[0].split(":")[0] and not stripped.endswith(";"):
            kind, name, bases_raw = t_m.group(1), t_m.group(2), t_m.group(3)
            clean_name = name.split("<")[0].split("`")[0]
            if type_stack:
                parent_type = types[type_stack[-1][1]]["full_name"]
                full_name = f"{parent_type}+{clean_name}"
            else:
                full_name = f"{current_ns}.{clean_name}" if current_ns else clean_name
            bases = (
                [b.strip() for b in bases_raw.split(",") if b.strip()]
                if bases_raw
                else []
            )
            types.append(
                {
                    "full_name": full_name,
                    "name": clean_name,
                    "namespace": current_ns,
                    "kind": kind,
                    "bases": bases,
                    "source_kind": source_kind,
                    "rel_path": rel_path,
                    "line": idx,
                    "methods": [],
                    **digest,
                }
            )
            matched_type = True
            new_type_idx = len(types) - 1
            if "{" in line:
                type_stack.append((brace_depth + line.count("{") - line.count("}"), new_type_idx))
            else:
                pending_type_idx = new_type_idx

        if (
            not matched_type
            and type_stack
            and brace_depth == type_stack[-1][0]
            and not stripped.startswith("[")
            and "=" not in line.split("(")[0]
        ):
            m_m = CTOR_RE.match(line) or METHOD_RE.match(line)
            if m_m:
                m_name = m_m.group(1)
                if m_name not in NON_METHOD_KEYWORDS:
                    types[type_stack[-1][1]]["methods"].append(
                        {
                            "name": m_name,
                            "line": idx,
                            "signature": stripped,
                        }
                    )

        brace_depth += line.count("{") - line.count("}")
        if not matched_type and pending_type_idx is not None and "{" in line:
            type_stack.append((brace_depth, pending_type_idx))
            pending_type_idx = None
        while type_stack and brace_depth < type_stack[-1][0]:
            type_stack.pop()

    file_meta = {"source_kind": source_kind, "rel_path": rel_path, **digest}
    return file_meta, types


def parse_xml_def_file(path: Path, rel_path: str, expansion: str) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    digest = compute_file_digest(path)
    text = path.read_bytes().decode("utf-8-sig", errors="replace")
    defs: list[dict[str, Any]] = []
    try:
        root = ET.fromstring(text)
    except ET.ParseError:
        return {"source_kind": "xml_def", "rel_path": rel_path, **digest}, defs

    if root.tag != "Defs":
        return {"source_kind": "xml_def", "rel_path": rel_path, **digest}, defs

    for elem in root:
        if not isinstance(elem.tag, str):
            continue
        def_name_el = elem.find("defName")
        def_name = def_name_el.text.strip() if def_name_el is not None and def_name_el.text else None
        raw_xml = ET.tostring(elem, encoding="unicode")
        defs.append(
            {
                "def_type": elem.tag,
                "def_name": def_name,
                "name_attr": elem.attrib.get("Name"),
                "parent_name": elem.attrib.get("ParentName"),
                "abstract": elem.attrib.get("Abstract", "").lower() == "true",
                "expansion": expansion,
                "rel_path": rel_path,
                "raw_xml": raw_xml,
            }
        )

    return {"source_kind": "xml_def", "rel_path": rel_path, **digest}, defs


def cmd_index(args: argparse.Namespace) -> int:
    game_dir = Path(args.game_dir).resolve()
    decompiled_dir = Path(args.decompiled_dir).resolve()
    out_path = Path(args.index_path).resolve()
    out_path.parent.mkdir(parents=True, exist_ok=True)

    files: dict[str, dict[str, Any]] = {}
    types: list[dict[str, Any]] = []
    defs: list[dict[str, Any]] = []

    if not decompiled_dir.exists():
        print(f"Decompiled directory not found: {decompiled_dir}", file=sys.stderr)
        return 2

    for cs_path in sorted(decompiled_dir.rglob("*.cs")):
        if "obj" in cs_path.parts or "Properties" in cs_path.parts and cs_path.name == "AssemblyInfo.cs":
            pass
        rel = cs_path.relative_to(decompiled_dir).as_posix()
        f_meta, f_types = parse_cs_file(cs_path, rel, "decompiled")
        files[f"decompiled:{rel}"] = f_meta
        types.extend(f_types)

    official_src = game_dir / "Source"
    if official_src.exists():
        for cs_path in sorted(official_src.rglob("*.cs")):
            rel = cs_path.relative_to(game_dir).as_posix()
            f_meta, f_types = parse_cs_file(cs_path, rel, "official_source")
            files[f"official_source:{rel}"] = f_meta
            types.extend(f_types)

    data_dir = game_dir / "Data"
    if data_dir.exists():
        for exp_dir in sorted(p for p in data_dir.iterdir() if p.is_dir()):
            defs_dir = exp_dir / "Defs"
            if not defs_dir.exists():
                continue
            for xml_path in sorted(defs_dir.rglob("*.xml")):
                rel = xml_path.relative_to(game_dir).as_posix()
                f_meta, f_defs = parse_xml_def_file(xml_path, rel, exp_dir.name)
                files[f"xml_def:{rel}"] = f_meta
                defs.extend(f_defs)

    version_txt = (game_dir / "Version.txt").read_text(encoding="utf-8").strip()
    payload = {
        "schema_version": 1,
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "game_version": version_txt,
        "game_dir": str(game_dir),
        "decompiled_dir": str(decompiled_dir),
        "stats": {
            "files": len(files),
            "types": len(types),
            "methods": sum(len(t["methods"]) for t in types),
            "xml_defs": len(defs),
        },
        "files": files,
        "types": types,
        "defs": defs,
    }
    out_path.write_text(json.dumps(payload, indent=2, ensure_ascii=False), encoding="utf-8")
    print(
        f"[rw_harness] Indexed {payload['stats']['files']} files, "
        f"{payload['stats']['types']} C# types ({payload['stats']['methods']} methods), "
        f"and {payload['stats']['xml_defs']} XML Defs -> {out_path}"
    )
    return 0


def load_index(index_path: Path) -> dict[str, Any]:
    if not index_path.exists():
        raise FileNotFoundError(
            f"Index not found at {index_path}. Run `python scripts/research/rw_harness.py index` first."
        )
    return json.loads(index_path.read_text(encoding="utf-8"))


def resolve_source_path(idx: dict[str, Any], source_kind: str, rel_path: str) -> Path:
    if source_kind == "decompiled":
        return Path(idx["decompiled_dir"]) / Path(rel_path)
    return Path(idx["game_dir"]) / Path(rel_path)


def select_type_candidates(idx: dict[str, Any], query: str, kind: str = "any") -> list[dict[str, Any]]:
    q_low = query.lower()
    exact = []
    suffix = []
    partial = []
    for t in idx["types"]:
        if kind != "any" and t["source_kind"] != kind:
            continue
        fn = t["full_name"].lower()
        nm = t["name"].lower()
        if fn == q_low or nm == q_low:
            exact.append(t)
        elif fn.endswith("." + q_low) or fn.endswith("+" + q_low):
            suffix.append(t)
        elif q_low in fn or q_low in t["rel_path"].lower():
            partial.append(t)
    return exact or suffix or partial


def cmd_find_type(args: argparse.Namespace) -> int:
    idx = load_index(Path(args.index_path))
    q = args.pattern.lower()
    matches = [
        t
        for t in idx["types"]
        if (args.kind == "any" or t["source_kind"] == args.kind)
        and (q in t["full_name"].lower() or q in t["rel_path"].lower())
    ]
    for t in matches[: args.limit]:
        bases = f" : {', '.join(t['bases'])}" if t["bases"] else ""
        print(
            f"[{t['source_kind']}] {t['full_name']}{bases} | "
            f"{t['rel_path']}:{t['line']} ({t['lines']} lines, sha256:{t['sha256'][:12]})"
        )
    print(f"Total matches: {len(matches)}")
    return 0 if matches else 1


def cmd_show_type(args: argparse.Namespace) -> int:
    idx = load_index(Path(args.index_path))
    matches = select_type_candidates(idx, args.type_query, args.kind)
    if not matches:
        print(f"No matching type for {args.type_query!r}", file=sys.stderr)
        return 1
    if len(matches) > 1 and matches[0]["full_name"].lower() != args.type_query.lower():
        # If exact full_name didn't disambiguate, prefer official_source + decompiled list if multiple distinct files
        distinct_files = {(m["source_kind"], m["rel_path"]) for m in matches}
        if len(distinct_files) > 1 and not any(
            m["full_name"].lower() == args.type_query.lower() for m in matches
        ):
            print(f"Multiple types matched {args.type_query!r}; specify full Namespace.Type:", file=sys.stderr)
            for m in matches[:20]:
                print(f"  [{m['source_kind']}] {m['full_name']} ({m['rel_path']})", file=sys.stderr)
            return 1

    chosen = matches[0]
    if args.kind == "any":
        # Prefer decompiled unless official_source matches exact query and --prefer-official is not set
        for m in matches:
            if m["source_kind"] == "decompiled":
                chosen = m
                break

    src_path = resolve_source_path(idx, chosen["source_kind"], chosen["rel_path"])
    lines = src_path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
    start = max(1, args.start)
    end = min(len(lines), args.end if args.end is not None else min(len(lines), start + 399))
    print(
        f"# [{chosen['source_kind']}] {chosen['full_name']}\n"
        f"# File: {chosen['rel_path']} | Lines: {start}-{end} of {len(lines)} | SHA-256: {chosen['sha256']}"
    )
    for ln in range(start, end + 1):
        print(f"{ln:5d}: {lines[ln - 1]}")
    if end < len(lines):
        print(f"# ... truncated at line {end} (total {len(lines)}; use --start {end + 1} --end {min(len(lines), end + 400)})")
    return 0


def extract_brace_block(lines: list[str], start_line_1based: int) -> tuple[int, int]:
    idx = start_line_1based - 1
    depth = 0
    saw_brace = False
    while idx < len(lines):
        line = lines[idx]
        if not saw_brace:
            if "{" in line:
                saw_brace = True
            elif line.strip().endswith(";"):
                return start_line_1based, idx + 1
        depth += line.count("{") - line.count("}")
        if saw_brace and depth <= 0:
            return start_line_1based, idx + 1
        idx += 1
    return start_line_1based, len(lines)


def cmd_show_method(args: argparse.Namespace) -> int:
    idx = load_index(Path(args.index_path))
    matches = select_type_candidates(idx, args.type_query, args.kind)
    if not matches:
        print(f"No matching type for {args.type_query!r}", file=sys.stderr)
        return 1
    chosen = matches[0]
    if args.kind == "any":
        for m in matches:
            if m["source_kind"] == "decompiled":
                chosen = m
                break

    m_name_low = args.method_name.lower()
    hits = [m for m in chosen["methods"] if m["name"].lower() == m_name_low]
    if not hits:
        print(
            f"Method {args.method_name!r} not found in {chosen['full_name']} ({chosen['rel_path']}). "
            f"Indexed methods: {', '.join(m['name'] for m in chosen['methods'][:25])}",
            file=sys.stderr,
        )
        return 1

    src_path = resolve_source_path(idx, chosen["source_kind"], chosen["rel_path"])
    lines = src_path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
    print(
        f"# [{chosen['source_kind']}] {chosen['full_name']}.{args.method_name}\n"
        f"# File: {chosen['rel_path']} | Total lines: {len(lines)} | SHA-256: {chosen['sha256']}"
    )
    for hit in hits:
        s, e = extract_brace_block(lines, hit["line"])
        print(f"\n--- Method {hit['name']} ({s}..{e}) ---")
        for ln in range(s, e + 1):
            print(f"{ln:5d}: {lines[ln - 1]}")
    return 0


def cmd_find_refs(args: argparse.Namespace) -> int:
    idx = load_index(Path(args.index_path))
    sym = args.symbol
    pattern = re.compile(rf"\b{re.escape(sym)}\b") if re.match(r"^[A-Za-z0-9_]+$", sym) else re.compile(re.escape(sym))
    count = 0
    for key, f_meta in sorted(idx["files"].items()):
        kind = f_meta["source_kind"]
        if args.kind == "cs" and kind not in ("decompiled", "official_source"):
            continue
        if args.kind not in ("all", "cs") and kind != args.kind:
            continue
        src_path = resolve_source_path(idx, kind, f_meta["rel_path"])
        lines = src_path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
        for ln, line in enumerate(lines, start=1):
            if pattern.search(line):
                print(f"[{kind}] {f_meta['rel_path']}:{ln}: {line.strip()}")
                count += 1
                if count >= args.limit:
                    print(f"... reached limit {args.limit}")
                    return 0
    print(f"Total refs: {count}")
    return 0 if count > 0 else 1


def cmd_find_def(args: argparse.Namespace) -> int:
    idx = load_index(Path(args.index_path))
    dt = args.def_type.lower()
    pat = args.pattern.lower()
    hits = []
    for d in idx["defs"]:
        if dt not in ("*", "any", "all") and d["def_type"].lower() != dt:
            continue
        hay = f"{d.get('def_name') or ''} {d.get('name_attr') or ''} {d['rel_path']}".lower()
        if pat in hay:
            hits.append(d)
    for d in hits[: args.limit]:
        parent = f" ParentName={d['parent_name']}" if d["parent_name"] else ""
        name_attr = f" Name={d['name_attr']}" if d["name_attr"] else ""
        print(
            f"[{d['expansion']}] <{d['def_type']}> defName={d['def_name'] or '-'}{name_attr}{parent} | {d['rel_path']}"
        )
    print(f"Total Def matches: {len(hits)}")
    return 0 if hits else 1


def merge_xml_elements(chain: list[ET.Element]) -> ET.Element:
    merged = ET.Element(chain[-1].tag)

    def apply_children(target: ET.Element, source: ET.Element) -> None:
        for child in source:
            if not isinstance(child.tag, str):
                continue
            existing = target.find(child.tag)
            if existing is None or child.attrib.get("Inherit", "").lower() == "false":
                if existing is not None:
                    target.remove(existing)
                target.append(ET.fromstring(ET.tostring(child, encoding="unicode")))
            elif child.tag == "li" or list(child):
                # Merge list items (<li>) or recurse into sub-elements
                if any(sub.tag == "li" for sub in child):
                    for li in child:
                        existing.append(ET.fromstring(ET.tostring(li, encoding="unicode")))
                elif list(existing) and list(child):
                    apply_children(existing, child)
                else:
                    target.remove(existing)
                    target.append(ET.fromstring(ET.tostring(child, encoding="unicode")))
            else:
                target.remove(existing)
                target.append(ET.fromstring(ET.tostring(child, encoding="unicode")))

    for el in chain:
        apply_children(merged, el)
    return merged


def cmd_show_def(args: argparse.Namespace) -> int:
    idx = load_index(Path(args.index_path))
    dt = args.def_type.lower()
    target_q = args.def_name.lower()

    by_name_attr: dict[str, dict[str, Any]] = {}
    for d in idx["defs"]:
        if d.get("name_attr"):
            by_name_attr[f"{d['def_type'].lower()}:{d['name_attr'].lower()}"] = d

    candidates = [
        d
        for d in idx["defs"]
        if (dt in ("*", "any", "all") or d["def_type"].lower() == dt)
        and (
            (d.get("def_name") or "").lower() == target_q
            or (d.get("name_attr") or "").lower() == target_q
        )
    ]
    if not candidates:
        print(f"No Def matched ({args.def_type}, {args.def_name})", file=sys.stderr)
        return 1

    leaf = candidates[0]
    chain_defs = [leaf]
    cur = leaf
    seen = set()
    while cur.get("parent_name"):
        key = f"{cur['def_type'].lower()}:{cur['parent_name'].lower()}"
        if key in seen or key not in by_name_attr:
            break
        seen.add(key)
        cur = by_name_attr[key]
        chain_defs.append(cur)
    chain_defs.reverse()

    print(
        f"# Def Chain ({len(chain_defs)} level(s)): "
        + " -> ".join(
            f"{d.get('def_name') or d.get('name_attr')} ({d['rel_path']})" for d in chain_defs
        )
    )
    for d in chain_defs:
        f_meta = idx["files"].get(f"xml_def:{d['rel_path']}", {})
        print(f"\n--- [{d['expansion']}] {d['rel_path']} (sha256:{f_meta.get('sha256', '?')[:12]}) ---")
        print(d["raw_xml"])

    if len(chain_defs) > 1:
        merged = merge_xml_elements([ET.fromstring(d["raw_xml"]) for d in chain_defs])
        ET.indent(merged, space="  ")
        print("\n--- Merged Effective Def (ParentName resolved) ---")
        print(ET.tostring(merged, encoding="unicode"))
    return 0


def load_or_init_lock(lock_path: Path, game_dir: Path) -> dict[str, Any]:
    if lock_path.exists():
        return json.loads(lock_path.read_text(encoding="utf-8"))

    version_txt = (game_dir / "Version.txt").read_text(encoding="utf-8").strip()
    asm_path = game_dir / "Assembly-CSharp.dll"
    asm_digest = compute_file_digest(asm_path)

    decompiler_info: dict[str, Any] = {
        "tool": "ilspycmd",
        "version": "9.1.0.7988",
        "gui_tool": "ILSpy",
        "gui_version": "11.2.0.10050",
        "runtime": "Microsoft.NETCore.App 8.0.21",
    }
    if DEFAULT_DECOMPILE_META.exists():
        meta = json.loads(DEFAULT_DECOMPILE_META.read_text(encoding="utf-8-sig"))
        decompiler_info["version"] = meta.get("ilspycmd_version", decompiler_info["version"])
        decompiler_info["gui_version"] = meta.get("ilspy_gui_version", decompiler_info["gui_version"])

    return {
        "schema_version": 2,
        "verified_on": datetime.now().strftime("%Y-%m-%d"),
        "purpose": "Cryptographic E1 evidence lock for local RimWorld 1.7.5028 rev893 files actually audited by PD World stages. No upstream DLLs, C#, or XML files are copied into git.",
        "game_version": version_txt,
        "assemblies": [
            {
                "relative_path": "Assembly-CSharp.dll",
                "bytes": asm_digest["bytes"],
                "sha256": asm_digest["sha256"],
                "git_blob_sha1": asm_digest["git_blob_sha1"],
            }
        ],
        "decompiler": decompiler_info,
        "audited_decompiled_files": [],
        "audited_official_source_files": [],
        "audited_xml_defs": [],
        "evidence_claims": [],
    }


def symbol_present_in_text(symbol: str, text: str) -> bool:
    leaf = symbol.split(".")[-1].split("+")[-1].strip()
    if not leaf:
        return False
    return bool(re.search(rf"\b{re.escape(leaf)}\b", text))


def cmd_lock_stage(args: argparse.Namespace) -> int:
    game_dir = Path(args.game_dir).resolve()
    decompiled_dir = Path(args.decompiled_dir).resolve()
    lock_path = Path(args.lock_path).resolve()
    lock = load_or_init_lock(lock_path, game_dir)
    lock["schema_version"] = 2
    lock.setdefault("evidence_claims", [])
    lock["verified_on"] = datetime.now().strftime("%Y-%m-%d")

    bucket_map = {
        "decompiled": ("audited_decompiled_files", decompiled_dir),
        "official_source": ("audited_official_source_files", game_dir),
        "xml_def": ("audited_xml_defs", game_dir),
    }

    shared_symbols = [s.strip() for s in args.symbols.split(",") if s.strip()] if args.symbols else []
    if shared_symbols and len(args.entries) > 1:
        print(
            "Refusing to broadcast --symbols across multiple --entry files; "
            "use per-entry syntax '<kind>:<rel_path>::Sym1,Sym2' or pass one --entry per call.",
            file=sys.stderr,
        )
        return 2

    for entry in args.entries:
        if ":" not in entry:
            print(f"Invalid --entry {entry!r}; expected <decompiled|official_source|xml_def>:<rel_path>[::Sym1,Sym2]", file=sys.stderr)
            return 2
        kind, rest = entry.split(":", 1)
        if kind not in bucket_map:
            print(f"Unknown entry kind {kind!r}; choose from {list(bucket_map)}", file=sys.stderr)
            return 2
        if "::" in rest:
            raw_rel, raw_syms = rest.split("::", 1)
            entry_symbols = [s.strip() for s in raw_syms.split(",") if s.strip()]
        else:
            raw_rel = rest
            entry_symbols = list(shared_symbols)

        rel = PurePosixPath(raw_rel.replace("\\", "/"))
        if rel.is_absolute() or ".." in rel.parts or not rel.parts:
            print(f"Invalid relative path {raw_rel!r}", file=sys.stderr)
            return 2

        bucket_name, base_dir = bucket_map[kind]
        full_path = base_dir.joinpath(*rel.parts).resolve(strict=True)
        if not full_path.is_relative_to(base_dir.resolve()):
            print(f"Path escapes base dir: {full_path}", file=sys.stderr)
            return 2

        text = full_path.read_text(encoding="utf-8-sig", errors="replace")
        for sym in entry_symbols:
            if not symbol_present_in_text(sym, text):
                print(
                    f"Symbol {sym!r} not found in {kind}:{rel.as_posix()}; refusing polluted symbol lock.",
                    file=sys.stderr,
                )
                return 2

        digest = compute_file_digest(full_path)
        bucket: list[dict[str, Any]] = lock[bucket_name]
        existing = next((item for item in bucket if item["path"] == rel.as_posix()), None)
        if existing is None:
            existing = {
                "path": rel.as_posix(),
                "stages": [],
                "symbols_reviewed": [],
            }
            bucket.append(existing)
        existing["bytes"] = digest["bytes"]
        existing["lines"] = digest["lines"]
        existing["sha256"] = digest["sha256"]
        existing["git_blob_sha1"] = digest["git_blob_sha1"]
        if args.stage not in existing["stages"]:
            existing["stages"] = sorted(existing["stages"] + [args.stage])
        if entry_symbols:
            merged_syms = sorted(set(existing.get("symbols_reviewed", [])) | set(entry_symbols))
            existing["symbols_reviewed"] = merged_syms

    for b in ("audited_decompiled_files", "audited_official_source_files", "audited_xml_defs"):
        lock[b].sort(key=lambda r: r["path"])

    lock_path.parent.mkdir(parents=True, exist_ok=True)
    lock_path.write_text(json.dumps(lock, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(
        f"[rw_harness] Updated {lock_path} for stage {args.stage}: "
        f"{len(lock['audited_decompiled_files'])} decompiled, "
        f"{len(lock['audited_official_source_files'])} official_source, "
        f"{len(lock['audited_xml_defs'])} xml_defs."
    )
    return 0


def cmd_add_claim(args: argparse.Namespace) -> int:
    game_dir = Path(args.game_dir).resolve()
    decompiled_dir = Path(args.decompiled_dir).resolve()
    lock_path = Path(args.lock_path).resolve()
    lock = load_or_init_lock(lock_path, game_dir)
    lock["schema_version"] = 2
    claims: list[dict[str, Any]] = lock.setdefault("evidence_claims", [])

    bucket_map = {
        "decompiled": ("audited_decompiled_files", decompiled_dir),
        "official_source": ("audited_official_source_files", game_dir),
        "xml_def": ("audited_xml_defs", game_dir),
    }
    bucket_name, base_dir = bucket_map[args.kind]
    rel = PurePosixPath(args.file.replace("\\", "/"))
    if rel.is_absolute() or ".." in rel.parts or not rel.parts:
        print(f"Invalid relative path {args.file!r}", file=sys.stderr)
        return 2
    full_path = base_dir.joinpath(*rel.parts).resolve(strict=True)
    if not full_path.is_relative_to(base_dir.resolve()):
        print(f"Path escapes base dir: {full_path}", file=sys.stderr)
        return 2

    lines = full_path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
    if args.start_line < 1 or args.end_line < args.start_line or args.end_line > len(lines):
        print(
            f"Invalid line range [{args.start_line}, {args.end_line}] for {rel} (total {len(lines)} lines)",
            file=sys.stderr,
        )
        return 2
    snippet = "\n".join(lines[args.start_line - 1 : args.end_line])
    if not symbol_present_in_text(args.method, snippet):
        print(
            f"Method/symbol {args.method!r} does not appear in {rel}:{args.start_line}-{args.end_line}",
            file=sys.stderr,
        )
        return 2

    digest = compute_file_digest(full_path)
    bucket: list[dict[str, Any]] = lock[bucket_name]
    existing_file = next((item for item in bucket if item["path"] == rel.as_posix()), None)
    if existing_file is None:
        existing_file = {"path": rel.as_posix(), "stages": [], "symbols_reviewed": []}
        bucket.append(existing_file)
    existing_file["bytes"] = digest["bytes"]
    existing_file["lines"] = digest["lines"]
    existing_file["sha256"] = digest["sha256"]
    existing_file["git_blob_sha1"] = digest["git_blob_sha1"]
    if args.stage not in existing_file["stages"]:
        existing_file["stages"] = sorted(existing_file["stages"] + [args.stage])
    if args.method not in existing_file["symbols_reviewed"]:
        existing_file["symbols_reviewed"] = sorted(set(existing_file["symbols_reviewed"]) | {args.method})

    claim = {
        "stage": args.stage,
        "kind": args.kind,
        "file": rel.as_posix(),
        "method": args.method,
        "lines": [args.start_line, args.end_line],
        "sha256": digest["sha256"],
        "observed_behavior": args.observed.strip(),
        "caller": args.caller.strip(),
        "failure_path": args.failure_path.strip(),
        "pd_design_decision": args.decision.strip(),
    }
    for k in ("observed_behavior", "caller", "failure_path", "pd_design_decision"):
        if not claim[k]:
            print(f"Claim field {k} must be non-empty", file=sys.stderr)
            return 2

    replaced = False
    for i, c in enumerate(claims):
        if (
            c.get("stage") == claim["stage"]
            and c.get("kind") == claim["kind"]
            and c.get("file") == claim["file"]
            and c.get("method") == claim["method"]
        ):
            claims[i] = claim
            replaced = True
            break
    if not replaced:
        claims.append(claim)
    claims.sort(key=lambda c: (c["stage"], c["file"], c["lines"][0], c["method"]))
    lock["verified_on"] = datetime.now().strftime("%Y-%m-%d")

    lock_path.write_text(json.dumps(lock, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"[rw_harness] Locked claim {claim['stage']} {claim['file']}:{args.start_line}-{args.end_line} ({claim['method']})")
    return 0


def cmd_experiment_init(args: argparse.Namespace) -> int:
    stage = args.stage
    exp_dir = Path(args.experiments_dir).resolve() / stage
    exp_dir.mkdir(parents=True, exist_ok=True)
    note_path = exp_dir / "experiment-notes.md"
    game_dir = Path(args.game_dir).resolve()
    player_log = r"%USERPROFILE%\AppData\LocalLow\Ludeon Studios\RimWorld by Ludeon Studios\Player.log"
    content = (
        f"# Reference Experiment — {stage}\n\n"
        f"- 日期：{datetime.now().strftime('%Y-%m-%d')}\n"
        f"- 游戏副本：`{game_dir}`（`1.7.5028 rev893`）\n"
        f"- 待确认边界问题：{args.question}\n\n"
        f"## 实验启动方式（仓库外实机观察）\n\n"
        f"1. 如需快速无存档单地图验证，运行：\n"
        f"   ```powershell\n"
        f"   & '{game_dir / 'RimWorldWin.exe'}' -quicktest\n"
        f"   ```\n"
        f"2. 打开 Dev Mode（开发模式）或仅在 `{game_dir / 'Mods'}` 下放临时轻量只读日志 Mod（严禁将 Mod 源码或游戏资产拷贝回 pd-world 仓库）。\n"
        f"3. 观察日志位置：`{player_log}`。\n\n"
        f"## 观察记录与结论\n\n"
        f"- **Tick / 事件序列实际观察结果**：\n"
        f"- **是否推翻或补充静态代码判断**：\n"
        f"- **对应回填至阶段文档**：`docs/stages/{stage}-*.md`\n"
    )
    note_path.write_text(content, encoding="utf-8")
    print(f"[rw_harness] Created Reference Experiment template: {note_path}")
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--game-dir", default=str(DEFAULT_GAME_DIR))
    p.add_argument("--decompiled-dir", default=str(DEFAULT_DECOMPILED_DIR))
    p.add_argument("--index-path", default=str(DEFAULT_INDEX_PATH))
    p.add_argument("--lock-path", default=str(DEFAULT_LOCK_PATH))
    p.add_argument("--experiments-dir", default=str(DEFAULT_EXPERIMENTS_DIR))

    sub = p.add_subparsers(dest="cmd", required=True)

    sub.add_parser("index", help="Index decompiled C#, official Source/, and Data/*/Defs XML")

    ft = sub.add_parser("find-type", help="Find C# types by substring")
    ft.add_argument("pattern")
    ft.add_argument("--kind", choices=["any", "decompiled", "official_source"], default="any")
    ft.add_argument("--limit", type=int, default=40)

    st = sub.add_parser("show-type", help="Show numbered lines of a C# type file")
    st.add_argument("type_query")
    st.add_argument("--kind", choices=["any", "decompiled", "official_source"], default="any")
    st.add_argument("--start", type=int, default=1)
    st.add_argument("--end", type=int, default=None)

    sm = sub.add_parser("show-method", help="Show complete method body from a C# type")
    sm.add_argument("type_query")
    sm.add_argument("method_name")
    sm.add_argument("--kind", choices=["any", "decompiled", "official_source"], default="any")

    fr = sub.add_parser("find-refs", help="Search symbol references across C# and/or XML")
    fr.add_argument("symbol")
    fr.add_argument("--kind", choices=["all", "cs", "decompiled", "official_source", "xml_def"], default="all")
    fr.add_argument("--limit", type=int, default=80)

    fd = sub.add_parser("find-def", help="Find XML Defs by type and name pattern")
    fd.add_argument("def_type")
    fd.add_argument("pattern")
    fd.add_argument("--limit", type=int, default=40)

    sd = sub.add_parser("show-def", help="Show XML Def and resolve ParentName inheritance")
    sd.add_argument("def_type")
    sd.add_argument("def_name")

    ls = sub.add_parser("lock-stage", help="Lock audited C#/XML files for a stage in rimworld-1.7.5028.lock.json")
    ls.add_argument("--stage", required=True)
    ls.add_argument("--entry", dest="entries", action="append", required=True)
    ls.add_argument("--symbols", default="")

    ac = sub.add_parser("add-claim", help="Lock a method-level E1 evidence claim with line range and design decision")
    ac.add_argument("--stage", required=True)
    ac.add_argument("--kind", choices=["decompiled", "official_source", "xml_def"], required=True)
    ac.add_argument("--file", required=True)
    ac.add_argument("--method", required=True)
    ac.add_argument("--start-line", type=int, required=True)
    ac.add_argument("--end-line", type=int, required=True)
    ac.add_argument("--observed", required=True)
    ac.add_argument("--caller", required=True)
    ac.add_argument("--failure-path", required=True)
    ac.add_argument("--decision", required=True)

    ei = sub.add_parser("experiment-init", help="Create Reference Experiment checklist under artifacts/research/experiments/")
    ei.add_argument("--stage", required=True)
    ei.add_argument("--question", required=True)

    return p


def main() -> int:
    parser = build_parser()
    args = parser.parse_args()
    dispatch = {
        "index": cmd_index,
        "find-type": cmd_find_type,
        "show-type": cmd_show_type,
        "show-method": cmd_show_method,
        "find-refs": cmd_find_refs,
        "find-def": cmd_find_def,
        "show-def": cmd_show_def,
        "lock-stage": cmd_lock_stage,
        "add-claim": cmd_add_claim,
        "experiment-init": cmd_experiment_init,
    }
    try:
        return dispatch[args.cmd](args)
    except (OSError, ValueError, FileNotFoundError) as exc:
        print(f"Error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
