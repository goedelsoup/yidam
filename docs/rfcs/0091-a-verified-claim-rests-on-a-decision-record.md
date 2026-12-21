# RFC-0091 — A `[verified]` claim may rest on a decision record

- **Status:** Implemented
- **Surface:** `check verified-unsourced`
- **Track:** I74
- **Relates to:**
  - #2300, which this answers, and its epic #2313 (uses outside research). #2300 put three
    routes and asked for one to be picked. This picks the first.
  - RFC-0031 (the node prose model). Its second open question records why an edge's `source:`
    may name a decision record. This RFC gives a node's claim the same ground.
  - RFC-0050 (the list property type), whose evidenced entry carries a `source:` that is read
    here as an edge's is.
  - RFC-0046 (the quotation type), which said four readers "read one count". That is amended
    here, because one of the four now reads something beside the count.
  - RFC-0019 (`cites:`). Its rule that a foreign tag is not a local source is kept.
  - RFC-0038 (rules and evidence), which fixes how the prelude states this rule and where its
    reasons live.
- **Versioning layers touched:**
  - **CLI.** `verified-unsourced` reports fewer nodes. No check, command, flag or key is added.
  - **Prelude.** One rule in `guidelines/agent-conduct.md` gains five words, and its evidence
    section gains a paragraph.
  - **Reports.** The check's rationale changes, in `yidam lint --explain` and in
    `checks[].rationale` of `yidam lint --format json`. No shape changes.
  - **MCP contract, SDKs, parity suite, class schema.** None here. #2387 adds `claims[].decisions`.
  - **The bump.** Patch. A corpus can only lose findings.
- **Downstream reference case:**
  - A rulebook, a design bible and a product specification, three of the uses #2313 collects.
    Each holds facts that are true because someone with the authority decided them.

## Summary

A node that asserts `[verified]` and reaches a decision record this corpus holds is no longer
reported by `verified-unsourced`. A node that reaches nothing is reported as before. A decision
record is not counted as a citation of any catalog entry, so every catalog count is unchanged.

## Problem

`[verified]` means supported by a committed primary source. `verified-unsourced` reported a
node that asserts one and links no catalog entry. Its repair is a citation or a demotion.

Some facts are true because a corpus decided them. "The quorum is five." "The river runs
north." Neither is inferred and neither is open. The ground of each is the decision, and the
decision is a committed file under `.yidam/decisions/`.

An edge could already rest on one. `edge-source-unresolved` resolves a `source:` that names a
decision record by its `id:`, and its rationale says why: an edge can rest "on a rule this
corpus wrote rather than on a document it retrieved, for which a catalog entry would be the
wrong citation". So a `verified` edge whose `source:` named a record passed both edge checks,
and the node that held the edge was still warned.

#2300 lists what that cost a corpus of stipulated facts. It could tag the fact `[inference]`,
which is untrue. It could carry the warning, which an example corpus may not. Or it could
catalogue a second document that records the same decision, which often does not exist.

## Proposal

### 1. What counts as a held record

A held record is a `.yml` file directly under `.yidam/decisions/`, which is what
`yidam decisions` reads. A record whose YAML does not parse is still held. It is held by its path and named by its file
stem, because its `id:` could not be read. `malformed-yaml` reports the file once, and reporting
every node that names it would put one defect on many nodes.

### 2. How a node reaches one

A node rests on a held record when any one of these is true.

| Written as | Matched when |
|---|---|
| a `links:` entry's `target:` | the path resolves to the record's file |
| a markdown link in the node's prose | the path resolves to the record's file |
| a `links:` entry's `source:` | the trimmed value is the record's `id:` or file stem |
| an evidenced entry's `source:` | the value is the record's `id:` or file stem |

The two `source:` rows are the reading `edge-source-unresolved` and `entry-source-unresolved`
already apply. All three checks ask one index, `DecisionIndex` in `corpus/decision.rs`, so a
record an edge may rest on and a record a claim may rest on are the same set.

One record discharges the finding for the whole node, as one catalog entry does. The check has
never matched a claim to its source, and this RFC does not start.

### 3. What does not reach one

- **A bare mention.** `decisions/walk-depth` in a code span, or a `references:` entry
  `decision/walk-depth`, keeps a record out of `decision-uncited`. Neither discharges this
  check. A mention says the record is relevant. A link or a `source:` says the claim leans on it.
- **A `source:` written as a path to the record.** `edge-source-unresolved` reports that value
  as an error, because a `source:` names a record by `id:`. A value one check refuses must not
  satisfy another.
- **A quotation's `of:`.** A quotation names a catalog entry and the words taken from it. A
  decision record is not catalogued and has no vault bytes to compare.
- **A record in a dependency.** A held record is this corpus's own. RFC-0019's rule stands.

### 4. A record is not a citation

`citations()` and the functions it reads are unchanged. A node that rests on a record alone is
passed by this check and appears in no catalog entry's citation list. So `catalog-uncited`,
`catalog-unobtained-but-cited`, `catalog-expired`, `yidam catalog audit`, `yidam rename` and the
MCP `claims` tool's `sources` all read what they read before.

That gap is deliberate. A record is what the corpus ruled. The catalog counts what the corpus
retrieved. Counting the first as the second would be the over-count the check exists to prevent.

### 5. What the record grounds

A decision record grounds the ruling and nothing about the world. "The quorum is five" may rest
on the record that set it. "Five is the most common quorum" may not, and still needs a catalog
entry. The check cannot tell the two apart, and it never could tell a relevant catalog entry
from an irrelevant one. It asks whether a claim rests on anything. Which thing is the author's
call, and the prelude says so.

## What this overrules

- **The check's rationale** said a node "linking to no catalog entry has claimed a standing it
  cannot demonstrate". A node that links a held record can demonstrate it, from inside the
  repository. The rationale now names both grounds.
- **The check's own documentation** said its resolution is the one `citations` performs, "so
  the two cannot come to disagree about what a citation is". They still agree about what a
  citation is. They no longer agree about which nodes are sourced, and §4 is why.
- **`Held::resolves` in `edge_claims.rs`** said "a record is not a catalog entry, and citing
  one is not citing a source". The first half stands. The second stands for counting and is
  overruled for standing: for a ruling, the record is the source.
- **#2300's own defence of the old rule** was that "an edge records that two things are
  related, and a ruling can settle that; a claim records that something is so". A ruling can
  settle that something is so, when the thing is what the corpus ruled.

## What this keeps

- **The direction of the check.** The rationale still says that "over-counting evidence is the
  flattering error", and that "nothing here proposes a promotion, ever". This RFC promotes
  nothing. It stops reporting a claim that already had a committed ground.
- **RFC-0019's rule.** A `cites:` into a dependency does not source a local claim, and a node
  that has only one is still reported with the detail that says so. A node with a `cites:` and
  a held record is not reported.
- **The severity.** Warn. The repair is still a citation or a demotion, and still the author's.
- **The finding's title and detail.** No expected lint report moves.

## What this does not touch

- **`decision-uncited`.** Its six reference forms are unchanged. It answers whether a record is
  referred to. This answers whether a claim leans on one. `uncited.rs` keeps its own reading
  and is not moved onto the shared index, because it counts mentions the index does not hold.
- **The MCP contract.** `tools.json` says nothing about this check, and no output shape moves.
- **The edge checks.** `DecisionIndex` compares a name exactly as `Held` did, and each caller
  trims as it did. No edge finding appears or disappears.

## Migration & compatibility

A corpus that upgrades can lose `verified-unsourced` findings and cannot gain one. No authored
file has to change. No baseline goes stale, because a baseline records what gates. This check
is a warning and attaches no age, so `escalate_after` never raises one of its findings.

## Alternatives considered

- **Count a decision record as a citation.** One reading would then serve every consumer. It
  would also put a record in `catalog audit` and in `claims`'s `sources`, which name catalog
  entries, and it would need a contract change to say so.
- **Leave the check, and document it (#2300's route 2).** A stipulated fact would be verified
  by the catalogued record of its adoption. That works when such a document exists. It fails
  when the decision record is the only record there is, which is the case #2300 was filed for.
- **A distinct standing for stipulated facts (route 3).** It would say most exactly what such a
  fact is. It also changes the claim vocabulary every corpus has adopted, for a distinction the
  ground already carries.
- **A marker on the record that admits it as a ground.** It would keep tool-written records
  out. No corpus has asked for it, and the edge check has admitted every record since #1067.

## Open questions

- **Should a record a tool wrote count?** `yidam backfill` and a kuten write decision records.
  Each is a committed ruling, and each is admitted here as the edge check admits it. If a
  corpus is found resting claims on a record nobody ruled, a marker is the repair.
- **Should `claims` serve the ground?** Resolved 2026-12-21, route 1. The MCP `claims` tool
  returned `sources: []` for a claim this check passes on a record alone. It now serves a new
  `decisions` field beside `sources`, holding the ids of the records the claim's node rests on.
  `sources` stays catalog entries only, so §4 is unchanged. The field costs one contract bump,
  0.60.0 (#2387).
