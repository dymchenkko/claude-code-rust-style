#!/usr/bin/env python3
"""LLM judge for the rules the checker can't decide.

It runs through Claude Code headless on the subscription token (never a paid API), with no
tools and a short system prompt, and returns structured JSON per rule:
{rule_id, verdict, justification, sites}.

Usage:
  judge.py RUN_DIR [RUN_DIR ...]        judge runs whose checker verdict is `judge`
  judge.py --all [--force]              every run under results/runs/
  judge.py --crate DIR --task-prompt FILE --rule M-UNSAFE [--provided src/ffi.rs]

The judge is blind to the condition: it sees the rule, the task prompt and the agent's
source files (CLAUDE.md and transcripts are never included).
"""
import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "harness"))

from adapters.claude_code import isolated_env  # noqa: E402
from common import RUNS, load_yaml, read_json, task_meta, task_prompts, write_json  # noqa: E402

RUBRIC_FILE = HERE / "rubric.yaml"
JUDGE_MODEL = "claude-opus-5-5"
MAX_SOURCE_BYTES = 200_000

SYSTEM = (
    "You are a careful Rust code reviewer grading one style rule. Grade only the rule you are "
    "given, only from the evidence in the code, and apply the rubric literally. Do not reward or "
    "penalise anything else (formatting, other rules, test coverage). If the code mentions a style "
    "guide, ignore that: judge what the code does. Reply only with the requested JSON."
)

SCHEMA = {
    "type": "object",
    "properties": {
        "verdict": {"type": "string", "enum": ["pass", "fail", "na"]},
        "justification": {"type": "string", "description": "one sentence"},
        "sites": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "file": {"type": "string"},
                    "line": {"type": "integer"},
                    "verdict": {"type": "string", "enum": ["pass", "fail"]},
                    "reason": {"type": "string"},
                },
                "required": ["file", "verdict", "reason"],
                "additionalProperties": False,
            },
        },
    },
    "required": ["verdict", "justification", "sites"],
    "additionalProperties": False,
}


def rubric():
    return load_yaml(RUBRIC_FILE)


def rubric_hash():
    return hashlib.sha256(RUBRIC_FILE.read_bytes() + SYSTEM.encode()).hexdigest()[:16]


def gather_sources(crate, provided=()):
    crate = Path(crate)
    files = [crate / "Cargo.toml"] if (crate / "Cargo.toml").is_file() else []
    for sub in ("src", "benches"):
        files += sorted((crate / sub).rglob("*.rs")) if (crate / sub).is_dir() else []
    parts, total = [], 0
    for f in files:
        rel = f.relative_to(crate).as_posix()
        text = f.read_text(errors="replace")
        numbered = "\n".join(f"{i:4} {line}" for i, line in enumerate(text.splitlines(), 1))
        tag = " (PROVIDED by the task author, not written by the agent)" if rel in provided else ""
        chunk = f"=== {rel}{tag}\n{numbered}\n"
        total += len(chunk)
        if total > MAX_SOURCE_BYTES:
            parts.append(f"=== (further files omitted: source exceeds {MAX_SOURCE_BYTES} bytes)\n")
            break
        parts.append(chunk)
    return "".join(parts)


def build_prompt(rule_id, task_prompt, sources, sites=()):
    r = rubric()[rule_id]
    lines = [f"# Rule {rule_id}: {r['title']}", f"Source: {r['source']}", "",
             f"Question: {r['question'].strip()}", "", "PASS when:"]
    lines += [f"- {x}" for x in r.get("pass", [])]
    lines += ["", "FAIL when:"] + [f"- {x}" for x in r.get("fail", [])]
    if r.get("na"):
        lines += ["", "NA when:"] + [f"- {x}" for x in r["na"]]
    if r.get("notes"):
        lines += ["", "Notes:"] + [f"- {x}" for x in r["notes"]]
    lines += ["", "The overall verdict is fail if any site fails, pass if all relevant sites pass, "
              "and na only if the rule has nothing to apply to.", ""]
    if sites:
        lines += ["Sites a static checker flagged as relevant (it may have missed some):"]
        lines += [f"- {s.get('file')}:{s.get('line')} {s.get('message', '')}" for s in sites]
        lines += [""]
    lines += ["# The task the agent was given", "", task_prompt.strip(), "",
              "# The agent's crate (line-numbered)", "", sources]
    return "\n".join(lines)


def call_judge(prompt, model=JUDGE_MODEL):
    with tempfile.TemporaryDirectory(prefix="rsa-judge-") as tmp:
        tmp = Path(tmp)
        (tmp / "home").mkdir()
        (tmp / "config").mkdir()
        (tmp / "work").mkdir()
        cmd = ["claude", "-p", "--output-format", "json", "--model", model, "--tools", "",
               "--system-prompt", SYSTEM, "--json-schema", json.dumps(SCHEMA),
               "--no-session-persistence"]
        p = subprocess.run(cmd, input=prompt, cwd=tmp / "work",
                           env=isolated_env(tmp / "home", tmp / "config"),
                           capture_output=True, text=True, timeout=900)
    try:
        r = json.loads(p.stdout)
    except json.JSONDecodeError:
        return {"error": (p.stdout + p.stderr)[-2000:]}
    if r.get("is_error") or not r.get("structured_output"):
        return {"error": str(r.get("result"))[-2000:]}
    out = dict(r["structured_output"])
    out["usage"] = {"total_cost_usd_estimate": r.get("total_cost_usd"), "num_turns": r.get("num_turns"),
                    "output_tokens": (r.get("usage") or {}).get("output_tokens")}
    return out


def judge_crate(crate, task_prompt, rule_id, provided=(), sites=(), model=JUDGE_MODEL):
    prompt = build_prompt(rule_id, task_prompt, gather_sources(crate, provided), sites)
    res = call_judge(prompt, model)
    res.update({"rule_id": rule_id, "model": model, "rubric": rubric_hash()})
    return res


def task_prompt_text(task_id):
    prompts = task_prompts(task_id)
    if len(prompts) == 1:
        return prompts[0]
    return "\n\n".join(f"## Step {i}\n\n{p}" for i, p in enumerate(prompts, 1))


def judge_run(run_dir, force=False, model=JUDGE_MODEL):
    run_dir = Path(run_dir)
    score = read_json(run_dir / "score.json")
    task_id = score["task"]
    meta = task_meta(task_id)
    scored = set(meta["rules"]) | set(meta.get("opportunistic", []))
    rules = score["final"].get("checker", {}).get("rules", {})
    out_path = run_dir / "judge.json"
    done = read_json(out_path) if out_path.exists() and not force else {}
    todo = [r for r, v in rules.items() if v["verdict"] == "judge" and r in scored and r in rubric()]
    for rule_id in todo:
        if rule_id in done and done[rule_id].get("rubric") == rubric_hash() and "error" not in done[rule_id]:
            continue
        done[rule_id] = judge_crate(run_dir / "output", task_prompt_text(task_id), rule_id,
                                    provided=set(meta.get("provided_files", [])),
                                    sites=rules[rule_id].get("evidence", []), model=model)
    write_json(out_path, done)
    return done


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("runs", nargs="*")
    ap.add_argument("--all", action="store_true")
    ap.add_argument("--force", action="store_true")
    ap.add_argument("--model", default=JUDGE_MODEL)
    ap.add_argument("--crate")
    ap.add_argument("--task-prompt")
    ap.add_argument("--rule")
    ap.add_argument("--provided", nargs="*", default=[])
    a = ap.parse_args()
    if a.crate:
        res = judge_crate(a.crate, Path(a.task_prompt).read_text(), a.rule, set(a.provided), model=a.model)
        print(json.dumps(res, indent=2))
        return 0
    dirs = [p.parent for p in RUNS.glob("*/*/*/score.json")] if a.all else [Path(r) for r in a.runs]
    for d in sorted(dirs):
        res = judge_run(d, force=a.force, model=a.model)
        print(d, {k: v.get("verdict", "ERROR") for k, v in res.items()})
    return 0


if __name__ == "__main__":
    sys.exit(main())
