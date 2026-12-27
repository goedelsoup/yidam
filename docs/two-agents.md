# Two agents, one graph

Two agents read **Low flow** at the same commit. One asks about units. The other
asks whether a change in dam operations divides the record into two periods.
Both want to improve the same paragraph. Who gets to change `main`?

In this local exercise, **the agents draft questions and a reviewer controls
integration**. Run it with two MCP clients, or play both parts yourself.

| Where work overlaps | Who handles it | What survives |
| --- | --- | --- |
| Two writes target one proposal branch | Git checks the branch tip for the MCP writer | The first update and a chance to retry |
| A selected draft needs an earlier edit | `yidam propose accept` aborts the conflicting pick | The original review tip and both drafts |
| Two answers edit the same lines | The reviewer resolves a Git merge | Both parent histories and the reviewed text |
| Two claims disagree despite a clean merge | The reviewer compares evidence | Only claims the evidence supports should reach `main` |

## 1. Two readers start at A

Start a fresh lab from the template root. Use a configured Git identity and
a CLI with `propose accept`. Only the disposable copy enables MCP writes.

```sh
lab=$(mktemp -d)
cp -R examples/streamflow/.yidam "$lab/"
cd "$lab"
printf '[serve]\nact = true\n' > .yidam/config.toml
git init -q -b main
git add .yidam
git commit -m 'genesis: review two questions about Low flow'
base=$(git rev-parse HEAD)
node=.yidam/corpus/concept/low-flow.yml
```

Keep this shell for review. Connect each [MCP client](mcp-server.md) to its own
`yidam serve --mcp` process in `$lab`. Both share the same local Git refs.
Separate clones would need to exchange commits. The
[remote drafting workflow](mcp-server.md#drafting-for-callers-on-other-machines)
has a separate handoff.

Check that both initialization replies report the same `capabilities.yidam.corpus.commit`
and that `capabilities.yidam.act` is true. Call `get_node` for `concept/low-flow`
and `gage/canyon-outlet`. These direct reads work without an index.

![Two readers start at A. The first publishes Q1. The other retries against the new tip and appends Q2. Main stays at A.](../yidam/web/docs/public/diagrams/team-race.png)

[Enlarge the concurrent writes](../yidam/web/docs/public/diagrams/team-race.svg)

Give each client one of these `tools/call` parameter objects. Preview both before
either writes.

**Agent 1 · Units**

```json
{ "name": "doubt", "arguments": { "id": "concept/low-flow", "detail": "Which units apply to 7Q10 at Canyon Outlet?", "dry_run": true } }
```

**Agent 2 · Periods**

```json
{ "name": "doubt", "arguments": { "id": "concept/low-flow", "detail": "Can we pool the pre- and post-change records at Canyon Outlet?", "dry_run": true } }
```

Both previews name `propose/doubt/<short-id-of-A>`. Neither reserves the branch.
Check the node, detail and `head`. Repeat each call with `dry_run` set to `false`.
Save each `finding.id` and `written.commits[0]` alongside the agent's name.
The local commits identify the tool as author, so the Git author alone cannot
distinguish these readers.

### What happens if the writes overlap?

The [writer](../yidam/cli/src/cmd/propose/write.rs) asks Git to update the
branch only if its tip still matches the value the writer read.
This is a **compare-and-swap**. Here is how to interpret the
[reader's receipt](../yidam/cli/src/cmd/serve/doubt.rs).

| Response | Next action |
| --- | --- |
| `written.commits` contains a draft | Save its ID. The checkout still shows A. |
| `already: true` and `written: null` | The same question is recorded. Count it once. |
| `doubt-refused` says the branch moved | With the same baseline, retry the same words. The writer reads the new tip. |
| The served node differs from `HEAD` | Restart, reread the changed node and decide whether the question still applies. |

In our simultaneous run, Units landed first. Periods received the branch-moved
refusal and succeeded on retry. Repeating each question returned `already: true`.
If the calls arrive in sequence, both can succeed immediately. Either order is
valid. **Q1 and Q2 always mean publication order.**

The [lint-driven `propose` tool](inside-a-proposal.md) uses `propose/<short-id-of-A>`
instead. It refuses to replace an existing branch. Inspect its drafts before
requesting more work. MCP offers no `force` option.

## 2. Review the commits together

Stop both servers before switching branches. In the reviewer shell, verify
that the proposal contains exactly two commits. Compare them with the receipts.

```sh
branch="propose/doubt/$(git rev-parse --short "$base")"
git log --reverse --oneline "$base..$branch"
q2=$(git rev-parse "$branch")
q1=$(git rev-parse "$q2^")
git show "$q1" -- "$node"
git show "$q2" -- "$node"
git switch -c review/low-flow "$base"
yidam propose list
```

![Q2 needs lines introduced by Q1. Picking Q2 alone aborts. Selecting both lets the gate check them in branch order.](../yidam/web/docs/public/diagrams/team-review.png)

[Enlarge the review comparison](../yidam/web/docs/public/diagrams/team-review.svg)

**Try the failure first.** Q1 creates `yidam.findings`. Q2 appends to that list.
The following pick should fail in this fresh copy.

```sh
yidam propose accept "$q2"
git status --short
git rev-parse HEAD
```

Expect a diagnostic naming the missing earlier commit, a clean checkout and
the original tip A. The [accept command](../yidam/cli/src/cmd/propose/accept.rs)
aborts the cherry-pick. There are no conflict markers to edit here.

Only take both if both questions belong in the graph. If Q1 is unsuitable,
leave the drafts pending and prepare an independent edit on a clean review branch.
A patch dependency gives no reason to endorse a claim.

```sh
yidam propose accept "$q2" "$q1"
git log --reverse --oneline "$base..HEAD"
git diff --exit-code "$q2" HEAD
```

The reversed arguments are deliberate. The reviewer selects commits. Yidam
replays them in proposal order and [compares the gate before and after](inside-a-proposal.md#the-validation-gate).
A new failing check and node pair rolls back the batch. Here the gate passes
and the final diff is empty. The reviewed commits can have different IDs.

## 3. Let both writers edit independently

The agents now need permission to edit files through Git. MCP `doubt` only
records the questions. Give each writer a separate worktree from the same
reviewed tip. They share Git history and each has its own files and staging area.

```sh
units=$(mktemp -d)
periods=$(mktemp -d)
git worktree add -b answer/units "$units" HEAD
git worktree add -b answer/periods "$periods" HEAD
```

Each agent inserts one paragraph after a blank line at the **end of the same
`description: |` block**, just before `properties:`. Preserve the two leading
spaces and leave the findings alone.

**Agent 1** adds this line in `$units/$node`.

```yaml
  At Canyon Outlet, report 7Q10 in cubic feet per second. [inference]
```

**Agent 2** adds this line in `$periods/$node`.

```yaml
  At Canyon Outlet, keep the pre- and post-change records separate. [inference]
```

Commit each edit from the reviewer shell. Inspect both patches against the
common starting point before integrating either.

```sh
git -C "$units" commit -m 'revise: clarify units for Canyon Outlet' -- "$node"
git -C "$periods" commit -m 'revise: clarify periods for Canyon Outlet' -- "$node"
git diff HEAD answer/units -- "$node"
git diff HEAD answer/periods -- "$node"
```

## 4. Resolve the conflict and publish the answer

![Two worktrees edit the same paragraph. A reviewer checks the gage, combines the answers in a two-parent merge and closes both questions before advancing main.](../yidam/web/docs/public/diagrams/team-merge.png)

[Enlarge the merge history](../yidam/web/docs/public/diagrams/team-merge.svg)

```sh
git merge --ff-only answer/units
git merge --no-ff --no-commit answer/periods
git status --short
git diff -- "$node"
```

The first merge advances `review/low-flow`. The second stops with `UU` on
Low flow because both edits occupy the same lines. This ordinary Git merge
**stays open**. To abandon it, `git merge --abort` returns to the units edit.

Check the [Canyon Outlet gage](../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml).
It gives the discharge units and cautions against pooling the two periods.
Both answers can stand. Replace the conflict markers and their contents with
one paragraph, keeping the indentation.

```yaml
  At Canyon Outlet, report 7Q10 in cubic feet per second. Keep the pre- and
  post-change records separate when estimating it. [inference]
```

**What if an agent recommended pooling?** Git could merge that sentence cleanly
in another paragraph. The claim would still contradict the gage. Ask for evidence
and keep the affected question open until the discrepancy is resolved.

```sh
git add "$node"
git diff --cached --check
git diff --cached -- "$node"
git commit -m 'synthesize: state the units and the regulation boundary together'
```

In this exercise both questions are answered. Remove the two records by their
saved finding IDs, then remove the empty `findings` and `yidam` keys. Review
the entire result, including the edits made after the acceptance gate.

```sh
git diff -- "$node"
git commit -m 'close: Low flow now answers both Canyon Outlet questions' -- "$node"
yidam graph-check
yidam lint
git diff main HEAD
git log --graph --oneline --decorate --all
```

Expect a single added paragraph in the net diff. In our run all eight instances
passed and lint reported one informational `decision-uncited` finding.
After review, advance the local baseline.

```sh
git switch main
git merge --ff-only review/low-flow
yidam pack concept --format json
```

If `main` has diverged, stop. Integrate the new baseline on the review branch,
review the combined diff and rerun both checks before trying again.

Look for **cubic feet per second** and **post-change records separate** in
`text`. The graph read needs no vector index. For indexed readers,
[rebuild and reconnect](agent-walkthrough.md#4-the-next-agent-repeats-the-reads).
The merge commit preserves both answer branches as parents. The earlier
`open` commits explain why the paragraph exists.

[When agents disagree](when-agents-disagree.md) shows how to review a clean merge that leaves contradictory instructions in the next context pack.
