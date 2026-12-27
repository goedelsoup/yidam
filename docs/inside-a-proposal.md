# Inside a proposal

An agent spots an expired source. What can it commit? Who checks the change?
When does the next reader see it?

Follow one `open:` draft from an MCP call to `main`.
**The agent can record that the source needs review. Only a reviewer decides
whether that record belongs on the baseline.** The source itself stays expired.

![The agent previews a change, then requests a write. The server creates a Git branch and returns the draft ID for review.](../yidam/web/docs/public/diagrams/proposal-call.png)

[Enlarge the MCP sequence](../yidam/web/docs/public/diagrams/proposal-call.svg)

The letters below stand for commit IDs. **A** is the starting commit, **D** the
draft, and **R** the reviewed result. This walkthrough uses a local stdio server.
The [remote drafting workflow](mcp-server.md#drafting-for-callers-on-other-machines)
hands drafts to a separate process.

## The starting commit · A

From the root of a yidam template checkout, copy the
[acting test corpus](../yidam/sdks/parity/mcp/corpus-acting/) into a new temporary
repository. Use a shell with Git identity configured and a CLI with `propose accept`.

```sh
lab=$(mktemp -d)
cp -R yidam/sdks/parity/mcp/corpus-acting/.yidam "$lab/"
cd "$lab"
git init -q -b main
git add .yidam
git commit -m 'genesis: an acting corpus'
base=$(git rev-parse HEAD)
yidam lint
```

Look for `catalog-expired`. The [operating record](../yidam/sdks/parity/mcp/corpus-acting/.yidam/catalog/operating-record.md)
has a retrieval date in 2020 and a one-day lifetime. The example deliberately
uses a fictional source. The warning alone tells you nothing about whether
the underlying information changed.

[Connect an MCP client](mcp-server.md) to `yidam serve --mcp` in this temporary
repository. Keep your shell open for review. The fixture sets `[serve] act = true`.
The server checks the Git committer identity at startup.
Look for `capabilities.yidam.act` in the initialization result and `propose` in
`tools/list`.

## The preview and the write

Ask the client to call `propose` with `dry_run` set to true. Here are the
`tools/call` parameters, with the JSON-RPC envelope omitted.

```json
{ "name": "propose", "arguments": { "dry_run": true } }
```

The [MCP handler](../yidam/cli/src/cmd/serve/tools.rs) calls the
[proposal planner](../yidam/cli/src/cmd/propose/mod.rs) against the served repository.
Unlike a [snapshot query](inside-a-query.md#three-views-of-one-edit), planning runs
lint against the files on disk. The writer builds commits from `HEAD`.
Uncommitted changes under `.yidam/` block even the preview because those inputs could disagree.

The planner checks findings, configured thresholds, existing questions and recorded
declines. Here the catalog's own lifetime licenses an
[`open:` question](../yidam/cli/src/cmd/propose/draft.rs).
The agent supplies no patch. Other eligible changes include `withdraw`, `close`
and `revise`. The [proposal rules](cli-reference.md#propose-is-deliberately-small)
describe what each can change.

Check the preview before requesting a write.

| Field | Expected value in this example |
| --- | --- |
| `head` | Short ID of A |
| `proposals[0].check` | `catalog-expired` |
| `proposals[0].verb` | `open` |
| `proposals[0].node` | `.yidam/catalog/operating-record.md` |
| `written` | `null` |

Now make the second call.

```json
{ "name": "propose", "arguments": {} }
```

**The write plans again.** Compare the returned `head`, paths and findings with
the preview. Stop and inspect any difference. When the server writes a branch,
`written` contains a receipt like this one. Your IDs will differ.

```json
{
  "branch": "propose/403b9d7",
  "commits": ["5d743dc"]
}
```

## The draft commit · D

![The writer seeds a temporary Git index from A, stages the finding and creates D. The working files, user index and current branch stay in place.](../yidam/web/docs/public/diagrams/proposal-index.png)

[Enlarge the Git write path](../yidam/web/docs/public/diagrams/proposal-index.svg)

The [writer](../yidam/cli/src/cmd/propose/write.rs) uses `GIT_INDEX_FILE` to
give Git a temporary staging area. `read-tree` starts it at A. The writer stages
the changed file and uses `write-tree` and `commit-tree` to create D with parent A.
Finally, `update-ref` publishes the local branch. Its name contains **A's** short ID.

The server reloads after writing. The checkout still contains A, so a read on that
connection can return exactly what it returned before. A second write at A refuses
to replace the existing branch. If the server reports that it wrote but failed to
reload, inspect the branch before retrying.

## The review

In the original shell, inspect the branch and pin its tip. This fixture produces
exactly one draft. Compare its short ID with the receipt.

```sh
yidam propose list
proposal="propose/$(git rev-parse --short "$base")"
draft=$(git rev-parse "$proposal")
git status --short
git log --oneline "$base..$draft"
git show --format=fuller "$draft"
```

Expect a clean checkout and one changed catalog file. Read the `Finding:` and
`Proposed-from:` trailers beside the patch. The first identifies the check and
path. The second identifies A.

The patch adds a record under `yidam.findings` in the source's frontmatter.
Its `standing` is `open`. The retrieval date, lifetime and source text should
all be unchanged. A new retrieval date would claim somebody checked the source.
The agent has no evidence for that.

If the draft is wrong, leave it off the review branch. A
[recorded decline](cli-reference.md#refusing-a-draft) can also prevent the same
proposal from returning at a later commit.

## The validation gate

![Acceptance compares every previously reported check and node pair with the failures after cherry-picking. A new failing pair restores the branch.](../yidam/web/docs/public/diagrams/proposal-gate.png)

[Enlarge the gate comparison](../yidam/web/docs/public/diagrams/proposal-gate.svg)

Use a review branch to keep `main` at A during validation. The branch is a choice
for this exercise. `propose accept` operates on whichever branch you have checked out.

```sh
git switch -c review/operating-record "$base"
yidam propose accept "$draft"
```

The [accept command](../yidam/cli/src/cmd/propose/accept.rs) takes **commit IDs**.
It requires an attached branch, a clean `.yidam/` and an empty staging area.
It records the gate, cherry-picks the named drafts and runs the gate again.

| Outcome | Effect on the review branch |
| --- | --- |
| A pick conflicts | Abort the picks. The original drafts remain available. |
| A failing check and node pair was absent from the first report | Restore the original tip. |
| Only previously reported pairs fail | Keep the picks and list outstanding failures. |
| No failures | Keep the picks. Nothing is pushed. |

The comparison uses the check ID and node path. Even an earlier warning counts
as a previous report. Review any remaining failures before merging.

## The reviewed commit · R

![The draft D and reviewed commit R both descend from A. A fast-forward moves main to R while the proposal branch still names D.](../yidam/web/docs/public/diagrams/proposal-history.png)

[Enlarge the branch history](../yidam/web/docs/public/diagrams/proposal-history.svg)

After successful acceptance, verify the result. In this single-draft example
the reviewed tree should match D exactly, even if the commit IDs differ.

```sh
yidam graph-check
yidam lint
git diff --exit-code "$draft" HEAD
git diff "$base" HEAD
reviewed=$(git rev-parse HEAD)
```

The first diff should be empty. The second should show only the finding you
reviewed. Expect the expiry warning to remain. Once satisfied, advance `main`
to the reviewed commit.

```sh
git switch main
git merge --ff-only "$reviewed"
git log --graph --decorate --oneline --all
```

A fast-forward moves the branch pointer without adding a merge commit.
If the histories diverged, Git refuses. Review against the new baseline before
trying again. The original proposal branch still names D.

<details>
<summary>Why can the next preview be empty while lint still warns?</summary>

Restart the MCP server on the merged checkout and repeat the dry run.
The planner finds the existing open record and avoids duplicating it.
Lint still sees the expired date. Recording the question and resolving it
are separate events.

</details>

The [session integration test](../yidam/cli/tests/suite/session_journeys.rs)
takes a shorter path. It fast-forwards directly to D after checking the draft.
That Git operation alone skips the before-and-after gate in `propose accept`.

What if the gap comes from a reader? [Follow an agent’s question through review and reindexing](agent-walkthrough.md).
