#!/usr/bin/env bash
# Fetch a released `yidam` for this host and print the path of the binary.
#
#   scripts/released-cli.sh <version>     0.35.0, v0.35.0 or cli/v0.35.0
#
# The host's tarball from the `cli/v<version>` release, checked against that release's own
# SHA256SUMS before anything in it is run, and kept under the CLI's target directory so a second
# call downloads nothing. Only the path goes to stdout. Three callers need a binary this tree
# cannot build: `receipt-compat.sh`, `record-compat.sh` and `fleet-check.py`.
set -euo pipefail

version="${1:?usage: scripts/released-cli.sh <version>}"
version="${version#cli/}"
version="${version#v}"

cd "$(dirname "$0")/.."

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  *)
    echo "released-cli: no ${version} release asset for $(uname -s)-$(uname -m)" >&2
    exit 1
    ;;
esac

dir="yidam/cli/target/released-cli/${version}"
name="yidam-${version}-${target}"
base="https://github.com/rigpai/yidam/releases/download/cli%2Fv${version}"
mkdir -p "$dir"

if [ ! -x "$dir/$name/yidam" ]; then
  curl -fsSL --retry 3 -o "$dir/$name.tar.gz" "$base/$name.tar.gz"
  curl -fsSL --retry 3 -o "$dir/SHA256SUMS" "$base/SHA256SUMS"
  want="$(awk -v f="$name.tar.gz" '$2 == f { print $1 }' "$dir/SHA256SUMS")"
  if [ -z "$want" ]; then
    echo "released-cli: $name.tar.gz is not in the release's SHA256SUMS" >&2
    exit 1
  fi
  if command -v sha256sum >/dev/null; then
    got="$(sha256sum "$dir/$name.tar.gz" | awk '{ print $1 }')"
  else
    got="$(shasum -a 256 "$dir/$name.tar.gz" | awk '{ print $1 }')"
  fi
  if [ "$got" != "$want" ]; then
    echo "released-cli: $name.tar.gz is $got, the release says $want" >&2
    exit 1
  fi
  tar -xzf "$dir/$name.tar.gz" -C "$dir"
fi

echo "$PWD/$dir/$name/yidam"
