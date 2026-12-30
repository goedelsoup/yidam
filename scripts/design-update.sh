#!/usr/bin/env bash
# Replace this repository's copy of the design system with a release of rigpai/design.
#
#   scripts/design-update.sh <version>     0.1.0 or v0.1.0
#
# `yidam/design/` is a copy. Its source is https://github.com/rigpai/design, and a change is made
# there, released, and brought here by this script (#3295). It checks the release's yidam bundle
# against the release's own SHA256SUMS, then replaces `yidam/design/` whole, so that a file dropped
# upstream goes away here too. The bundle also carries the docs and VS Code icons, which live
# outside that directory.
#
# `yidam/design.lock` records the version and a checksum of every copied file.
# `yidam/cli/tests/gates/design_lock.rs` holds the copy to it, so a hand edit fails CI. The lock
# sits beside `yidam/design/` and not in it, so that the crate does not package it.
#
# A person runs this and commits the result. No build and no CI job runs it.
set -euo pipefail

version="${1:?usage: scripts/design-update.sh <version>}"
version="${version#v}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "design-update: '$version' is not a version such as 0.1.0" >&2
  exit 2
fi

cd "$(dirname "$0")/.."

design=yidam/design
lock=yidam/design.lock
archive="yidam-v${version}.tar.gz"
base="https://github.com/rigpai/design/releases/download/v${version}"

sums() {
  if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

curl -fsSL --retry 3 -o "$tmp/$archive" "$base/$archive"
curl -fsSL --retry 3 -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"
want="$(awk -v f="$archive" '$2 == f { print $1 }' "$tmp/SHA256SUMS")"
if [ -z "$want" ]; then
  echo "design-update: $archive is not in the release's SHA256SUMS" >&2
  exit 1
fi
got="$(sums "$tmp/$archive" | awk '{ print $1 }')"
if [ "$got" != "$want" ]; then
  echo "design-update: $archive is $got, the release says $want" >&2
  exit 1
fi
tar -xzf "$tmp/$archive" -C "$tmp"
bundle="$tmp/yidam"

# Everything is read and placed before anything here changes, so a bundle this script does not
# understand leaves the tree as it was.
if [ ! -f "$bundle/design/tokens.css" ]; then
  echo "design-update: $archive has no design/tokens.css" >&2
  exit 1
fi
: >"$tmp/icons"
while IFS= read -r icon; do
  case "$icon" in
    docs/favicon.svg) to="yidam/web/docs/public/favicon.svg" ;;
    docs/logo-mark*.svg) to="yidam/web/docs/src/assets/${icon#docs/}" ;;
    vscode/*) to="yidam/editors/vscode/resources/${icon#vscode/}" ;;
    *)
      echo "design-update: $archive has icons/$icon, and this script does not know where it goes" >&2
      exit 1
      ;;
  esac
  printf '%s\t%s\n' "$icon" "$to" >>"$tmp/icons"
done < <(cd "$bundle/icons" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)
if [ ! -s "$tmp/icons" ]; then
  echo "design-update: $archive has no icons" >&2
  exit 1
fi

# The icons the last copy placed. Their directories hold other files, so they go one by one.
if [ -f "$lock" ]; then
  awk -v d="$design/" '/^[0-9a-f]+  / && index($2, d) != 1 { print $2 }' "$lock" |
    while IFS= read -r old; do rm -f "$old"; done
fi
rm -rf "$design"
cp -R "$bundle/design" "$design"
while IFS=$'\t' read -r icon to; do
  mkdir -p "$(dirname "$to")"
  cp "$bundle/icons/$icon" "$to"
done <"$tmp/icons"

{
  echo "# The files copied from https://github.com/rigpai/design. Written by"
  echo "# \`mise run design-update <version>\`. Do not edit it, or a file it names."
  echo "version $version"
  { find "$design" -type f && cut -f 2 "$tmp/icons"; } | LC_ALL=C sort |
    while IFS= read -r file; do sums "$file"; done
} >"$tmp/lock"
mv "$tmp/lock" "$lock"

echo "design-update: rigpai/design v$version, $(grep -c '^[0-9a-f]*  ' "$lock") files. Read the diff, then commit it."
