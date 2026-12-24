#!/usr/bin/env bash
# Run `tests/suite/receipt_compat.rs` against the released CLI it is about (#475, amended 2026-09-30).
#
# The claims under test are about the last release that wrote the previous receipt format: that
# this tree re-records its receipts once, and that it reruns a receipt this tree writes. Those are
# claims about a binary this tree cannot build, so `released-cli.sh` fetches it: a tag or a bare
# version, checked against that release's own SHA256SUMS before anything in it is run.
#
# The version is pinned in mise.toml rather than read as "the latest `cli/v*`": once the release
# that writes format 3 is out, the latest would be it, and the test would be comparing this tree
# with itself. 0.31.0 is the last release that writes format 2 (#991). Move the pin to the last release that wrote the previous format when FORMAT_VERSION
# next moves.
set -euo pipefail

version="${YIDAM_PREVIOUS_VERSION:?set by the receipt-compat task in mise.toml}"
# Assigned before it is used, so a failed download stops here under `set -e`.
previous="$(scripts/released-cli.sh "$version")"

YIDAM_PREVIOUS_BIN="$previous" \
  cargo test --manifest-path yidam/cli/Cargo.toml --locked --test suite receipt_compat:: -- --ignored
