#!/usr/bin/env bash
# Cut a release tag for one layer, in the order the layers actually require.
#
#   ./release.sh <layer> <version> [--dry-run] [--yes]
#   mise run release <layer> <version>
#
# Releasing this repository requires knowing several things that are true,
# documented, and nowhere near the shell about to run `git tag`:
#
#   - `sdk/rust/v*` must be published BEFORE `cli/v*`, or the CLI's publish
#     fails on a missing `yidam-core`. That was written at the top of
#     publish-crates.yml, by the person who then tagged them in the other order
#     seven hours later.
#   - Tag patterns differ per layer: `sdk/rust/v*` SDK, `cli/v*` CLI,
#     `bootstrap/v*` protocol, `editor/v*` extension, `edit/v*` the web
#     editor. The template has none: it ships in the CLI's release.
#     `editor/v*` and `edit/v*` are disjoint patterns, four characters apart;
#     `edit` is not an abbreviation of `editor` here.
#   - A workflow fires only if it EXISTS at the ref being pushed. Adding the
#     workflow after the tag produces a tag that triggers nothing, silently.
#
# Each of those was recorded. None was enforced. This does the ordering instead
# of describing it — VERSIONING.md still explains *why* the layers version
# independently, which is the part worth reading once rather than every time.
#
# It never pushes. Creating a tag is local and reversible; pushing one starts an
# irreversible publish, so that stays a thing a person types.

set -euo pipefail

cd "$(dirname "$0")"

DRY_RUN=0
ASSUME_YES=0
LAYER=""
VERSION=""

for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    --yes|-y)  ASSUME_YES=1 ;;
    -*)        printf 'unknown flag: %s\n' "$arg" >&2; exit 2 ;;
    *)         if [ -z "$LAYER" ]; then LAYER="$arg"; elif [ -z "$VERSION" ]; then VERSION="$arg"; fi ;;
  esac
done

usage() {
  cat >&2 <<'USAGE'
usage: ./release.sh <layer> <version> [--dry-run] [--yes]

layers:
  sdk/rust    tag sdk/rust/v<version>     — publishes yidam-core to crates.io
  cli         tag cli/v<version>          — binaries, tap, and yidam to crates.io;
                                            a prelude change takes this one too
  bootstrap   tag bootstrap/v<version>    — protocol version; no workflow
  editor      tag editor/v<version>       — the VS Code extension
  edit        tag edit/v<version>         — @goedelsoup/yidam-edit on npm

Order: sdk/rust before cli, always. The CLI depends on yidam-core by
{ path, version } and cannot publish until crates.io holds a matching one.
USAGE
}

# ── every refusal is named ───────────────────────────────────────────────────
#
# A dry run reports ALL of them rather than stopping at the first, because the
# thing being checked is a state with several independent ways of being wrong,
# and finding them one release attempt at a time is the habit this replaces.
REFUSALS=0
refuse() {
  REFUSALS=$((REFUSALS + 1))
  printf 'refused: %s: %s\n' "$1" "$2" >&2
}

[ -n "$LAYER" ] && [ -n "$VERSION" ] || { usage; exit 2; }

# ── what does this layer tag, and what serves that tag? ──────────────────────
#
# MANIFEST is the file whose declared version must equal the requested one.
# WORKFLOWS is what must exist at HEAD for the tag to do anything at all.
case "$LAYER" in
  template)
    # The `v*` series ended at v0.26.0 (#2593). Its tags stay, and none follows them.
    refuse template-series-ended "the template has no tag of its own; a prelude change is a cli release. See VERSIONING.md, Layer 1"
    exit 1 ;;
  sdk/rust)
    TAG="sdk/rust/v$VERSION";      MANIFEST="yidam/sdks/rust/Cargo.toml";       WORKFLOWS=".github/workflows/publish-crates.yml" ;;
  cli)
    # tap.yml as well as release.yml: release.yml *calls* it by path, and a local
    # `uses:` resolves at the caller's ref — so a tag carrying release.yml without
    # tap.yml fires a release whose tap job cannot start. The other three the same way.
    TAG="cli/v$VERSION";           MANIFEST="yidam/cli/Cargo.toml";                     WORKFLOWS=".github/workflows/release.yml .github/workflows/tap.yml .github/workflows/cluster-image.yml .github/workflows/publish-crates.yml .github/workflows/install-channels.yml" ;;
  bootstrap)
    TAG="bootstrap/v$VERSION";     MANIFEST="yidam/tests/harness/yidam-harness/src/lib.rs"; WORKFLOWS="" ;;
  editor)
    TAG="editor/v$VERSION";        MANIFEST="yidam/editors/vscode/package.json";        WORKFLOWS=".github/workflows/editor.yml" ;;
  edit)
    # The web editor, published to npm and nowhere else. Its own layer argument
    # rather than a flag on `editor`, because the two artifacts carry separate
    # versions and a shared entrance is a shared cadence by accident.
    TAG="edit/v$VERSION";          MANIFEST="yidam/editors/web/package.json";           WORKFLOWS=".github/workflows/edit.yml" ;;
  *)
    refuse unknown-layer "'$LAYER' is not a layer; see VERSIONING.md"
    usage
    exit 1 ;;
esac

case "$VERSION" in
  [0-9]*.[0-9]*.[0-9]*) ;;
  *) refuse bad-version "'$VERSION' is not major.minor.patch" ;;
esac

# ── the declared version must be the requested one ───────────────────────────
declared=""
if [ ! -f "$MANIFEST" ]; then
  refuse missing-manifest "$MANIFEST does not exist"
else
  case "$MANIFEST" in
    *.toml) declared=$(sed -n 's/^version = "\(.*\)"/\1/p' "$MANIFEST" | head -1) ;;
    *.json) declared=$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' "$MANIFEST" | head -1) ;;
    *.rs)   declared=$(sed -n 's/.*PROTOCOL_VERSION: &str = "\([^"]*\)".*/\1/p' "$MANIFEST" | head -1) ;;
  esac
  if [ "$declared" != "$VERSION" ]; then
    refuse version-mismatch "$MANIFEST declares '$declared', you asked for '$VERSION'"
  fi
fi

# ── the registry description must name the same version ─────────────────────
#
# `server.json` is what the MCP registry is told about `yidam serve --mcp`, and the cli
# tag publishes it (publish-crates.yml, job `registry`). Its version is not read from the
# manifest at publish time, so a release cut with it behind announces the previous version.
# `server_json.rs` fails the same disagreement on every pull request; this is the copy
# that stands in front of the tag.
if [ "$LAYER" = "cli" ] && [ -f server.json ]; then
  listed=$(sed -n 's/^  "version": *"\([^"]*\)".*/\1/p' server.json | head -1)
  if [ "$listed" != "$VERSION" ]; then
    refuse server-json-version "server.json declares '$listed', you asked for '$VERSION'; the MCP registry would be told the old version"
  fi
fi

# ── an upgrade note still staged is one nobody filed ─────────────────────────
#
# `docs/upgrading.md` carries the sentence a version number cannot: your working
# setup will behave differently, and here is the repair. `release.yml` prepends
# that file's `## <tag>` section to the generated notes, so a note filed under the
# tag reaches the release and a note still staged in `.changes/upgrading/` does not.
#
# Both ways that can go wrong are silent. The note is dropped from the release
# being cut, or — if nobody notices — carried into the next one, describing a
# change that shipped a version ago. Neither shows up as a failure anywhere.
#
# So a staged note refuses the tag. The repair is `mise run file-upgrade-notes
# <tag>` and a commit. A release with nothing to say has nothing staged and is
# never asked about it.
#
# Read from HEAD for `WORKFLOWS`'s reason: the tag names a commit, and a note that
# is only in the working tree is a note the tagged ref does not carry.
#
# An `sdk/rust` tag is not asked (#3242). `publish-crates.yml` reads no upgrade note: only
# `release.yml` does, on a `cli/v*` tag. The crate can be released between two CLI releases,
# and the notes staged then are mostly the CLI's. Filing them under `sdk/rust/v<x>` to get
# past this would put them in a section no release prints. They stay staged, the crate's own
# note among them, and the next `cli` tag files and carries them all.
NOTES="docs/upgrading.md"
STAGED_NOTES=".changes/upgrading"
if [ "$LAYER" = "sdk/rust" ]; then
  :
elif git cat-file -e "HEAD:$NOTES" 2>/dev/null; then
  # Every `.md` under the directory except its README, which explains the directory.
  staged=$(git ls-tree --name-only "HEAD:$STAGED_NOTES" 2>/dev/null | grep '\.md$' | grep -vx 'README.md' || true)
  if [ -n "$staged" ]; then
    count=$(printf '%s\n' "$staged" | wc -l | tr -d ' ')
    refuse staged-upgrade-note "$count note(s) are staged in $STAGED_NOTES/; run 'mise run file-upgrade-notes $TAG' and commit so the release carries them"
  fi
else
  refuse missing-upgrade-notes "$NOTES is absent at HEAD; release.yml reads it for the notes it publishes"
fi

# ── a tag whose workflow does not exist yet fires nothing ────────────────────
#
# Checked against HEAD, not the working tree: the tag names a commit, and a
# workflow that is only staged is a workflow the tagged ref does not have.
for wf in $WORKFLOWS; do
  if ! git cat-file -e "HEAD:$wf" 2>/dev/null; then
    refuse no-workflow "$wf is not present at HEAD, so $TAG would trigger nothing"
  fi
done

# ── git state ────────────────────────────────────────────────────────────────
branch=$(git rev-parse --abbrev-ref HEAD)
if [ "$branch" != "main" ]; then
  refuse not-main "HEAD is on '$branch'; releases are cut from main"
fi
if [ -n "$(git status --porcelain)" ]; then
  refuse dirty-tree "the working tree has uncommitted changes"
fi
if git fetch --quiet origin main 2>/dev/null; then
  if [ "$(git rev-parse HEAD)" != "$(git rev-parse origin/main)" ]; then
    behind=$(git rev-list --count HEAD..origin/main)
    ahead=$(git rev-list --count origin/main..HEAD)
    refuse not-synced "HEAD is $ahead ahead / $behind behind origin/main; a tag on an unpushed commit names a commit nobody else has"
  fi
else
  printf 'note: could not reach origin; skipping the sync check.\n' >&2
fi
# `refs/tags/$TAG` and not `$TAG`. `git ls-remote`'s pattern matches a path SUFFIX, not a
# ref: asked for `v0.1.0` it returns `editor/v0.1.0` and `sdk/rust/v0.1.0`, so the first
# template release was refused as already existing against two tags belonging to other
# layers. The layers share one tag namespace and every place that resolves a tag in this
# repository has now asked a question meaning "this layer" in a form that answers for any of
# them — `releases/latest` in three callers, the nearest-tag `git describe` in the provenance
# pin, and this. The full ref path is the only spelling that means one tag.
if git rev-parse -q --verify "refs/tags/$TAG" >/dev/null; then
  refuse tag-exists "$TAG already exists locally"
elif git ls-remote --exit-code --tags origin "refs/tags/$TAG" >/dev/null 2>&1; then
  refuse tag-exists "$TAG already exists on origin"
fi

# ── the ordering, enforced rather than described ─────────────────────────────
#
# This is the precondition that failed. The CLI depends on yidam-core by
# { path, version }: cargo builds against the path here and packages the
# VERSION, so crates.io must already hold a matching yidam-core before `yidam`
# can be published at all. Asking crates.io is the only way to know — the
# manifest says what is required, never what exists.
if [ "$LAYER" = "cli" ] && [ -f yidam/cli/Cargo.toml ]; then
  core=$(sed -n 's/.*yidam-core = {.*version = "\([^"]*\)".*/\1/p' yidam/cli/Cargo.toml | head -1)
  if [ -z "$core" ]; then
    refuse core-version-unreadable "cannot tell which yidam-core version yidam/cli/Cargo.toml requires"
  elif ! command -v curl >/dev/null 2>&1; then
    refuse registry-unreachable "curl is not available, so the yidam-core precondition cannot be checked"
  else
    # The status code, not the body. `curl -f` collapses "this version does not
    # exist" and "crates.io is down" into the same empty string, and those two
    # want opposite responses: one means tag the SDK first, the other means try
    # again later. Guessing between them is how a precondition check becomes a
    # thing people learn to ignore.
    tmp=$(mktemp)
    code=$(curl -sS -m 20 -o "$tmp" -w '%{http_code}' \
             -H 'User-Agent: yidam-release' \
             "https://crates.io/api/v1/crates/yidam-core/$core" 2>/dev/null || echo 000)
    body=$(cat "$tmp"); rm -f "$tmp"
    case "$code" in
      200)
        case "$body" in
          *'"num":"'"$core"'"'*|*'"num": "'"$core"'"'*)
            printf 'yidam-core %s is on crates.io.\n' "$core" ;;
          *)
            refuse dependency-unpublished "crates.io answered for yidam-core $core without naming that version" ;;
        esac ;;
      404)
        refuse dependency-unpublished "yidam-core $core is not on crates.io — tag sdk/rust/v$core first, or the CLI's publish fails on a missing dependency" ;;
      *)
        refuse registry-unreachable "crates.io answered $code; cannot confirm yidam-core $core is published" ;;
    esac
  fi
fi

# ── the packaged build, which is a different build ───────────────────────────
#
# `cargo package` copies only what lives under the crate root. A path escaping it
# — `include_str!("../../../../prelude/…")` — resolves in the working tree and in
# every CI job, because the tree is right there, and is simply absent from the
# tarball. Nothing builds that tarball until `cargo publish` does, and that runs
# after the tag is pushed and the binaries are built.
#
# `cli/v0.3.0` was one command from that: five platform binaries, a GitHub
# release and a Homebrew formula all naming a version `cargo install` could not
# install. Found by running this by hand; it is here so the next one is not found
# that way.
#
# `--locked` because the release publishes locked, and `--allow-dirty` is refused
# by the dirty-tree check above rather than passed here.
if [ "$LAYER" = "cli" ] || [ "$LAYER" = "sdk/rust" ]; then
  if ! command -v cargo >/dev/null 2>&1; then
    refuse cargo-missing "cargo is not on PATH, so the packaged build cannot be verified"
  else
    printf 'verifying the packaged build (cargo publish --dry-run)...\n'
    if cargo publish --dry-run --manifest-path "$MANIFEST" --locked >/tmp/release-package-check.log 2>&1; then
      printf 'the packaged crate builds.\n'
    else
      refuse package-unbuildable "cargo publish --dry-run failed for $MANIFEST — the published crate would not build. See /tmp/release-package-check.log"
    fi
  fi
fi

# The npm equivalent, and the same argument one ecosystem over. `npm publish`
# packs only what lives under the package root, so a module imported from outside
# it resolves in the working tree and in every CI job and is absent from the
# tarball — the identical failure signature `packaging.rs` records twice for
# `cargo package`. `check-package.mjs` packs, installs the tarball's production
# dependencies into a directory outside this repository, and starts the server
# there; an import that only resolves from inside the tree fails at that start.
#
# It runs in `ci-editor-web` on every pull request as well. This is the second
# entrance, for the reason the cli branch above has one: a green CI run is not
# evidence about the tree being tagged, and the tag is the moment at which finding
# out is no longer free.
if [ "$LAYER" = "edit" ]; then
  if ! command -v npm >/dev/null 2>&1; then
    refuse npm-missing "npm is not on PATH, so the packed tarball cannot be verified"
  else
    printf 'verifying the packed tarball (npm pack, install, run)...\n'
    if (cd yidam/editors/web && npm run build && npm run package) >/tmp/release-pack-check.log 2>&1; then
      printf 'the packed tarball runs.\n'
    else
      refuse package-unbuildable "npm run package failed for yidam/editors/web — the published tarball would not run. See /tmp/release-pack-check.log"
    fi
  fi
fi

# ── a publishing credential, asked about before the tag rather than after ────
#
# `cli/v*` pushes a rendered formula to goedelsoup/homebrew-tap. That is a second
# repository, and it needs a PAT this repository's GITHUB_TOKEN cannot stand in
# for. When the PAT is missing the release publishes every other channel and goes
# red at the tap alone — which is loud, and loud at the one moment the situation
# cannot be fixed by pausing: the assets are out, the release notes say `brew
# install`, and the tap serves the previous version until a person acts. That is
# cli/v0.2.1 exactly (#246); "loud" and "fixed" are different states, and the tap
# is wrong in between.
#
# A missing credential is knowable before the tag, which is the whole argument
# for asking here. Secret VALUES are never readable — only whether the name
# exists, and only with admin on the repository. Being unable to ask is refused
# rather than assumed, for the same reason an unreachable crates.io is: a check
# that guesses when it cannot see is a check people learn to skip.
# One implementation, because the argument is one argument. Each caller passes its
# own refusal names so they stay greppable words in this file rather than strings
# this function assembles.
require_secret() {
  local secret=$1 missing=$2 unknown=$3 remedy=$4
  if ! command -v gh >/dev/null 2>&1; then
    refuse "$unknown" "gh is not installed, so whether $secret exists cannot be checked"
    return
  fi
  # `-i` prints the status line even when the request fails, which is what
  # separates "the secret is not there" from "you cannot see whether it is".
  local resp status
  resp=$(gh api -i "repos/{owner}/{repo}/actions/secrets/$secret" 2>&1 || true)
  # One awk rather than `sed | head`: `set -o pipefail` is on, and a reader that
  # exits early on a producer still writing is a way for this check to abort the
  # script over its own plumbing.
  status=$(printf '%s\n' "$resp" | awk '/^HTTP\// { print $2; exit }')
  case "$status" in
    200)
      printf '%s is set.\n' "$secret" ;;
    404)
      refuse "$missing" "$secret is not set on this repository, so $remedy" ;;
    401|403)
      refuse "$unknown" "GitHub answered $status; listing a repository's secrets needs admin, so whether $secret exists cannot be confirmed" ;;
    *)
      refuse "$unknown" "could not ask GitHub whether $secret exists${status:+ (HTTP $status)}" ;;
  esac
}

if [ "$LAYER" = "cli" ]; then
  require_secret HOMEBREW_TAP_TOKEN tap-token-missing tap-token-unknown \
    "the release would ship every channel but the tap. Create a fine-grained PAT with Contents: read and write on goedelsoup/homebrew-tap and add it under that name"
fi

# npm is the `edit` layer's only channel — `edit.yml` creates no GitHub release,
# because the package *is* the artifact. So a missing NPM_TOKEN is not "every
# channel but one" as it is above; it is the release publishing nothing at all
# while the tag, the packed tarball and the green package job all say otherwise.
#
# `edit/v0.1.0` is why this is here. The token was absent from the repository at
# the moment the tag was pushed, and the check that would have said so ran only
# for `cli` — a layer-shaped hole in a precondition whose argument never had
# anything to do with which layer was being tagged.
if [ "$LAYER" = "edit" ]; then
  require_secret NPM_TOKEN npm-token-missing npm-token-unknown \
    "the tag would pack a tarball, upload it as an artifact, and fail at the publish — with npm serving nothing and the version spent. Create an npm automation token with publish rights on the @goedelsoup scope and add it under that name"
fi

# ── signing ──────────────────────────────────────────────────────────────────
#
# `git tag -s` is what VERSIONING.md's release process writes, and it fails at
# the moment of tagging if no signing key is configured — after every other
# check has passed, which is the least useful moment to find out.
if [ -z "$(git config --get user.signingkey || true)" ]; then
  refuse no-signing-key "git has no user.signingkey; VERSIONING.md's release process signs tags"
fi

if [ "$REFUSALS" -gt 0 ]; then
  printf '\n%d refusal(s). Nothing was tagged.\n' "$REFUSALS" >&2
  exit 1
fi

# ── say what will happen, then ask ───────────────────────────────────────────
printf '\n  tag      %s\n' "$TAG"
printf '  commit   %s  %s\n' "$(git rev-parse --short HEAD)" "$(git log -1 --format=%s | cut -c1-60)"
printf '  version  %s (from %s)\n' "$declared" "$MANIFEST"
if [ -n "$WORKFLOWS" ]; then
  printf '  fires    %s\n' "$(echo "$WORKFLOWS" | tr ' ' '\n' | sed 's|.github/workflows/||' | paste -sd', ' -)"
else
  printf '  fires    nothing — this layer is a tag consumers pin, not a publish\n'
fi
printf '\n'

if [ "$DRY_RUN" -eq 1 ]; then
  printf 'dry run: every check passed. Nothing was tagged.\n'
  exit 0
fi

if [ "$ASSUME_YES" -eq 0 ]; then
  printf 'Create this tag? [y/N] '
  read -r reply
  case "$reply" in
    y|Y|yes|YES) ;;
    *) printf 'nothing was tagged.\n'; exit 1 ;;
  esac
fi

git tag -s "$TAG" -m "$LAYER $VERSION"
printf '\ncreated %s locally. Nothing is published until you push it:\n\n  git push origin %s\n\n' "$TAG" "$TAG"
