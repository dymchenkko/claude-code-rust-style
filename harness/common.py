"""Shared paths, pinned versions and small helpers for the harness."""
import hashlib
import json
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent.parent
TASKS = ROOT / "tasks"
SUPPORT = TASKS / "_shared" / "support.rs"
RULES = ROOT / "rules" / "rules.yaml"
CONDITIONS_FILE = ROOT / "conditions" / "conditions.yaml"
RESULTS = ROOT / "results"
RUNS = RESULTS / "runs"
CACHE = ROOT / ".cache"
CHECKER = ROOT / "checker" / "target" / "release" / "checker"

# Workspaces live outside the repo so the agent can't discover this repo's
# CLAUDE.md, hidden tests or reference solutions by walking up the tree.
SANDBOX = Path(tempfile.gettempdir()) / "rsa-sandbox"
SCORE_TARGET = Path(tempfile.gettempdir()) / "rsa-score-target"

# Everything the agent must not see in its workspace, and that never counts as its output.
SNAPSHOT_IGNORE = shutil.ignore_patterns("target", ".git", "CLAUDE.md", ".claude")

GOOGLE_PIN = {
    "repo": "google/styleguide",
    "commit": "cceb297e93677c31053e5e75de6b701a9204fc03",
    "retrieved": "2026-11-21",
}
MICROSOFT_PIN = {
    "repo": "microsoft/rust-guidelines",
    "commit": "9585e288d21d2da994a0550c926a09b62d79f8bd",
    "changelog": "2026.6",
    "agents_all_txt_sha256": "e69533b0541a5d185ad9d8304f5eb5cf4b033135b7046f89c499b6126dced3b6",
}


def load_yaml(path):
    return yaml.safe_load(Path(path).read_text())


def conditions():
    return load_yaml(CONDITIONS_FILE)


def task_meta(task_id):
    return load_yaml(TASKS / task_id / "task.yaml")


def all_task_ids():
    return sorted(p.name for p in TASKS.iterdir() if (p / "task.yaml").is_file())


def task_prompts(task_id):
    """The prompt(s) of a task: one for a short task, one per step for a long task."""
    tdir = TASKS / task_id
    if (tdir / "prompt.md").is_file():
        return [(tdir / "prompt.md").read_text()]
    meta = task_meta(task_id)
    return [(tdir / s["file"]).read_text() for s in meta["steps"]]


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def sh(cmd, cwd=None, env=None, timeout=None):
    p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout, p.stderr


def write_json(path, obj):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(json.dumps(obj, indent=2, sort_keys=False) + "\n")


def read_json(path):
    return json.loads(Path(path).read_text())


def plugin_dir(cond):
    """Local checkout of a condition's plugin at its pinned commit (created by setup.py)."""
    p = cond["plugin"]
    return CACHE / f"{p['name']}-{p['commit'][:12]}"


def touch_all(root):
    # A shared cargo target dir would otherwise trust copied mtimes and skip rebuilding.
    for f in Path(root).rglob("*"):
        if f.is_file():
            os.utime(f)
