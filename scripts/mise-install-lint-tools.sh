#!/usr/bin/env bash
#
# Install the tools the three lint tasks name, trying up to three times (#1941).
#
#   scripts/mise-install-lint-tools.sh
#
# `ts-typecheck`, `py-lint` and `sh-lint` each declare their tools in the `tools` table of
# their own task in `mise.toml`, and none of the five is in `[tools]`, so neither the mise
# install nor the cache the `ci (lint)` job restores holds them. Each task would download its
# tools when it started, and a download that arrived corrupt failed the job three times on
# 2026-12-01: mise checks the archive against the checksum it expects and refuses the
# install, with a different hash each time.
#
# This installs them first, in one place, and tries again when that fails. The tools are not
# added to `[tools]`: `mise install` runs in every derived repository, and a tool pinned
# there is a download every corpus pays for.
#
# The versions are read from the tasks through `mise tasks info`, so they stay written once,
# in `mise.toml`. The tasks run unchanged afterwards and find the tools installed.
#
# A failed attempt may leave the archive it fetched in mise's `downloads` directory. Whether
# mise fetches again over a file that is already there is not something this script could
# confirm, so a retry does not rely on it: the directory is emptied before each further
# attempt, and the archive is then downloaded again whichever way mise behaves. The directory
# holds only archives that are already unpacked into `installs`.
#
# Environment, both for tests:
#   MISE_DATA_DIR            where mise keeps `downloads` (mise's own variable)
#   YIDAM_LINT_INSTALL_PAUSE_SECS  seconds between attempts; 5 by default
set -euo pipefail

readonly ATTEMPTS=3
readonly TASKS=(ts-typecheck py-lint sh-lint)
pause="${YIDAM_LINT_INSTALL_PAUSE_SECS:-5}"
data="${MISE_DATA_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/mise}"

if ! command -v jq >/dev/null 2>&1; then
  echo "::error::jq is not installed; it reads the tools out of the lint tasks"
  exit 1
fi

tools=()
for task in "${TASKS[@]}"; do
  specs=$(mise tasks info "$task" --json |
    jq -r '(.tools // {}) | to_entries[] | "\(.key)@\(.value | if type == "object" then .version else . end)"')
  while IFS= read -r spec; do
    [[ -n "$spec" ]] && tools+=("$spec")
  done <<<"$specs"
done

# A task that lost its `tools` table would leave nothing to install, and the retry would then
# be a loop over an empty command that passes.
if [[ ${#tools[@]} -eq 0 ]]; then
  echo "::error::no tools found in the tasks ${TASKS[*]}; mise.toml no longer names any"
  exit 1
fi

for ((attempt = 1; attempt <= ATTEMPTS; attempt++)); do
  echo "lint tools, attempt $attempt of $ATTEMPTS: mise install ${tools[*]}"
  if mise install "${tools[@]}"; then
    exit 0
  fi
  if ((attempt < ATTEMPTS)); then
    echo "::warning::mise install failed (attempt $attempt of $ATTEMPTS); downloading again"
    rm -rf "${data:?}/downloads"
    sleep "$pause"
  fi
done

echo "::error::mise install failed $ATTEMPTS times for: ${tools[*]}; the mise error above names the tool"
exit 1
