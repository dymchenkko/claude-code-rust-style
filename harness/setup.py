#!/usr/bin/env python3
"""Prepare everything a run needs and verify the pins.

- builds the checker (release)
- verifies the vendored Microsoft agents file against its pinned sha256
- clones each condition's plugin at its pinned commit into .cache/ and verifies it
"""
import sys

from common import CACHE, CHECKER, ROOT, conditions, plugin_dir, sh, sha256


def main():
    ok = True
    code, _, err = sh(["cargo", "build", "--release", "--quiet"], cwd=ROOT / "checker")
    print(f"checker build: {'ok' if code == 0 else 'FAILED'}")
    ok &= code == 0 and CHECKER.is_file()
    if code:
        print(err)

    for cid, cond in conditions().items():
        if cf := cond.get("context_file"):
            got = sha256(ROOT / cf["path"])
            good = got == cf["sha256"]
            ok &= good
            print(f"{cid} context file sha256: {'ok' if good else 'MISMATCH ' + got}")
        if p := cond.get("plugin"):
            dest = plugin_dir(cond)
            if not dest.is_dir():
                CACHE.mkdir(exist_ok=True)
                code, _, err = sh(["git", "clone", "--quiet", p["repo"], str(dest)])
                if code:
                    print(err)
                    return 1
                sh(["git", "checkout", "--quiet", p["commit"]], cwd=dest)
            _, head, _ = sh(["git", "rev-parse", "HEAD"], cwd=dest)
            good = head.strip() == p["commit"]
            for rel, digest in (p.get("verify_sha256") or {}).items():  # optional file pins
                good &= sha256(dest / rel) == digest
            ok &= good
            print(f"{cid} plugin {p['name']}@{p['tag']}: {'ok' if good else 'MISMATCH'} ({dest})")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
