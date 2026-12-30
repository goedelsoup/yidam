#!/usr/bin/env bash
# File the staged upgrade notes under the tag being cut.
#
#   scripts/file-upgrade-notes.sh <tag>
#   mise run file-upgrade-notes cli/v0.17.0
#
# A note is written as its own file under `.changes/upgrading/`, one `### ` note per file, while
# the version it ships in is still unknown. This moves every one of them into
# `docs/upgrading.md` under `## <tag>` and deletes the files, staging both. The commit is left to
# the person cutting the release, and `release.sh` refuses the tag while any note is unfiled.
# An `sdk/rust` tag is not refused and is not filed under: its notes go out with the next `cli` tag.
#
# Why files and not a section of the document: every pull request that wrote a note used to
# insert it at the same line — the top of `## Unreleased` — and two insertions at one line are a
# merge conflict. Separate files cannot collide. It also takes the choice of heading away from
# the author, which is how three notes came to be filed under a tag that had already shipped
# (#772).
#
# Order is newest first, by the issue number each file name starts with. Filing into a section
# that already exists — a note merged after the first filing but before the tag — puts the new
# notes at the top of it.
#
# Then `scripts/trim-upgrade-notes.py` moves the releases that are no longer among the newest to
# the pages for their ranges, so the document does not grow with every release (#2784).
#
# Every problem is reported before anything is written, so a refusal leaves the tree untouched.

set -euo pipefail

TAG="${1:-}"
if [ -z "$TAG" ] || [ "$#" -ne 1 ]; then
  printf 'usage: scripts/file-upgrade-notes.sh <tag>   (e.g. cli/v0.17.0)\n' >&2
  exit 2
fi

cd "$(git rev-parse --show-toplevel)"

DOC="docs/upgrading.md"
DIR=".changes/upgrading"
# The line new sections go under. A marker rather than "before the first `## `", because the
# document opens with `## ` sections of its own that are not releases.
ANCHOR='<!-- file-upgrade-notes: new release sections go below this line -->'

problems=()

case "$TAG" in
  *v[0-9]*.[0-9]*.[0-9]*) ;;
  *) problems+=("'$TAG' does not name a release tag (expected something like cli/v0.17.0)") ;;
esac

[ -f "$DOC" ] || problems+=("$DOC is missing")
if [ -f "$DOC" ] && ! grep -qxF "$ANCHOR" "$DOC"; then
  problems+=("$DOC has no line reading: $ANCHOR")
fi

# What finds a heading, and what `release.yml` finds the filed section with.
READ="scripts/upgrade_sections.py"
# The trim is asked first, while nothing is written yet.
TRIM="scripts/trim-upgrade-notes.py"
while IFS= read -r line; do
  [ -n "$line" ] && problems+=("${line#refused: }")
done < <(python3 "$TRIM" --check --filed "$TAG" 2>&1 || printf 'refused: %s --check failed\n' "$TRIM")

notes=()
if [ -d "$DIR" ]; then
  while IFS= read -r name; do
    [ -n "$name" ] && notes+=("$name")
  done < <(find "$DIR" -maxdepth 1 -type f -name '*.md' ! -name README.md -exec basename {} \; \
             | sort -t- -k1,1nr -k2)
fi

for name in ${notes[@]+"${notes[@]}"}; do
  file="$DIR/$name"
  if ! [[ "$name" =~ ^[0-9]+-[a-z0-9-]+\.md$ ]]; then
    problems+=("$file: the name must be <issue>-<slug>.md; the issue number orders the notes")
  fi
  first=$(awk 'NF { print; exit }' "$file")
  if [[ "$first" != "### "* ]]; then
    problems+=("$file: the first line must be the note's '### ' heading")
  fi
  # A `#` or `##` heading would end the release section early: release.yml reads up to the next
  # `## `, so everything after it would reach no release.
  # A `## ` line in a code fence is an example, and every reader takes it as one (#3079). A fence
  # that is never closed would take in the releases below the note, so it is refused.
  if ! headings=$(python3 "$READ" --headings "$file" 2>&1); then
    problems+=("${headings#refused: }")
    continue
  fi
  outer=$(awk -F '\t' '$2 ~ /^##? / { print $1; exit }' <<< "$headings")
  if [ -n "$outer" ]; then
    problems+=("$file:$outer: a '#' or '##' heading would split the release section")
  fi
done

if [ "${#problems[@]}" -gt 0 ]; then
  printf 'refused: %s\n' "${problems[@]}" >&2
  exit 1
fi

if [ "${#notes[@]}" -eq 0 ]; then
  printf 'nothing to file: %s holds no notes\n' "$DIR" >&2
  exit 0
fi

block=$(mktemp)
trap 'rm -f "$block" "$block.doc"' EXIT
for name in "${notes[@]}"; do
  printf '\n' >> "$block"
  # Trailing blank lines dropped, so the spacing between notes is this loop's and not the files'.
  awk '{ lines[NR] = $0 } NF { last = NR } END { for (i = 1; i <= last; i++) print lines[i] }' \
    "$DIR/$name" >> "$block"
done

heading="## $TAG"
# By the line it is on, because a note may show the same heading in an example.
at=$(python3 "$READ" --headings "$DOC" \
  | awk -F '\t' -v heading="$heading" '$2 == heading && !at { at = $1 } END { print at }')
if [ -n "$at" ]; then
  # Into the existing section, above what is already filed there.
  awk -v at="$at" -v block="$block" '
    { print }
    NR == at { while ((getline line < block) > 0) print line }
  ' "$DOC" > "$block.doc"
else
  awk -v anchor="$ANCHOR" -v heading="$heading" -v block="$block" '
    { print }
    $0 == anchor { print ""; print heading; while ((getline line < block) > 0) print line }
  ' "$DOC" > "$block.doc"
fi
cat "$block.doc" > "$DOC"

for name in "${notes[@]}"; do
  rm -f "$DIR/$name"
done
git add -A -- "$DOC" "$DIR"
python3 "$TRIM" --filed "$TAG"

printf 'filed %d note(s) under %s in %s; review and commit it before cutting the tag\n' \
  "${#notes[@]}" "$heading" "$DOC" >&2
