#!/usr/bin/env python3
"""Run tasks under conditions with an agent adapter, save everything, then score.

Examples:
  run.py --dry-run                                 # the 3 dry-run tasks x all conditions x 1 rep
  run.py --tasks err-duration-parser --conditions C0 C1 --reps 1
  run.py --all --reps 3                            # the full run (ask first: it costs money)

A run is skipped if results/runs/<task>/<cond>/r<rep>/done exists, so an interrupted
batch can be restarted with the same command.
"""
import argparse
import datetime as dt
import importlib
import shutil
import sys
import re
import threading
import time
import traceback
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

import score as scoring
from common import (GOOGLE_PIN, MICROSOFT_PIN, RESULTS, ROOT, RUNS, SANDBOX, SNAPSHOT_IGNORE, TASKS,
                    all_task_ids, conditions, plugin_dir, sh, task_meta, task_prompts, write_json)

FAILED = RESULTS / "failed_attempts"
DRY_RUN_TASKS = ["err-duration-parser", "svc-user-store", "long-log-cli"]
GIT = ["git", "-c", "user.name=bench", "-c", "user.email=bench@localhost", "-c", "commit.gpgsign=false"]


def build_prompt(text, cond, step_index):
    suffix = cond.get("prompt_suffix")
    if suffix and step_index == 0:
        return text.rstrip() + "\n\n" + suffix + "\n"
    return text


def make_workspace(task_id, cond, adapter, sandbox):
    ws = sandbox / "work"
    shutil.copytree(TASKS / task_id / "starter", ws)
    (ws / ".gitignore").write_text("/target\n")
    adapter.prepare(ws, cond)
    sh(["git", "init", "--quiet", "-b", "main"], cwd=ws)
    sh(GIT + ["add", "-A"], cwd=ws)
    sh(GIT + ["commit", "--quiet", "-m", "starter"], cwd=ws)
    return ws


def snapshot(ws, dest):
    if dest.exists():
        shutil.rmtree(dest)
    shutil.copytree(ws, dest, ignore=SNAPSHOT_IGNORE)


def diff(ws):
    sh(GIT + ["add", "-A"], cwd=ws)
    _, out, _ = sh(GIT + ["diff", "--cached", "HEAD", "--", ".", ":(exclude)CLAUDE.md"], cwd=ws)
    return out


LIMIT_RE = re.compile(r"usage limit|rate.?limit|limit reached|quota|too many requests|\b429\b|overloaded", re.I)
_pause_lock = threading.Lock()
_pause_until = 0.0


def infra_failure(step):
    """An API/network/usage-limit failure, not agent behaviour: the run is discarded and retried.
    Returns None (agent outcome), "limit" or "infra"."""
    res = step["result"]
    if step["timed_out"]:
        return None  # a stuck agent is agent behaviour; scored and flagged
    if res is None:
        return "infra"
    if res.get("api_error_status") == 429 or (res.get("is_error") and LIMIT_RE.search(res.get("result_text", ""))):
        return "limit"
    if res.get("terminal_reason") == "api_error" or (step["exit_code"] != 0 and not res.get("num_turns")):
        return "infra"
    return None


def pause_all(seconds):
    global _pause_until
    with _pause_lock:
        _pause_until = max(_pause_until, time.time() + seconds)
        until = _pause_until
    print(f"usage limit hit: pausing all runs until {dt.datetime.fromtimestamp(until):%Y-%m-%d %H:%M}", flush=True)


def wait_if_paused():
    while (left := _pause_until - time.time()) > 0:
        time.sleep(min(left, 60))


class UsageStop(Exception):
    pass


_usage_lock = threading.Lock()   # guards _usage
_budget_lock = threading.Lock()  # one thread at a time decides whether to wait
_usage = {}                      # window -> (utilization 0..1, resets_at epoch)
_stop_reason = None


def note_usage(windows):
    with _usage_lock:
        _usage.update(windows)


def usage_str():
    with _usage_lock:
        return " ".join(f"{k}={100 * v[0]:.0f}%" for k, v in sorted(_usage.items()))


def wait_for_budget(adapter, args, new_run):
    """Keep subscription usage under --max-weekly / --max-five-hour. A new run starts only below
    the cap minus --usage-headroom (so runs already going have room to finish their step); a step
    inside a running long task only needs to be below the cap. Over the 5-hour cap: wait for that
    window to reset. Over the weekly cap: stop starting work (resume the batch after the reset)."""
    global _stop_reason
    if not (args.max_weekly or args.max_five_hour):
        return
    head = args.usage_headroom if new_run else 0
    with _budget_lock:
        while True:
            if _stop_reason and new_run:
                raise UsageStop(_stop_reason)
            with _usage_lock:
                five, week = _usage.get("five_hour"), _usage.get("seven_day")
            now = time.time()
            if args.max_weekly and week and week[0] >= args.max_weekly - head and (week[1] or 0) > now:
                _stop_reason = (f"weekly usage at {100 * week[0]:.0f}% (cap {100 * args.max_weekly:.0f}%), "
                                f"resets {dt.datetime.fromtimestamp(week[1]):%Y-%m-%d %H:%M}")
                print(f"STOPPING: {_stop_reason}", flush=True)
                raise UsageStop(_stop_reason)
            if args.max_five_hour and five and five[0] >= args.max_five_hour - head:
                reset = (five[1] or now + 1800) + 120
                if reset > now:
                    print(f"usage cap: 5-hour window at {100 * five[0]:.0f}% (cap {100 * args.max_five_hour:.0f}%); "
                          f"waiting until {dt.datetime.fromtimestamp(reset):%Y-%m-%d %H:%M}", flush=True)
                    while time.time() < reset:
                        time.sleep(min(reset - time.time(), 60))
                try:
                    fresh = adapter.probe_usage()
                except Exception as e:  # e.g. a probe timeout after the machine slept
                    fresh = {}
                    print(f"usage check failed ({type(e).__name__})", flush=True)
                if "five_hour" not in fresh or (fresh["five_hour"][1] or 0) <= time.time():
                    # No fresh reading (offline, asleep): never trust the old one; retry shortly.
                    time.sleep(120)
                    continue
                note_usage(fresh)
                print(f"usage after reset: {usage_str()}", flush=True)
                continue
            return


def run_one(task_id, cid, rep, adapter, args):
    run_dir = RUNS / task_id / cid / f"r{rep}"
    if (run_dir / "done").exists():
        return f"{task_id}/{cid}/r{rep}: skipped (done)"
    infra_tries, limit_waits, attempt = 0, 0, 0
    while True:
        wait_if_paused()
        attempt += 1
        try:
            line = attempt_one(task_id, cid, rep, adapter, args, attempt)
        except UsageStop as e:
            if run_dir.exists() and not (run_dir / "done").exists():
                shutil.rmtree(run_dir)  # unfinished: redone from scratch on the next resume
            return f"{task_id}/{cid}/r{rep}: not run ({e})"
        if not isinstance(line, tuple):
            return line
        kind = line[1]
        # Keep the failed attempt for transparency, then retry from a fresh workspace.
        dest = FAILED / f"{task_id}-{cid}-r{rep}-attempt{attempt}-{kind}-{int(time.time())}"
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(run_dir), dest)
        if kind == "limit":
            limit_waits += 1
            if limit_waits > args.max_limit_waits:
                return f"{task_id}/{cid}/r{rep}: STOPPED, usage limit persisted; rerun the same command later"
            pause_all(args.limit_wait)
        else:
            infra_tries += 1
            if infra_tries >= args.attempts:
                return f"{task_id}/{cid}/r{rep}: INFRA FAILURE after {infra_tries} attempts (see {FAILED.name}/)"
            time.sleep(args.retry_wait)


def attempt_one(task_id, cid, rep, adapter, args, attempt):
    cond = conditions()[cid]
    run_dir = RUNS / task_id / cid / f"r{rep}"
    wait_for_budget(adapter, args, new_run=True)
    if run_dir.exists():
        shutil.rmtree(run_dir)
    run_dir.mkdir(parents=True)
    sandbox = SANDBOX / f"{task_id}-{cid}-r{rep}"
    if sandbox.exists():
        shutil.rmtree(sandbox)
    sandbox.mkdir(parents=True)

    ws = make_workspace(task_id, cond, adapter, sandbox)
    session = adapter.Session(sandbox, ws, cond, model=args.model, effort=args.effort,
                              budget_usd=args.budget_usd, timeout_s=args.timeout)
    meta = {"task": task_id, "condition": cid, "rep": rep, "agent": adapter.NAME,
            "model": args.model, "effort": args.effort,
            "attempt": attempt,
            "started": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"), "steps": []}
    for i, text in enumerate(task_prompts(task_id)):
        prompt = build_prompt(text, cond, i)
        if i:
            t_wait = time.time()
            wait_for_budget(adapter, args, new_run=False)
            if time.time() - t_wait > 300:  # prompt cache gone: flag for the cost analysis
                meta.setdefault("paused_before_steps", []).append(i + 1)
        sdir = run_dir / "steps" / f"{i + 1:02d}"
        sdir.mkdir(parents=True)
        (sdir / "prompt.md").write_text(prompt)
        res = session.run_step(prompt, sdir / "transcript.jsonl")
        meta["steps"].append(res)
        note_usage(adapter.usage_from_transcript(sdir / "transcript.jsonl"))
        snapshot(ws, sdir / "crate")
        if kind := infra_failure(res):
            meta["infra_failure"] = {"step": i + 1, "kind": kind}
            write_json(run_dir / "meta.json", meta)
            if not args.keep_sandbox:
                shutil.rmtree(sandbox, ignore_errors=True)
            return (None, kind)
        if res["timed_out"] or res["exit_code"] != 0:
            break
    meta["finished"] = dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds")
    snapshot(ws, run_dir / "output")
    (run_dir / "diff.patch").write_text(diff(ws))
    write_json(run_dir / "meta.json", meta)

    s = scoring.score_run(run_dir)
    (run_dir / "done").write_text("")
    if not args.keep_sandbox:
        shutil.rmtree(sandbox, ignore_errors=True)
    f = s["final"]
    cost = sum((st["result"] or {}).get("total_cost_usd") or 0 for st in meta["steps"])
    return (f"{task_id}/{cid}/r{rep}: build={f['build_ok']} hidden={scoring.hidden_summary(f)} cost=${cost:.2f} "
            f"wall={sum(st['wall_s'] for st in meta['steps']):.0f}s | {usage_str()}")


def write_manifest(adapter, args, runs):
    conds = conditions()
    _, rustc, _ = sh(["rustc", "--version"])
    _, head, _ = sh(["git", "rev-parse", "HEAD"], cwd=ROOT)
    _, dirty, _ = sh(["git", "status", "--porcelain"], cwd=ROOT)
    manifest = {
        "written": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "agent": adapter.NAME,
        "agent_version": adapter.version(),
        "model": args.model,
        "effort": args.effort,
        "benchmark_commit": head.strip(),
        "benchmark_dirty": bool(dirty.strip()),
        "rustc": rustc.strip(),
        "google_style_guide": GOOGLE_PIN,
        "microsoft_guidelines": MICROSOFT_PIN,
        "plugins": {cid: {k: c["plugin"][k] for k in ("repo", "tag", "commit")} for cid, c in conds.items() if c.get("plugin")},
        "conditions": {cid: c["name"] for cid, c in conds.items()},
        "batch": {"tasks": sorted({r[0] for r in runs}), "conditions": sorted({r[1] for r in runs}),
                  "reps": sorted({r[2] for r in runs})},
    }
    path = RESULTS / "manifest.json"
    history = []
    if path.exists():
        import json
        old = json.loads(path.read_text())
        history = old.pop("previous", [])
        history.append(old)
    manifest["previous"] = history
    write_json(path, manifest)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--agent", default="claude_code")
    ap.add_argument("--tasks", nargs="*")
    ap.add_argument("--all", action="store_true", help="every task")
    ap.add_argument("--dry-run", action="store_true", help=f"tasks {DRY_RUN_TASKS}, 1 rep")
    ap.add_argument("--conditions", nargs="*")
    ap.add_argument("--reps", type=int, default=1)
    ap.add_argument("--first-rep", type=int, default=1)
    ap.add_argument("--model", default="claude-opus-5-5")
    ap.add_argument("--effort", default=None)
    ap.add_argument("--budget-usd", type=float, default=10.0, help="per-step safety cap")
    ap.add_argument("--timeout", type=int, default=2400, help="per-step timeout in seconds")
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--attempts", type=int, default=3, help="tries per run on API/network failure")
    ap.add_argument("--retry-wait", type=int, default=120, help="seconds between attempts")
    ap.add_argument("--limit-wait", type=int, default=1800, help="pause after a usage-limit error (s)")
    ap.add_argument("--max-limit-waits", type=int, default=48, help="per run; 48 x 30 min = 24 h")
    ap.add_argument("--keep-sandbox", action="store_true")
    ap.add_argument("--max-weekly", type=float, default=None,
                    help="stop before weekly subscription usage passes this fraction, e.g. 0.5")
    ap.add_argument("--max-five-hour", type=float, default=None,
                    help="wait for the 5-hour reset before usage passes this fraction")
    ap.add_argument("--usage-headroom", type=float, default=0.05,
                    help="a new run starts only below the cap minus this")
    args = ap.parse_args()

    adapter = importlib.import_module(f"adapters.{args.agent}")
    adapter.auth_env()  # fail fast without credentials
    tasks = DRY_RUN_TASKS if args.dry_run else all_task_ids() if args.all else (args.tasks or [])
    if not tasks:
        ap.error("give --tasks, --all or --dry-run")
    conds = args.conditions or list(conditions())
    for cid, c in conditions().items():
        if cid in conds and c.get("plugin") and not plugin_dir(c).is_dir():
            sys.exit("Plugin checkout missing: run harness/setup.py first.")
    for t in tasks:
        task_meta(t)
    runs = [(t, c, r) for r in range(args.first_rep, args.first_rep + args.reps) for t in tasks for c in conds]
    write_manifest(adapter, args, runs)
    print(f"{len(runs)} runs, {args.jobs} at a time")
    if args.max_weekly or args.max_five_hour:
        note_usage(adapter.probe_usage())
        print(f"usage caps: weekly={args.max_weekly} five_hour={args.max_five_hour}; "
              f"current usage: {usage_str() or 'unknown'}", flush=True)

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futs = {pool.submit(run_one, t, c, r, adapter, args): (t, c, r) for t, c, r in runs}
        for fut in as_completed(futs):
            try:
                print(fut.result(), flush=True)
            except Exception:
                print(f"{'/'.join(map(str, futs[fut]))}: HARNESS ERROR", flush=True)
                traceback.print_exc()
    return 0


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).parent))
    sys.exit(main())
