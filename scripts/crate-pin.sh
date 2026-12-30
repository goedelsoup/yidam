#!/usr/bin/env bash
#
# Does crates.io hold a newer release of a crate the CLI pins exactly?
#
#   curl -fsS https://index.crates.io/ml/-k/ml-kem | scripts/crate-pin.sh ml-kem
#
# `ml-kem` is pinned with `=` because nobody has audited it, so a fix in it reaches yidam's
# connections only when the pin moves (#2700). `.github/workflows/crate-pins.yml` runs this
# weekly, and it exits 1 where the pin is behind or yanked.
#
# The index is read on stdin, one JSON object per line, so a test needs no network. A
# pre-release and a yanked version are not releases to move to.

set -euo pipefail

crate="${1:?usage: crate-pin.sh <crate> < index}"
manifest="$(dirname "$0")/../yidam/cli/Cargo.toml"

pin="$(sed -n "s/^$crate = { version = \"=\([^\"]*\)\".*/\1/p" "$manifest")"
if [ -z "$pin" ]; then
  echo "error: yidam/cli/Cargo.toml has no \`$crate = { version = \"=…\"\` line, so there is no exact pin to compare" >&2
  exit 2
fi

index="$(cat)"
state="$(jq -rs --arg pin "$pin" 'map(select(.vers == $pin)) | if . == [] then "absent" elif .[0].yanked then "yanked" else "listed" end' <<<"$index")"
newest="$(jq -rs 'map(select(.yanked | not) | .vers | select(test("^[0-9]+\\.[0-9]+\\.[0-9]+$"))) | max_by(split(".") | map(tonumber)) // ""' <<<"$index")"

if [ "$state" = absent ] || [ -z "$newest" ]; then
  echo "error: the index given does not list $crate $pin, so it is not $crate's or it is cut short" >&2
  exit 2
fi
if [ "$state" = yanked ]; then
  echo "error: $crate $pin, which yidam/cli/Cargo.toml pins, was yanked. The newest release is $newest." >&2
  exit 1
fi

behind="$(jq -rn --arg a "$pin" --arg b "$newest" '[$a, $b] | map(split(".") | map(tonumber)) | .[0] < .[1]')"
if [ "$behind" = true ]; then
  echo "error: yidam/cli/Cargo.toml pins $crate $pin and crates.io has $newest. Read what changed, then move the pin." >&2
  exit 1
fi
echo "$crate $pin is the newest release"
