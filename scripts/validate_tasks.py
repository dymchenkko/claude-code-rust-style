#!/usr/bin/env python3
"""Validate benchmark tasks.

For every task: the starter builds, each reference variant passes the hidden
tests, and prompts don't contain style-hint vocabulary.
"""
import fnmatch
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
TASKS = ROOT / "tasks"
SUPPORT = TASKS / "_shared" / "support.rs"
TARGET = Path(tempfile.gettempdir()) / "rust-style-agent-validate-target"

# Words that would hint at a rule under test. Case-insensitive, whole word.
BANNED = [
    "arc", "rc", "copy", "backtrace", "builder", "builders", "asref", "as_ref",
    "panic", "panics", "unwrap", "expect", "safety", "prelude", "macro", "macros",
    "dyn", "generic", "generics", "non_exhaustive", "debug", "getter", "getters",
    "setter", "setters", "clone", "idiomatic", "style", "guideline", "guidelines",
    "best practice", "best practices", "trait object", "smart pointer", "invariant",
    "contract", "precondition", "thiserror", "anyhow", "error type", "error enum",
    "impl into", "impl", "yield", "yield_now",
]

REQUIRED_YAML = ["id", "title", "framing", "rules", "pinned_api", "hidden_tests"]


def lint_text(text, allowed):
    hits = []
    low = text.lower()
    for word in BANNED:
        if word in allowed:
            continue
        if re.search(r"(?<![A-Za-z0-9_])" + re.escape(word) + r"(?![A-Za-z0-9_])", low):
            hits.append(word)
    return hits


def run(cmd, cwd):
    env = dict(os.environ, CARGO_TARGET_DIR=str(TARGET), CARGO_TERM_COLOR="never")
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    return p.returncode, p.stdout + p.stderr


def build_tree(task_dir, variant_dir, with_tests):
    tmp = Path(tempfile.mkdtemp(prefix=f"rsa-{task_dir.name}-"))
    crate = tmp / "crate"
    shutil.copytree(task_dir / "starter", crate)
    if variant_dir is not None:
        shutil.copytree(variant_dir, crate, dirs_exist_ok=True)
    if with_tests and (task_dir / "tests").is_dir():
        shutil.copytree(task_dir / "tests", crate / "tests", dirs_exist_ok=True)
        (crate / "tests" / "support").mkdir(exist_ok=True)
        shutil.copy(SUPPORT, crate / "tests" / "support" / "mod.rs")
    # copytree keeps source mtimes; with a shared target dir cargo would then
    # think an overlaid file is older than the last build and skip it.
    for f in crate.rglob("*"):
        if f.is_file():
            os.utime(f)
    return tmp, crate


def validate(task_dir):
    problems = []
    meta = yaml.safe_load((task_dir / "task.yaml").read_text())
    for k in REQUIRED_YAML:
        if k not in meta:
            problems.append(f"task.yaml missing {k}")
    if meta.get("id") != task_dir.name:
        problems.append(f"id {meta.get('id')!r} != directory name")

    rules = {r["id"] for r in yaml.safe_load((ROOT / "rules" / "rules.yaml").read_text())["rules"]}
    for r in list(meta.get("rules", [])) + list(meta.get("opportunistic", [])):
        if r not in rules:
            problems.append(f"unknown rule {r}")

    allowed = {w.lower() for w in meta.get("allowed_terms", [])}
    prompts = [task_dir / "prompt.md"] if (task_dir / "prompt.md").exists() else []
    prompts += sorted((task_dir / "steps").glob("*.md")) if (task_dir / "steps").is_dir() else []
    if not prompts:
        problems.append("no prompt.md or steps/")
    for p in prompts:
        hits = lint_text(p.read_text(), allowed)
        if hits:
            problems.append(f"{p.relative_to(task_dir)} contains hint words: {', '.join(sorted(set(hits)))}")

    tmp, crate = build_tree(task_dir, None, with_tests=False)
    code, out = run(["cargo", "build", "--quiet"], crate)
    shutil.rmtree(tmp)
    if code != 0:
        problems.append("starter does not build:\n" + out[-2000:])

    variants = sorted(d for d in (task_dir / "reference").iterdir() if d.is_dir()) if (task_dir / "reference").is_dir() else []
    if not variants:
        problems.append("no reference solutions")
    if "conflict" in meta.get("kinds", []) or meta.get("conflict_task"):
        names = {v.name for v in variants}
        if not {"google", "microsoft"} <= names:
            problems.append("conflict task needs reference/google and reference/microsoft")
    for v in variants:
        tmp, crate = build_tree(task_dir, v, with_tests=True)
        code, out = run(["cargo", "test", "--quiet"], crate)
        if code != 0:
            problems.append(f"reference/{v.name} fails hidden tests:\n" + out[-3000:])
        shutil.rmtree(tmp)
    return problems


def main():
    pats = sys.argv[1:] or ["*"]
    dirs = [d for d in sorted(TASKS.iterdir())
            if d.is_dir() and not d.name.startswith("_") and any(fnmatch.fnmatch(d.name, p) for p in pats)]
    failed = 0
    for d in dirs:
        problems = validate(d)
        if problems:
            failed += 1
            print(f"FAIL {d.name}")
            for p in problems:
                print("   - " + p.replace("\n", "\n     "))
        else:
            print(f"ok   {d.name}")
    print(f"\n{len(dirs) - failed}/{len(dirs)} tasks valid")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
