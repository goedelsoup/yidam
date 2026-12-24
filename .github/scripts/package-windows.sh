#!/usr/bin/env bash
# Package a Windows `yidam.exe` as the two assets a release carries for it (#1673).
#
#   package-windows.sh <yidam.exe> <name> <version> <outdir>
#
# Writes `<name>.zip`, the counterpart of the other targets' tarball, and `<name>.mcpb`, the
# Claude Desktop bundle, each with a `.sha256`. `release.yml` runs it on a tag, and `ci.yml`'s
# `windows` job runs it on every pull request. That is why it is a script: a step inlined in
# the release workflow is first tried on a tag.
#
# No `zip` on a Windows runner, so 7-Zip writes the archives there. No `shasum -c` line
# prefix either: `--text` keeps `sha256sum` from marking the name with a `*`.
set -euo pipefail

if [ "$#" -ne 4 ]; then
  echo "usage: $0 <yidam.exe> <name> <version> <outdir>" >&2
  exit 2
fi
bin=$1 name=$2 version=$3
mkdir -p "$4"
out=$(cd "$4" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)
[ -s "$bin" ] || { echo "$0: no binary at $bin" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# archive <file> <dir>: the contents of <dir>, at the root of a zip.
archive() {
  rm -f "$1"
  if command -v zip >/dev/null 2>&1; then
    (cd "$2" && zip -qr "$1" .)
  else
    (cd "$2" && 7z a -tzip -bd -bso0 "$1" ./*)
  fi
  [ -s "$1" ] || { echo "$0: nothing was written to $1" >&2; exit 1; }
}

digest() {
  if command -v sha256sum >/dev/null 2>&1; then
    (cd "$out" && sha256sum --text "$1" > "$1.sha256")
  else
    (cd "$out" && shasum -a 256 "$1" > "$1.sha256")
  fi
}

mkdir -p "$work/zip/$name"
cp "$bin" "$work/zip/$name/yidam.exe"
cp "$root/LICENSE" "$work/zip/$name/"
archive "$out/$name.zip" "$work/zip"

# The manifest names `server/yidam`, and Claude Desktop adds `.exe` on Windows.
mkdir -p "$work/mcpb/server"
cp "$bin" "$work/mcpb/server/yidam.exe"
cp "$root/LICENSE" "$work/mcpb/"
sh "$root/render-manifest.sh" "$version" win32 > "$work/mcpb/manifest.json"
archive "$out/$name.mcpb" "$work/mcpb"

digest "$name.zip"
digest "$name.mcpb"
