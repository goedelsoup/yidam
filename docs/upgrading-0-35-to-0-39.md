# Upgrade notes, 0.35 to 0.39

*The notes of the releases from `cli/v0.35` to `cli/v0.39`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

## cli/v0.35.0

### A seat you run yourself says what its `Config` hash covers

**`electors.md` gains an optional `Covers` column (#2610).** It says in words what the seat's
`Config` hash covers, such as *the system prompt and the tool list*. A seat that `yidam dispatch`
runs leaves it blank. Its declaration already fixes what the hash covers.

**An agent seat you run yourself now reads as `unrecorded` until it fills in `Covers`.** Before,
two such seats with different hashes read as `distinct-seats`. Two people can hash one setup
differently, so that answer was not safe. Nothing changes for these seats:

- a human seat
- a seat whose branch carries `.yidam/sangha/dispatch/<name>.toml` at the tip that was read
- seats with the same `Model`, `Version` and `Config`, which still read as `shared-configuration`
- a seat that leaves `Model`, `Version` or `Config` blank, which was already `unrecorded`

**A settled resolution can gain a finding.** `resolution-independence-mismatch` reports one that
states `distinct-seats` over such a seat. The finding is Info, so it does not gate. The registry is
read at the tips the record names, so adding `Covers` today does not clear it. Change the
record's `independence:` to `unrecorded`, or leave the finding. A record that states no value is no
longer asked to write `distinct-seats` over such a seat.

**To adopt it,** add the column to your registry after `Config`, and fill it in on each seat's own
branch. Columns are found by their header, so a registry without it still parses. An older `yidam`
ignores the column. If your registry already has a `Covers` column of its own, rename that one.

**`PROTOCOL.md` answers two more questions (#2608, #2609).** Your copy was installed once, so add
these by hand. The first goes at the end of step 4, and the second under "What binds, and what does
not":

```markdown
   **Where the positions together entail an important claim that none of them states, you may open
   a `ma/*` position carrying it**, as `[inference]`, for a later resolution to settle. This is
   permitted, not required: recording it as an open question under `What remains open` is enough.
```

```markdown
- **A later conflict with an abstainer's un-adopted position is an ordinary tension.** When a later
  resolution reads that position, the conflict becomes an open-question node or a new synthesis
  like any other.
```

### `yidam lint --resolve` merges a lint baseline left in conflict

**Two branches that each bless a finding no longer cost one of them its clock (#2607).**
Run `yidam lint --resolve` during the merge, once every other file is resolved and added. It keeps both
sides' entries, each with its own `since` and `note`. It stages nothing.
[Troubleshooting](troubleshooting.md#a-merge-conflicts-in-the-lint-baseline) shows the steps.

**Stop taking one side and running `yidam lint --bless`.** That restarted the other side's `since` and
dropped its notes. A merge you resolved that way keeps the later `since`, and nothing here repairs it.

**The error on a conflicted baseline now names this command.** It was a YAML parse error before.

### `neighbors` lists what rests on a node

**`yidam neighbors` takes `--in`, `--out` and a repeatable `--rel <relationship>` (#2543).** They
apply at every hop. `yidam neighbors <node> --in --rel supported-by --depth 5` is the dependents of
a node. [The reference](cli-reference.md#what-rests-on-a-node) says how an unknown name is reported.

Without a new flag the output is unchanged. Do nothing unless you want the filter.

### `yidam serve --lsp` offers quick fixes

**The language server now answers `textDocument/codeAction` (#2539).** It offers the edits
`yidam lint --fix` makes, one finding at a time. Your editor applies them, and the server writes no file.

Five of the six checks it covers read Markdown. If your Neovim or Helix configuration starts yidam only for
YAML, add Markdown to it. [Editor setup](editor-setup.md#neovim) has the new configuration.

If you fix a finding your baseline lists, the gate fails until you remove that entry.

The web editor does not show quick fixes yet.

**A line citation is now checked against the unsaved text of the file it cites.** Before, a link
with `../` in it was checked against the saved file.

### `yidam lint --fix` makes the repairs that leave no choice

**`yidam lint --fix` edits files for six checks (#2539).** They are the three line-citation checks,
`property-type`, `broken-prose-link` and `catalog-pin-abbreviated`. Each repairs only a finding with
exactly one correct edit. Run `yidam lint --fix --dry-run` first to read the diff.
[The reference](cli-reference.md#checks-and-gates) says when each applies.

**It never writes `.yidam/lint-baseline.yml`.** If it repairs a finding your baseline lists, the gate
fails until you remove that entry. `--fix` names each one.

**A finding in `lint --format json` may now carry `fix`.** It is a new field, and `format_version` is
still `"1"`. Each edit says which file and range to replace, what is there now, and what to write.
Do nothing unless you want to read it.

### The VS Code extension offers quick fixes

**The extension now offers the repairs `yidam lint --fix` makes (#2539).** It offers them one finding at
a time, with the titles the language server uses. VS Code applies the edit, and you save the file.

You need extension 0.5.0 or later, and `yidam` 0.35.0 or later. With an older `yidam`, the
extension offers nothing and reports no error.

If a line has changed since the last lint, it is offered nothing. Save the file to lint it again.

### `yidam regen --resolve` settles a merge conflict inside a REGEN block

**Two branches that each add a node no longer need a hand-edited index (#2538).**
Run `yidam regen --resolve` during the merge. It regenerates each block in conflict and leaves
every other conflict as it was. It stages nothing.
[Troubleshooting](troubleshooting.md#a-merge-conflicts-inside-a-regen-block) shows the steps.

**Your `AGENTS.md` does not name it yet.** That file is installed once, so add this to its gate
section by hand:

```markdown
**A merge conflict inside a REGEN block** is right on neither side. Resolve and `git add` any
conflicted node first, then run `yidam regen --resolve`: it regenerates those blocks and lists
every conflict it left for you. It stages nothing.
```

**A practice block refreshed during a merge now reads both parents.** It read HEAD alone, so it
could be stale in the commit that carried it.

### A proposal is reviewed with `propose list` and `propose accept`

**`yidam propose list` shows every open `propose/*` branch (#2537).** It gives each draft's verb and
files, and says whether the branch still holds the commit it was drafted from.

**`yidam propose accept <commit>...` takes the drafts you name and runs the gate.** A conflict or a
new failure takes none of them, and your branch stays where it was.
[The reference](cli-reference.md#reviewing-what-propose-drafted) has each case.

**Deleting a proposal branch does not refuse a draft.** It comes back at the next `HEAD`.
To refuse one for good, name it under `declines:` in a decision record:

```yaml
declines:
  - node: .yidam/corpus/concept/low-flow.yml
    finding: orphan-in
```

Class changes are declined as before. An entry under `declines:` that cannot be read is now always
reported. Before, only a corpus that sets `[propose] revise_class_after` saw it.

In `propose` JSON, `withheld` now lists declined findings beside declined class changes.
An older binary ignores a `node:` entry, and drafts the finding again.
Do nothing if you do not use `propose`.

### A norm can list what its rule reads

**A role may name a `reads` property under `[norms]` (#2511).** A norm then lists there the role
properties its `judges` module or `measures` script reads. A class that leaves one unbound is no
longer judged or measured by that norm. The norm is `partial`, and the `unbound-term` gap names it.

A norm that lists nothing is evaluated as before, so nothing is owed. To use it, add
`reads = "reads"` to `role.toml` and declare the property on the norm's class. Then write
`reads: [decision]` on the norm. An older CLI refuses a `role.toml` that has the key, so upgrade
every reader of the role first. [RFC-0079 §4](rfcs/0079-rules-read-another-corpus-through-a-role.md#4-translating-selects)
says what a list covers.

### A link may carry a qualifier its class declares

**An edge in a class file may hold `qualifiers:`, and `yidam query` filters a hop on one (#2496).**
Each entry is a `name` and a closed list of string `values`. A link then writes the key beside
`relationship`, such as `status: pending`. The query is `agency -permits[status=pending]-> site`.
[Class files](configuration.md) says how to declare one.
[Filtering a hop](cli-reference.md#filtering-a-hop) says how to ask.

**Two new checks are errors and gate.** They are `edge-qualifier-invalid` and `edge-qualifier-value`.
Neither can fire until a class writes `qualifiers:`. `edge-key-undeclared` is still a warning, and it
now skips a key that a class declares.

**Run `yidam schema` after declaring one.** Your editor underlines the new key until you do.

**An older `yidam` ignores the declaration.** Its `lint` warns `edge-key-undeclared` on each link that
carries the key, and does not gate. Its `query` refuses the filtered hop as `parse`. Move every
checkout and CI pin to this release before you rely on the two checks.

The SDKs, the exports and the MCP tools do not carry link qualifiers yet. Do nothing unless you want
to declare one.

### A quoted number is no longer read into a number field

**A setting that wants a number now refuses a quoted one, such as `"7"` (#2474).**
The YAML parser moved to `serde-saphyr` 3.1.0, which reads quoted text as text.
Releases cli/v0.32.0 to cli/v0.34.0 read the quoted number.
Earlier releases refused it, as this one does.

To fix a refused file, remove the quotes. The error names the line and the column.
A property value does not change: a quoted number there was always text.

Both parser versions were compared over 23,653 tracked documents in 23 repositories.
Every document read to the same tree and was written back to the same bytes.

### `yidam cycle settle` records an act a round tried, kept or undone

**An undone round no longer leaves no trace (#2421).** `yidam cycle settle` records one act, what it
did to the gates, and why. `yidam cycle acts` lists them. The plugin's `running-a-round` skill now
calls both.

**The record is a branch named `yidam/acts`.** It appears the first time an act is settled. It shares
no history with yours, and no report counts it.

**Nothing pushes it.** Run `git push origin yidam/acts` to keep it past the checkout.
[The reference](cli-reference.md#the-ledger-keeps-what-a-round-tried) says what is stored, and how
two machines' ledgers join.

**A branch named exactly `yidam` blocks it.** Git cannot hold both names. Rename yours first.

### Open questions in class files are listed, aged and closed

**Your count of open questions may rise.** `propose` can record a question in a class file, and
`yidam open-questions` and the `questions` clock of `yidam due` read only nodes. Both now read class
files too. No question is new: each was already in a file. If the clock turns due, a question there
is older than your `[due] questions_after`.

`yidam open-questions` writes its list into the root `README.md`. If a class file holds a question,
`yidam regen --check` fails until you run `yidam regen`.

In JSON, `class_questions` is new and `open_questions` is unchanged. `yidam status` and the MCP
`open_questions` tool still count nodes only.

**`propose` now drafts a `close:` for these.** It does so once the finding is gone, as it already did
on nodes. [The reference](cli-reference.md#a-question-in-a-class-file) says when.

**`findings-malformed` now reads class files.** It is an error, so a `yidam:` block there that does
not read as findings fails `yidam lint`. Repair the block, or remove it.

`propose` no longer drafts a question onto a file whose `yidam:` block does not read. The draft
replaced the block, and lost every record in it.

### `propose` can ask about a gap callers keep hitting

**A new key, `[propose] open_gap_after`, licenses it (#1909).** It is a number of recorded calls.
Past it, `yidam propose` drafts an `open:` question for a class with no instance, or a relationship
no instance authors. The question goes in the class file, marked as raised from usage.

Unset, nothing is drafted. To use it, set `[serve] record` and run `yidam record --fold`, since only
the committed counts are read. [The reference](cli-reference.md#a-question-raised-from-usage) says
what is skipped and how to decline one.

In `propose` JSON, `open_gap_after` is new. The MCP tool's answer has no new field.
An older binary refuses a configuration key it does not know. Upgrade every reader before you set it.

### A server other machines reach can take proposals

**`yidam serve --mcp --http --drafts` offers `propose` off loopback (#429).** The server holds no git key.
It leaves each proposal in your vault as a draft. A scheduled sweep lands it on `propose/<head>`, or
refuses it and records why.

**Nothing changes until you pass `--drafts`.** Without it `[serve] act` is still refused off loopback.
The flag needs `--oauth`, `--vault-url` and a caller mapped in `[serve.oauth.authors]`.
Each draft commits as that person. `doubt` stays on local servers.

- **To land drafts**, run `yidam cluster land --drafts`, or schedule it with
  `yidam cluster workflow --sweep "*/5 * * * *"`. On S3 the sweep needs to list the bucket under `drafts/`.
- **To see what became of one**, call `propose` with `draft` set to the id it answered with.
- **If you call `cluster land` with neither flag**, it now refuses. It takes `--step-output` or `--drafts`.

[Cluster runs](cluster-runs.md#land-what-a-server-drafted) has the permissions and an example overlay.

**The MCP contract is 0.63.0.** Two more things in it affect a client you already run:

- **`propose` takes `draft`.** On a server that drafts, its answer carries a `draft` field, and `written` is null.
  A client must not read `branch` there as a branch that exists.
- **`query`, `pack` and `estimate` take a filter on a hop**, as `yidam query` does.
  They refused one with the code `parse` before.

### `serve --bundle` takes the bundle a landing names

The cluster guide said to serve a landing's `next.bundle`. That bundle is a git bundle, and the
server could read only a `.yiz`. It failed with "invalid gzip header". It now reads both.

A git bundle brings the corpus's own config. The server applies `[serve] tools` and the rest of it, and
withholds `act` unless you pass `--drafts`.
