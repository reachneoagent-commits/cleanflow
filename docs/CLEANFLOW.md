# Cleanflow maintenance

Fork of tw93/Mole (remote `upstream`, built on the tag in `rebrand/upstream.json`).

- Our code: `app/`, `rebrand/`, `.github/workflows/cleanflow-*.yml`, this file.
- Upstream files are changed only by `rebrand/apply.py`.
- `app/engine/adapter.sh` sources upstream libraries. `app/scripts/check-adapter.sh` says whether a merge broke it.
- The app removes files itself, to the Trash, after checks in `app/src-tauri/src/safety.rs`. The engine only ever scans with `--dry-run`, except the three `optimize` tasks listed in `TASKS` (`tools.rs`).

## Build

    app/scripts/build-engine.sh
    cd app && npm ci && npx tauri build

## Merging an upstream release

1. `git fetch upstream tag <TAG> --no-tags` and `git merge <TAG>` on a branch. Merge commit, never squash.
2. Conflicts in README.md or workflows: take either side, then `python3 rebrand/apply.py`.
3. Set the tag in `rebrand/upstream.json`, run `app/scripts/check-adapter.sh`, build, open the app and try each screen in Practice mode.
4. Open a pull request. Never auto-merge or auto-release.
