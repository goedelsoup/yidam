# RFC-0026 — A run is a commit somebody can refuse (the orchestrator layer)

- **Status:** Implemented
- **Commands:** `run`, `phase`, `cluster`, `gather`, `dispatch`
- **Track:** I21
- **Relates to:**
  - RFC-0020 (the carriage rule this extends from findings to executions)
  - RFC-0023 (the store whose bytes a receipt records, and the sentence this design is a second application of)
  - RFC-0024 (the policy layer, and the constitutional-family question it deliberately left open — this RFC is what needs it settled)
  - RFC-0019 (the citation contract a cross-corpus gather is bound by)
  - RFC-0003 (the light binary this must run in)
  - RFC-0001 (the report contract it emits on)
  - RFC-0018 (the precedent that a new surface is a CLI surface and **not** a fourth parity function)
  - RFC-0009 (the execution authority this must not claim)
- **Versioning layers touched:** template (the prelude gains a capability-manifest section;
  `directories.md` gains one) / bootstrap protocol (the scaffold gains
  `.yidam/capabilities.toml`) / tooling (`yidam` CLI implements it) — **no parity-surface change,
  no MCP contract change in this RFC**
- **Parent epic:** #460 — this RFC specifies **#471** through **#476**
- **Amended 2026-09-25 (#941):** the status reads `Implemented` on the command surface above —
  `run` and `phase` shipped, and 0.14.0 was cut with them. Two of #460's children are open and
  neither is a command: **#475**, the invariant of §3 as a permission rather than a code path,
  and **#476**, asking a `tonpa` pin a question. An `Accepted` status would have been the
  truer reading of those two and a false one about a released binary, and the release is the
  half a reader can check.
- **Amended 2026-09-26 (#1028):** §4.2 states the read half of `writes` — what a
  calculator puts in `.yidam/computed/` and how a reader reaches it. `writes` governed the
  executor from the first commit and governed nothing else; two calculators wrote there for
  weeks and no retrieval surface could see a word of it.
- **Amended 2026-09-26 (#475):** §7 is new. The invariant of §3 is a permission on a
  cluster — a credential the landing pod alone mounts — and not a code path. `yidam cluster`
  is the command surface. Three things the build settled that the epic did not say: a `.yiz`
  cannot feed a step, so what crosses between pods is a git bundle in the vault; admission
  reads the manifest's staleness beside `due`'s clocks, because `due` has no clock for a
  receipt that no longer matches; and under `--format json` a pod's record sits under a
  `record` key in the report envelope rather than flattened into it.
- **Amended 2026-09-27 (#1080):** §4.3 states the read half of the *input* — what a calculator
  is handed. §4 said a step is invoked in a tree holding what `reads` resolves to, and that is
  all it said, so the corpus arrived as bytes. Both example calculators answered *what does this
  link point at* in awk, which was a second implementation of `corpus/edges.rs` that no gate
  compared against the first.
- **Amended 2026-09-29 (#1162):** §6's promise that an aged re-run whose answer had not moved
  "still lands a commit" is scoped to the branch. On the proposal route the branch has not
  moved, so the receipt names the same head and the tree is the one already proposed. Nothing
  lands, and the pending proposal stands as the answer. The report said the opposite of what
  happened, and now says where the tree was matched.
- **Amended 2026-09-30 (#475):** §7.1 is new. The catalog commands commit through a
  temporary index as well as the working tree, so they run in a pod. Every workflow runs
  `catalog-fetch`, `catalog-extract` and `catalog-reconcile` ahead of the manifest, from a set
  compiled into the binary. The receipt is `format_version: 2`, and records what produced the
  output. Connectors stay unrunnable in `run` (#460 decision 9).
- **Amended 2026-09-30 (#476):** §8 is new. `yidam gather` asks installed `tonpa` peers one
  question on one machine and lands what they said as `cites:` on a `?` question node, on a
  `propose/*` branch. Four premises in #476 were checked against the code and corrected there:
  no `open:` frontmatter key exists (a question is a `?`-label node, RFC-0037); `citations::moved`
  writes no `open:` either, it prints its questions; no class-correspondence mechanism existed;
  and the vault's `has` is not on the local path, because `tonpa` fetches over HTTP. The cluster
  fan-out is a follow-up child.
- **Amended 2026-09-30 (#1217):** §8.1 is new. A gather runs on a cluster as four pods: one
  `survey`, one `ask` per peer, one `gather` and one `land`. None of the first three has a git
  secret. The query is translated where the gather is planned, and a peer's bundle is fetched
  only when the vault's `has` says it is absent. A local `yidam gather` now writes a v2 receipt
  per peer as well, at `.yidam/runs/gather/<name>/<peer>.yml`. The build turned up one gap: the
  lander's class check alone would have let an off-vocabulary subject through, such as `chore:`,
  because `classify_commit` calls every unlisted verb epistemic. So a gather's commits must be
  `open:`, and nothing else is landed.
- **Amended 2026-09-30 (#477):** §9 is new. `yidam dispatch` runs an agent elector as a run
  and proposes its position onto `propose/elector/*`. The definition comes before a cluster
  could supply one by accident. The registry row is checked first, and a run never writes it.
  The receipt corroborates the row, and a new lint reports where the two part. Three things the
  build settled: the elector is launched as a connector the dispatcher constructs, which leaves
  `run`'s refusal of connectors standing; a seat that binds a key is told to sign the position
  onto its branch, because the dispatch commit is unsigned; and the report derives
  `independence:` but never counts positions.
- **Amended 2026-09-30 (#1215):** §10 is new. The last three verbs of the measurement table
  author their own commits, opt in with `--commit`, through the writer the catalog uses. `regen:`
  commits the files whose blocks changed. `index:` and `bundle:` commit the entry that
  `vault push` writes to `.yidam/index.lock`. `index-build` and `bundle` author nothing, because
  what they write is not tracked.
- **Amended 2026-09-30 (#1229):** §7.2 is new. The objects around a generated workflow are a
  Kustomize base and a streamflow overlay under `yidam/cluster/`, and a test builds the overlay
  against the workflow. The base's names are roles, and an overlay's prefix makes them the ones
  #1228 derives. A one-shot `Workflow` stays out, because Kustomize refuses `generateName`, and
  the secret hash suffix is off. `--kustomize` is not built: it would remove no step.
- **Amended 2026-11-05 (#1452):** §2's settle subsection is rewritten. The owner decided
  (#1438) that `phase settle --merge` may write a phase's merge, under the `yidam phase`
  author with the person as committer. The licence is phase refs only, onto a baseline that
  is an ancestor of the phase, so the merged tree is the tree `settle` checked. `propose/*`
  still merges by hand, and §7's cluster credential is unchanged. §2 records the check
  against the constitution's Article V.
- **Amended 2026-12-03 (#1255):** `yidam cluster network-policy` takes `--flavour <plain|cilium>`.
  `plain` is unchanged. `cilium` writes `CiliumNetworkPolicy` and names the remote, the vault and
  STS by host, not CIDR, since CIDRs rot. One table says what each kind reaches, and each flavour
  renders it. The internet pods stay on CIDRs: `toFQDNs` cannot exclude a name and a deny rule
  takes none, so the rule is the address space with `[cluster.egress] remote` as `except`.
  `toFQDNs` cannot name an in-cluster Service, so that case stays on the plain flavour. The
  e2e runs under Calico and Cilium.
- **Amended 2026-12-06 (#2286):** §8.2 is new. An intersection's landed record (RFC-0079)
  runs on a cluster as a step named `intersect/<name>`. The pod builds the record at the pin
  with `--land`'s own refusals and installs each locked dependency from the vault or its url.
  The lander lands only one `compute:` commit by `yidam intersect` that writes the record and
  nothing else. It goes to the branch, and is re-parented only when nothing the record rests
  on moved.
- **Downstream reference case:** none yet. The first consumer is `examples/streamflow`, by
  construction — see "Why the first thing built is not the manifest".

> **Amended 2026-09-20 — the epistemic arm is built.** §2's second sentence had no
> implementation: `manifest.rs` refused an epistemic verb at load, so nothing could produce an
> epistemic commit at all and the clause was held by making the whole family undeclarable. It is
> now a second **destination**. `Capability::route` reads the verb through the families
> `classify_commit` already draws and returns where the commit goes — the invoking branch for an
> operational verb, `propose/<head>` for an epistemic one — and the property §3.1 exists to
> protect is stated in the executor's module doc as the thing that must not weaken: *there is no
> path, and no config value, by which a run advances the current branch with an epistemic
> commit.* There is no manifest field, and `deny_unknown_fields` is what makes an attempt to
> write one a parse error rather than a line somebody reads as effective. §2.1 below is the
> record.

> **Amended 2026-09-20 — a capability that depends on model weights must pin them.** §1's
> input state is *"a commit sha plus a digest over the config and manifest that governed it"*,
> which is complete for a deterministic calculator and silently incomplete for anything whose
> output depends on weights: the same `input_state` then produces a different output sha on
> different hardware, and the corpus records a change that is not one. **§4.1 is the pin**, and
> it is fields on the manifest rather than a new file, for reasons that turn on which direction
> the declaration flows. It is specified and deliberately **not built** — no capability in any
> corpus runs a model today, and §4.1.6 says what would have to be true first.

> **Amended 2026-09-22 — the manifest is a plan, and `crates-index` can tell a crate that
> implements something from one that does not.** #471 shipped one step per invocation, which was
> the vertical slice and said so. #472 generalised it: `after` declares what a step waits for,
> and a run resolves the transitive closure, orders it so every dependency precedes what declares
> it, and invokes each stale step against the commit the one before it landed — a cycle is
> refused with the cycle named, and nothing runs. Freshness is the input state §1 already
> specified, now read *before* a step is invoked rather than after, so a fresh step is skipped
> rather than run and discarded; `ageing_days` is §6's declared interval for the case an input
> state cannot see, and it is per capability because that is where the catalog's TTL already
> lives. `--dry-run` resolves the plan and writes nothing. And §4's `writes` refusal now has a
> companion that is the same argument about `reads`: a step is invoked in a tree holding exactly
> what it declares, so a capability that did not declare its own implementation is refused by
> name rather than failing in a shell. The index column is below.

> **Noted 2026-09-04.** Open question 2 — does a write-capable MCP tool live in the existing tier
> or a new one — is answered by [RFC-0029](0029-write-tier.md): the same tier mechanism, with an
> opt-in declaration and an identity gate (declarable only where a git author identity exists).
> The question's #426 clause is discharged rather than carried: RFC-0027 corrected the premise —
> a profile is a projection of the canonical list, so a new tier changes nothing a profile
> serves — and RFC-0029 §2.4 restates the constraint in that corrected form. The invariant this
> RFC states is what made the answer safe to give; RFC-0029 §3 says how.

## Summary

The *"verb determines the commit's type"* ([`GRAPH.md:700-773`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/GRAPH.md#L700-L773)): that section closes the commit vocabulary, and seven of its operational verbs name
acts a *pipeline* performs rather than acts a person performs. Four of them —
[`extract`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/GRAPH.md#L759), [`refresh`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/GRAPH.md#L760),
[`compute`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/GRAPH.md#L761), [`reconcile`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/GRAPH.md#L764) —
name capabilities that exist nowhere in this repository. The other three have a command that
produces an artifact and stops.

Not one of the seven authors its own commit. `cmd/propose/write.rs:251` is the only non-test code
path in the CLI that calls `git commit-tree`.

> **The verbs were written for a runtime that was never built.**

This specifies that runtime. Its unit is a **run**, and the design question it answers is not
*which execution engine* — `mise` and CI already sequence, and `due` already answers what is owed —
but **what a run may author, and what stops it authoring more**:

> A run authors **operational** commits directly. Every **epistemic** commit it produces goes to a
> proposal branch, and nothing merges itself.

That needs no new authority concept, because the commit vocabulary's own split is the permission
model. It is RFC-0020's *carriage, not composition* applied one level out: from what a proposal may
say about a finding, to what an execution may say about a corpus.

## Problem

### The measurement

Sort every command the CLI ships by what it does to the repository and four kinds come out: reports
that read and print, gates that read and exit nonzero, exports that write outside the graph, and
builds that write derived bytes. Then `yidam propose`, which writes commits — and it is alone.

| Verb | `GRAPH.md` says | What performs it | Authors its commit |
|---|---|---|---|
| `extract:` | Structured data pulled from a primary source | nothing — no command exists | no |
| `refresh:` | A connector re-run against its source | nothing — no command, and no connector | no |
| `compute:` | A calculator run and its output committed | nothing — no command, and no calculator | no |
| `reconcile:` | Catalog and corpus brought back into agreement | `catalog-audit` reports the disagreement | no |
| `index:` | The vector index rebuilt | `index-build` writes the index | artifact only |
| `bundle:` | The export bundle regenerated | `bundle` writes the bundle | artifact only |
| `regen:` | REGEN blocks refreshed | `regen` rewrites the blocks | artifact only |

Reproduce the right-hand columns:

```sh
grep -c 'Command::new("git")' yidam/cli/src/cmd/{regen,bundle,index_build}.rs   # 0, 0, 0
grep -rn 'commit-tree' yidam/cli/src/ --include='*.rs' | grep -v test           # propose/write.rs only
grep -n 'Reconcile' yidam/cli/src/main.rs                                       # no matches
```

Three of the seven produce an artifact and stop; a person then stages it and writes the subject
line by hand. **That is the moment provenance is invented rather than recorded** — the commit
saying `refresh: gauge records through August` is a person's account of what a tool did, written
after the fact, checkable against nothing.

### The same absence, from three directions

- **The domain computer is a scaffold with no runtime.** `sadhana/crates/README.md` describes
  connectors and calculators. Nothing declares which exist, invokes them, or records that one ran.
  `crates-index` reports on *directories*, so a crate that implements a connector and one that
  implements nothing are the same row.
- **A phase is a convention about ref names.** `prelude/PHASES.md` specifies a branch, declared
  outputs and a `--no-ff` merge. Nothing holds any of it. `cmd/phases.rs` derives `state` from ref
  shape, which is why #272 reports 26 active phases against a true count of 1.
- **`due` says it is time to something that cannot act.** `cmd/due.rs` exists because *"a practice
  is performed because it is time, and nothing here said it was time."* Of its four clocks exactly
  one has a mechanical discharge, and `cmd/serve/tools.rs` dispatches thirteen tools of which every
  one reads.

This is the third instance of a pattern this repository keeps finding and the first of its kind.
#194 found *the mechanism exists and has no path to a user*. #249–#253 found *every command is a
report, a gate, or an export*. This one is **the vocabulary names acts nothing can perform**.

## Proposal

### 1 — The unit is a run, and its output is commits

A **run** is one execution of one or more declared steps. It has:

- an **input state**: a commit sha plus a digest over the config and manifest that governed it, so
  *has this already run against this corpus* is an equality check rather than a heuristic;
- **steps**, recorded as they complete, which is what makes a run resumable and an interrupted
  phase legible;
- **outputs**, classified before they land;
- a **receipt**: what ran, against what, producing which bytes.

The receipt is RFC-0023's sentence applied to execution. That RFC says *a vault stores bytes, git
stores the record of them*; a receipt is that record for a computation rather than a fetch.

### 2 — The invariant, and why it needs no new mechanism

> A run authors operational commits directly. Every epistemic commit it produces goes to a proposal
> branch, and nothing merges itself.

`GRAPH.md`'s operational family is defined as *"the pipeline advanced; no understanding changed"* —
which is precisely the class of act a machine may perform unsupervised. The vocabulary already drew
the line this layer needs, years before anything could cross it.

Three consequences, each closing a shortcut somebody will reasonably propose:

- **A run may not author a node.** That is `establish:`, which is epistemic.
- **A run may not resolve.** Article V confines synthesis to a resolution event and forbids
  introducing what no elector held.
- **A run may not decide a question is answered.** RFC-0020 already applied this correction to
  `propose`; this layer inherits the finding, not the temptation.

**The invariant is mechanically testable**, which is the property that makes it worth stating this
way: classify every commit a run wrote by leading verb, and assert the epistemic ones are all on a
`propose/*` ref. `classify_commit` is already a parity function with fixtures in three SDKs.

#### 2.1 — The second route, and why it is not a permission

*Built 2026-09-20.* The first slice implemented half of the sentence above and held the other half
by refusing the verb at load. That was honest about what existed — there was nowhere for an
epistemic commit to go — and it had a cost that only became visible when something wanted the arm:
a run could compute a number and could not open a question about one. Deterministic calculators
never needed it. A classifier does, and that is what surfaced the gap.

The refusal is replaced by a destination:

| the capability's verb | where its commit goes | what moves |
|---|---|---|
| operational (`compute`, `extract`, …) | the branch the run was invoked from | that branch |
| epistemic (`establish`, `revise`, …) | `propose/<head>` | nothing the person was on |

**`Capability::route` takes `&self` and reads one field.** It is a total function of `verb`, and
`verb` is closed by the manifest's own validation, so there is no third answer and no arm to get
wrong. A manifest cannot declare a route; `deny_unknown_fields` means `route = "branch"`,
`allow_direct = true` and `epistemic = false` are all parse errors rather than ignored lines. That
distinction is the design: an *ignored* permission is worse than a refused one, because the corpus
that wrote it believes it is in effect.

The reasoning is §3.1's, unchanged. A field here would make the safety argument a config value,
which is the contradiction RFC-0024 named. What changed is only that the rule now has two branches
instead of one and a half.

Three things follow that are worth writing down because somebody will want each of them:

- **The proposal commit is stacked on the proposal branch, not on HEAD**, when one already stands
  at this head. The receipt still records HEAD as the input state — the step read HEAD — so two
  epistemic runs at one head accumulate the way `propose`'s commits do rather than each discarding
  the other.
- **Idempotence is measured against the proposal branch's tip.** `already_landed` compares the
  receipt and the output blobs at whatever ref the run is about to move, so a re-run that computes
  the same answer writes nothing on either route.
- **Nothing merges itself, and the report says so.** An epistemic run prints the `git log
  --reverse` that reviews the branch and the two things a person may then do with it. The commit's
  own trailing paragraph says the corpus is unchanged until somebody merges, where an operational
  one says the pipeline advanced and no understanding changed.

#### `phase settle` prepares; `--merge` writes only what it checked

*Built 2026-09-23 (#473), with `phase start` and `phase run` beside it; `--merge` built
2026-11-05 (#1452).* The surface is three verbs: `start` snapshots the input state §1
specifies and commits it to `.yidam/phases/<name>.yml` on the phase's own branch, `run`
records the plan before the first step and each step as it completes, and `settle` validates
and drafts. The record is committed as `scaffold:` — operational, so the invariant below is
untouched rather than argued around. RFC-0028 §3 makes the composition call the record is
ranked under. `phase_record.rs`'s `settle_authors_no_commit_and_moves_no_ref` asserts that
`settle` without a flag writes nothing, over the whole object graph rather than over the
branch.

`phase:` is an **epistemic** verb, and this section first concluded from that that no tool
may author the `--no-ff` merge. `cmd/due.rs` reached the same limit, of the phase clock:

> A person. Merging a phase, or abandoning it, is not a mechanical consequence of a finding.

That sentence still holds, and it is about *deciding*. #1438 measured what the limit cost: one
derived corpus ran 135 rounds and typed 71 `phase:` merges by hand, each one the subject
`settle` had already drafted. The owner decided that the tool may *write* the merge once a
person has decided it. That is `yidam phase settle --merge`, and its licence is narrow:

- It writes a `phase/<name>` merge and nothing else. `propose/*` is merged by a person, as
  before. The run route's sentence above, *nothing merges itself*, is about those branches.
- The phase must be ready, and its baseline must be an ancestor of it. The merge's tree is
  then the phase tip's tree, which is the tree `settle` checked, so the commit resolves
  nothing. A baseline that moved on is refused.
- The checkout must be the commit, apart from the REGEN blocks `settle` staged. The
  baseline must not be checked out in another worktree, and it moves by a compare-and-swap
  `update-ref`.
- The author is `yidam phase`, and the committer is the person who ran it. Nothing is
  pushed, and no cluster pod settles a phase: §7's credential is unchanged.

**The check against Article V, on the record.** Article V of
[the constitution](../../yidam/prelude/CONSTITUTION.md) governs resolution between `ma/*`
positions, and a phase merge is not one. Its rule is still the right test of a tool-written
merge: *synthesis, not generation.* A merge commit keeps to it only where it introduces
nothing that the merged branch did not already hold. Each limit above exists for that. The
ancestor precondition makes the merge's tree the phase's tree, so there is no resolution in
which anything could be introduced. The clean checkout keeps a person's edit in progress out
of a commit under a tool's name. The scope keeps the licence off the refs where the tool
*would* be choosing: a proposal a person has not reviewed, an evolution of a rigpa, a
resolution between electors. PHASES.md states the scope in the vendored prelude.

`phase_record.rs`'s `settle_merge_*` tests hold each refusal.

### 3 — The invariant is not policy-expressible, and RFC-0024 left that open for this

RFC-0024 shipped an authoritative policy layer: a corpus policy overrides a built-in guard by
package name and can therefore **loosen** it. It also drew the boundary and named what it deferred
([`0024-policy-as-code.md`](0024-policy-as-code.md), "Composition"):

> Disclosure is authoritative. **The constitution cannot be** […] a build that removed a refusal
> Article V imposes would be exactly that contradiction.
>
> So composition is a property of a **family**, not of the layer, and this RFC fixes it only for
> disclosure. When the constitutional family is built it needs the tighten-only composition
> declined above, and the open question is where that gets declared — in the policy itself, or in
> the Rust that owns the family. It is named here so that the disclosure design does not foreclose
> it, and left open because nothing yet needs it settled.

**This layer is what needs it settled**, and this RFC answers rather than inherits:

1. **What a run may author is not policy.** It is Rust, in the executor, with no override path. A
   corpus that could write an authoritative policy here could license its own runs to author
   `establish:` on the baseline, and the entire safety argument would become a config value. This
   is the contradiction RFC-0024 names, arriving through the door it left open.
2. **Tighten-only composition, for the constitutional family, is declared in the Rust that owns the
   family** — not in the policy. The reason is the one RFC-0024 gives for the boundary itself: a
   family whose composition rule is written in the artefact it composes can be loosened by editing
   that artefact. The Rust that owns a constitutional refusal is the only place the refusal cannot
   be edited out of.
3. **What *is* corpus-policy-governed:** step admission and throughput. Whether a step may run,
   how often, and how many proposal branches may stand open are judgements a corpus makes about
   itself, exactly like `escalate_after` — *"a value compiled into the binary would be one corpus's
   answer imposed on every other"* (`config.rs:52`). Those belong in policy. What a run may
   **author** does not.

The distinction to keep: **policy decides whether a run happens; it does not decide what a run may
say.**

### 4 — The manifest

`.yidam/capabilities.toml`. Per entry: `name`, `kind` (`connector` | `calculator`), how to invoke
it, `reads`, `writes`, the verb it authors, what it waits for, and how it ages.

```toml
[capability.low-flow]
kind   = "calculator"
run    = ["cargo", "run", "-p", "lowflow", "--"]
reads  = [".yidam/corpus/gage/**"]
writes = [".yidam/corpus/reach/**"]
verb   = "compute"
after  = ["gather-gages"]   # optional — what must be up to date first
ageing_days = 30            # optional — see §6
```

`writes` is load-bearing rather than documentation. It is what lets the executor refuse a step that
wrote outside its declaration, and what makes the operational/epistemic classification decidable
**before** the step runs rather than after it has already produced a tree.

`reads` is load-bearing on the same terms and in a way worth stating, because it has a consequence
a first reader meets as a puzzle: the step is invoked in a tree holding exactly what `reads`
resolves to, so **a capability must declare its own implementation**. The executor refuses a `run`
argument that names a tracked file the declaration does not cover, rather than leaving it to a
shell to report a missing file. Declaring it is also what puts the implementation in the input
state, so editing a calculator is what makes its step stale.

`after` is resolved and not advisory. A run plans the transitive closure and orders it, so a step
is never invoked against an upstream that had not run — and a step may not come `after` one
declaring an epistemic verb, because what that step writes lands on a proposal branch and is not
in the tree a dependent would be materialized from. Waiting for it would mean waiting for a person
to merge, which is not a thing a plan can contain.

Credentials are **named, never carried**. `vault/mod.rs` states the rule this inherits: a committed
file is not a place for a secret. A capability declares which secret it needs by name; the value
arrives from the environment.

### 4.1 — A capability whose output depends on weights pins them

*Specified 2026-09-20. Not built — see §4.1.6.*

Everything above assumes a step is a function of its declared inputs. `already_landed` says so
outright: a calculator *"that is not a function of its inputs — a clock, a random seed, a network
read it did not declare — would otherwise have its new output silently dropped on the grounds that
its inputs had not moved, which is the one failure that would make a receipt a lie."*

Model weights are a fourth item on that list and the only one a corpus would add **on purpose**. A
capability that classifies, embeds or scores is reproducible exactly to the degree that its
weights, precision, tokenizer and thresholds are fixed and recorded; without that, the same
`input_state` computes a different output sha on different hardware, and the commit that lands
records a change to the corpus that did not happen.

#### 4.1.1 — The precedent, and what it establishes

`embed.config.json` — `docs/domain-computer.md`, *"Embedding reproducibility"* — already solved
this once for the index:

> `model_file` matters as much as `model_id`: quantized and fp32 exports of the same model drift ~1e-2 per element, far beyond retrieval-safe tolerance.

Two things carry over. **A model identity is not a pin** — the weights file is half the answer and
the precision is the reason. And a tolerance that cannot be met is **declared rather than
widened**: sentence-transformers cannot load the quantized export, so its looser bound lives in
the fixture's `[known_delta]` section where a reader meets it, instead of the shared bound being
loosened until everything passes.

#### 4.1.2 — Fields on the manifest, echoed in the receipt. No new file.

```toml
[capability.tier-classifier]
kind   = "calculator"
run    = ["cargo", "run", "-p", "tier", "--"]
reads  = [".yidam/corpus/**"]
writes = [".yidam/computed/**"]
verb   = "assess"

[capability.tier-classifier.model]
id            = "Xenova/all-MiniLM-L6-v2"
revision      = "e4ce9877abf3edfe10b0d82785e83bdcb973e22e"
weights       = "b4c6…"   # content address of the weights, 64 hex — see 4.1.3
tokenizer     = "9a1f…"   # ditto, and it is not optional — see below
precision     = "q8"
output_digits = 4

[capability.tier-classifier.model.thresholds]
accept = 0.82
```

**Why not a file.** `embed.config.json` is written by a producer and read by three runtimes, and
carried into every index-bearing export; it is an *artifact of a build*. A capability's pin flows
the other way — a person declares it and one runner reads it — which is what a manifest is. And a
separate file is the one shape that fails unsafely, for the reason §4.1.5 gives.

**Why no change to the input state.** `Receipt::input_state` already *"takes the declaration whole
rather than field by field: every field of it is part of the identity, so a signature that
enumerated them would have to be revisited — and silently could not be — each time #472 adds
one."* A pin added to `Capability` is in the input state the day it exists, with no second place
to forget it. `manifest_sha256` covers the same bytes a second time; that redundancy is existing
behaviour and is left alone.

**The fields, and why each is there.**

| field | what it fixes |
|---|---|
| `id` | which model |
| `revision` | which state of it — a commit on the model host, **never a tag**. A tag moves, which is the defect `external-citation-pin-moved` reports one layer up and for the same reason. |
| `weights` | §4.1.1's finding as a field: the export, by content, not by name |
| `tokenizer` | the same argument on the input side. A tokenizer is a second set of weights and nobody thinks of it as one; two tokenizers disagreeing about a sentence is the same failure as two exports disagreeing about a vector, with no error signal either. |
| `precision` | `q8`, `fp16`, `fp32`. Named rather than inferred from a filename, because a filename is a convention of one model host. |
| `thresholds` | the number that turns a score into a decision. Untyped, per capability, for the reason a node's `properties` are: the vocabulary is the domain's, not this layer's. |
| `output_digits` | §4.1.4. |

#### 4.1.3 — Where the weights live: the catalog and the vault, which are one mechanism

Weights are not committed. RFC-0023 is the mechanism and its sentence is the design — *a vault
stores bytes, git stores the record of them* — and the record already exists. `CatalogArtifact`
carries `sha256`, `bytes`, `media_type`, `vault` and `redistributable`; `yidam vault push` and
`pull` already move exactly those bytes; `yidam vault verify` already re-hashes what is cached and
reports anything that is not what it claims.

Model weights are that object precisely. They are bytes obtained from somewhere, too large to
commit, with a routing question and — for a model licence — a real `redistributable` question that
a corpus must not be able to answer casually.

**So the pin carries the content address and nothing else about the bytes.** The catalog entry is
where they came from, how big they are, which vault holds them, and whether they may leave the
machine. One hash, two readers: the vault entry's recorded hash **is** the pin, rather than a
second copy of it that can drift.

Two consequences:

- A new check, `capability-model-unanchored`: a pin whose address no catalog entry declares. That
  is the join made checkable, and it is the same shape as `catalog-artifact-unroutable`.
- Before invoking, the executor resolves the address through the vault cache and refuses when the
  bytes are absent or do not hash to what was declared. `yidam vault verify`'s predicate, called —
  not a second one.

#### 4.1.4 — Declared output precision, and the honest account of what it buys

`output_digits` says how many significant digits the capability writes. It is **declared, not
enforced**: nothing here can check that a calculator rounded, and a check that tried would be
parsing the calculator's own output format.

What it buys is a falsifier, and the mechanism is already built. `already_landed` compares output
blobs by git object id, so a run whose inputs and weights are unchanged and whose output respects
the declared digit writes **no commit at all**. A capability that drifts below the declared digit
therefore lands a commit whose entire content is noise, visibly, on the next run — and the
question changes from *why did this number move?* to *the capability did not honour its own
declaration.* That is a smaller and answerable question, which is the whole of the claim.

#### 4.1.5 — The migration hazard, measured, and why the refusal is the right outcome

`Capability` is `#[serde(deny_unknown_fields)]`. A manifest carrying a `[capability.x.model]`
table therefore **fails to parse on every released binary**. Measured against `yidam 0.12.0`, with
the table appended to `examples/streamflow`'s manifest:

```
Error: parsing .yidam/capabilities.toml

Caused by:
    TOML parse error at line 25, column 22
       |
    25 | [capability.low-flow.model]
       |                      ^^^^^
    unknown field `model`, expected one of `kind`, `run`, `reads`, `writes`, `verb`
```

The blast radius, also measured: **every capability in that manifest stops running**, including
unpinned ones, because the refusal is at `Manifest::parse` and before `get(step)`. `yidam lint` is
unaffected — it reported `0 finding(s), no errors` on the same tree — so the gate survives and
only `run` is down.

**This is the correct failure, and it is the reason the pin is not a file.** The alternative is an
old binary that reads the manifest, ignores the pin, runs a model capability without verifying the
weights, and reports success — which is the exact defect the pin exists to prevent, delivered
silently. `deny_unknown_fields`'s own module doc already made this argument about `after`: *"A
binary that silently ignored an `after = [...]` it did not implement would run a dependent step
before the step it depends on and report success — the failure would be in the corpus, not in the
exit code."*

So: **upgrade the binary, then add the pin.** The order is forced, the error names the field, the
line and the accepted set, and `yidam --version` is the next thing a reader checks. What cannot be
improved is the message itself — a binary already released cannot be taught to say *this is a
field from a later version*, and claiming otherwise in this RFC would be describing a fix nobody
can ship backwards.

#### 4.1.6 — Why this is specified and not built

No capability in any corpus runs a model. Shipping the fields now would add a declaration nothing
reads and nothing writes, which is the shape this repository keeps finding at the end of a
measurement rather than the start of one. Three things should be true before the fields land:

1. **A real model capability exists**, so the pin is verified against weights somebody actually
   loads rather than against a fixture written to satisfy it.
2. **`capability-model-unanchored` has a subject** — a catalog entry holding those weights — so
   the join in §4.1.3 is exercised rather than asserted.
3. **The parity question is asked once**, in the form §4 already answers for the manifest: this
   stays Rust-only unless a second runtime loads the same weights, and if one does, the precedent
   is `embed_config`'s — a declared exception with a named non-SDK runner, not a fourth parity
   function.

The decision this RFC makes now is the shape and the migration, because both are cheaper to settle
before there is a corpus to migrate than after.

#### 4.1.7 — The pin and the route are the same argument

A capability that classifies is almost always epistemic — `assess`, `establish`, `revise` — so
§2.1 routes its output to `propose/<head>` and a person reads it before it reaches the corpus.
**The pin is what makes that review possible.** A reviewer asked to accept a proposal generated by
a model needs to know which weights, at which precision, above which threshold; without a pin the
honest answer is *some model, on whoever's machine ran it*, and the proposal branch is a formality.

#### No parity-surface change

The manifest parser stays Rust-only, and this RFC says so explicitly because an earlier draft of
#460 had it joining the parity surface.

No `.yidam/` config file has ever been a parity function. The ten are document and graph parsers;
`embed_config` is a declared **exception** with a section in `parity/README.md` naming the non-SDK
runner that reads it. RFC-0018 established that a new surface is a CLI surface and not a fourth
parity function, and RFC-0024 followed it and declared *"no parity-surface change"* in its header.
Admitting this one would mean three implementations that must agree, of a file no SDK consumes.

### 4.2 — What a calculator writes is read back by declaration

*Amended 2026-09-26 (#1028).*

`writes` is load-bearing on the way **in** — §4 says so, and the executor refuses a step that wrote
outside its declaration. It was nothing at all on the way **out**. `examples/streamflow` declared
two calculators writing `.yidam/computed/**`, both ran, both committed, and no surface in the CLI
opened the directory: `paths.rs` had no helper for it, `doctor` did not ask about it, and `embed`
walked past it. A computed answer could be produced, receipted and reviewed, and still not reach a
search. That is the failure shape in "Why the first thing built is not the manifest", arrived at
from the other end — not a surface with no consumer, but a **product** with no consumer.

**A file declares its own readability rather than being guessed at.** A top-level
`format_version: 1` and a `signals:` list whose rows each carry a `node:`:

```yaml
format_version: 1
method:
  rule: |
    A derived assertion travels only as far as the weakest claim beneath it.
signals:
  - node: gage/canyon-outlet
    travels_as: open
    downgraded: true
```

Every other key in a row is a signal about that node. Everything outside `signals:` is not read —
`method:` above is a calculator's account of itself, and a summary table beside it stays legal. A
file carrying no `format_version` is **listed and not read**, so a calculator whose output is a
report rather than a table is visible in `doctor` and silently ignored by `embed`, instead of
having to be either renamed or parsed on a guess.

Guessing was the alternative, and it was tried first: streamflow's disclosure calculator wrote a
`tiers:` block, and a reader inferring structure from shape read its three tier names as three
nodes. A wrong answer that parses is worse here than no answer, because the signal it invents is
attached to a node reference nothing else in the corpus uses.

**A row is keyed in the reference grammar (RFC-0032) and in nothing else.** `gage/canyon-outlet`,
`node/gage/canyon-outlet`, or the absolute form naming this corpus. The alternatives were a
class-scoped id and a bare filename, and the reason to refuse both is that either one is a second
permanent name for a node the corpus already names one way. A revision pin is refused rather than
accepted and ignored: a signal computed at a past commit is not a signal about the node as it
stands, and ignoring the pin would attach it as though it were.

**A signal name is repository-wide, and a collision is refused naming both files.** The rejected
alternative is a per-file namespace, which sounds safer and is worse: it makes a calculator's
filename load-bearing, so renaming the file renames every signal, and it gives each signal a second
permanent name at the one place — a query filter — where a short one is the whole value. Two files
claiming `tier` is one word meaning two things; `doctor` says so and names them.

**Validation is against the manifest, not against the directory.** A computed file is attributed to
the capability whose `writes` covers its path, and a file no declaration covers is reported. That
follows §6.1 exactly — the correspondence is declared, never inferred — and it is what makes
"which calculator asserted this, and has it run since its inputs moved" answerable from the
committed record rather than from a filename convention.

**Freshness is the receipt, read back.** §6 says freshness is `due`'s clocks and not a second
mechanism; this adds no third one. `doctor` reads the receipt committed at HEAD, recomputes the
input state from the working tree, and reports a step whose inputs have moved. It reads the receipt
from **HEAD** and not from disk for a reason found by running the command: §5's executor touches
neither the working tree nor the index, so between a run and the `git restore` that syncs a
checkout, a receipt on disk is the *previous* one. Reading disk made `doctor` answer *it has never
run against this corpus* in exactly the window where a run had just happened — and the honest answer
in that window is the other one: the result stands, the files are at HEAD and not in your checkout.

**Where a signal surfaces, and where it deliberately does not.** `yidam embed` attaches a node's
signals to its embedding record as a `signals` object, **absent** where there is none — additive, so
an index already built stays valid and a corpus computing nothing is byte-identical to before.
Signals are not folded into the embedded text: a boolean concatenated into prose is a token the
model has no use for and a fact a filter can no longer read. `doctor` gains a `computed` question
and `status --format json` the counts. What is **not** here is an index column, and that is
deliberate rather than pending: #1029 owns the local index schema, and `index-push` builds its
remote metadata from the local rows rather than from the embedding JSON, so filterable metadata
follows that decision instead of duplicating it.

### 4.3 — What a calculator is handed is resolved, not raw

*Amended 2026-09-27 (#1080).*

§4 says the step stands in a tree holding exactly what `reads` resolves to. That settles what a
step may see and says nothing about the **form** it sees it in, and the form was bytes. A
calculator over the corpus therefore began by writing a parser, and both of `examples/streamflow`'s
did: a regex over node YAML, and an awk `function resolve(base, t)` re-deriving link targets.

**A second resolver is the failure, not the awk.** `corpus/edges.rs`'s `resolve_target` is the one
answer the rest of the system gives — `yidam graph`, `yidam lint` and every reader go through it —
and a calculator that answered again could disagree with `yidam graph` about the same corpus with
nothing in the repository able to notice. The line count was the symptom; the duplication was the
defect, and it is the shape §4 already refuses everywhere else by making a declaration load-bearing
rather than advisory.

So the executor sets a fifth environment name beside `$YIDAM_IN`, `$YIDAM_OUT`, `$YIDAM_STEP` and
`$YIDAM_INPUT_COMMIT`: **`$YIDAM_GRAPH`**, naming a file that holds the corpus as `yidam` read it —
classes and their properties, nodes with their labels and properties, malformed nodes named as
such, and every link with its target already resolved to a repository-relative path.

**Tab-separated line records, and not `yidam graph --json`.** The obvious move is to reuse the
report the CLI already emits, and it is the wrong one. Every consumer of this file is a shell
script, and JSON parsed in awk is a worse parser than the YAML regex it replaces — the duplication
would survive the change in a less honest form. Line records have a reader in every shell: one
record per line, a leading field naming the kind, and a kind you do not know is a line you skip,
which is what lets the format grow without breaking a consumer. `graph --json` also carries no node
properties at all, and `claim_tag` — the value `travel-tier` exists to compute over — is one.

**It is sliced to the step's `reads`, and `exists` is not.** The file describes the nodes the step
may see, so it grants no view the scratch tree does not. But whether a link's target is present is
answered against the whole input commit: a target outside the slice is not missing, it is not this
step's business, and a calculator told otherwise would call every link out of its own subtree
broken.

**The digest is in the input state.** Changing how `yidam` resolves a link changes what every
calculator read, so it makes their steps stale — the same argument §4 makes for a capability
declaring its own script. That in turn forces one builder: `run` and `doctor` must agree about this
file or every step reads stale forever, so both call the same function, and a test says so.

### 5 — The executor writes the way `propose` already writes

The write half is not new code. `cmd/propose/write.rs` builds commits against a temporary index
(`GIT_INDEX_FILE`), and its module doc gives the reason, which applies here unchanged and with more
force:

> The reason is not tidiness: a command that stashed, branched, committed and switched back would
> fail halfway on a dirty tree and leave somebody's work somewhere they did not put it.

Four properties follow, and a run needs every one: it touches neither the working tree nor
`.git/index`; it is safe to run mid-edit; it writes objects and one ref; and it separates author
from committer, so the record says the tool drafted and a person ran it.

### 6 — Freshness is `due`'s clocks, not a second mechanism

A step's staleness is a fifth reading of machinery that already exists. `cmd/due.rs` reads four
clocks and refuses to compile an interval into the binary, for `config.rs:52`'s reason. This RFC
adds no interval type, no scheduler, and no second notion of "stale".

`due` gains the column it was always missing: what would discharge this clock, and whether anything
can.

**Two readings, and the second is declared.** A step is stale when what it reads, or what it
declares, is not what its committed receipt was computed from — §1's input state, asked before the
step is invoked rather than after, so a fresh step is skipped rather than run and thrown away. For
anything that is a function of its declared inputs that is the whole answer.

It is not the whole answer for a connector, whose input state can sit unchanged across a year in
which everything it describes moved. `ageing_days` is that case, and it is the catalog clock's
distinction exactly — *"An expiry does not claim the upstream changed. It claims nobody has
looked."* It is declared **per capability** rather than as a `[due]` key for the same reason a
source's TTL is declared on the source: reading it from a second place would be a second place to
set one number. The age is measured from the commit that last carried the receipt, which is the
clock the receipt deliberately does not hold.

A step re-run under an ageing rule whose answer had not moved still lands a commit, and that is
the intent rather than an oversight: the receipt names a new input commit, and that commit is the
record that somebody looked. The report distinguishes it from a step whose output changed, because
those are different events and only one of them is a change to the corpus.

That holds on the branch, and only there. An epistemic step lands on `propose/<head>` and the
branch does not move, so its re-run names the same head, builds the same receipt, and reproduces
the tree already proposed. Nothing lands. This is kept rather than worked around, because the
receipt carries no clock and a second clock would be a second place to read age from. The
pending proposal already holds the answer, and a person has not yet ruled on it. Until they do,
the step's age does not reset, so each run re-checks it. That is `due`'s direction for a clock it
cannot satisfy: the corpus that asked to be re-checked is owed the check, not reassured.

### 6.1 — A directory is not a capability

`crates-index` and `packages-index` reported on directories, so a crate implementing a connector
and a crate implementing nothing produced the same row — the first of the three symptoms in the
Problem section, and the one that survives longest because a table of directories looks like a
table of capabilities. Each row now names the capability that runs it and its kind, read from the
manifest, and an em dash where nothing declares it.

**The correspondence is declared, never inferred.** A capability claims a package by naming it in
`run` — the package name as a token, which is `cargo run -p <name>`'s own spelling, or a path at
or under its directory. Nothing guesses from a crate's name or its shape. #460's failure table has
that as *"a gather aligns schemas by name"*, and the answer is the same one: correspondence is
declared per thing, never inferred from resemblance.

The guard on this is discovery in both directions and carries no list: every declared capability
resolves to a file the repository tracks, and every implementation beside one is declared. Even
the directory implementations live in is discovered — it is wherever declarations point — so a
corpus that keeps its calculators somewhere else is covered by the same two assertions.

### 7 — On a cluster, the invariant is which pod holds the credential

§3 holds that what a run may author is not policy. On one machine that is Rust with no override
path: `cmd/run` routes by the verb's class and nothing in a manifest can change where a class
goes. #475 asked what that becomes when the run is split into pods, and the answer is that a
code path is not a permission. A pod running the same binary against the same manifest could
be handed a flag, a field or an environment variable, and the check would still be a check.

**The invariant is a mount.** A workflow is one `pin`, then for each step a `step` and a
`land`. The step pod computes: it fetches a pinned bundle from the vault, clones it into
scratch, invokes the capability, writes the receipt and builds the commit object — `cmd/run`'s
loop body, to the line, with the ref write taken out. It has no `--remote` and no `--branch`.
It mounts no git secret. What it emits is `{sha, class, verb, receipt, bundle}`, and a sha is
not a permission: the commit exists in a bundle in the vault and nowhere a ref can reach. The
lander is the one component that may update a ref and holds the only credential that can. It
reads the class off the commit's own subject, not off the record, and pushes to the branch or
to `propose/<input>` with a compare-and-swap. RFC-0026 §3's requirement — not expressible as a
manifest field or a policy override — is met by there being no field: the pod that could set
one cannot land, and the pod that lands does not read one.

**The test is an attempt.** A valid, well-formed commit, handed to the lander against a remote
the process cannot write, is refused in the remote's words, and the branch does not move. The
same record with the permission restored lands. Nothing in this binary agreed to refuse; the
credential was the whole difference. If that test ever passes because of a check, the
invariant has become a code path again.

**What crosses between pods is a git bundle, never a checkout.** #460 said a pod gets a pinned
read-only bundle and never a shared PVC. The epic's word was the vault's `.yiz`, and that
cannot feed a step: a `.yiz` is a tree, and a step needs the commit its receipt names as
`input` and the history `cmd/run` reads freshness from. So `pin` bundles `refs/heads/<branch>`
and `step` bundles `<input>..refs/yidam/out`, and both go into the vault content-addressed.
A `file://` vault on a `ReadWriteMany` claim is a store of immutable digests, not a working
tree, which is why it is not the shared volume the epic refuses.

**`due` is the admission gate, and staleness sits beside it.** `admit` reads `due`'s clocks as
`yidam due` reads them, then asks `run --dry-run`'s question of the manifest at the tip — `due`
has no clock for a receipt that no longer matches, because `due` predates receipts — and
counts the open `propose/*` branches against `[cluster] max_open_proposals`. That cap is the
throughput judgement §3 assigns to the corpus. A clock that is not owed submits no workflow:
the generated `CronWorkflow` carries `admit` first and a `when` on its verdict.

**The lander retries by re-parenting, and refuses by declaration.** A branch that moved
between the pin and the landing is the ordinary case on a cluster. The lander rebuilds the
commit on the new tip when the step's declared `reads`, the manifest and the config are
byte-identical at both parents, and refuses when they are not — a receipt over stale inputs is
not a receipt. The refusal is the next admission's stale step, which runs at the new tip. A
result the tip already holds is not landed again.

**Pod logs are not provenance.** A calculator's stderr is passed through to the pod's own for
whoever is debugging it, and recorded nowhere. Everything that matters is in the committed
receipt, on the ref the lander wrote.

**What is not built:** no shared volume holding a corpus; no operator reimplementing the DAG,
because Argo's DAG is the dependency graph and the manifest is generated from
`.yidam/capabilities.toml`; and no long-lived pod holding a checkout, because every pod clones
into scratch, does one act and exits. Nothing in #471 through #474 changed to accommodate this.

### 7.1 — The catalog runs on the cluster too, and the receipt says what ran

*Amended 2026-09-30 (#475).*

§7 shipped with the manifest's calculators as the only steps. `due` already read the catalog's
clocks, so admission could find a catalog entry overdue and submit a workflow that did nothing
about it. Three changes close that, and a fourth makes the record say what did the work.

**The catalog commands have a second write mode.** `catalog fetch`, `extract` and `reconcile`
committed on the current branch through the working tree, which a pod does not have. They now
take a writer: the working tree, which is still the default on a laptop and changes nothing that
ships, or a temporary index over a pinned commit. The temporary index is `propose/write.rs`'s
committer, not a third one. It builds each commit with `GIT_INDEX_FILE`, `write-tree` and
`commit-tree`, and moves no ref. Both modes refuse an epistemic subject before anything is
written. The author is `yidam catalog`, and the committer is whoever runs it — on a cluster, the
pod — the split `048e0d78` set for `run`.

**The built-in steps are one constant.** `cluster::builtin::BUILTINS` names `catalog-fetch`
(`refresh:`), `catalog-extract` (`extract:`) and `catalog-reconcile` (`reconcile:`), in that
order. The workflow generator emits them ahead of the manifest's plan, and `cluster step` and
`cluster land` resolve a name there before they read the manifest. The tests derive from the same
constant. A manifest that declares one of those names has no workflow: either reading of it would
be wrong.

This is not a way round #460 decision 9. A connector declared in a manifest is still refused by
`run` and by `cluster workflow`, because it would be this binary invoking an argv that reads the
world. The built-ins are not declared. The binary calls its own library code, and the only
connectors a pod runs are the three the constant names. A built-in's commits are folded into one,
carrying the receipt, and it emits the same `{sha, class, verb, receipt}` record as a calculator.
The lander does not know which kind of step built what it lands, and the missing write credential
refuses a built-in's sha exactly as it refuses a calculator's.

**The receipt records what produced the output.** `format_version` is 2. It adds `model`,
`version`, `config` and `image_digest`, each optional and absent from the YAML when it does not
apply. `version` is this binary's, for a step whose program is this binary: a built-in, or a
typed calculator it interprets. A shell step records none, because yidam only launched its argv.
`model` and `config` are for a dispatched elector, which is #477's. `image_digest` is taken only
from a reference pinned by `@sha256:`. The workflow passes the step the same parameter its
container runs, and a tag records nothing, because a tag names whatever was pushed last.

None of the four is in the input state. The input state answers *has this already run against
this corpus*, and a new binary or image is not a new corpus. Folding them in would re-run every
step at every upgrade.

The bump is additive, and that is tested against the released binary rather than argued. `mise
run receipt-compat` downloads `cli/v0.17.0`, checks it against the release's `SHA256SUMS`, and
has it read v2 receipts carrying all four fields. `run --dry-run` reads through `committed_state`
and must call every step fresh. `doctor` reads through `Landed` and must not call one stale. It
is its own CI job, because `ci-cli` does not reach the network.

**The step record does not carry the receipt's version.** The record between pods is
`CONTRACT_VERSION`'s. It names the receipt by path and copies none of its fields, so a receipt
bump is never a contract bump, and a lander a release behind still reads the record. A test reads
both key sets off the serialized structs and fails if the record gains a field the receipt has.

**What is not built.** In a pod, the bytes a fetch obtains go to that pod's cache, not to the
vault. `catalog-extract` in a later pod therefore records what it can read and skips the PDFs it
cannot, saying why. Carrying fetched bytes into the vault between pods is not part of this.

### 7.2 — What surrounds a workflow is a Kustomize overlay

*Amended 2026-09-30 (#1229).*

A generated workflow names four objects it does not create: a service account, two git secrets
and a vault. Until now they were a manual's `kubectl` lines, and nothing checked that the lines
created what the workflow named. They are now a Kustomize base and an example overlay under
`yidam/cluster/`, and a test builds the overlay and compares the result with the workflow.

**Kustomize, not Helm.** yidam already generates the one manifest that varies by corpus. What
is left is fixed objects under a per-corpus name, which is a prefix, not a template. A chart
would put a second renderer beside the generator, with its own values file that could disagree
with `[cluster]`. `kubectl apply -k` needs no tool the cluster does not already have.

**The base carries roles, not names.** Its objects are named `run`, `git-read`, `git-write` and
`vault`. An overlay's `namePrefix: yidam-<corpus>-` produces the names #1228 derives, and Kustomize
rewrites the RoleBinding's references to match. The prefix and the derivation are two statements
of one rule, so the test holds them to each other: every object the workflow names must be built,
and nothing else may be.

**Two facts the build settled.**

- *A one-shot `Workflow` cannot be in the overlay.* It carries `generateName`, and Kustomize
  refuses an object without `metadata.name`. So does `kubectl apply`. The overlay holds the
  `CronWorkflow`, which has a name, and a one-shot run is `kubectl create -f` after the overlay
  is applied. The cron workflow sits above the prefixed layer, or it would be prefixed twice.
- *The secret generator's hash suffix is off.* Kustomize rewrites references to a generated
  secret in the kinds it knows, and it knows none inside an Argo template. With the suffix on,
  the workflow mounts a secret that does not exist. The test fails if the suffix returns.

**The base is versioned with the binary.** A derived repository has no `yidam/`, so its overlay
names the base by URL at a `cli/v*` tag. The generator and the base it expects then come from one
release. CI builds only the in-repo path, since no released tag carries the base until the next
one.

**What is not built.** `yidam cluster workflow --kustomize` was proposed, to write the overlay as
well. Its best case writes a kustomization naming a tagged URL, which is one copied file. It
removes no step, so it waits for a corpus whose overlay shows one. `[cluster.names]` overrides
are patched by hand; no prefix produces them, and the test covers the derived names only.

### 8 — A gather asks peers a question and lands what they said, cited

#476 is the last of #460's children, and the one that crosses a corpus boundary. `tonpa` pins a
peer and `query --across` can read it, and neither can *ask* it anything: `--across` matches
class names by spelling, which is the alignment #460's failure table forbids, and it returns rows
rather than landing anything a corpus keeps. `yidam gather <name>` is the surface, and this is
the one-machine slice — a cluster fan-out reuses §7 and is its own child.

**The question is a query in the gatherer's own classes, translated per peer by a file a person
wrote.** `.yidam/gathers/<name>.toml` names a question in words, an RFC-0018 query, the property
whose value is the answer, an optional key, the local class to land as, and a `[peers.<name>]`
correspondence per peer mapping local class and property names to the peer's. The query is
checked against the local schema first, so a spec the gathering corpus could not ask itself is
refused before any peer is read. The translation rewrites each step's class and each predicate's
property, then runs through the same `check` and `execute` `--across` uses, once per peer and
against that peer's own schema. No anchor: it would rank by an embedding the peer did not
compute.

**What a peer's maps may hold.** A correspondence is read into the three maps a binding's layer
holds (RFC-0086 §9), and may be written either way. Written flat, a class maps to one class and
a property holds for every pair of classes. Written as a layer is, a class may map to a list of
the peer's classes, `properties` may be nested per pair of classes, and `relationships` may bind
a local relationship to the peer's, with a `direction` of `same` or `reversed`. With a
relationship bound, the query may hop over it and count it with `#rel` or `#^rel` (RFC-0084).
The peer is asked one translated query per combination of its classes, and every one or none:
a relationship the query names and the maps do not bind, a predicate one combination cannot
carry, or a class the query lands on with no `answer` or `key` bound makes the peer
`unaligned`. Two of one peer's classes answering under one key is still that peer's question.

**An answer is a citation, never an import.** Each matched value becomes an RFC-0019 `cites:`
entry — package, node, the bundle manifest's `commit`, and a span quoted from the node's own
bytes, `prop: value` where that form is there verbatim and the bare value where YAML quoting kept
it out. Before landing, each entry is put to `citations::findings` — the predicate the four lint
checks filter — and one the gate would fault is not landed; its node is reported `unquotable`.
No `tag` is written: a peer's standing is the peer's, and the weakest-claim rule cannot be
computed across the boundary. No `links:` entry is written, no node is copied, and no property
of the landed node records a value of its own.

**Disagreement is a second question, not a resolution.** Two peers disagree when rows with an
equal key carry different answer sets. Each such key lands a second `?` node citing every answer
given under it. Choosing between them is the resolution Article V confines to a sangha; a
peer that disagrees with *itself* is that peer's question and is not compared.

**Every peer has an outcome, and absence is one of them.** `answered`, `empty`, `unaligned` (a
class, property or relationship the correspondence does not reach, or one the peer does not declare, or a
translated query the peer's schema rejects), `refused` (a path dependency — a working tree has no
commit to cite — or a bundle whose manifest records none, or one that is not what `tonpa.lock`
pins), `missing` (named, not installed) and `undeclared` (installed, not named). The report
carries all of them, and so does the landed node's description, so a reader of the corpus alone
can see who was not heard from. A gather that silently asked fewer peers than it names would read
as a consensus it does not have.

**It writes the way §5 writes.** One `open:` commit per question node, authored `yidam gather`,
built on a temporary index from `HEAD`, on `propose/gather/<name>/<head>`. `.yidam/` must be
committed, for `propose`'s reason. The tree is built first: if `HEAD` or the branch already holds
exactly it, nothing is committed and no ref moves, so a repeat over unchanged peers writes
nothing. A branch holding a different answer is refused without `--force`.

**Each peer's answer has a receipt.** `.yidam/runs/gather/<name>/<peer>.yml` is written for each
peer that answered or came back empty, in `format_version: 2`. It records the gather spec's
bytes, the peer's `bundle.yiz` where its hash is known, the pin as the input commit, and the
nodes that cite the peer. These receipts land in the gather's first commit.

**What is not built.** Locally nothing is fetched: a gather reads what `tonpa install` left, and
a bundle's lock hash is checked rather than refreshed. §8.1 is the cluster path, which does fetch.
Open question 1 — how a corpus declines
to be gathered from — stays open; a gather reads only what a peer published.

### 8.1 — On a cluster, each peer is asked in its own pod

*Amended 2026-09-30 (#1217).*

A generated workflow gives each gather in `.yidam/gathers/` four tasks after the last step. They
all read the pin that step's land moved.

- **`cluster survey <name>`** plans the gather at that pin. Peer names come from `tonpa.lock`,
  because a pod has no `tonpa install` behind it. Each planned peer gets an *ask*: its lock `url`
  and `sha256`, the manifest commit it is pinned to, and the query **already translated** by the
  correspondence. The correspondence file is still the only place that knows both vocabularies,
  and an asker never reads it. Peers that cannot be asked get their outcome here: `undeclared`,
  `missing`, `unaligned`, or `refused` for a path dependency or a lock entry with no commit.
- **`cluster ask`** runs once per ask, as a `withParam` fan-out with `continueOn: failed`. It
  takes the peer's bundle from the vault when `has` answers yes. Otherwise it fetches the lock
  `url`, checks the bytes against the lock's sha256, and only then `put`s them in the vault. It
  unpacks the bundle and refuses an entry that would leave its directory. It checks that the
  manifest's commit is the pinned one, runs the translated query, and puts one record in the
  vault. A pod that fails on a fetch, a hash, a manifest or a parse still writes a record,
  `refused` with the reason.
- **`cluster gather <name>`** re-plans at the same pin and holds every record to that plan. A
  record that is absent, from another format version, for a different ask, or citing a package
  or commit other than the one pinned makes that peer `refused`, and the peer stays in the roll
  call. It builds §8's tree with the same functions a local run uses, so the same pins give the
  same tree, and a test compares the two. If that tree is already the pin's own tree, it builds
  nothing.
- **`cluster land`** takes a step record named `gather/<name>` as a gather. It refuses the
  record unless the commits run linearly from the pin, and every commit is `open:`. It also
  refuses any change that is not an addition under `.yidam/corpus/**/gather-<name>*.yml` or
  `.yidam/runs/gather/<name>/`. It pushes to `propose/gather/<name>/<pin>` with an empty lease
  and computes that name itself, because short-sha width varies from clone to clone. If the
  branch already holds this tree, nothing lands. If it holds another tree, the land is refused.
  The lander is the only pod with a write credential, as §7 requires.

Checking only the commit's class would not have been enough. `classify_commit` is total, so an
unlisted verb such as `chore:` is epistemic and would have been proposed. A gather opens questions
and does nothing else, so its lander accepts only `open:`.

### 8.2 — An intersection's record lands from a pod

*Amended 2026-12-06 (#2286).*

RFC-0079's landed record was written by `intersect run <name> --land`, on the current branch of
a working tree. A generated workflow now gives each binding in `.yidam/intersections/` a step
named `intersect/<name>`, after every capability. Its decisions are RFC-0079's second amendment.
What it asks of this RFC's pods is below.

- **`cluster step intersect/<name>`** clones the pin and installs each dependency seat from its
  lock, as `cluster ask` installs a peer: from the vault when `has` answers yes, otherwise from
  the lock `url`, checked against the lock's sha256 and then put in the vault. A pinned path
  dependency has no bundle, so the pod refuses it, and `cluster workflow` makes no step of a
  binding over a path dependency (RFC-0079's third amendment). The pod then runs what `--land` runs, with
  the same refusals, and writes the record through §7.1's detached writer. A pin that already
  holds those bytes builds nothing.
- **`cluster land`** takes a step record named `intersect/<name>` as an intersection. The commit
  must have one parent, the pin. Its verb must be `compute`, its author `yidam intersect`, and
  its one change, an addition or a modification, must be that binding's record. It goes to the
  branch with a lease. A moved branch is re-parented over only when every path the record rests
  on, as the binding at the pin names them, has the same blob at the new tip. Otherwise it is
  refused, as a capability's is when the move touched what it reads.

The step pod reaches only the vault unless the binding has a dependency seat. Then it may also
fetch that seat's bundle, so its template is its own and labelled for the internet, as
`catalog-fetch`'s is.

### 9 — An elector run is defined before a cluster defines it

#477. An agent seat's positions were written by whatever an operator launched, and nothing
recorded what ran. A pod has an image and a digest, so a cluster would have supplied a definition
by accident. `yidam dispatch <question> --seat <name>…` is the definition, on one machine.

**Everything is read at the seat's tip.** The seat declares its occupant in
`.yidam/sangha/dispatch/<name>.toml` on its own branch. The declaration gives the model and
version, the argv, the `reads` globs, and the `config` globs whose files are its operative
configuration. The registry row and the corpus the elector is handed are read at that tip as
well. That is *"the state of the agent that held it"*, which is what `independence:` is derived
from.

**Registry first.** The dispatcher refuses a seat whose row does not already describe the
occupant. `Model`, `Version` and `Config` must be filled in and must agree with the declaration.
`Config` is compared with the sha256 of `{run, files}` over the configuration files, and a prefix
of at least seven characters matches. A run never writes the registry, so a model bump is an
update a person commits before the next dispatch. A human seat is refused, because a person
answers for their own seat.

**The run is §2's shell arm.** The declared `reads` are checked out of the tip into a scratch
tree. The elector is handed `$YIDAM_SEAT`, `$YIDAM_QUESTION`, `$YIDAM_POSITION`, `$YIDAM_MODEL`,
`$YIDAM_MODEL_VERSION` and `$YIDAM_CONFIG` beside the usual four. It may write its position and
its seat's commitments file and nothing else. An out-of-scope write fails the run, and so does a
run that writes no position. The capability is constructed by the dispatcher as a connector. It
is never declared in `capabilities.toml`, so `run` still refuses every connector.

**A position is epistemic, so it is proposed.** It lands as `open:`, or as `revise:` where the
seat already holds a position on the question. The branch is
`propose/elector/<name>/<question>/<tip>`, parented on the seat's tip and authored
`yidam dispatch`. The receipt is written beside the position at `.yidam/runs/elector/<name>.yml`,
with v2's `model`, `version` and `config`. Repeating over an unchanged tip writes nothing, and a
branch holding a different answer is refused without `--force`. The seat moves only when whoever
answers for it takes the commit. An unkeyed seat fast-forwards. A seat whose row binds a key
runs `git cherry-pick -S`, because the dispatch commit is unsigned and
`elector-signature-unverified` gates on an unsigned tip. Nothing here moves a seat, authors
`resolve:`, or merges.

**The receipt corroborates and never derives.** `independence:` is still derived from registry
rows alone. A test pins that removing the receipts, or committing ones that disagree, leaves it
unchanged. `elector-receipt-disagrees` (warn) reads a receipt and the registry at the same tip.
It reports a model, version or config that differs, and a value the row leaves blank. Tips come
from each seat's current branch and from every tip a resolution names.

**No count of positions.** Three seats under one configuration are one position read three
times. The report lists the seats and derives `independence:` over the ones that ran, with the
lint's own function, so three dispatches of one configuration read `shared-configuration`. It
never reports how many positions it produced.

**What is not built.** There is no cluster arm. A pod would run this same definition, and its
image digest would be one more receipt field. Nothing transports a position between seats, and
nothing signs.

### 10 — `index:`, `bundle:` and `regen:` are authored by the command that wrote the tracked file

*Amended 2026-09-30 (#1215).* The measurement table left three verbs at *artifact only*: a
command wrote the bytes and a person typed the subject. Each now authors its own commit when
given `--commit`. The commit goes through the operational writer in `cmd/operational.rs`, which
the catalog commands use too. It refuses an epistemic subject before it writes anything. It
commits only the paths it names, from the working tree, and leaves other staged work where it
was. It refuses a named path that already carries uncommitted edits. A re-run that changes
nothing commits nothing.

What gets committed is the tracked file the command changed, and nothing else:

| Verb | Authored by | What the commit holds |
|---|---|---|
| `regen:` | `yidam regen --commit` | the files whose REGEN blocks the run rewrote |
| `index:` | `yidam vault push --index --commit` (or `--embeddings`) | the artifact's entry in `.yidam/index.lock`: sha256, bytes, vault, and the embedding model |
| `bundle:` | `yidam vault push --bundle --commit` | the bundle's entry in `.yidam/index.lock` |

**`index-build` and `bundle` write no commit.** `.yidam/index/` and `.yidam/bundle.yiz` are
gitignored in a derived repository. Their bytes stamp the HEAD they were built at and the time,
so no two builds agree and a tracked copy would never settle. RFC-0023 already gives the
answer: a vault stores the bytes, and git stores the record of them. The record is the lock
entry, and `vault push` is the command that writes it. A verb whose output is not tracked writes
no commit. It does not start tracking a file in order to have one.

Each command commits under its own author, `yidam regen` or `yidam vault`, as `propose`,
`run`, `phase` and `catalog` already do. `phase settle` refreshes blocks without
committing them. `phase settle --merge` commits them first under `yidam phase`, ahead of the
merge it writes. The index workflow in
`sadhana/github/workflows/` runs `vault push --index --commit` and pushes what it authored. It
used to type the subject itself.

## What this does not do

- **It does not schedule.** `mise` and CI decide when; `due` answers what is owed. This answers what
  happened.
- **It does not synthesize.** No run merges a branch, resolves a tension, or closes a question.
  Article V is the ceiling and RFC-0009 owns the question of who may execute a resolution.
- **It does not replace the agent.** `PHASES.md` says the agent directs which connectors and
  calculators to invoke and synthesizes their outputs into corpus nodes. That stays true. What
  changes is that the invoking becomes an act the repository can record.

## Why the first thing built is not the manifest

The failure this repository keeps finding is *a surface with no consumer*: the fixture directory no
runner reads, the mechanism with no path to a user, the documented capability nothing demonstrates.
A manifest format with no executor is exactly that shape, and it would pass every gate while
asserting nothing.

So #471 declares **one** calculator in `examples/streamflow`, invokes it, commits its output as
`compute:`, and writes the receipt — no dependency resolution, no clocks, no second step.
Everything after it is generalisation of something that already works.

Two constraints on that first slice, both learned here:

- **The fixture must be git-tracked.** `tests/suite/example_corpus.rs` treats an untracked file under
  `examples/*/.yidam/` as ungated — *"nothing here runs against it"*.
- **streamflow proves the mechanism only.** It is 8 nodes; it could not carry the retrieval claim
  in #264 and it cannot carry a throughput one. No performance claim rests on it.

## Open questions

1. **How does a corpus decline to be gathered from?** #476's cross-corpus gather reads a peer at a
   pin, through a bundle that peer published — and publishing is currently the whole of the consent.
   That is probably right inside one organisation and probably not past that boundary. Named here
   so the gather design does not foreclose it, and left open because nothing yet needs it settled.
2. ~~**Does a write-capable MCP tool live in the existing tier or a new one?** RFC-0005 froze thirteen
   tool names and every one reads. #474 adds the first write-capable surface, which is a contract
   change rather than an addition. The refusal shape already exists — `refuse_unbacked` in
   `cmd/serve/tools.rs` declines a tool a server does not declare — and should be reused rather
   than re-invented. #426 records that the ChatGPT connector wants two specific names against
   RFC-0005's thirteen; whatever is decided must not make that worse.~~ **Settled by
   [RFC-0029](0029-write-tier.md) §2.1** (struck 2026-11-05, #1441). The mechanism is the existing
   one, with one new tier, `act`, which differs from the others in a single rule. Other tiers are
   declared whenever the server can back them. `act` is declared only when the deployment's
   configuration says `[serve] act = true`, and is never inferred. The refusal is
   `refuse_unbacked`'s frozen shape, reused. `cycle` sits in the same tier (§2.3), so a "next act"
   never reaches an agent on a surface where it cannot act. #426's constraint is corrected in
   §2.4, because RFC-0027 retracted its premise.
3. **Where does a receipt live when a corpus has no vault?** The record is committed either way.
   Whether the *outputs* a receipt names must be retrievable, or may be absent with the receipt
   still standing as provenance, is not settled. RFC-0023's answer for catalog artifacts — a stale
   vault cannot lie, because the digest is in the commit — probably transfers, and has not been
   checked against a computation whose output nothing else references.
