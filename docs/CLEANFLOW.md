# Cleanflow maintenance

Fork of tw93/Mole (remote `upstream`, built on the tag in `rebrand/upstream.json`).

- Our code: `app/`, `rebrand/`, `.github/workflows/cleanflow-*.yml`, this file.
- Upstream files are changed only by `rebrand/apply.py`.

## Build

    app/scripts/build-engine.sh
    cd app && npm ci && npx tauri build

## Merging an upstream release

1. `git fetch upstream tag <TAG> --no-tags` and `git merge <TAG>` on a branch. Merge commit, never squash.
2. Conflicts in README.md or workflows: take either side, then `python3 rebrand/apply.py`.
3. Set the tag in `rebrand/upstream.json`, build, open the app and compare Status.
4. Open a pull request. Never auto-merge or auto-release.
