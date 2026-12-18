#!/bin/bash
# Cleanflow's only door into the engine's libraries. Upstream files are sourced, never edited.
# Every "scan" here runs the engine in dry-run mode; removal happens in the app, to the Trash.
set -euo pipefail
export LC_ALL=C LANG=C
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# Packaged apps keep the engine beside this file; a source checkout keeps it two folders up.
[[ -d "$ROOT/lib" ]] || ROOT="$(cd "$ROOT/../.." && pwd)"
cmd="${1:-}"
shift || true

# Rows are NUL-free, tab separated: tag, then fields.
row() { local IFS=$'\t'; printf '%s\n' "$*"; }

case "$cmd" in
    purge-scan)
        export MOLE_DRY_RUN=1 MOLE_SKIP_MAIN=1
        source "$ROOT/bin/purge.sh"
        # The engine calls this to show its menu. List what it found, then cancel.
        select_purge_categories() {
            local i
            for ((i = 0; i < ${#item_paths[@]}; i++)); do
                row CF "${item_paths[i]}" "${item_sizes[i]}" "${item_recent_flags[i]:-false}"
            done
            return 1
        }
        # Without a terminal the engine skips that menu; make this one call show it anyway.
        def=$(declare -f clean_project_artifacts)
        patched=${def/'[[ -t 0 ]]'/true}
        [[ "$patched" != "$def" ]] || { echo "engine changed: purge menu hook not found" >&2; exit 3; }
        eval "$patched"
        clean_project_artifacts || true
        ;;
    installers-scan)
        export MOLE_DRY_RUN=1 MOLE_TEST_MODE=1
        source "$ROOT/bin/installer.sh"
        unset MOLE_TEST_MODE
        collect_installers || true
        for ((i = 0; i < ${#INSTALLER_PATHS[@]}; i++)); do
            row CF "${INSTALLER_PATHS[i]}" "${INSTALLER_SIZES[i]}"
        done
        ;;
    leftovers) # bundle-id app-name
        source "$ROOT/lib/core/common.sh"
        find_app_files "$1" "$2" | while IFS= read -r p; do [[ -z "$p" ]] || row CF "$p"; done
        ;;
    slim-scan | slim-run) # slim-run: app paths to slim
        export MOLE_TEST_MODE=1
        [[ "$cmd" == slim-scan ]] && export MOLE_DRY_RUN=1
        source "$ROOT/bin/slim.sh"
        unset MOLE_TEST_MODE
        slim_preflight
        collect_slim_candidates || exit 0
        if [[ "$cmd" == slim-scan ]]; then
            for ((i = 0; i < ${#SLIM_APP_PATHS[@]}; i++)); do
                row CF "${SLIM_APP_PATHS[i]}" "${SLIM_APP_BYTES[i]}"
            done
            exit 0
        fi
        slim_start_operation_session
        for ((i = 0; i < ${#SLIM_APP_PATHS[@]}; i++)); do
            for wanted in "$@"; do
                [[ "$wanted" == "${SLIM_APP_PATHS[i]}" ]] || continue
                before=$total_slimmed
                slim_one_app "$i" || true
                if [[ $total_slimmed -gt $before ]]; then
                    row CF ok "${SLIM_APP_PATHS[i]}"
                else
                    row CF failed "${SLIM_APP_PATHS[i]}" "${SLIM_FAILED_REASONS[${#SLIM_FAILED_REASONS[@]} - 1]:-not changed}"
                fi
            done
        done
        slim_end_operation_session
        ;;
    optimize-list)
        source "$ROOT/lib/core/common.sh"
        source "$ROOT/lib/optimize/catalog.sh"
        for ((i = 0; i < ${#MOLE_OPTIMIZE_ACTIONS[@]}; i++)); do
            row CF "${MOLE_OPTIMIZE_ACTIONS[i]}" "${MOLE_OPTIMIZE_HEALTH_NAMES[i]}" "${MOLE_OPTIMIZE_DESCRIPTIONS[i]}"
        done
        ;;
    optimize-run) # action, preview|run
        export MOLE_CURRENT_COMMAND=optimize
        [[ "${2:-preview}" == run ]] || export MOLE_DRY_RUN=1
        source "$ROOT/lib/core/common.sh"
        for lib in core/sudo optimize/diagnostics optimize/maintenance optimize/catalog optimize/tasks check/health_json manage/whitelist; do
            source "$ROOT/lib/$lib.sh"
        done
        load_whitelist optimize
        # No password prompt from a window: tasks that need admin rights skip themselves.
        export MOLE_OPTIMIZE_SUDO_AVAILABLE=false FIRST_ACTION=false
        optimize_outcomes_reset
        execute_optimization "$1"
        ;;
    *)
        echo "unknown command: $cmd" >&2
        exit 2
        ;;
esac
