#!/usr/bin/env python3
"""The only edits Cleanflow makes to files that came from upstream. Run after every merge.

Everything else Cleanflow adds lives in new paths (app/, rebrand/, docs/CLEANFLOW.md), so it
cannot collide with upstream. --check reports what still needs applying and changes nothing.
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OURS = {"cleanflow-release.yml", "cleanflow-upstream-check.yml"}


def main() -> int:
    check = "--check" in sys.argv
    pending = []
    readme = ROOT / "README.md"
    wanted = (ROOT / "rebrand" / "README.md").read_text(encoding="utf-8")
    if not readme.exists() or readme.read_text(encoding="utf-8") != wanted:
        pending.append("README.md")
        if not check:
            readme.write_text(wanted, encoding="utf-8")
    # Upstream's workflows publish Mole and need its secrets; they must not run here.
    for flow in sorted((ROOT / ".github" / "workflows").glob("*.yml")):
        if flow.name not in OURS:
            pending.append(f"remove {flow.relative_to(ROOT)}")
            if not check:
                flow.unlink()
    for item in pending:
        print(("needs " if check else "applied ") + item)
    return 1 if check and pending else 0


if __name__ == "__main__":
    sys.exit(main())
