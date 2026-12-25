#!/usr/bin/env python3
"""Run the checker on every task's reference solutions and compare with expectations.

Expectations live in checker/tests/reference_expectations.yaml as
  <task>/<variant>: {RULE-ID: verdict, ...}
Only the listed rules are asserted. `--table` prints all verdicts instead.
"""
import json
import subprocess
import sys
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).parent))
from validate_tasks import TASKS, build_tree  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
CHECKER = ROOT / "checker" / "target" / "release" / "checker"
EXPECT = ROOT / "checker" / "tests" / "reference_expectations.yaml"
ABBR = {"pass": "P", "partial": "p", "fail": "F", "na": ".", "judge": "J"}


def run_checker(task_dir, variant_dir):
    tmp, crate = build_tree(task_dir, variant_dir, with_tests=False)
    out = subprocess.run([str(CHECKER), "--crate", str(crate), "--task", str(task_dir / "task.yaml")], capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"checker failed on {task_dir.name}/{variant_dir.name}: {out.stderr}")
    return json.loads(out.stdout)


def main():
    table = "--table" in sys.argv
    expectations = yaml.safe_load(EXPECT.read_text()) if EXPECT.exists() else {}
    rule_ids = [r["id"] for r in yaml.safe_load((ROOT / "rules" / "rules.yaml").read_text())["rules"]]
    failures = []
    if table:
        print(" " * 34 + " ".join(f"{i:>2}" for i in range(len(rule_ids))))
    for task_dir in sorted(d for d in TASKS.iterdir() if d.is_dir() and not d.name.startswith("_")):
        for variant in sorted((task_dir / "reference").iterdir()):
            key = f"{task_dir.name}/{variant.name}"
            report = run_checker(task_dir, variant)
            verdicts = {rid: r["verdict"] for rid, r in report["rules"].items()}
            if table:
                print(f"{key:34}" + " ".join(f"{ABBR[verdicts[r]]:>2}" for r in rule_ids))
            for rid, want in (expectations.get(key) or {}).items():
                allowed = want if isinstance(want, list) else [want]
                if verdicts[rid] not in allowed:
                    ev = "; ".join(e["message"] for e in report["rules"][rid]["evidence"][:4])
                    failures.append(f"{key} {rid}: got {verdicts[rid]}, expected {want} ({ev})")
    if table:
        print("\nrules: " + ", ".join(f"{i}={r}" for i, r in enumerate(rule_ids)))
        print("P pass, p partial, F fail, . na, J judge")
    for f in failures:
        print("MISMATCH " + f)
    print(f"\n{len(failures)} mismatches")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
