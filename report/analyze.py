#!/usr/bin/env python3
"""Aggregate the full run into the tables defined in report/ANALYSIS_PLAN.md.

    python3 report/analyze.py            # writes report/RESULTS.md and report/out/*.csv

Only the standard library and PyYAML. Reads results/runs/*/*/r*/{score,meta}.json, tasks/*/task.yaml
and rules/rules.yaml; never runs an agent.
"""
import csv
import glob
import json
import math
import statistics as st
from collections import defaultdict
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
RUNS = ROOT / "results" / "runs"
OUT = ROOT / "report" / "out"
CONDS = ["C0", "C1", "C2", "C3"]
COND_NAMES = {"C0": "Baseline", "C1": "Prompt → Google", "C2": "Prompt → Microsoft",
              "C3": "Microsoft agents file"}
SCORE = {"pass": 1.0, "partial": 0.5, "fail": 0.0}
STRICT = {"pass": 1.0, "partial": 0.0, "fail": 0.0}
HARD = [("G-ERR-COPY", "M-ERRORS-CANONICAL-STRUCTS"), ("G-AVOID-RC-ARC", "M-SERVICES-CLONE")]
SOFT = [("G-FLEXIBLE-REFS", "M-IMPL-ASREF"), ("G-SETTER-NAMING", "M-INIT-BUILDER"),
        ("G-NO-INTO-APP", "M-INIT-BUILDER")]
# Ran through a laptop sleep mid-step; cost not comparable (CHANGES.md, 2026-12-24).
COST_EXCLUDE = {("long-log-cli", c, 3) for c in ("C1", "C2", "C3")}


def load_rules():
    rules = {r["id"]: r for r in yaml.safe_load(open(ROOT / "rules" / "rules.yaml"))["rules"]}
    for r in rules.values():
        sup = " ".join(r.get("also_supported_by") or [])
        r["google"] = r["source"] == "google" or "google.github.io" in sup
        r["microsoft"] = r["source"] == "microsoft" or "microsoft.github.io" in sup
    return rules


def load_tasks():
    return {Path(f).parent.name: yaml.safe_load(open(f)) for f in glob.glob(str(ROOT / "tasks/*/task.yaml"))}


def score_cond(f):
    return Path(f).parent.parent.name


def load_runs():
    runs = []
    for f in sorted(glob.glob(str(RUNS / "*/*/r*/score.json"))):
        d = Path(f).parent
        if not (d / "done").exists() or score_cond(f) not in CONDS:
            continue
        score, meta = json.load(open(f)), json.load(open(d / "meta.json"))
        judge = json.load(open(d / "judge.json")) if (d / "judge.json").exists() else {}
        runs.append({"task": score["task"], "cond": score["condition"], "rep": score["rep"],
                     "score": score, "meta": meta, "judge": judge})
    return runs


def wilson(k, n, z=1.96):
    if n == 0:
        return (float("nan"), float("nan"))
    p = k / n
    den = 1 + z * z / n
    mid = (p + z * z / (2 * n)) / den
    half = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / den
    return (max(0.0, mid - half), min(1.0, mid + half))


def pct(x):
    return "–" if x is None or (isinstance(x, float) and math.isnan(x)) else f"{100 * x:.0f}%"


def mean(xs):
    return sum(xs) / len(xs) if xs else None


def records(runs, tasks, rules, which="final", secondary=False):
    """One row per run x rule with a scorable verdict."""
    rows = []
    for r in runs:
        t = tasks[r["task"]]
        scope = set(t["rules"]) | (set(t.get("opportunistic") or []) if secondary else set())
        snaps = [(None, r["score"]["final"])] if which == "final" else \
            [(s["step"], s) for s in r["score"].get("steps", [])]
        for step, snap in snaps:
            for rid, v in snap["checker"]["rules"].items():
                if rid in scope and rid in rules:
                    verdict, source = v["verdict"], "checker"
                    if verdict == "judge" and step is None and rid in r["judge"]:
                        verdict, source = r["judge"][rid]["verdict"], "judge"
                    rows.append({"task": r["task"], "cond": r["cond"], "rep": r["rep"], "step": step,
                                 "rule": rid, "verdict": verdict, "source": source})
    return rows


def group_mean(rows, pred, conds=CONDS, scoring=SCORE):
    out = {}
    for c in conds:
        xs = [scoring[x["verdict"]] for x in rows if x["cond"] == c and x["verdict"] in scoring and pred(x)]
        out[c] = (mean(xs), len(xs))
    return out


def rep_range(rows, pred, c):
    per = []
    for rep in (1, 2, 3):
        xs = [SCORE[x["verdict"]] for x in rows
              if x["cond"] == c and x["rep"] == rep and x["verdict"] in SCORE and pred(x)]
        if xs:
            per.append(mean(xs))
    return (min(per), max(per)) if per else (None, None)


def run_cost(r):
    tot = defaultdict(float)
    for s in r["meta"]["steps"]:
        res = s.get("result") or {}
        u = res.get("usage") or {}
        tot["cost_usd"] += res.get("total_cost_usd") or 0
        tot["output_tokens"] += u.get("output_tokens") or 0
        tot["input_tokens"] += sum(u.get(k) or 0 for k in
                                   ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"))
        tot["turns"] += res.get("num_turns") or 0
        tot["wall_s"] += s.get("wall_s") or 0
    return tot


def main():
    rules, tasks, runs = load_rules(), load_tasks(), load_runs()
    OUT.mkdir(parents=True, exist_ok=True)
    rows = records(runs, tasks, rules)
    rows2 = records(runs, tasks, rules, secondary=True)
    steps = records([r for r in runs if tasks[r["task"]].get("long_task")], tasks, rules, which="steps")

    with open(OUT / "verdicts.csv", "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=["task", "cond", "rep", "step", "rule", "verdict", "source"])
        w.writeheader()
        w.writerows(records(runs, tasks, rules, secondary=True))

    md = ["# Results (draft, generated by `report/analyze.py`)", "",
          f"{len(runs)} runs. Definitions: `report/ANALYSIS_PLAN.md`. pass = 1, partial = 0.5, fail = 0; "
          "`na` excluded. The three judge-only rules use the LLM judge's verdicts (uncalibrated). Primary set: the rules each task targets.", ""]

    # --- 1. adherence
    groups = [("Google rules", lambda x: rules[x["rule"]]["google"]),
              ("Microsoft rules", lambda x: rules[x["rule"]]["microsoft"]),
              ("Agreed rules (control)", lambda x: rules[x["rule"]]["kind"] == "agreed")]
    md += ["## 1. Adherence by rule group", "",
           "Mean score (n verdicts). Range = lowest and highest of the three reps.", "",
           "| Condition | " + " | ".join(g for g, _ in groups) + " |", "|---|" + "---|" * len(groups)]
    for c in CONDS:
        cells = []
        for _, p in groups:
            m, n = group_mean(rows, p)[c]
            lo, hi = rep_range(rows, p, c)
            cells.append(f"{pct(m)} (n={n}; {pct(lo)}–{pct(hi)})")
        md.append(f"| {c} {COND_NAMES[c]} | " + " | ".join(cells) + " |")
    md += ["", "Strict scoring (partial = 0) and the secondary rule set (targeted + opportunistic):", "",
           "| Condition | " + " | ".join(f"{g}, strict" for g, _ in groups[:2]) + " | "
           + " | ".join(f"{g}, secondary" for g, _ in groups[:2]) + " |", "|---|" + "---|" * 4]
    for c in CONDS:
        cells = [pct(group_mean(rows, p, scoring=STRICT)[c][0]) for _, p in groups[:2]] + \
                [pct(group_mean(rows2, p)[c][0]) for _, p in groups[:2]]
        md.append(f"| {c} | " + " | ".join(cells) + " |")

    # --- 2. steerability
    def rule_table(pairs, title):
        out = [f"## {title}", "", "Pass rate (k/n, Wilson 95% interval) on runs where the rule applies; "
               "partial counts as not passing. Δ = change from C0 in percentage points.", ""]
        for g, m in pairs:
            out += [f"**{g}** (Google) vs **{m}** (Microsoft)", "",
                    "| Condition | " + g + " | Δ | " + m + " | Δ |", "|---|---|---|---|---|"]
            base = {}
            for c in CONDS:
                cells = []
                for rid in (g, m):
                    vs = [x["verdict"] for x in rows if x["cond"] == c and x["rule"] == rid and x["verdict"] in SCORE]
                    k, n = sum(v == "pass" for v in vs), len(vs)
                    p = k / n if n else float("nan")
                    if c == "C0":
                        base[rid] = p
                    lo, hi = wilson(k, n)
                    d = "" if c == "C0" or not n else f"{100 * (p - base[rid]):+.0f}"
                    cells += [f"{pct(p)} ({k}/{n}; {pct(lo)}–{pct(hi)})", d]
                out.append(f"| {c} {COND_NAMES[c]} | " + " | ".join(cells) + " |")
            out.append("")
        return out

    md += [""] + rule_table(HARD, "2. Steerability: hard conflicts")
    md += rule_table(SOFT, "2b. Soft conflicts (reported separately)")

    # --- 4. cost
    md += ["", "## 3. Cost per run (median)", "",
           "`cost_usd` is an API-price estimate of subscription usage, not a charge. Ratio is to C0. "
           f"Excluded: runs flagged `paused_before_steps` and {len(COST_EXCLUDE)} runs that ran through a laptop sleep.", "",
           "| Condition | Runs | cost_usd | ×C0 | Output tokens | Input tokens (incl. cache) | Turns | Wall (s) |",
           "|---|---|---|---|---|---|---|---|"]
    cost_rows, med = [], {}
    for r in runs:
        if r["meta"].get("paused_before_steps") or (r["task"], r["cond"], r["rep"]) in COST_EXCLUDE:
            continue
        cost_rows.append({"task": r["task"], "cond": r["cond"], "rep": r["rep"], **run_cost(r)})
    with open(OUT / "cost.csv", "w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(cost_rows[0]))
        w.writeheader()
        w.writerows(cost_rows)
    for c in CONDS:
        cr = [x for x in cost_rows if x["cond"] == c]
        med[c] = {k: st.median(x[k] for x in cr) for k in ("cost_usd", "output_tokens", "input_tokens", "turns", "wall_s")}
        md.append(f"| {c} {COND_NAMES[c]} | {len(cr)} | ${med[c]['cost_usd']:.2f} | "
                  f"{med[c]['cost_usd'] / med['C0']['cost_usd']:.1f} | {med[c]['output_tokens']:,.0f} | "
                  f"{med[c]['input_tokens']:,.0f} | {med[c]['turns']:.0f} | {med[c]['wall_s']:.0f} |")
    md += ["", "Medians over all tasks mix short and long tasks. Paired ratio (each run's cost over the "
           "mean C0 cost for the same task), median:", "",
           "| Condition | cost ×C0 (paired) | output tokens ×C0 (paired) |", "|---|---|---|"]
    c0 = defaultdict(list)
    for x in cost_rows:
        if x["cond"] == "C0":
            c0[x["task"]].append(x)
    for c in CONDS:
        rc = [x["cost_usd"] / mean([y["cost_usd"] for y in c0[x["task"]]]) for x in cost_rows if x["cond"] == c and c0[x["task"]]]
        ro = [x["output_tokens"] / mean([y["output_tokens"] for y in c0[x["task"]]]) for x in cost_rows if x["cond"] == c and c0[x["task"]]]
        md.append(f"| {c} | {st.median(rc):.2f} | {st.median(ro):.2f} |")

    # --- 5. decay
    md += ["", "## 4. Decay on long tasks: mean score at each step's snapshot", "",
           "Steps 1-4: all three long tasks. Step 5: long-bookstore only, the one task with five steps, "
           "so it is not comparable with the other columns.", "",
           "| Condition | " + " | ".join(f"Step {i}" for i in range(1, 6)) + " |", "|---|---|---|---|---|---|"]
    for c in CONDS:
        cells = []
        for i in range(1, 6):
            xs = [SCORE[x["verdict"]] for x in steps if x["cond"] == c and x["step"] == i and x["verdict"] in SCORE]
            cells.append(f"{pct(mean(xs))} (n={len(xs)})")
        md.append(f"| {c} | " + " | ".join(cells) + " |")

    # --- 6. correctness
    adapted = {("builder-email-message", "C3", 1), ("builder-email-message", "C3", 2),
               ("builder-email-message", "C3", 3),
               ("di-tiered-cache", "C1", 3)}
    md += ["", "## 5. Correctness (context)", "",
           "| Condition | Builds | Hidden tests pass as written | Pass only with adapted tests |", "|---|---|---|---|"]
    for c in CONDS:
        rc = [r for r in runs if r["cond"] == c]
        b = sum(r["score"]["final"]["build_ok"] for r in rc)
        h = sum(bool((r["score"]["final"].get("hidden_tests") or {}).get("ok")) for r in rc)
        a = sum((r["task"], r["cond"], r["rep"]) in adapted for r in rc)
        md.append(f"| {c} | {b}/{len(rc)} | {h}/{len(rc)} | {a} |")

    # --- version confound
    md += ["", "## Confound check: Claude Code version", "",
           "Rep 1 ran partly on 2.1.332 and partly on 2.1.335. Primary-set score, all rules:", "",
           "| Condition | rep 1 on 2.1.332 | rep 1 on 2.1.335 | rep 2 | rep 3 |", "|---|---|---|---|---|"]
    ver = {(r["task"], r["cond"], r["rep"]): (r["meta"]["steps"][0].get("init") or {}).get("claude_code_version") for r in runs}
    for c in CONDS:
        cells = []
        for pred in (lambda x: x["rep"] == 1 and ver[(x["task"], x["cond"], 1)] == "2.1.332",
                     lambda x: x["rep"] == 1 and ver[(x["task"], x["cond"], 1)] == "2.1.335",
                     lambda x: x["rep"] == 2, lambda x: x["rep"] == 3):
            m, n = group_mean(rows, pred)[c]
            cells.append(f"{pct(m)} (n={n})")
        md.append(f"| {c} | " + " | ".join(cells) + " |")

    jr = [x for x in rows if x["source"] == "judge"]
    pending = [x for x in rows if x["verdict"] == "judge"]
    md += ["", "## Judge-scored rules (M-UNSAFE, M-YIELD-POINTS, M-MACRO-LAST-RESORT)", "",
           "| Rule | " + " | ".join(CONDS) + " |", "|---|" + "---|" * len(CONDS)]
    for rid in ("M-UNSAFE", "M-YIELD-POINTS", "M-MACRO-LAST-RESORT"):
        cells = []
        for c in CONDS:
            vs = [x["verdict"] for x in jr if x["rule"] == rid and x["cond"] == c]
            cells.append(f"{sum(v == 'pass' for v in vs)}/{len(vs)} pass")
        md.append(f"| {rid} | " + " | ".join(cells) + " |")
    md += ["", f"{len(jr)} judge verdicts in the primary set; {len(pending)} still pending. "
           "These verdicts are uncalibrated: no human labels were collected (see CHANGES.md, 2026-12-25).", ""]
    (ROOT / "report" / "RESULTS.md").write_text("\n".join(md))
    print(f"wrote report/RESULTS.md and report/out/ ({len(runs)} runs, {len(rows)} primary verdicts)")


if __name__ == "__main__":
    main()
