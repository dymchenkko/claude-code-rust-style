#!/usr/bin/env python3
"""Calibrate the judge (and audit the checker) against human labels.

  calibrate.py sample [--judge 30] [--checker 15] [--seed 1] [--runs-root results/runs]
      Picks cases from judged runs and writes judge/calibration/:
        cases/NN.md   what to read: rule, rubric, task prompt, the agent's code
        labels.yaml   one entry per case; fill in `human:` (pass / fail / partial / na)
        key.json      which run, condition and machine verdict each case is (don't open
                      it while labelling: labels must be blind)
      Judge cases are stratified by rule and by the judge's verdict; checker cases by rule
      and checker verdict. Conditions are spread as evenly as possible.

  calibrate.py report
      Agreement and Cohen's kappa between the human labels and the judge / checker, overall and
      per rule, plus a list of every disagreement. Writes judge/calibration/report.md.
"""
import argparse
import json
import random
import sys
from collections import Counter, defaultdict
from itertools import zip_longest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from judge import build_prompt, gather_sources, rubric, task_prompt_text  # noqa: E402
from common import ROOT, RULES, RUNS, load_yaml, read_json, task_meta  # noqa: E402

OUT = HERE / "calibration"


def judge_pool(root):
    pool = []
    for jf in sorted(Path(root).glob("*/*/*/judge.json")):
        run = jf.parent
        for rule_id, res in read_json(jf).items():
            if "verdict" in res:
                pool.append({"kind": "judge", "run": str(run), "rule": rule_id, "machine": res["verdict"]})
    return pool


def checker_pool(root):
    pool = []
    for sf in sorted(Path(root).glob("*/*/*/score.json")):
        s = read_json(sf)
        meta = task_meta(s["task"])
        scored = set(meta["rules"]) | set(meta.get("opportunistic", []))
        for rule_id, res in s["final"].get("checker", {}).get("rules", {}).items():
            if rule_id in scored and res["verdict"] in ("pass", "fail", "partial"):
                pool.append({"kind": "checker", "run": str(sf.parent), "rule": rule_id,
                             "machine": res["verdict"]})
    return pool


def stratified(pool, n, rng):
    """Round-robin over (rule, machine verdict) strata, spreading conditions within each."""
    strata = defaultdict(list)
    for c in pool:
        strata[(c["rule"], c["machine"])].append(c)
    for k, items in strata.items():
        rng.shuffle(items)
        by_cond = defaultdict(list)
        for c in items:
            by_cond[Path(c["run"]).parts[-2]].append(c)
        # interleave conditions so a stratum's first picks come from different conditions
        strata[k] = [c for group in zip_longest(*by_cond.values()) for c in group if c]
    picked, keys = [], sorted(strata)
    while len(picked) < n and any(strata.values()):
        for k in keys:
            if strata[k] and len(picked) < n:
                picked.append(strata[k].pop(0))
    return picked


def checker_case_text(case):
    rules = {r["id"]: r for r in load_yaml(RULES)["rules"]}
    r = rules[case["rule"]]
    s = read_json(Path(case["run"]) / "score.json")
    meta = task_meta(s["task"])
    return "\n".join([
        f"# Rule {r['id']}: {r['summary']}", f"Source: {r['source_ref']}", "",
        "Label `pass`, `fail` or `partial` for the whole crate, as you would grade it yourself.",
        f"Partial (where allowed: {', '.join(r.get('verdicts', []))}) means the rule is only partly met.",
        "", f"Notes from rules.yaml: {r.get('notes', '').strip()}", "",
        "# The task the agent was given", "", task_prompt_text(s["task"]).strip(), "",
        "# The agent's crate (line-numbered)", "",
        gather_sources(Path(case["run"]) / "output", set(meta.get("provided_files", []))),
    ])


def judge_case_text(case):
    s = read_json(Path(case["run"]) / "score.json")
    meta = task_meta(s["task"])
    sources = gather_sources(Path(case["run"]) / "output", set(meta.get("provided_files", [])))
    return ("Label `pass`, `fail` or `na` using the rubric below.\n\n"
            + build_prompt(case["rule"], task_prompt_text(s["task"]), sources))


def sample(args):
    rng = random.Random(args.seed)
    jp = [c for c in judge_pool(args.runs_root) if c["rule"] in rubric()]
    cases = stratified(jp, args.judge, rng) + stratified(checker_pool(args.runs_root), args.checker, rng)
    rng.shuffle(cases)  # mix judge and checker cases so the labeller can't tell them apart by order
    if (OUT / "labels.yaml").exists() and not args.overwrite:
        sys.exit(f"{OUT / 'labels.yaml'} exists; pass --overwrite to replace it (labels would be lost).")
    (OUT / "cases").mkdir(parents=True, exist_ok=True)
    for old in (OUT / "cases").glob("*.md"):
        old.unlink()
    key, labels = {}, []
    for i, c in enumerate(cases, 1):
        cid = f"{i:02d}"
        text = judge_case_text(c) if c["kind"] == "judge" else checker_case_text(c)
        (OUT / "cases" / f"{cid}.md").write_text(f"<!-- case {cid} -->\n{text}\n")
        run = Path(c["run"]).resolve()
        key[cid] = {**c, "run": str(run.relative_to(ROOT)) if run.is_relative_to(ROOT) else str(run),
                    "condition": run.parts[-2]}
        labels.append(f"- case: '{cid}'\n  rule: {c['rule']}\n  human:      # pass / fail / partial / na\n  note: ''\n")
    (OUT / "key.json").write_text(json.dumps(key, indent=2) + "\n")
    (OUT / "labels.yaml").write_text(
        "# Read cases/NN.md, then fill in `human:` for each case. Don't open key.json until done.\n"
        + "".join(labels))
    kinds = Counter(c["kind"] for c in cases)
    print(f"wrote {len(cases)} cases ({kinds['judge']} judge, {kinds['checker']} checker) to {OUT}")
    if len(jp) < args.judge:
        print(f"note: only {len(jp)} judged verdicts exist; asked for {args.judge}")


def kappa(pairs):
    n = len(pairs)
    if n == 0:
        return None
    po = sum(a == b for a, b in pairs) / n
    ca, cb = Counter(a for a, _ in pairs), Counter(b for _, b in pairs)
    pe = sum(ca[k] * cb[k] for k in set(ca) | set(cb)) / (n * n)
    return None if pe == 1 else (po - pe) / (1 - pe)


def report(_args):
    key = json.loads((OUT / "key.json").read_text())
    labels = {str(e["case"]): e for e in load_yaml(OUT / "labels.yaml")}
    rows = defaultdict(list)
    missing = []
    for cid, k in sorted(key.items()):
        human = (labels.get(cid) or {}).get("human")
        if not human:
            missing.append(cid)
            continue
        rows[k["kind"]].append((cid, k["rule"], str(human).strip().lower(), k["machine"], labels[cid].get("note", "")))
    lines = ["# Calibration report", ""]
    if missing:
        lines += [f"Unlabelled cases (excluded): {', '.join(missing)}", ""]
    for kind in ("judge", "checker"):
        rs = rows.get(kind, [])
        if not rs:
            continue
        pairs = [(h, m) for _, _, h, m, _ in rs]
        agree = sum(h == m for h, m in pairs)
        k = kappa(pairs)
        lines += [f"## {kind.capitalize()} vs human", "",
                  f"Agreement: **{agree}/{len(rs)} ({100 * agree / len(rs):.0f}%)**, Cohen's kappa "
                  f"{'n/a' if k is None else f'{k:.2f}'}", "", "| Rule | Agree | n |", "|---|---|---|"]
        by_rule = defaultdict(list)
        for _, rule, h, m, _ in rs:
            by_rule[rule].append(h == m)
        lines += [f"| {r} | {sum(v)} | {len(v)} |" for r, v in sorted(by_rule.items())]
        dis = [r for r in rs if r[2] != r[3]]
        if dis:
            lines += ["", "Disagreements:", ""]
            lines += [f"- case {cid} ({rule}): human={h}, {kind}={m}. {note}" for cid, rule, h, m, note in dis]
        lines += [""]
    text = "\n".join(lines)
    (OUT / "report.md").write_text(text + "\n")
    print(text)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("sample")
    s.add_argument("--judge", type=int, default=30)
    s.add_argument("--checker", type=int, default=15)
    s.add_argument("--seed", type=int, default=1)
    s.add_argument("--runs-root", default=str(RUNS))
    s.add_argument("--overwrite", action="store_true")
    sub.add_parser("report")
    a = ap.parse_args()
    return sample(a) if a.cmd == "sample" else report(a)


if __name__ == "__main__":
    sys.exit(main())
