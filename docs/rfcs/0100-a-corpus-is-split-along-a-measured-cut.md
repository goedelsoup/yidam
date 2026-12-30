# RFC-0100 — A corpus is split along a measured cut, and an edge crosses it as a pinned seam

- **Status:** Accepted
- **Commands:** `tonpa split`
- **Surface:** `check seam-unresolved`, `check seam-unlicensed`, `check seam-pin-moved`, `check seam-unpinned`
- **Track:** I83
- **Relates to:**
  - #2689, which this answers in part. "What this does not touch" says which of its questions are left.
  - #2690 (parent epic).
  - RFC-0019 (`cites:`). It rejected a foreign node as an edge target, with three reasons. §2
    keeps the rule for `links:` and answers each reason for a new key.
  - RFC-0018 (the query surface)
  - #268 (`--across`). A query runs once per corpus, so no hop can cross. §2.5 keeps that and joins two runs.
  - RFC-0063 (a pinned path dependency). §1.4 pins the new dependency the way it does.
  - RFC-0093 (`migrate`). §1.2 composes with `migrate split`, and §1.5 uses its rule for
    drafting a decision record.
  - RFC-0077 (`covers`)
  - RFC-0076 (other names). §3 reads both across the dependency set.
  - The RFC-0092 draft leaves the choice of corpora to the session host. §3.4 keeps that answer.
  - The [RFC-0083 draft](https://github.com/goedelsoup/yidam/blob/510400335a377dfba8284d486b9fbd55b6f69bcb/docs/rfcs/0083-tonpa-has-no-registry.md)
    argued against a registry for dependency names. [PR #2331](https://github.com/goedelsoup/yidam/pull/2331)
    closed without merging.
  - RFC-0098 (`answer`). Its router reads what §3.1 reports. Nothing there is changed.
  - #476 (`gather`)
  - RFC-0079 (`intersect`). These two reads already span corpora. Neither is changed.
- **Versioning layers touched:**
  - **The bump.** Phase 0 adds one subcommand, `tonpa split --dry-run`, marked experimental
    (#2799). It adds no key, check or file. Phase 1 adds `covers --across` and one argument on the
    MCP `covers` tool, under contract 0.68.0 (#2800). Phases 2 to 4 are not built, and each is
    still a reason to stop.
  - **CLI, when built.** Minor. One subcommand, `tonpa split`. `covers` and `query --across`
    change what they report.
  - **Node model, when built.** Minor. One optional key on an instance, `seams:`, and one
    optional key on a class's edge declaration, `package:`.
  - **Reports.** Four lint checks, a `seams` section in `covers`, and `seam` on a query row.
  - **Prelude.** `agent-conduct.md` and GRAPH.md state the seam rule. The rule on `links:` and
    on claim tags is unchanged.
  - **Bundle format.** `manifest.yml` gains `lineage` where a corpus has one.
  - **MCP contract.** `covers` gains `across`. `get_node` returns `seams:` because it is part
    of the node.
  - **Lock, index format, SDKs' parity functions.** None. Open question 5 asks about parity.
- **Parent epic:** #2690
- **Downstream reference case:** `city-engine` and the six corpora it depends on. The Problem
  section measures them.

## Summary

A corpus cannot be split except by hand, and a split by hand loses every edge that crossed the
cut. This RFC proposes three things, and the order matters.

1. **A cut is measured before it is made.** `yidam tonpa split --dry-run` names the classes to
   move and reports what the cut would cross. It writes nothing.
2. **An edge may cross a boundary as a seam.** A seam is a new key on a node, `seams:`. It
   names a node in a pinned dependency and a relationship the host's own class declares. Only
   `--across` follows it. `links:` keeps RFC-0019's rule unchanged.
3. **A question that spans corpora says so.** `covers --across` reports which corpus names
   each word of a question. A class that lives in a dependency is named, not reported unknown.

`tonpa split` without `--dry-run` is built last. It moves the classes into a new repository,
declares the dependency, and turns each crossing edge into a seam.

## Problem

Evidence is at `ef1c93be` for this repository. **Measured** is a count I took with a script
over a derived corpus at the commit named. The script reads each instance's `links:` block
with a regular expression. It is not the CLI's edge reader. **Surveyed** is from reading the
code or the docs.

### No command splits a corpus, and no document says how

**Surveyed.** #2689 states it: no design for partitioning one corpus exists. `migrate split`
divides a class within one corpus (RFC-0093 §6). `clone` copies the template into a new
directory. `tonpa add` declares a dependency. Nothing connects them.

A split by hand is four steps: a new repository with its own genesis, the class files and
instances moved, the dependency declared, and every crossing edge rewritten. The last step
is the cost. Nothing finds the crossing edges, and nothing may keep them.

### A cut crosses most of the edges, and they do not all run one way

**Measured**, `land-use-activity` at `4f2110f`: 1,062 nodes, 17 classes, 1,658 typed edges.
Only 31 edges join two nodes of one class. Any cut along class lines therefore moves edges
by the hundred.

| Class moved alone | Nodes | Edges leaving it | Edges arriving |
|---|---|---|---|
| `parameter` | 686 | 883 | 0 |
| `profile-point` | 208 | 208 | 0 |
| `model` | 9 | 83 | 687 |
| `finding` | 25 | 109 | 212 |

`parameter` is two thirds of the corpus and every one of its crossing edges points out of it.
`model` is nine nodes and is pointed at 687 times. The two cuts are not the same kind of
event, and nothing reports the difference today.

**Measured**, `traffic-design` at `7c568cb6`: 744 nodes, 22 classes, 2,152 typed edges, 234
within a class. No class there has edges running one way only except `parameter` (218 out,
none in).

Sources are shared across a cut as well. In `land-use-activity`, `parameter` cites 21 catalog
entries, and all 21 are also cited by another class.

### A crossing edge has nowhere to go

**Surveyed.** A foreign node may be read and may not be an edge target. RFC-0019 argued that
rule and `agent-conduct.md` states it. The query surface enforces it by construction:
`cmd/query/mod.rs` runs a query once per corpus, so that "no execution ever holds two
corpora's nodes at once".

What a host may write is `cites:`: a package, a node, a commit and a verbatim span. A
citation is not traversable and is not a relationship. It says a local claim leaned on a
sentence. It cannot say that a parameter belongs to a model.

**Measured**, `city-engine` at `ea2e3112`: 368 nodes, 7 classes, and six pinned path
dependencies holding 2,577 nodes between them. It is the one derived corpus that composes
others, and this is what it wrote in place of an edge:

- No node carries `cites:`.
- 308 of the 368 nodes name a dependency in prose.
- A class, `corpus-binding`, exists to stand for a dependency. It has six instances, one for
  each. Each carries the dependency's name and commit as two string properties.
- 62 asks are filed under `.yidam/asks/`, 13 of them open.

The host needed to say that a component reads a corpus. It could say so only of the corpus
as a whole, in a node it invented, joined by a string no tool resolves. Earlier it had kept
67 mirrored class files for the same reason (`c315b96a`).

### A question that spans corpora is noticed by spelling

**Surveyed.** An empty query offers `--across` when a dependency holds the class asked for.
`absence.rs` decides that by looking for a directory of that name in the dependency's
corpus. A dependency that calls the class something else is not found. `gather` and
`intersect` solve the same naming problem with a declared correspondence, and the hint reads
neither.

`covers` says which words of a question a corpus names. It reads one corpus. A question
whose words are half here and half in a dependency reads as half covered, with no word on
where the rest is.

## Proposal

### 1. The cut

#### 1.1 The report comes first

```sh
yidam tonpa split --dry-run parameter profile-point --into ../land-use-parameters --as dependent
```

The report is the first deliverable, and it is useful with nothing else built. It gives:

- the nodes and classes that would move, and the ones that would stay;
- the crossing edges, counted by relationship and by direction;
- the catalog entries cited from both sides, and the ones cited from one;
- the class edge declarations that name a class on the other side;
- the decisions, skills, bench questions and bindings that name a moved node;
- which side would have to hold the seams (§1.3), and whether that side can.

It exits 0 and writes nothing. `--format json` gives the same fields.

#### 1.2 A split names classes

The arguments are class names. Every instance of a named class moves, and no instance of
another class does. A split never infers its members, which is the rule `migrate split`
follows for a class.

To move part of a class, divide the class first with `migrate split`, then split the corpus
along the new class. Each step is one reviewed event with its own record.

#### 1.3 One side depends on the other

A dependency runs one way. RFC-0019 argued why: a producer whose build a stranger's citation
could break has handed strangers a veto. So after a split, every seam is written by the side
that depends.

`--as dependent` makes the new corpus depend on the origin. `--as dependency` makes the
origin depend on the new corpus. One is required. There is no default, because the report
in §1.1 is what tells a person which is right.

An edge that already runs from the dependent side to the other becomes a seam as written. An
edge that runs the other way is rewritten from the far end, with `direction: in` on the
seam. The node that used to write it loses the link, and the report counts those.

For `land-use-activity`, moving `parameter` and `profile-point` with `--as dependent` rewrites
no edge from the far end. Moving `model` either way rewrites 83 or 687.

#### 1.4 What the command writes

Without `--dry-run`, and only on a clean tree:

**In the new repository**, which must not exist:

- The template, as `clone` writes it, at the origin's pin.
- The moved classes and their instances, at the same paths.
- A copy of each catalog entry a moved node cites. A source is copied, not moved, when both
  sides cite it.
- The origin's `universal.yml`, its constitution, and its elector register.
- The decision records a moved `[verified]` claim rests on (RFC-0091).
- `lineage` in `.yidam/config.toml`: the origin's `genesis_hash`, and the commit the split
  was made at. `manifest.yml` carries it into a bundle.
- One genesis commit. The repository is bootstrapped, so `.yidam.toml` is not left behind.

**In the origin**, as one `migrate:` commit:

- The moved instances and class files are removed.
- `tonpa.toml` gains the new corpus as a pinned path dependency, with `rev` at its genesis
  commit. Under `--as dependent` the new corpus gains the origin, pinned at the split commit.
- Each crossing edge becomes a seam (§2), on the side §1.3 names.
- Each class edge declaration that named a moved class gains `package:` (§2.2).

History is not rewritten. The moved nodes' history stays in the origin, and `lineage` says
where. A filtered history would give a new corpus commits dated before it existed.

#### 1.5 The decision is recorded on both sides

A split is a decision of the origin's sangha. The command takes `--decision <id>` as
`migrate` does. Without it a record is drafted, with its `rationale` left `[open]`, and the
draft is reported. The new corpus receives the same record, so its first commit says why it
exists.

Claim tags on moved nodes stand. The electors who settled them are the new corpus's electors
on its first day, and `lineage` names the register they were settled under. What that
register becomes afterwards is the new corpus's business.

#### 1.6 Refusals

A split is refused, with the count, where:

- a named class does not exist, or every class is named;
- `--into` exists;
- the tree is dirty, or the corpus fails `lint` before the split;
- the side that must hold the seams is a corpus this command cannot write.

### 2. The seam

#### 2.1 A key of its own

```yaml
class: parameter
label: Trip rate, general office
seams:
  - package: land-use-activity
    node: model/ite-trip-generation
    relationship: parameterises
    commit: 4f2110f
links:
  - target: ../profile-point/office-am-peak.yml
    relationship: sampled-at
```

| Field | Required | What it says |
|---|---|---|
| `package` | yes | the dependency, as `tonpa.toml` names it |
| `node` | yes | `<class>/<name>` in that dependency |
| `relationship` | yes | a relationship this node's class declares toward that package |
| `commit` | yes | the dependency's commit the seam was written against |
| `direction` | no | `in` where the far node is the subject. Default `out` |

A seam is not a link. It sits beside `links:` and `cites:` and is read by neither's reader.

#### 2.2 The class licenses it

A class's edge declaration gains one optional key:

```yaml
edges:
  - relationship: parameterises
    target: model
    package: land-use-activity
    direction: out
```

`target` is then a class of that dependency, by the dependency's own name for it. A seam
with no such declaration is `seam-unlicensed`. The declaration is an ontology change, so it
arrives by a `decide:` commit like any other.

This is the part RFC-0019 said `cites:` could not ask of a class, and it was right about
citations. Which corpora a claim may lean on is a governance question. Which classes a
relationship may reach is what `edges:` has always answered.

#### 2.3 What a seam claims

A seam is a local claim. This sangha asserts it, tags it and is accountable for it. It says
that this node stood in this relationship to that node, as that node was at that commit.

It rests on the far node's existence and class at the pin. It does not rest on the far
node's content, and it borrows no tag. A claim about what the far node says is a `cites:`
entry with a span, and a node may carry both. A `[verified]` claim is not discharged by a
seam, for the reason it is not discharged by a citation.

#### 2.4 The three objections, answered

RFC-0019 rejected "foreign nodes become edge targets" on three counts.

- **Every traversal would have to learn to skip it.** A seam is not in `links:`. A reader
  that does not know the key never sees it, which is the safe failure.
- **A link has nowhere to put a pin.** A seam has `commit`, and it is required.
- **A corpus cannot revise a class it does not own.** It does not have to. The host declares
  the relationship in its own class file and names the far class as a target. When the far
  class is renamed or retired, the host's declaration fails a check at the next
  `tonpa update`. The producer owes nothing and learns nothing.

So this RFC amends RFC-0019's rejection and keeps its rule. A foreign node is still never a
target in `links:`.

#### 2.5 Only `--across` follows it

`query`, `neighbors`, `paths` and `graph-check` do not follow a seam by default. Under
`--across`, a hop over a seam's relationship ends the run in the host and starts one in the
dependency, at the named node. The two runs are joined on that node. No run holds two
corpora's nodes, so the property `cmd/query/mod.rs` argues for is kept.

A row reached over a seam carries `origin`, as every foreign row does, and `seam` with the
commit. Where the lock has moved past that commit, the row says so.

A seam is followed one corpus deep. A dependency's own seams are not followed from the host.

#### 2.6 Four checks

All four run in the light build, and mirror the four `external-citation-*` checks.

| Check | Severity | Fires when |
|---|---|---|
| `seam-unresolved` | Error | the node is absent from the dependency as installed |
| `seam-unlicensed` | Error | no edge declaration covers it, or the far node is not of the declared class |
| `seam-pin-moved` | Info | the lock's commit differs from the seam's `commit` |
| `seam-unpinned` | Warning | the package is a live path dependency |

There is no drift check, because a seam quotes nothing. `seam-pin-moved` is discharged by
reading the far node at the new pin and moving `commit`.

### 3. A question that spans corpora

#### 3.1 `covers --across`

`covers --across` looks each word up in the host and in every installed dependency. Each
matched line names the corpora that matched it. A summary line, `spans`, lists the corpora a
fully covered answer would need.

It stays advisory and exits 0. No model and no index are involved, as today. The MCP tool
gains the same argument.

#### 3.2 The hint reads names

`absence.elsewhere` stops looking for a directory. It asks each dependency whether it names
the class: by slug, by label, or by one of the other names RFC-0076 lets a class declare.

#### 3.3 A declared class is not an unknown one

A query step that names a class the host knows only through an `edges:` entry with
`package:` is not answered "unknown class". It is answered with the package that holds it
and the `--across` form of the same query.

#### 3.4 Only declared corpora are routed to

Nothing here lists the corpora on a machine. [RFC-0092 §2.4](0092-a-session-names-the-corpus-it-holds.md#24-what-stays-with-the-host)
leaves that list out of the session protocol. A split does not need it either.
Every split leaves a declaration on the side that depends, so the question
"does this span the part we carved out" is answerable from `tonpa.toml`.

The other side is not told who depends on it. A person asking there holds both roots in one
session, which RFC-0092 §3 provides.

## What this does not touch

- **`links:`.** Its reader, `dangling-edge`, and the rule that a link stays inside the
  corpus.
- **`cites:` and its four checks.**
- **Claim tags.** No tag is computed from a foreign one.
- **`gather` and `intersect`.** They compare and judge across corpora. A seam relates.
- **The rest of #2689.** Class namespaces, nested instances, a nested catalog, parallel
  fetch and the vector index decision of RFC-0033 §8.4 are not decided here.
- **Merging two corpora.** The inverse is a separate design.

## Migration & compatibility

Nothing changes for a corpus that never splits and writes no seam. `seams:` and `package:`
are optional. A binary older than this RFC ignores both, because neither an instance nor a
`ClassEdge` denies unknown keys. It then reads the declaration's `target` as a local class
that does not exist. So a corpus that writes one raises its `cli_ref` first.

A corpus that already composes others by hand, as `city-engine` does, is not migrated. Its
`corpus-binding` nodes remain legal. Phase 3 measures whether it adopts seams.

## Alternatives considered

- **Split and convert every crossing edge to `cites:`.** It needs no new key. Rejected
  because a citation needs a span and an edge has none to give, and because 883 untraversable
  citations is the loss this RFC is about.
- **Seams inside `links:`, marked by a `package:` field.** RFC-0019 rejected it and the
  reasons hold. A reader that forgets the field crosses the boundary silently.
- **A correspondence file per dependency, as `gather` has.** It would let a seam name a local
  class that a map translates. Rejected for now: a seam names one far node, so it can name
  the far class directly. A map is worth its cost when one question is asked of many peers.
- **Rewrite history into the new repository.** Rejected in §1.4.
- **Split by a query, or by a subgraph.** More precise than classes. Rejected because the
  result has no rule a later node can be placed by. A class is that rule.
- **A registry of corpora, so routing reaches undeclared ones.** A split already records
  the dependency in `tonpa.toml` (§3.4).
- **Do nothing, and wait for a corpus to outgrow one repository.** #2689 measured 64,000
  nodes with nothing failing, so size is not yet the reason. The reasons present today are
  a different sangha, a part to publish alone, and a composing corpus with no edges.

## Roadmap

Each phase ships alone, and each is a reason to stop.

0. **The cut report.** `tonpa split --dry-run`, run over the six composed corpora and the
   two largest derived ones. No writes. Built in #2799, and "Phase 0: what the report found"
   has the results.
1. **Routing.** `covers --across`, and the hint by name (§3.1, §3.2). Built in #2800, and
   "Phase 1: what routing found" has the decisions and the measurement.
2. **Seams as a field.** The key, `package:` on an edge declaration, and the four checks.
3. **Seams under `--across`.** The joined run (§2.5), and §3.3.
4. **The split.** `tonpa split` writes.

The split is last on purpose. Built before seams, it could only destroy edges.

## Falsifier

- **The cut report is wrong** if phase 0 finds no cut in any measured corpus where one side
  can hold every seam without rewriting more than a tenth of the crossing edges. Then cuts
  do not run one way, and §1.3 needs a two-way design or none.
- **The seam is wrong** if, a release after phase 3, `city-engine` still writes none. It is
  the one corpus with the need measured.
- **Routing is wrong** if `spans` names more than one corpus for most questions in a composed
  corpus's bench set. A signal that always fires routes nothing.

## Phase 0: what the report found

Phase 0 is built (#2799). Evidence here is of two kinds. **Run** is the output of
`yidam tonpa split --dry-run`, at the commit that added it, on 2026-12-28. **Read only** is a
figure this phase did not measure again.

### The Problem section's counts reproduce

The Problem section counted with a script that reads `links:` by regular expression. The
command counts through `corpus::Edges`, the reader `query` and `graph-check` use. **Run**, at
the commits the Problem section names:

| Figure | The script | `tonpa split --dry-run` |
|---|---|---|
| `land-use-activity` at `4f2110f`: nodes, classes, edges | 1,062, 17, 1,658 | 1,062, 17, 1,658 |
| Edges that join two nodes of one class | 31 | 31 |
| `parameter` alone: nodes, leaving, arriving | 686, 883, 0 | 686, 883, 0 |
| `profile-point` alone | 208, 208, 0 | 208, 208, 0 |
| `model` alone | 9, 83, 687 | 9, 83, 687 |
| `finding` alone | 25, 109, 212 | 25, 109, 212 |
| Catalog entries `parameter` cites, and those another class cites too | 21, 21 | 21, 21 |
| `traffic-design` at `7c568cb6`: nodes, classes, edges | 744, 22, 2,152 | 744, 22, 2,152 |
| Edges within a class there | 234 | 234 |
| Classes there with edges one way only | `parameter`: 218 out, 0 in | `parameter`: 218 out, 0 in |
| `city-engine` at `ea2e3112`: nodes, classes | 368, 7 | 368, 7 |

No figure differs, so there is no disagreement to settle. The two readers can differ on a
link written in flow style, on a target with a backslash, and on a target that names no node.
On these two corpora at these commits, none of those moved a count.

The six dependencies hold 2,577 nodes at the commits `city-engine` pins. That count is of
tracked instance files at each pin, read with `git ls-tree`, and it matches. **Read only:** the
other `city-engine` figures. The report does not count prose mentions of a dependency, `cites:`
keys or asks.

The counts also agree with `query`. **Run**, on `land-use-activity`, moving `parameter`: the
report gives 686 `parameter-of` edges, 172 `estimated-by` and 25 `related-to`. The queries
`model <-parameter-of- parameter`, `finding <-estimated-by- parameter` and
`trip-generation-rate <-related-to- parameter` match 686, 172 and 25 nodes. A query counts
nodes and the report counts edges. They are equal here because each `parameter` authors one
edge of each kind. `graph --format json` lists every link, and gives the same three counts.

### The first falsifier is not met

**Run**, at each corpus's `HEAD`. Each class was moved alone, once per class. A cut is "within a
tenth" where one choice of `--as` rewrites at most a tenth of its crossing edges. It is "one
way" where one choice rewrites none.

| Corpus | Commit | Nodes | Classes | Edges | Within a class | Cuts that cross | Within a tenth | One way |
|---|---|---|---|---|---|---|---|---|
| `civic-infrastructure` | `3dbe0599` | 253 | 14 | 354 | 14 | 14 | 6 | 4 |
| `land-use-activity` | `4f2110f6` | 1,062 | 17 | 1,658 | 31 | 17 | 8 | 6 |
| `traffic-design` | `578332bd` | 783 | 22 | 2,305 | 238 | 22 | 2 | 1 |
| `travel-demand` | `e3815a15` | 190 | 14 | 428 | 16 | 14 | 6 | 4 |
| `urban-environment-health` | `a5657484` | 106 | 13 | 149 | 3 | 13 | 4 | 3 |
| `urban-land-markets` | `478cb8ba` | 222 | 12 | 491 | 6 | 12 | 4 | 2 |
| `ohio-legislation-tracker` | `630e1a8a` | 2,546 | 15 | 24,728 | 65 | 15 | 9 | 5 |
| `google-data-centers-and-defense` | `e0163cbe` | 1,752 | 10 | 4,024 | 242 | 10 | 3 | 3 |

The first six are the corpora `city-engine` composes, at `HEAD` and not at its pins. The last
two are the two corpora with the most nodes among the derived corpora on the machine that ran
this.

Of 117 single-class cuts, 42 are within a tenth and 28 run one way. Every corpus has one. The
falsifier asked for a corpus with none, so §1.3 stands: a cut can run one way.

The largest such cut in each corpus:

| Corpus | Class | Nodes | Leaving | Arriving | `--as` | Rewritten |
|---|---|---|---|---|---|---|
| `civic-infrastructure` | `parameter` | 130 | 132 | 0 | `dependent` | 0 |
| `land-use-activity` | `parameter` | 686 | 883 | 0 | `dependent` | 0 |
| `traffic-design` | `parameter` | 196 | 218 | 0 | `dependent` | 0 |
| `travel-demand` | `finding` | 56 | 171 | 17 | `dependent` | 17 (9.0%) |
| `urban-environment-health` | `parameter` | 70 | 70 | 0 | `dependent` | 0 |
| `urban-land-markets` | `parameter` | 53 | 105 | 0 | `dependent` | 0 |
| `ohio-legislation-tracker` | `bill` | 1,570 | 21,993 | 224 | `dependent` | 224 (1.0%) |
| `google-data-centers-and-defense` | `event` | 603 | 1,858 | 0 | `dependent` | 0 |

Two things the tables do not show. First, `traffic-design` is the weak case: 20 of its 22
classes exchange edges both ways, and the best of those rewrites 16.3%. A corpus shaped like it
has one clean cut and no second. Second, the cut in §1.1, `parameter` with `profile-point`
out of `land-use-activity`, crosses 1,091 edges and rewrites none under `--as dependent`.

A moved class shares most of its sources. Moving `parameter` out of `land-use-activity` leaves
21 catalog entries cited from both sides and none cited from the moved part alone. So the copy
rule of §1.4 is the common case, not the exception.

### What phase 0 decided

- **Edges are read through `corpus::Edges`.** An edge is a `links:` entry that lands on an
  instance. A link to a class file, to the catalog, or to a file that is absent is not one.
- **`--into` is optional on a dry run.** Nothing is written there. Given, the report says
  whether the directory exists.
- **A missing `--as` is refused, and the report gives both.** The cost of the other choice is
  in `seams.other`, so one run answers which side should depend.
- **The report is one object, `cut`,** declared in `report.schema.json`. Phase 4 reads it back.
- **Four kinds of file are read as text.** A decision record, a skill, a bench set and a
  binding have no field that holds a node. A mention is a whole `<class>/<name>`.
- **The command is experimental.** Open question 4 is its name.

"Whether that side can" hold the seams (§1.1) is not in the report. On a dry run both sides are
corpora the command would write, so the answer is always yes. The refusal in §1.6 belongs to
phase 4.

## Phase 1: what routing found

Phase 1 is built (#2800): `covers --across`, `across` on the MCP `covers` tool, and the
`elsewhere` hint by name. This section is a note dated 2026-12-28.

### Three decisions §3.1 left open

- **`across` and `corpus` are refused together on `covers`, as on `query`.** RFC-0092 §2.1
  proposes `corpus` for this tool, and §2.2 refuses it with `across` on `query`. `covers` follows
  that. `corpus` reads one dependency in place of the host and merges nothing. `across` reads
  the host and what the host declares, and names each. Under `corpus`, the dependencies to read
  would be that dependency's own, which the host has not declared and which need not be
  installed (§3.4, and §2.5's one corpus deep). The alternative rejected was to let `corpus`
  narrow `across` to the host and one dependency. Each row's `corpora` already says that.
  `corpus` is not built, so nothing refuses the pair yet: the tool refuses any argument its
  schema does not list. The refusal lands with RFC-0092.
- **A live path dependency is read, and every row that names it is marked `unpinned`.** It is
  in the set `query --across` reads, and `covers --across` reads that set from the same
  snapshot. Leaving it out would report a word unmatched that the next call finds. The mark is
  `unpinned: true` on the row's entry and in `across.corpora`, and `(unpinned)` in the text,
  the word `intersect run` and RFC-0092 §2.1 use. The alternative rejected was to read pinned
  dependencies only. `examples/journalism` holds `property` as a live path, and would then
  name nothing.
- **With no dependency installed, `covers --across` answers for the host alone.** It is not
  refused. `across.corpora` has one entry, and the text says that only this corpus was read.
  `query --across` does the same and reports `scope: local`. The alternative rejected was a
  refusal. The command is advisory and exits 0 on a miss, so a script that always passes the
  flag should not fail on a corpus with nothing installed.

### What else phase 1 decided

- **The host is named `.`.** `intersect` and `gather` already spell it so, and `tonpa.toml`
  refuses a dependency of that name.
- **`spans` is the fewest corpora that name every matched word.** Among sets of one size the
  one holding the host is taken, then the earliest by name. A word two corpora name needs one
  of them. Listing every corpus that matched anything would fire on nearly every question, and
  the third falsifier is about exactly that. `spans` says nothing of an unmatched word.
- **A hyphenated term is matched only where one corpus names every part.**
- **A dependency's class files are its vocabulary, with each class's declared other names.**
  `corpus::Class::names` is the one list. `covers --across` takes its class words from it, and
  the hint resolves against it through `corpus::classes_named`. Plain `covers` read no alias when
  this landed. Since 2026-12-29 it reads the same list (#3098, contract 0.70.0).
- **A dependency that is declared and not installed is not read and not listed.**
- **The hint asks for the slug the query wrote, and requires an instance.** A dependency that
  names the class and holds nothing in it is not listed. One with no class file is still found
  by a directory of the name, as before.

### The hint finds a class `--across` does not reach

§3.2 is built as written, and it found a limit. A dependency that calls the class something
else is checked against its own ontology under `--across`, by the word the query wrote. It is
excluded as `corpus-excluded`. So for that dependency the hint does not offer `--across`. Its
message gives the dependency's own slug and says to query that corpus for it. Where the slug
is the same, the offer is the one it was. A test holds both halves. #3097 tracks the spanning
run, which no phase here covers: §3.3 is about a class the host knows through `package:`.

**Closed 2026-12-29 (#3097, contract 0.69.0).** `query --across` now asks each dependency for a
class by the names the hint reads, so the hint offers `--across` for it again. A match by label or
alias is said in a `class-resolved` diagnostic, and the rows keep the dependency's own class. A
name two of its classes share chooses neither.

### The third falsifier is not met where it could be measured

`city-engine` at `ea2e3112` has no bench set, and none in its history. So the falsifier is not
measured on the corpus this RFC names. #3099 tracks that.

Three composed corpora on the machine that ran this have a question set, and all three are
examples in this repository. **Run**, at the commit that added `covers --across`, on 2026-12-28:
`yidam covers --across --format json` once for each `question:` in
`.yidam/bench/questions.yml`.

| Corpus | Dependencies read | Questions | `spans` of one corpus | `spans` of two | `spans` names a dependency |
|---|---|---|---|---|---|
| `examples/journalism` | `property`, a live path | 19 | 19 | 0 | 0 |
| `examples/cloud-inventory` | `fleet-controls` and `site-controls`, live paths | 13 | 10 | 3 | 4 |
| `examples/incidents` | `cloud-inventory`, a live path | 22 | 21 | 1 | 1 |

`spans` named more than one corpus for 4 of 54 questions, which is 7%. It named a dependency at
all for 5. The falsifier asked for "most", so on these corpora it is not met.

Two things limit what that says. Each of these corpora holds about a dozen nodes. And their
question sets were written to ask only about the host's own nodes, which rule 6 at the head of
`examples/journalism/.yidam/bench/questions.yml` states. A low count was the likely result.
The measurement shows the signal does not always fire. It does not show how often it fires on
questions written without that rule.

`covers --across` was also run once on `city-engine`, on a question made up for the purpose. It
read all seven corpora and gave `spans: ., traffic-design`. That is a check that the command
runs there, and no part of the measurement.

## Open questions

1. **Does a seam age?** `seam-pin-moved` is Info. A `due` clock over it, as asks have, would
   make an unread move visible. Lean: yes, in phase 3, after the count of moved pins is known.
2. **Can `tonpa update` rewrite a seam when the far node was renamed?** The dependency's
   `moved-from:` says where it went. Lean: offer the rewrite, never apply it unasked.
3. **Does the new corpus need an ontology dialogue?** Bootstrap holds one. A split inherits
   classes that were already argued. Lean: no dialogue, and the first `ontology` clock is due
   from the split.
4. **Is `tonpa split` the right name?** `migrate split` divides a class. A top-level `split`
   would read as either. Lean: keep it under `tonpa`, because what it produces is a
   dependency.
5. **Do the SDKs read `seams:`?** `find_reachable` models an edge with no origin. Lean: not
   before a consumer asks, which is RFC-0019's answer for `cites:`.
6. **Seams more than one corpus deep.** §2.5 stops at one. A chain needs the dependency's
   own dependencies installed, and a rule for a cycle. Lean: wait for a case.
7. **Should the elector register be copied?** §1.5 copies it. A split made to hand a part to
   other people wants a new one. Lean: copy by default, and let `--sangha <file>` name
   another, with tags then demoted as a foreign tag is.
