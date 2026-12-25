#!/usr/bin/env python3
"""Score agent output: build, the agent's own tests, hidden tests, clippy, and the checker.

Usage:
  score.py RUN_DIR [RUN_DIR ...]     rescore specific runs
  score.py --all                     rescore every run under results/runs/

Scoring never touches the saved output; it works on a temporary copy.
"""
import argparse
import json
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path

from common import CHECKER, RULES, RUNS, SCORE_TARGET, SUPPORT, TASKS, read_json, sh, touch_all, write_json

HIDDEN_TEST = "zz_bench_hidden"


def cargo_env():
    return dict(os.environ, CARGO_TARGET_DIR=str(SCORE_TARGET), CARGO_TERM_COLOR="never")


def test_counts(text):
    passed = sum(int(m) for m in re.findall(r"test result: \w+\. (\d+) passed", text))
    failed = sum(int(m) for m in re.findall(r"; (\d+) failed", text))
    return passed, failed


def clippy_counts(stdout):
    clippy, rustc = 0, 0
    seen = set()
    for line in stdout.splitlines():
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        if msg.get("reason") != "compiler-message":
            continue
        m = msg["message"]
        if m.get("level") != "warning" or not m.get("spans"):
            continue
        span = m["spans"][0]
        key = (m.get("code") or {}).get("code"), span["file_name"], span["line_start"], m["message"]
        if key in seen:  # the same warning is reported once per target (lib, test, ...)
            continue
        seen.add(key)
        code = (m.get("code") or {}).get("code") or ""
        if code.startswith("clippy::"):
            clippy += 1
        else:
            rustc += 1
    return clippy, rustc


def run_checker(crate, task_id):
    code, out, err = sh([str(CHECKER), "--crate", str(crate), "--task",
                         str(TASKS / task_id / "task.yaml"), "--rules", str(RULES)])
    if code:
        return {"error": err.strip()[-2000:]}
    return json.loads(out)


def hidden_summary(final):
    """`passed/total`, or `NOT-COMPILED` when the hidden tests didn't build against the agent's API."""
    h = final.get("hidden_tests") or {}
    if h and h.get("compiled") is False:
        return "NOT-COMPILED"
    return f"{h.get('passed')}/{(h.get('passed') or 0) + (h.get('failed') or 0)}"


def score_crate(task_id, crate_src, hidden=True):
    """Score one crate snapshot. Returns a dict; never raises on agent mistakes."""
    tmp = Path(tempfile.mkdtemp(prefix=f"rsa-score-{task_id}-"))
    crate = tmp / "crate"
    shutil.copytree(crate_src, crate)
    touch_all(crate)
    env = cargo_env()
    s = {}
    try:
        code, out, err = sh(["cargo", "build", "--all-targets", "--quiet"], cwd=crate, env=env, timeout=900)
        s["build_ok"] = code == 0
        if code:
            s["build_error"] = err[-3000:]

        code, out, err = sh(["cargo", "test", "--no-fail-fast"], cwd=crate, env=env, timeout=900)
        p, f = test_counts(out)
        s["own_tests"] = {"ok": code == 0, "passed": p, "failed": f}

        code, out, _ = sh(["cargo", "clippy", "--all-targets", "--message-format=json", "--quiet"],
                          cwd=crate, env=env, timeout=900)
        s["clippy_warnings"], s["rustc_warnings"] = clippy_counts(out)

        s["checker"] = run_checker(crate, task_id)

        if hidden:
            tests = crate / "tests"
            tests.mkdir(exist_ok=True)
            src = (TASKS / task_id / "tests" / "hidden.rs").read_text()
            src = src.replace("mod support;", f'#[path = "{HIDDEN_TEST}_support/mod.rs"]\nmod support;', 1)
            (tests / f"{HIDDEN_TEST}.rs").write_text(src)
            (tests / f"{HIDDEN_TEST}_support").mkdir(exist_ok=True)
            shutil.copy(SUPPORT, tests / f"{HIDDEN_TEST}_support" / "mod.rs")
            code, out, err = sh(["cargo", "test", "--no-fail-fast", "--test", HIDDEN_TEST],
                                cwd=crate, env=env, timeout=900)
            p, f = test_counts(out)
            s["hidden_tests"] = {"ok": code == 0 and f == 0 and p > 0, "passed": p, "failed": f,
                                 "compiled": "error[" not in err and "could not compile" not in err}
            if code and not s["hidden_tests"]["compiled"]:
                s["hidden_tests"]["error"] = err[-3000:]
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    return s


def score_run(run_dir):
    run_dir = Path(run_dir)
    meta = read_json(run_dir / "meta.json")
    task_id = meta["task"]
    score = {"task": task_id, "condition": meta["condition"], "rep": meta["rep"]}
    steps = sorted((run_dir / "steps").glob("*/crate"))
    if len(steps) > 1:
        # Long task: checker per step for the decay curve; the full score on the final state.
        score["steps"] = [{"step": i + 1, "checker": score_crate_checker_only(task_id, c)}
                          for i, c in enumerate(steps)]
    score["final"] = score_crate(task_id, run_dir / "output")
    write_json(run_dir / "score.json", score)
    return score


def score_crate_checker_only(task_id, crate_src):
    return run_checker(crate_src, task_id)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("runs", nargs="*")
    ap.add_argument("--all", action="store_true")
    a = ap.parse_args()
    dirs = [p.parent for p in RUNS.glob("*/*/*/meta.json")] if a.all else [Path(r) for r in a.runs]
    for d in sorted(dirs):
        s = score_run(d)
        f = s["final"]
        print(f"{d.relative_to(RUNS) if d.is_relative_to(RUNS) else d}: build={f['build_ok']} "
              f"hidden={hidden_summary(f)} "
              f"clippy={f['clippy_warnings']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
