# RFC-0085 — A change is read through a role at two revisions (`intersect diff`)

- **Status:** Implemented
- **Commands:** `intersect diff`
- **Surface:** `path docs/walkthroughs/a-change-to-an-inventory.md`
- **Track:** I68
- **Relates to:**
  - RFC-0079 (the role, the binding, the reduct and the law. This RFC evaluates them twice
    and adds nothing to any of them).
  - RFC-0014 (`yidam rename`, which writes the `moved-from:` line §3 reads)
  - RFC-0018 (`query --at` and `--between`, which read a corpus at a past commit by its tree,
    and the `a..b` form the range is written in)
  - RFC-0063 (a pinned path dependency is read at a commit of its sibling, the reading
    Phase 6 uses twice)
  - RFC-0070 (a gate that reads a tree that is not the working tree, and its rule for a root
    below the repository's top level)
  - RFC-0076 (an alias is not an identity, which is why §3 does not read one)
  - RFC-0032 (the `class/name` reference a row names a node by)
  - RFC-0001 (the report contract `intersect diff --format json` emits on)
- **Versioning layers touched:**
  - **CLI.** One subcommand, `intersect diff`, beside `check` and `run` (§2, §8). Neither of
    those changes, and no lint check is added.
  - **Reports.** One new report schema, the `intersect diff` report (§8). The `intersect`
    report is unchanged.
  - **Node files.** None. `moved-from:` is read as written and gains a second reader (§3).
  - **Directories, bundle format, lock, prelude, MCP contract, SDKs, parity functions, class
    schema.** None.
  - **The bump.** Minor for the CLI in each phase. A derived repository owes nothing on
    upgrade (Migration).
- **Parent epic:** #2116 — this RFC answers #2127, and specifies #2339 through #2343, one per
  phase
- **Downstream reference case:** a scratch pair built from `examples/cloud-inventory` and
  `examples/fleet-controls`, with the rule corpus pinned, and one commit to the inventory
  (Roadmap, Phase 5). The in-repository pair cannot serve as it sits, for the reason §2 gives.
  No external consumer has asked for this. The request is #2127.

## Summary

RFC-0079 reads one corpus's rules against another corpus's nodes, at one state. It answers
"what do the rules say of this inventory". It does not answer "what does this pull request
change about what the rules say". That is the fourth intersection shape RFC-0079's roadmap
lists, change × standing state, and this RFC specifies it.

`yidam intersect diff <name> <base>..<head>` reads the binding `<name>` at two commits of the
host. It evaluates each state exactly as `intersect run` does, and reports the difference in
three parts. The first is the change itself, seen through the role: which bound nodes
entered, left or moved, and which bound links were lost. The second is the transitions: each
norm's verdicts, quantities and applicability, before and after. The third is the gaps the
change opened and closed.

Two things are new. The first is **identity**: a statement of when a node at `head` is the
same node as one at `base`. It is the corpus's own answer. A node is its path, and a moved
node says where it came from in the `moved-from:` line `yidam rename` already writes. Nothing
is authored for it and nothing is inferred. The second is a **law for the pair**: rename both
states, each in its own way, and the report is renamed the same way and is otherwise equal.
A pure rename is therefore not a change, and the suite holds that with a planted case.

No rule reads two states. Each state is evaluated on its own and the binary joins the two
result sets. The command writes nothing.

## Problem

### What a reader does today

A reviewer who wants to know what a change does to the rules runs `intersect run` on each
side and compares two reports by eye. Three things go wrong.

**The two reports cannot be joined.** A row names a node as `class/name`. A node renamed
between the two runs is one row that vanished and one that appeared. Nothing in either
report says they are the same node, and RFC-0079 deliberately gives nothing that could:
*"The binary keeps the map from token to node and uses it once, to write the report's rows in
the subject's names."*
([`RFC-0079:492-493`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L492-L493)) A token is a
hash of a seed and the node's id, so a renamed node has a different token at each state.

**A vanished row has three causes and the reports do not say which.** A verdict present at
`base` and absent at `head` can mean the node was deleted, or the norm stopped applying to
it, or the norm was not evaluated at `head` at all. The first is the change working as
intended, the second is a question, and the third is a broken run.

**Running at `base` means checking it out.** `intersect run` reads the working tree. Reading
the other side needs a second checkout or a stash, with the dependencies installed for it.

### What RFC-0079 does not assume

RFC-0079 says so in its own list of what it leaves alone:
*"The reduct is built from one subject, and no evaluation holds two subjects."*
([`RFC-0079:896-897`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L896-L897)) Its roadmap
names what this shape adds:
*"Node identity between corpora, and evaluation at two revisions."*
([`RFC-0079:1010`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0079-rules-read-another-corpus-through-a-role.md#L1010))

#2127 lists five questions as not decided. Each is settled here.

| Question in #2127 | Decision | Where |
|---|---|---|
| Whether the change is a branch, a pin pair or a patch | Two commits of the host, `<base>..<head>`. Both states are evaluated by one binary. | §1, §2 |
| How identity is declared | It is not declared for this purpose. A node is its path, and a moved node carries `moved-from:`. | §3 |
| A diff of verdicts, a list of new gaps, or both | Both, and the change itself read through the role. | §5, §6 |
| Under `intersect`, or a separate command | `intersect diff`, a third subcommand. | §2, §8 |
| Whether the landed record (#2124) is a prerequisite | No. Both states are evaluated fresh, so no record is read. | §4, Alternatives |

## Proposal

The running example is RFC-0079's reference pair with one commit added to the inventory. The
commit does four things:

- it removes `account/platform-prod`;
- it adds `compute-instance/batch-worker`, owned by `account/workloads-prod`;
- it renames `network/workloads-main` to `network/workloads-core` with `yidam rename`;
- it moves `compute-instance/api-host` from zone `eu-west-1b` to `eu-west-1c`.

`build-runner` and `platform-default` were owned by the account the commit removes, and the
commit does not touch them. The question is what the controls say now.

### 1. A state

A **state** is everything a binding reads, at one commit of the host:

| Part | Read from |
|---|---|
| the binding, `.yidam/intersections/<name>.toml` | the commit's tree |
| `tonpa.toml` and `tonpa.lock` | the commit's tree |
| the host's own corpus, when it is the subject or a layer | the commit's tree |
| the host's own roles, when it is a layer | the commit's tree |
| a dependency seat | the dependency, at the pin that commit's lock names |

A state is a function of one commit. Everything in it is either in that commit's tree or
named by a hash in it. That is the reason the change is two commits and not a patch or a
branch name: a commit is the one thing the host has that fixes all five rows at once.

### 2. The change

```text
yidam intersect diff <name> <base>..<head>
```

The range is required and is written as `query --between` writes one. `base` and `head` are
resolved to commits and the report records both hashes. Neither is checked out.

**Seats.** RFC-0079 calls the subject and each layer a seat. The binding file is counted as
one here as well, because it can change between two commits like anything else. The report
lists every seat, the pin it had at each state, and whether it **moved**. When more than one
seat moved, the report says so and attributes no transition to any one of them (open
question 4).

**A local seat is read by tree.** The host's own corpus at a commit is built as `query --at`
builds it, by [`at_with`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/query/at.rs#L360), from blobs. The binding,
the lock and the host's roles are read from the same tree. The listing is taken under the
host's own prefix in the repository. RFC-0070 states the rule for a tree that is not the
working tree:
*"the root is the same subdirectory of the scratch tree"*
([`RFC-0070:107`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0070-a-gate-reads-the-staged-tree.md#L107)). The past-tree reader does not
follow that rule today, so a host below the git top level reads an empty corpus at a past
commit (#2338). Phase 2 depends on that being fixed.

**A dependency seat is read at the pin each state's lock names.** The code that builds a past
graph says why a dependency is harder:
*"A dependency's state at a past commit is not reconstructible from here"*
([`at.rs:411`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/query/at.rs#L411)), because the host has
*"whatever bundle is unpacked now, and a bundle carries no history"*
([`at.rs:412-413`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/query/at.rs#L412-L413)). So a dependency seat is
served by the installed copy when [`verify_installed`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/deps.rs#L863) says
it is the copy that state's lock pins. Phases 2 to 5 stopped there, and refused a seat whose
pin differs between `base` and `head`.

Phase 6 reads that seat. A pinned path dependency has a history: its sibling holds every
commit. A state the installed copy does not serve reads the sibling at the rev its own lock
names, by tree, as the host's corpus is read at a commit. That read is held to the state's
own lock entry: the corpus digest, each role's digest, and the export's hash when one was
locked. Nothing under `.yidam/tonpa/` is written. A fetched bundle has no such history, and
a bundle pin the installed copy does not serve is refused, naming the archive that is missing
(open question 6).

The first version covers the case #2127 describes. The host is the standing state's owner, the
pull request is a commit of the host, and the rules are a dependency the pull request does not
move. Phase 6 covers the other case, where the rules are what changed. A norm added, removed
or rewritten between the two pins gives transitions with no change to the subject, and the
seat listing names the layer as the seat that moved. A subject that is a dependency, moved
between two pins, is the same reading with the seats swapped.

**A live path seat is refused.** A live path dependency is the sibling's working tree, and
it has no state at `base`. `intersect run --land` refuses it in these words:
*"a working tree is not a pin"*
([`land.rs:104`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/land.rs#L104)). `intersect diff` refuses it
through the same test, [`is_live_path`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/deps.rs#L87), and names the seat.

The in-repository reference pair is a live path, and its walkthrough says why it stays one:
*"A live path inside this repository cannot be pinned to a commit of its own."*
([`controls-over-an-inventory.md:287-288`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/walkthroughs/controls-over-an-inventory.md#L287-L288))
So this RFC's reference case is a scratch pair with the rule corpus pinned (Phase 5). Open
question 8 asks whether a sibling inside the host's own repository could be read at the
host's commit instead.

### 3. Identity

Two nodes, one at each state, are **the same node** in two cases.

**The same path.** A node at `class/name` in both states is one node. This is the corpus's
own rule, stated where history is folded:
*"That is path identity, and it is the corpus's own. A node's id is its path"*
([`history.rs:119`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/history.rs#L119)).

**A declared move.** A file can carry a `moved-from:` line, because
*"a node can declare the node it continues"*
([`history.rs:128-129`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/history.rs#L128-L129)). `yidam rename`
writes the line, and so does a class rename under `yidam migrate`. A node at path `q` in
`head` continues the node at path `p` in `base` when all of these hold:

1. the file at `q` in `head` carries `moved-from:` resolving to `p`;
2. `p` is a node at `base`;
3. `p` is not a node at `head`;
4. `q` is not a node at `base`;
5. no other node at `head` claims `p`.

These are the rules the age fold, [`age_while`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/history.rs#L1188),
already applies to the same line. Rule 3 is its copy rule:
*"If the declared node is still in the tree when the new path arrives, the new path is a
second node"*
([`history.rs:1176-1177`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/history.rs#L1176-L1177)). Rule 4 is its
arrival rule:
*"The declaration is read in the frame where a path first appears."*
([`history.rs:1180`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/history.rs#L1180)) A line left in a file from
an older move names a path that was already gone at `base`, so it fails rule 2 and pairs
nothing. The fold gives the same reason:
*"so a later node that reuses the old path is not mistaken for it"*
([`history.rs:1182`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/history.rs#L1182)).

**Two endpoints, not a walk.** The age fold reads every commit between two frames. This
reading has two states and nothing between them. A node renamed twice inside the range
carries only its latest move:
*"The line replaces any earlier one, because each move names only the path it left."*
([`rename.rs:35-36`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/rename.rs#L35-L36)) Its `moved-from:` names the
middle path, which is at neither state, so it fails rule 2. The first version does not walk
the range to recover it (open question 2).

**An unresolved move is listed.** A `moved-from:` on a node that entered, and that fails one
of the rules, is reported with the rule it failed: `not-at-base`, `still-at-head` or
`claimed-twice`. The node is then an entry and, if `p` left, `p` is a departure. A reader
sees a pair that might have been one node and is told why it was not read as one.

**What is not read.** Three things could suggest identity and none is used.

- Git's rename detection. The history fold rejected it, since a similarity index is a
  measure *"that gives up once the text changes by half"*
  ([`history.rs:123`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/lint/history.rs#L123)). An identity that holds
  for a light edit and breaks for a heavy one is not an identity.
- An alias. RFC-0076 is explicit:
  *"An alias is never an identity: an edge still resolves by path"*
  ([`RFC-0076:44`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0076-a-node-or-class-declares-other-names.md#L44)).
- A token. Tokens are compared inside one evaluation only.

In the example, `network/workloads-core` carries
`moved-from: ../network/workloads-main.yml`. `network/workloads-main` is at `base` and not at
`head`, and `network/workloads-core` is not at `base`. They are one node.

### 4. Two evaluations

Each state is evaluated as `intersect run` evaluates it. RFC-0079 §4 to §10 apply unchanged:
`selects` is translated through that state's binding, the reduct is built from that state's
subject, `judges` and `measures` read it, and the law is tested on every norm. No rule is
handed two states, and no reduct holds nodes from both. The sentence RFC-0079 wrote about
`query --across` holds here across time as it holds there across corpora:
*"no execution ever holds two corpora's nodes at once"*
([`mod.rs:112`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/query/mod.rs#L112)).

The binary then joins the two result sets on identity (§3). The join is on the subject's
names, through the map each evaluation already keeps. Tokens are never compared across
states.

**Failures.** A norm that fails at either state, by breaking the law or by error, has its
transitions withheld, and its own gap with them
([amended](#amendment--the-gap-of-a-failed-norm-is-withheld-2026-12-28)). So may a
`missing-property` gap it found at the other state be
([amended](#amendment--a-missing-property-a-failed-norm-found-is-withheld-2026-12-29)).
The failure is reported as RFC-0079 reports it, with the state it happened at. A norm that exists
at one state only is not a failure. Its rows have no value on the other side, with the reason
`not-evaluated` (§6).

**One binary.** Both evaluations run in the invoking binary, with its engines and its
denied builtins. A difference between the two sides is therefore a difference in the inputs.
This is what reading two landed records cannot promise (Alternatives).

### 5. The change, through the role

The first part of the report is the change itself, in the role's terms. It answers the half
of #2127's example that asks which edges a change breaks. It is computed per layer, from the
two reducts and the identity, and it reads only what the binding binds.

**Nodes.** A bound node is one whose class sits under a role class.

| Listing | Meaning | Reason |
|---|---|---|
| `entered` | bound at `head`, and no node at `base` is the same node and bound | `added`: not in the subject at `base`. `bound`: in it, and its class was unbound. |
| `left` | bound at `base`, and no node at `head` is the same node and bound | `removed`, or `unbound` |
| `moved` | the same node at two paths | — |
| `carried` | a count: bound at both states, moved ones included | — |

**Links.** A bound link is a link the reduct keeps: over a bound relationship, landing on a
bound node. Each is written in the role's relationship name and the role's direction, with
both ends in the subject's names. Two links are the same link when their relationship and
both ends are the same under identity. A link whose only change is that an end was renamed
is not listed.

| Listing | Reason | Meaning |
|---|---|---|
| `lost` | `endpoint-left` | an end left the bound set |
| | `link-removed` | both ends are carried and the `links:` entry is gone |
| | `relationship-unbound` | the binding no longer binds the relationship |
| `gained` | `endpoint-entered`, `link-added`, `relationship-bound` | the same three, reversed |

**Values.** A carried node whose bound property differs is listed with the role's term and
the value at each state.

In the example the role sees this:

- `account/platform-prod` left (`removed`), `compute-instance/batch-worker` entered
  (`added`), `network/workloads-main` moved, and five nodes are carried.
- Two `holds` links are lost, from `account/platform-prod` to `compute-instance/build-runner`
  and to `network/platform-default`, both `endpoint-left`. The two files still write their
  `owned-by` entry. Lint calls that a broken link in the inventory. Here it is the fact the
  rule corpus cares about, in its own word: nobody `holds` those assets.
- One `holds` link is gained, from `account/workloads-prod` to
  `compute-instance/batch-worker`.
- `asset.placement` on `compute-instance/api-host` went from `eu-west-1b` to `eu-west-1c`.

The `holds` link from `account/workloads-prod` to the renamed network is in neither list.

### 6. Transitions

The second part is per norm. Every row is about one node under identity, named by its `head`
name, or by its `base` name if it left. A moved node's row also carries `was`.

| Field | Rows |
|---|---|
| `applies` | `entered` and `left`: nodes the norm applies to at one state only. `carried`: a count. |
| `verdicts` | `{node, from, to}` for each node whose verdict differs. `unchanged`: a count. |
| `quantities` | `{node, name, before, after}` for each value that differs. |
| `alignment` | `{from, to}`, present only when it differs. |

**A side with no value carries the reason.** `from` or `to` is null when the norm gave the
node no verdict at that state, and the row then has a `reason`:

| Reason | Meaning |
|---|---|
| `absent` | the node is not bound at that state |
| `not-selected` | the node is bound there, and the norm did not apply to it |
| `not-evaluated` | the norm did not run there: it was unaligned, or did not exist |
| `no-value` | the norm applied to the node there, and its script gave the node no value |

The first three are the causes the Problem section says a reader cannot tell apart today. The
fourth is a quantity's: a `measures` script may select a node and return no row for it.

**Gaps.** RFC-0079's five gap kinds are computed at each state. A gap is the same gap when
its kind, layer, term and subject class are the same, and its node is the same node where it
names one. An `empty-norm` or `unaligned-norm` gap is about one norm, so its norm must be the
same too: each such norm is its own gap, and its row's `norms` holds that norm alone. A norm is
known by its name, as in `norms`, so one renamed between the states closes a gap and opens
another. For the other kinds `norms` is what the gap costs, and a gap whose `norms` differ is
carried. The report lists the gaps `opened` and `closed`, and counts the ones `carried`. The
`empty-norm` or `unaligned-norm` gap of a norm that failed at either state is in none of the three
([amended](#amendment--the-gap-of-a-failed-norm-is-withheld-2026-12-28)). Nor is a
`missing-property` gap that only a failure keeps from being compared
([amended](#amendment--a-missing-property-a-failed-norm-found-is-withheld-2026-12-29)).

A class and a relationship of one name are two terms (#2829). Where `base` leaves the class unbound
and `head` the relationship, one gap closes and one opens. Both rows have the same `term`, and the
text report says which is the class.

In the example:

| Norm | What changed |
|---|---|
| `control/single-owner` | `compute-instance/build-runner` and `network/platform-default`: `satisfied` to `violated`. `compute-instance/batch-worker`: null to `satisfied`, reason `absent`. Two verdicts unchanged, one of them on the renamed network. |
| `control/holdings` | `account/workloads-prod`: `assets_held` 2 to 3. `account/platform-prod`: 2 to null, reason `absent`. |
| `control/commissioning-review` | Nothing. It applies to the same two instances. `batch-worker` is bound and too new, so it is not selected at `head` and was absent at `base`, and a node with no row at either state has no transition. |

Two gaps are carried, both `unbound-term` on `network`. None opened and none closed.

The two `violated` rows are the answer to the question. The commit did not edit either
asset. It removed their owner, and the rule corpus's own rule says what that cost, without
knowing what an account is.

### 7. The law for a pair

RFC-0079's law is about one subject. This is the same law for two.

Write `S`, `B` for the subject and binding at `base`, and `S′`, `B′` for them at `head`. Write
`ι` for the identity of §3: a set of pairs, a node of `S` and the node of `S′` that is the
same node.

```text
For every g that renames and reorders S, and every g′ that renames and reorders S′,
each as RFC-0079 §8 allows, chosen independently:

    diff(g·S, g·B, g′·S′, g′·B′, g′∘ι∘g⁻¹) = (g, g′)·diff(S, B, S′, B′, ι)

For every U and U′ of nodes whose classes B and B′ do not bind, with any links,
and any identity υ between them:

    diff(S ∪ U, B, S′ ∪ U′, B′, ι ∪ υ) = diff(S, B, S′, B′, ι)
```

`(g, g′)` acts on a row by renaming its `base` name with `g` and its `head` name with `g′`.
Whether a row shows `was`, and whether a pair is listed under `moved`, are renderings of `ι`:
a pair is shown as moved when its two names differ. They move with the renaming and are not
part of what the law holds equal.

**Why it holds.** RFC-0079's law gives `evaluate(g·S, g·B) = g·evaluate(S, B)` at each state.
The join reads rows by name and pairs them through `ι`, and it does nothing else: it reads no
token, no order and no node the binding does not bind. So the pair law follows from the
single law, which each evaluation tests (§4), and from the join being a join. There is no
new finding. `intersection-not-equivariant` at either state is the failure, and it already
withholds the norm's rows.

**What can still break it** is the half that is not a join: the derivation of `ι` from the
two trees. If `intersect diff` read identity from anything a renaming does not carry, a
rename would look like a change. Two planted cases in the suite hold that it does not.

- **A pure rename yields nothing.** One commit renames a node with `yidam rename`, and
  renames a bound class with `yidam migrate`, with the binding following. The report has the
  moves under `moved`, a moved binding seat, and no entry, no departure, no lost link, no
  changed value, no transition and no gap opened or closed. The control deletes the
  `moved-from:` line from the renamed node, and the same commit then reports one node `left`
  and one `entered`. A case that passed without its control would show nothing.
- **A change to unbound nodes yields nothing.** One commit adds, removes and relinks nodes
  of classes the binding does not bind. Every listing is empty and the subject seat is
  still reported as moved.

The law says nothing about values, as RFC-0079's does not. A changed value is a change.

### 8. The report, and the exit status

`intersect diff controls 3f1c..9ab2 --format json` for the example. RFC-0001's envelope is
omitted and hashes are cut short.

```json
{
  "intersection": "controls",
  "base": "3f1c…",
  "head": "9ab2…",
  "seats": [
    { "seat": "binding", "moved": false },
    { "seat": "subject", "corpus": ".", "moved": true },
    {
      "seat": "layer", "name": "fleet-controls", "corpus": "fleet-controls", "role": "fleet",
      "moved": false, "pin": { "base": "5d07…", "head": "5d07…" }
    }
  ],
  "layers": [
    {
      "name": "fleet-controls",
      "nodes": {
        "entered": [{ "node": "compute-instance/batch-worker", "reason": "added" }],
        "left": [{ "node": "account/platform-prod", "reason": "removed" }],
        "moved": [{ "from": "network/workloads-main", "to": "network/workloads-core" }],
        "carried": 5,
        "unresolved_moves": []
      },
      "links": {
        "lost": [
          {
            "relationship": "holds", "from": "account/platform-prod",
            "to": "compute-instance/build-runner", "reason": "endpoint-left"
          },
          {
            "relationship": "holds", "from": "account/platform-prod",
            "to": "network/platform-default", "reason": "endpoint-left"
          }
        ],
        "gained": [
          {
            "relationship": "holds", "from": "account/workloads-prod",
            "to": "compute-instance/batch-worker", "reason": "endpoint-entered"
          }
        ]
      },
      "values": [
        {
          "node": "compute-instance/api-host", "term": "asset.placement",
          "before": "eu-west-1b", "after": "eu-west-1c"
        }
      ]
    }
  ],
  "norms": [
    {
      "layer": "fleet-controls",
      "norm": "control/commissioning-review",
      "applies": { "entered": [], "left": [], "carried": 2 }
    },
    {
      "layer": "fleet-controls",
      "norm": "control/holdings",
      "applies": {
        "entered": [],
        "left": [{ "node": "account/platform-prod", "reason": "absent" }],
        "carried": 1
      },
      "quantities": [
        {
          "node": "account/workloads-prod", "name": "assets_held",
          "before": 2, "after": 3
        },
        {
          "node": "account/platform-prod", "name": "assets_held",
          "before": 2, "after": null, "reason": "absent"
        }
      ]
    },
    {
      "layer": "fleet-controls",
      "norm": "control/single-owner",
      "applies": {
        "entered": [{ "node": "compute-instance/batch-worker", "reason": "absent" }],
        "left": [],
        "carried": 4
      },
      "verdicts": [
        {
          "node": "compute-instance/batch-worker",
          "from": null, "to": "satisfied", "reason": "absent"
        },
        { "node": "compute-instance/build-runner", "from": "satisfied", "to": "violated" },
        { "node": "network/platform-default", "from": "satisfied", "to": "violated" }
      ],
      "unchanged": 2
    }
  ],
  "gaps": { "opened": [], "closed": [], "carried": 2 },
  "failures": []
}
```

The quantities are from a build with the typed calculator arm. A default build declines
`measures` at both states, as `intersect run` does, and the norm then has no `quantities`.

This is the report the CLI suite asserts for the reference case, row for row, and the
[walkthrough](../walkthroughs/a-change-to-an-inventory.md) prints its text rendering. An
`applies` row is an object, `{node, was?, reason}`, so that a moved node's row carries `was` as
§6 requires of every row, and says why its other side is empty.

The text rendering prints the same parts in the same order: the seats, each layer's change,
each norm's transitions, then the gaps. A norm with nothing to report prints one line. An
`empty-norm` or `unaligned-norm` gap ends with its norm in parentheses.

**Exit status.** `intersect diff` exits non-zero on a load error at either state, on a
refused seat, and on a rule failure at either state, because the report is then incomplete.
A transition to `violated` does not change the exit status in the first version. That is
RFC-0079's position on `violated` for `intersect run`, for the same reason, and open
question 5 keeps it open.

### 9. It writes nothing

`intersect diff` reads two trees and prints. It has no `--land`, it writes no record, and
`cluster step` does not accept it. A diff is a statement about a pair of commits, and the
record RFC-0079's amendment defines is a receipt for one state. Whether a diff should ever be
landed is open question 7, and the position is that it should not be until someone needs to
cite one.

## What this does not touch

- **No rule reads two states.** The three rule forms, the reduct and the law are RFC-0079's,
  unchanged. A norm cannot say "this must not decrease". Open question 3.
- **`intersect check` and `intersect run`.** Unchanged, as are the `intersect` report and the
  landed record.
- **`moved-from:`.** Its format, and what writes it, are unchanged. It gains a reader.
- **`yidam rename`.** Unchanged.
- **`yidam diff`.** Unchanged. It compares a corpus with itself in the corpus's own terms and
  knows nothing of a role. It also drops a renamed node today (#2337), which is its own
  defect and is not fixed here.
- **`query --at` and `--between`.** Their behaviour is unchanged. The reader under them is
  the one #2338 is about.
- **The working tree.** Neither commit is checked out, and nothing is installed or fetched.
- **No merged graph.** Each evaluation holds one state. The two meet as rows.

## Migration & compatibility

Additive. A repository with no binding has nothing for the command to read. A repository
with one gains a subcommand and owes nothing on upgrade.

One thing is worth knowing before the first use. A node that was renamed by hand, with
`git mv` and no `moved-from:` line, is read as one node that left and one that entered. That
is what the corpus says of it everywhere else, and the report lists both. The line can be
added by hand, and `yidam rename` writes it.

## Alternatives considered

- **Diff two landed records.** `intersect run --land` commits a record per state, so two
  commits that each carry one could be compared with no evaluation at all. It is rejected as
  the mechanism for four reasons. A record exists only where someone landed, so most pairs of
  commits have none. Two records may come from two binaries, and a difference between them is
  then not a difference in the inputs. A record's rows name nodes as written at one state and
  carry no identity, so the join this RFC needs would still have to be built. And landing
  needs every seat pinned, which would make #2124 a prerequisite for a question that does
  not need it.
- **Author identity in the binding.** A table in the binding, old name to new, would be
  explicit. It would also be a second place a rename has to be recorded, kept by the host
  about a subject that may not be the host's, and wrong the first time someone forgets it.
  The node file already says it.
- **Git rename detection.** Rejected in §3, for the reason the history fold rejected it.
- **A patch as the change.** A patch has to be applied to something to be read, which means
  a working tree the command would have to build. Two commits are already trees.
- **A branch name, or the working tree, as `head`.** A branch resolves to a commit and is
  accepted as one. The working tree is not a commit and its dependencies have no lock to be
  checked against. Open question 1.
- **A flag on `intersect run`.** `run --since <base>` would reuse a command. The output is a
  different report with a different schema, and `run` has `--land`, which a diff must not
  inherit. A subcommand keeps each report's contract its own.
- **A separate top-level command.** Nothing about the reading is separate. It is the same
  binding, the same role, the same evaluation and the same law, twice.
- **Extend `yidam diff`.** `yidam diff` is the corpus compared with itself. Teaching it a
  binding would put a dependency's vocabulary into a command that has none.
- **Run `intersect run` twice and diff the JSON.** This is what the Problem section
  describes. It works when no node moved and no row vanished.
- **A rule form that reads both states.** Rejected for the first version in §4, and kept as
  open question 3.

## Falsifier

This RFC is wrong if either of two things is found.

The first is the pure-rename case of §7 yielding a transition that the design cannot remove.
If a rename done with the corpus's own tool reads as a change, then identity by path and
`moved-from:` is not enough, and identity has to be authored after all.

The second is the reference case. Phase 5 writes the example's commit and a walkthrough of
its report. If the question "what did this commit do to the controls" is not answered better
by that report than by the two `intersect run` reports side by side, the three-part report is
the wrong shape, and a join of two reports is all that was needed.

A weaker result would count against the first version's scope without sinking the design: if
the first real use is a change to the rules and not to the subject, Phase 6 is the feature
and Phases 2 to 5 shipped the easier half first.

## Roadmap

Each phase is one change with its own tests. Phases 1 to 5 are the first version.

| Phase | Issue | What lands |
|---|---|---|
| 1 | #2127 | This RFC, as a Draft. |
| 2 | #2339 | States and identity: `intersect diff` exists, reads both states with dependency seats held still, lists the seats and each layer's nodes. The RFC moves to Accepted. Depends on #2338. |
| 3 | #2340 | Transitions: the two evaluations, the join, the three reasons, the exit status and the two planted cases. |
| 4 | #2341 | The change through the role: links lost and gained, and values. |
| 5 | #2342 | The reference case: the scratch pair and its commit asserted in the suite, and the walkthrough. The RFC moves to Implemented. |
| 6 | #2343 | Dependency seats that moved: a pinned path read at two revisions, and a bundle at two pins refused by the archive it is missing (open question 6). |

The status follows the two header lines, as RFC-0079's did. This RFC is a Draft while nothing
its header declares exists. Phase 2 builds the one declared command, and a Draft may declare
nothing that exists, so the status moves to Accepted there. It stays Accepted through Phases
3 and 4, because the walkthrough is the one declared entry still unbuilt. Phase 5 lands it,
and the status moves to Implemented with the first version.

Phases 3 and 4 both depend on Phase 2 and not on each other.

## Open questions

1. **Can the working tree be `head`?** Not in the first version. A reviewer's question is
   about two commits. An author's question, before committing, is about one commit and the
   working tree, and it is the more frequent one. It needs a rule for what the working
   tree's dependencies are checked against.
2. **Should a move of two hops inside the range be followed?** Not in the first version. It
   is listed as unresolved. Following it means walking the commits between the two states,
   which is what the age fold does and what §3 avoids.
3. **Should a rule be able to read both states?** "A quantity must not fall" and "a verdict
   may not go from `satisfied` to `violated`" are rules about a pair. The first version
   reports the pair and lets a reader, or a gate over the JSON, decide. A rule form over two
   reducts would need the pair law tested on the rule, and tokens that agree across states
   for the same node, which is the one thing §4 rules out.
4. **How is a transition attributed when several seats moved?** The report lists the seats
   and attributes nothing, and Phase 6 keeps it so. With the rules able to move, a transition
   can have two causes, a subject change and a rule change, and the listing says which seats
   moved. Evaluating the intermediate pairs, one seat moved at a time, would attribute it, at
   the cost of more evaluations and an order to choose. A reader who wants one cause can diff
   a range over which one seat moved.
5. **Should `intersect diff` be able to fail on a newly `violated` row?** Not in the first
   version. It is the natural gate for a pull request, and it is RFC-0079's open question 1
   in a form that is easier to defend: a host would be gating on what its own change did.
   The position is the same config key, absent by default.
6. **How is a moved bundle pin read?** *Resolved in Phase 6 (#2343): it is refused, and the
   refusal names what is missing.* A bundle carries no history and one copy is installed. The
   state the installed copy does not serve is refused with its pin, the lock's commit, and
   the archive it needs by URL and sha256. The other options were weighed and set aside:
   - *The cache.* There is none to read. `.yidam/tonpa/<name>/bundle.yiz` is the installed
     copy's own archive, one per dependency, replaced on every install. A store of past
     archives would be a new surface with its own eviction rule, for one reader.
   - *A fetch.* The archive's integrity is checkable against the lock's sha256, so a fetch
     would be safe. But it would make a read-only comparison of two commits depend on the
     network, and on a URL that an old lock names and that may no longer serve. §9 says the
     command writes nothing, and a fetch needs somewhere to put the archive.
   - *The refusal* costs a reader one step. A pinned path dependency is read at any pin, so a
     host that wants its rule changes diffed can pin the rules by path. A range over which
     the bundle pin holds still reads as before.

   A cache can be added later without changing the report: a state served from it reads as
   one served by the installed copy.
7. **Should a diff be landed, or run as a cluster step?** §9 says no.
8. **Can an in-repository live path dependency be read at the host's commit?** When the
   sibling is inside the host's own repository, the host's commit holds the sibling's tree
   too, so it has a state at `base` after all. Reading it that way would let the
   in-repository reference pair serve as this RFC's reference case. It would also make
   `intersect diff` read a seat that `intersect run` reports as `unpinned`, and the two
   commands would then disagree about what the same dependency is. Not in the first version.

## Amendment — the gap of a failed norm is withheld (2026-12-28)

§4 withholds the transitions of a norm that failed at either state, and did not say what becomes
of its gap. The command joined the gap as if the norm had been evaluated (#2830). A norm that
selects nothing at `base` and is refused at `head` was listed as a gap that closed. In the other
direction it was listed as one that opened. Neither is known: at one state nobody asked.

**The decision.** An `empty-norm` or `unaligned-norm` gap is about one norm. Where that norm failed
at either state, the gap is not in `opened` or `closed`, and it is not counted in `carried`. The
test is the one that leaves the norm out of `norms`, so a norm withheld there has its gap withheld
here.

- **Any failure withholds it.** A norm whose `judges` or `measures` rule failed was still selected
  for, so whether it is empty is known. The norm's `applies` rows are known in the same way, and §4
  withholds them. One rule covers both lists.
- **The withheld gaps are not counted.** `failures` already names each norm and the state it failed
  at, and the command exits non-zero. A count would add a field to say that twice.
- **The norm is known by its name** (§6). A norm renamed between the states is two norms, and only
  the one that failed has its gap withheld.
- **The other three kinds are unchanged.** `unbound-term` and `unbound-subject-class` are read from
  the binding and the classes, and no norm has to be evaluated for them. `missing-property` is
  found on the nodes the norms select, so a failed norm can hide one. It names a node, and other
  norms may select that node, so this rule does not settle it.
  [The next amendment](#amendment--a-missing-property-a-failed-norm-found-is-withheld-2026-12-29)
  does (#3022).

The shape of the report does not change.

## Amendment — a missing property a failed norm found is withheld (2026-12-29)

The amendment above left `missing-property` open. That gap is found on the nodes a norm selects. A
norm that found one at `base` and is refused at `head` selects nothing at `head`, and the gap was
listed as closed with nothing in the subject changed (#3022). In the other direction it was listed
as opened.

**The decision.** A `missing-property` gap found at one state only is withheld where a norm in its
`norms` failed at the other state. It is not in `opened` or `closed`, and it is not counted in
`carried`. The failure names it, under `withheld`. A gap found at both states is `carried`,
whichever norm found it at each.

- **A norm that did not fail may answer for the node.** Where one selects the gap's node at the
  other state, that state was asked whether the node has the property. The gap is absent because the
  property is there or is not bound, so the gap is listed as opened or closed. It need not be a norm
  in the gap's `norms`. One that is in `norms` and no longer selects the node answers nothing.
- **`norms` is read as the row prints it.** `intersect run` groups the nodes that lack one property,
  and `norms` is every norm that found any of them. A norm in it may not have selected this node.
  The gap is still withheld, since that norm might have selected the node at the state it failed at.
- **A node that is not at the other state** has no norm to answer for it, and its gap is withheld
  too. The layer's `nodes` say that it entered or left.
- **Any failure counts**, as above: a norm whose `judges` or `measures` rule failed has failed, and
  does not answer for a node.
- **The failure must be at the other state.** A norm refused at both states found no gap at either,
  so it is in no gap's `norms` and withholds none. A norm whose rule failed only at the state the
  gap was found at withholds nothing: the other state was asked.
- **A gap two failed norms found** is under both failures. A norm with two failures at one state
  lists it under the first.
- **The other two kinds**, `unbound-term` and `unbound-subject-class`, are unchanged.

`failures[]` gains `withheld`, a list of `missing-property` gaps written as `gaps.opened` writes
them. It is absent where there are none. The exit status does not change: a failure already fails
the command.
