#!/usr/bin/env bash
# Run `tests/suite/record_compat.rs`: the last released CLI and this tree, each reading every
# record the other commits (#3284). `released-cli.sh` fetches the release and checks its digest
# before anything in it is run.
#
# The version is pinned in mise.toml and not looked up as "the latest `cli/v*`". A lookup would
# change what every open pull request is compared with at the moment of a release, and the release
# process is where somebody reads what the comparison says. Two things keep the pin from being
# left behind: the warning below, from the day the release is out, and `tests/gates/last_release.rs`,
# which fails the pull request that prepares the one after it.
set -euo pipefail

cd "$(dirname "$0")/.."

version="${YIDAM_PREVIOUS_VERSION:?set by the record-compat task in mise.toml}"
# Assigned before it is used, so a failed download stops here under `set -e`.
previous="$(scripts/released-cli.sh "$version")"

# Between two releases this tree has the version of the last one. So where that is not the pin,
# either a release is being prepared, and there is nothing at the address yet, or it is out.
here="$(sed -n 's/^version = "\(.*\)"$/\1/p' yidam/cli/Cargo.toml | head -n 1)"
sums="https://github.com/rigpai/yidam/releases/download/cli%2Fv${here}/SHA256SUMS"
if [ "$here" != "$version" ] && curl -fsSL --retry 3 -o /dev/null "$sums" 2>/dev/null; then
  echo "::warning file=mise.toml::cli/v${here} is released, and record-compat still compares with" \
    "${version}. Move YIDAM_PREVIOUS_VERSION in [tasks.record-compat] to ${here}."
fi

YIDAM_PREVIOUS_BIN="$previous" \
  cargo test --manifest-path yidam/cli/Cargo.toml --locked --test suite record_compat:: -- \
  --ignored --nocapture
