#!/bin/sh
# Regenerate derived.bundle: a repository derived from yidam at cli/v0.15.0, as bootstrap
# left it there, with one dated read in its catalog. The upgrade journey
# (tests/suite/upgrade_journey.rs) starts from a clone of it.
#
#   yidam/cli/tests/fixtures/upgrade-from-v0.15.0/recipe.sh <yidam binary built from the tag>
#
# Build the binary from the tag's own source, so nothing is downloaded:
#
#   git archive cli/v0.15.0 | tar -x -C "$src"
#   cargo build --release --locked --manifest-path "$src/yidam/cli/Cargo.toml"
#
# The recipe stands in for the bootstrap dialogue the way `Derived::build` in the tag's
# derived_repo_smoke.rs does: the tag's MAPPING, with no domain library chosen and
# single-elector governance; the provenance pin; a genesis commit; the step 8.5 `yidam regen`
# and its commit. That step is the one place the tag's binary is needed, which is why the
# binary is an argument here and not something the journey runs. The last commit adds a
# catalog entry whose prose dates a read by the genesis commit, which is what
# `yidam migrate pins` read until cli/v0.39.0, and the `regen:` commit the tag's gate asks for after it. The
# recipe ends by running the tag's `regen --check`, so the bundle is clean at its release.
#
# Every date, name and setting is fixed, so the commits come out the same on any machine.
# The commit id of `main` names every byte of every file, so that id, recorded in
# provenance.toml as `head`, is the byte-for-byte check. The bundle file itself also comes
# out byte for byte the same under one git version (one pack thread). Under another, its
# pack bytes may differ while the objects in it do not.
#
# Override TAG to build the same recipe at another release. The journey's second deliberate
# break did that with cli/v0.16.0.
set -eu

TAG="${TAG:-cli/v0.15.0}"
bin="${1:?usage: recipe.sh <yidam binary built from $TAG>}"
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
case "$bin" in /*) ;; *) bin="$PWD/$bin" ;; esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
src="$work/src"
repo="$work/repo"
mkdir -p "$src" "$repo"

# No user or system git configuration: a signing key, a hook path or a default branch name
# from this machine would change the commits.
GIT_CONFIG_GLOBAL=/dev/null
GIT_CONFIG_NOSYSTEM=1
GIT_AUTHOR_NAME=Bootstrap
GIT_AUTHOR_EMAIL=bootstrap@yidam.test
GIT_COMMITTER_NAME=Bootstrap
GIT_COMMITTER_EMAIL=bootstrap@yidam.test
TZ=UTC
export GIT_CONFIG_GLOBAL GIT_CONFIG_NOSYSTEM GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL \
  GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL TZ

at() {
  GIT_AUTHOR_DATE="$1"
  GIT_COMMITTER_DATE="$1"
  export GIT_AUTHOR_DATE GIT_COMMITTER_DATE
}

# The tracked tree at the tag. `git archive` is what `ls-files` held there.
git -C "$root" archive "$TAG" | tar -x -C "$src"
pin=$(git -C "$root" rev-list -n 1 "$TAG")
committed=$(git -C "$root" log -1 --format=%as "$TAG")
template=$(git -C "$root" describe --tags --exact-match --match 'v[0-9]*' "$pin" 2>/dev/null || echo untagged)

# ── the tag's MAPPING, rows in its order ──────────────────────────────────────────────────
copy() { # copy <src path> <installed path>; a missing source installs nothing
  [ -e "$src/$1" ] || return 0
  mkdir -p "$(dirname "$repo/$2")"
  cp -R "$src/$1" "$repo/$2"
}
copy yidam/prelude .yidam/.vendor/prelude
rm -rf "$repo/.yidam/.vendor/prelude/domains" # no step 5 calculator named one
copy sadhana/root/README.md README.md
copy sadhana/root/AGENTS.md AGENTS.md
copy sadhana/root/CLAUDE.md .claude/CLAUDE.md
copy sadhana/root/mise.toml mise.toml
copy sadhana/root/gitattributes .gitattributes
copy sadhana/root/gitignore .gitignore
copy sadhana/root/PRACTICE.md PRACTICE.md
copy sadhana/github/workflows .github/workflows
# sadhana/sangha: collective governance only, and this is single-elector.
for d in catalog corpus skills; do copy "sadhana/$d" ".yidam/$d"; done
for d in crates web agents packages docs; do copy "sadhana/$d" "$d"; done
copy LICENSE LICENSE
copy mise.yidam.toml mise.yidam.toml
mkdir -p "$repo/.yidam/decisions"

# The provenance pin, in the form the tag's `yidam-vendor-update` writes it.
cat > "$repo/.yidam.toml" <<EOF
[yidam]
origin    = "git@github.com:goedelsoup/yidam.git"
commit    = "$pin"
template  = "$template"
committed = "$committed"
EOF

# The binary the repository pins. Ignored by the scaffold's .gitignore, so not in the bundle.
mkdir -p "$repo/.yidam/bin"
cp "$bin" "$repo/.yidam/bin/yidam"

g() { git -C "$repo" "$@"; }
g init -q -b main
g add -A
at "2026-09-26T09:00:00+00:00"
g commit -q -m "genesis: a derived repository at $TAG, empty of domain"

# Step 8.5.
(cd "$repo" && PATH="$repo/.yidam/bin:$PATH" ./.yidam/bin/yidam regen > /dev/null)
g add -A
at "2026-09-26T09:05:00+00:00"
g commit -q -m "regen: REGEN blocks populated on the first run of the gate"

# One dated read, the way catalog prose recorded a read before `commit` existed.
genesis=$(g rev-list --max-parents=0 HEAD)
short=$(printf '%.8s' "$genesis")
cat > "$repo/.yidam/catalog/practice-notes.md" <<EOF
---
name: practice-notes
description: This repository's own practice document, read as a source for how it works.
type: other
obtained: true
location:
  - kind: file
    value: PRACTICE.md
    description: The practice document as genesis wrote it.
---

# Practice notes

PRACTICE.md was read at commit $short, before any domain was written.
EOF
g add -A
at "2026-09-27T09:00:00+00:00"
g commit -q -m "source: the practice document, read at genesis"

# The entry moves three blocks, and the tag's gate wants them refreshed in a `regen:` commit.
(cd "$repo" && PATH="$repo/.yidam/bin:$PATH" ./.yidam/bin/yidam regen > /dev/null)
g add -A
at "2026-09-27T09:05:00+00:00"
g commit -q -m "regen: the catalog entry's blocks"
(cd "$repo" && ./.yidam/bin/yidam regen --check > /dev/null)

out="$here/derived.bundle"
g -c pack.threads=1 bundle create -q "$out" main
echo "tag       $TAG ($pin)"
echo "head      $(g rev-parse main)"
echo "genesis   $genesis"
echo "bundle    $out"
