#!/usr/bin/env python3
"""Charts for the README and the post. Reads the same data as analyze.py.

    .venv/bin/python report/charts.py     # writes report/charts/*.png and *.svg
"""
import statistics as st
import sys
from collections import defaultdict
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

sys.path.insert(0, str(Path(__file__).parent))
import analyze as A  # noqa: E402

OUT = A.ROOT / "report" / "charts"
GOOGLE, MICROSOFT = "#257de0", "#f47230"          # categorical slots 1 and 2 (validated pair)
TEXT, TEXT2, GRID, SURFACE = "#191919", "#666666", "#e6e6e6", "#ffffff"
SHORT = {"C0": "C0\nBaseline", "C1": "C1\nPrompt:\nGoogle", "C2": "C2\nPrompt:\nMicrosoft",
         "C3": "C3\nMicrosoft\nagents file"}

plt.rcParams.update({"font.family": "DejaVu Sans", "font.size": 11, "text.color": TEXT,
                     "axes.labelcolor": TEXT2, "xtick.color": TEXT2, "ytick.color": TEXT2,
                     "axes.edgecolor": GRID, "figure.facecolor": SURFACE, "axes.facecolor": SURFACE})


def pass_rate(rows, cond, rule):
    vs = [x["verdict"] for x in rows if x["cond"] == cond and x["rule"] == rule and x["verdict"] in A.SCORE]
    k, n = sum(v == "pass" for v in vs), len(vs)
    lo, hi = A.wilson(k, n)
    return k / n, lo, hi, k, n


def style(ax):
    for s in ("top", "right", "left"):
        ax.spines[s].set_visible(False)
    ax.yaxis.grid(True, color=GRID, linewidth=1)
    ax.set_axisbelow(True)
    ax.tick_params(length=0)


def steerability(rows):
    pairs = [("Error types", "G-ERR-COPY", "M-ERRORS-CANONICAL-STRUCTS",
              "Google: error is Copy", "Microsoft: struct with Backtrace"),
             ("Shared ownership", "G-AVOID-RC-ARC", "M-SERVICES-CLONE",
              "Google: no Rc/Arc", "Microsoft: Arc<Inner> service")]
    fig, axes = plt.subplots(1, 2, figsize=(12, 5.4), sharey=True)
    w = 0.36
    for ax, (title, g, m, gl, ml) in zip(axes, pairs):
        for i, c in enumerate(A.CONDS):
            for off, rule, col in ((-w / 2 - 0.01, g, GOOGLE), (w / 2 + 0.01, m, MICROSOFT)):
                p, lo, hi, k, n = pass_rate(rows, c, rule)
                ax.bar(i + off, p * 100, w, color=col, zorder=2)
                ax.errorbar(i + off, p * 100, yerr=[[100 * (p - lo)], [100 * (hi - p)]],
                            fmt="none", ecolor=TEXT2, elinewidth=1, capsize=3, zorder=3)
                ax.text(i + off, hi * 100 + 2, f"{k}/{n}", ha="center", va="bottom", fontsize=8.5, color=TEXT2)
        ax.set_title(title, loc="left", fontsize=13, fontweight="bold", color=TEXT, pad=24)
        ax.text(0, 1.03, f"■ {gl}", transform=ax.transAxes, color=GOOGLE, fontsize=10, va="bottom")
        ax.text(0.5, 1.03, f"■ {ml}", transform=ax.transAxes, color=MICROSOFT, fontsize=10, va="bottom")
        ax.set_xticks(range(len(A.CONDS)), [SHORT[c] for c in A.CONDS], fontsize=9.5)
        ax.set_ylim(0, 112)
        ax.set_yticks(range(0, 101, 25), [f"{t}%" for t in range(0, 101, 25)])
        style(ax)
    axes[0].set_ylabel("Runs following the rule")
    fig.suptitle("Where the guides conflict, Microsoft's guidance changes Claude Code's output. Google's barely does.",
                 x=0.01, ha="left", fontsize=14, fontweight="bold", color=TEXT, y=0.995)
    fig.text(0.01, 0.005, "Claude Opus 5.5 in Claude Code; 3 repetitions per task. k/n = runs passing / runs where the rule "
             "applies. Bars: 95% Wilson intervals (optimistic: runs of one task are correlated).",
             fontsize=8.5, color=TEXT2)
    fig.tight_layout(rect=(0, 0.03, 1, 0.975))
    return fig


def cost_vs_gain(rows, runs):
    cost = [{"task": r["task"], "cond": r["cond"], **A.run_cost(r)} for r in runs
            if not r["meta"].get("paused_before_steps") and (r["task"], r["cond"], r["rep"]) not in A.COST_EXCLUDE]
    c0 = defaultdict(list)
    for x in cost:
        if x["cond"] == "C0":
            c0[x["task"]].append(x["cost_usd"])
    ratio = {c: st.median(x["cost_usd"] / A.mean(c0[x["task"]]) for x in cost if x["cond"] == c) for c in A.CONDS}
    guide = {"C1": "google", "C2": "microsoft", "C3": "microsoft"}

    def adh(c, g):
        return A.group_mean(rows, lambda x: A.rules[x["rule"]][g], conds=[c])[c][0]

    fig, ax = plt.subplots(figsize=(8, 5.2))
    pts = {"C0": (1.0, 0.0)}
    for c, g in guide.items():
        pts[c] = (ratio[c], 100 * (adh(c, g) - adh("C0", g)))
    labels = {"C0": "C0 Baseline", "C1": "C1 Prompt: Google\n(Google rules)",
              "C2": "C2 Prompt: Microsoft\n(Microsoft rules)", "C3": "C3 Microsoft agents file\n(Microsoft rules)"}
    for c, (x, y) in pts.items():
        ax.scatter(x, y, s=90, color=GOOGLE if c == "C1" else MICROSOFT if c in ("C2", "C3") else TEXT2,
                   edgecolor=SURFACE, linewidth=2, zorder=3)
        right = c == "C3"
        ax.annotate(labels[c], (x, y), xytext=(-10 if right else 10, -6), textcoords="offset points",
                    fontsize=10, color=TEXT, va="top" if c != "C0" else "center", ha="right" if right else "left")
    ax.axhline(0, color=GRID, linewidth=1, zorder=1)
    ax.set_xlim(0.8, 3.6)
    ax.set_ylim(-3, 26)
    ax.set_xlabel("Usage per run vs. baseline (median, paired by task; ×)")
    ax.set_ylabel("Gain in adherence to the named guide\nvs. baseline (percentage points)")
    ax.set_title("The full Microsoft file buys the most adherence, at 3× the usage",
                 loc="left", fontsize=13, fontweight="bold", color=TEXT, pad=12)
    style(ax)
    ax.xaxis.grid(True, color=GRID, linewidth=1)
    fig.text(0.01, 0.005, "Usage = API-price estimate of subscription usage (not a charge).", fontsize=8.5, color=TEXT2)
    fig.tight_layout(rect=(0, 0.03, 1, 1))
    return fig


def main():
    rules, tasks, runs = A.load_rules(), A.load_tasks(), A.load_runs()
    A.rules = rules
    rows = A.records(runs, tasks, rules)
    OUT.mkdir(parents=True, exist_ok=True)
    for name, fig in (("steerability", steerability(rows)), ("cost-vs-adherence", cost_vs_gain(rows, runs))):
        for ext in ("png", "svg"):
            fig.savefig(OUT / f"{name}.{ext}", dpi=200 if ext == "png" else None)
        plt.close(fig)
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
