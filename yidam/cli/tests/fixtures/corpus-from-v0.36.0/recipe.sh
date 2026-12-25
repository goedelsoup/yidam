#!/bin/sh
# Write a small corpus with the released `yidam` this directory is named for, and record what
# that release's gates said of it. tests/suite/kept_corpus.rs loads it with every later build.
#
#   yidam/cli/tests/fixtures/corpus-from-v0.36.0/recipe.sh <the release's .tar.gz>
#
# The archive comes from the project's own releases page, with its `.sha256` beside it:
#
#   gh release download cli/v0.36.0 --repo goedelsoup/yidam --dir "$new_empty_dir" \
#     --pattern 'yidam-0.36.0-aarch64-apple-darwin.tar.gz*'
#
# Any host's archive will do. The recipe checks the digest before it runs anything, and refuses
# a binary whose version is not this directory's. It needs git, jq and a POSIX shell.
#
# To keep a corpus of another release, copy this file alone into `corpus-from-v<release>/` and
# run it with that release's archive. The release is read from the directory's name. The recipe
# writes the other three files, and the test finds the directory by itself.
#
# What the release wrote, and what stands in for a person:
#
# - `yidam init --example streamflow` writes and commits the nodes, edges, classes, catalog,
#   decisions and capabilities.
# - The heredocs below are the author's hand. They add faults on purpose, so that the recorded
#   findings cover every severity and both sides of the baseline.
# - `yidam lint --bless` writes the baseline, over the first faults.
# - `yidam propose` and `propose accept` write the finding record, for the fault that came later.
# - `yidam run` writes two computed files and their receipts, and commits them.
#
# Every date and name is fixed, so the commits come out the same on any machine. The commit id
# of `main`, recorded in provenance.toml as `head`, is the byte-for-byte check on the corpus.
set -eu

archive="${1:?usage: recipe.sh <yidam-VERSION-TARGET.tar.gz, with its .sha256 beside it>}"
here=$(cd "$(dirname "$0")" && pwd)
root=$(git -C "$here" rev-parse --show-toplevel)
version=$(basename "$here" | sed -n 's/^corpus-from-v//p')
[ -n "$version" ] || { echo "recipe: $here is not named corpus-from-v<release>" >&2; exit 1; }
tag="cli/v$version"
commit=$(git -C "$root" rev-parse "$tag^{commit}")
committed=$(git -C "$root" log -1 --format=%as "$commit")
# The template had its own `v*` tags, and a pin a `template` field, up to cli/v0.36.0. A later
# release's pin has no such line, so ask the task that release shipped whether it writes one.
template=
if git -C "$root" show "$commit:mise.yidam.toml" | grep '^template  = ' > /dev/null; then
  template=$(git -C "$root" describe --tags --exact-match --match 'v[0-9]*' "$commit")
fi

# ── the released binary, checked before it runs ───────────────────────────────────────────
asset=$(basename "$archive")
want=$(awk '{ print $1; exit }' "$archive.sha256")
if command -v sha256sum > /dev/null; then sum=sha256sum; else sum="shasum -a 256"; fi
got=$($sum "$archive" | awk '{ print $1 }')
[ "$got" = "$want" ] || { echo "recipe: $asset is $got, its .sha256 says $want" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -xzf "$archive" -C "$work"
bin="$work/${asset%.tar.gz}/yidam"
said=$("$bin" --version | head -1)
case "$said" in
  "yidam $version "*) ;;
  *) echo "recipe: $asset holds \"$said\", and this directory is $tag" >&2; exit 1 ;;
esac
built=$(echo "$said" | sed -n 's/^yidam \([^ ]*\) (\([^)]*\)).*/\1 (\2)/p')

repo="$work/repo"
mkdir -p "$repo"
cd "$repo"

# No user or system git configuration, and nothing of this shell's that yidam reads: either
# would change the commits.
for name in $(env | sed -n 's/^\(YIDAM_[A-Z0-9_]*\)=.*/\1/p'); do unset "$name"; done
GIT_CONFIG_GLOBAL=/dev/null
GIT_CONFIG_NOSYSTEM=1
GIT_AUTHOR_NAME=Keeper
GIT_AUTHOR_EMAIL=keeper@yidam.test
GIT_COMMITTER_NAME=Keeper
GIT_COMMITTER_EMAIL=keeper@yidam.test
TZ=UTC
export GIT_CONFIG_GLOBAL GIT_CONFIG_NOSYSTEM GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL \
  GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL TZ

at() {
  GIT_AUTHOR_DATE="${committed}T$1+00:00"
  GIT_COMMITTER_DATE="$GIT_AUTHOR_DATE"
  export GIT_AUTHOR_DATE GIT_COMMITTER_DATE
}
commit() {
  git add -A
  git commit -q -m "$1"
}

# ── the corpus ────────────────────────────────────────────────────────────────────────────
git init -q -b main
at 09:00:00
"$bin" init --example streamflow > /dev/null

# The pin, in the form this release's `yidam-vendor-update` writes it, and a config file: the
# two that a reader checks strictly. An empty `template` is a line this release does not write.
sed '/^template  = ""$/d' > .yidam.toml <<END
[yidam]
origin    = "git@github.com:goedelsoup/yidam.git"
commit    = "$commit"
template  = "$template"
committed = "$committed"
release   = "$tag"
cli       = "$built"
END
cat > .yidam/config.toml <<'END'
[corpus]
mode = "authored"
END
at 09:05:00
commit "scaffold: the pin and the config"

# The first faults: a node with no links that is `[verified]` and cites nothing, a property the
# class never declared, and a source nobody cites.
cat > .yidam/corpus/concept/rating-curve.yml <<'END'
class: concept
label: Rating curve
description: |
  The relation that turns a stage reading into a discharge at one gage. [verified]
properties:
  claim_tag: verified
END
cat > .yidam/corpus/reach/upper-valley.yml <<'END'
class: reach
label: Upper valley reach
description: |
  The segment below the valley gage, where tributaries dilute the operating signal. [inference]
properties:
  length_km: 31
  regulated: "partly"
  claim_tag: inference
  gradient: 0.002
links:
  - target: ../reach.ont.yml
    relationship: instance-of
  - target: ./lower-canyon.yml
    relationship: downstream-of
END
cat > .yidam/catalog/rating-manual.md <<'END'
---
name: rating-manual
description: An illustrative manual on rating curves, registered and not yet cited.
type: other
obtained: true
location:
  - kind: url
    value: https://example.org/rating-manual
    description: Illustrative. There is no such document.
---

# Rating manual

Registered so that this corpus holds a source no node cites.
END
at 09:10:00
commit "establish: a rating curve and the upper valley reach"

"$bin" lint --bless > /dev/null
at 09:15:00
commit "refresh: the lint baseline"

# The later fault, which the baseline does not hold: a reach measured by a gage nobody wrote.
cat > .yidam/corpus/reach/headwater.yml <<'END'
class: reach
label: Headwater reach
description: |
  The segment above the impoundment, where discharge still follows the catchment. [inference]
properties:
  length_km: 12
  regulated: "no"
  claim_tag: inference
links:
  - target: ../reach.ont.yml
    relationship: instance-of
  - target: ../gage/headwater-weir.yml
    relationship: measured-by
END
at 09:20:00
commit "establish: the headwater reach"

at 09:25:00
"$bin" propose > /dev/null
drafts=$(git for-each-ref --format='%(refname:short)' refs/heads/propose)
# shellcheck disable=SC2046 # one argument per commit
"$bin" propose accept $(git rev-list --reverse "main..$drafts") > /dev/null
git branch -q -D "$drafts"

at 09:30:00
"$bin" run disclosure-envelope > /dev/null
git reset -q --hard

# ── what this release says of it ──────────────────────────────────────────────────────────
# Both exit 1: the later fault is not in the baseline, and `graph-check` has none.
"$bin" lint --format json > "$work/lint.json" || true
"$bin" graph-check --format json > "$work/graph.json" || true

# `graph-check` reports no check id and no severity. Each node it names fails the gate, so it is
# recorded as one `error` per node.
jq -n -r --arg tag "$tag" --slurpfile lint "$work/lint.json" --slurpfile graph "$work/graph.json" '
  [ ($lint[0].checks[] | .id as $check | .violations[]
      | {command: "lint", check: $check, node, severity, in_baseline}),
    ($graph[0].nodes_with_issues[]
      | {command: "graph-check", check: "graph-check", node, severity: "error", in_baseline: false})
  ] | sort_by(.command, .check, .node)
  | "{\n  \"release\": \($tag | tojson),\n  \"findings\": [\n    "
    + (map(tojson) | join(",\n    ")) + "\n  ]\n}"
' > "$here/findings.json"

git -c pack.threads=1 bundle create -q "$here/corpus.bundle" main
head=$(git rev-parse main)

cat > "$here/provenance.toml" <<END
# Where corpus.bundle and findings.json came from. Written by recipe.sh beside it, which
# regenerates all three. tests/suite/kept_corpus.rs refuses a bundle whose \`main\` is not \`head\`.

# The release that wrote the corpus, and the commit it was built from.
tag = "$tag"
commit = "$commit"

# The release asset the binary came out of, its SHA-256, which matched the \`.sha256\` published
# beside it, and what the binary says it is. Another host's asset has another digest and writes
# the same \`head\`.
asset = "$asset"
sha256 = "$got"
binary = "yidam $built"

# \`main\` in the bundle. A commit id names every byte of every file under it, so the same id from
# a rerun of the recipe is the byte-for-byte check.
head = "$head"
END

echo "tag       $tag ($commit)"
echo "asset     $asset ($got)"
echo "head      $head"
echo "findings  $(jq '.findings | length' "$here/findings.json")"
