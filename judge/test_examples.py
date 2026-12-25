#!/usr/bin/env python3
"""Run the judge on the hand-written sanity cases and report how many match the expected verdict.

Uses a little subscription usage (one judge call per case). Results go to
judge/examples/results.json.
"""
import json
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from judge import judge_crate, load_yaml  # noqa: E402


def main():
    cases = load_yaml(HERE / "examples" / "examples.yaml")
    only = set(sys.argv[1:])
    results, hits = [], 0
    for c in cases:
        if only and c["name"] not in only:
            continue
        with tempfile.TemporaryDirectory() as tmp:
            crate = Path(tmp)
            (crate / "src").mkdir()
            (crate / "src" / "lib.rs").write_text(c["src"])
            (crate / "Cargo.toml").write_text('[package]\nname = "example"\nversion = "0.1.0"\nedition = "2024"\n')
            res = judge_crate(crate, c["prompt"], c["rule"])
        got = res.get("verdict", "ERROR")
        ok = got == c["expected"]
        hits += ok
        print(f"{'ok  ' if ok else 'MISS'} {c['name']:28} expected={c['expected']:5} got={got:5} {res.get('justification', res.get('error', ''))[:110]}")
        results.append({"name": c["name"], "expected": c["expected"], **res})
    print(f"\n{hits}/{len(results)} match")
    (HERE / "examples" / "results.json").write_text(json.dumps(results, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
