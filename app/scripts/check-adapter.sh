#!/bin/bash
# Fails if an upstream merge renamed something the adapter leans on.
set -euo pipefail
cd "$(dirname "$0")/../.."
bash -n app/engine/adapter.sh
[[ "$(bash app/engine/adapter.sh optimize-list | grep -c '^CF')" -gt 0 ]]
MOLE_SKIP_MAIN=1 bash -c 'source bin/purge.sh; declare -f clean_project_artifacts | grep -qF "[[ -t 0 ]]"; declare -f select_purge_categories >/dev/null'
grep -q 'item_paths+=("$item")' lib/clean/project.sh
MOLE_TEST_MODE=1 bash -c 'source bin/installer.sh; declare -F collect_installers >/dev/null'
MOLE_TEST_MODE=1 bash -c 'source bin/slim.sh; declare -F slim_preflight collect_slim_candidates slim_one_app >/dev/null'
bash -c 'source lib/core/common.sh; declare -F find_app_files >/dev/null'
echo "adapter: ok"
