# Standing drift: what a claim rests on, and how that goes stale

Research, 2026-12-30. It extends [the study of link drift](link-drift.md) from names to evidence.
That page asked whether a reference still resolves. This one asks whether a claim's standing still
has its ground, and whether the record of an epistemic act still says what happened.

It was read and run against `main` at `7bb1d8d46` (`yidam 0.37.0`), over the same scratch copies.
No product code was changed. Four issues were filed afterwards, on the owner's word: see section 7.

Labels are as before:

- **[M]** measured in this study, by running the binary.
- **[R]** read in code, an RFC or an issue, and not run.
- **[I]** inferred from the two above.
- **[D]** a design recommendation.

## 1. Summary

**A name breaks loudly. A standing goes stale quietly.** In the first study twelve of sixteen
kinds of reference failed `lint` when their target went away. Here most cells are a warning, a
clock or nothing. Three findings carry the page:

1. **A `[verified]` sentence is tied to no source.** The tie is the node's. One catalog link
   anywhere on a node clears every `[verified]` sentence in it, whatever the link is to [M].
2. **A commit's verb is held to a list and not to the commit.** Five commits whose verb
   contradicted their diff passed `lint --commits`, among them a standing raised from `[inference]`
   to `[verified]` under `fix:` [M].
3. **A debt to re-read is paid by any touch.** When a source gained a new version, a blank line
   appended to each citing node under `fix:` cleared all of it [M].

### The table: surface by event

Cells say what happens today. **Bold** cells were measured; the rest were read or inferred.

| Legend | Meaning |
|---|---|
| **err** | `lint` reports an error, so `gates run` and CI fail |
| **note** | a warning, an info finding or a clock, which gates nothing |
| **silent** | nothing reports it |
| n/a | the event cannot touch this surface |

| Surface | Its source is removed | Its source is weakened: unobtained, expired, or a new version | The node it rests on is demoted | The standing is edited | The commit's verb is wrong | History is rewritten |
|---|---|---|---|---|---|---|
| 1. `[verified]` in prose | **note**, only when the node's last source goes; **silent** while any remains | **err** if unobtained; note by age; **note** by clock for a new version | n/a | **silent** | **silent** | n/a |
| 2. `claim_tag` property on a node | as row 1 | as row 1 | n/a | **note** where the class declares it | silent | n/a |
| 3. Edge `claim_tag` and `source:` | **err** | as row 1 | **note**; silent where the far node tags only prose | silent | silent | n/a |
| 4. List entry `claim` and `source` | err; silent where the source is blank | as row 1 | n/a | silent | silent | n/a |
| 5. Local `cites:` with `tag:` | err | n/a | **err**; silent where the citation has no `tag:` | err | silent | n/a |
| 6. External `cites:` | **err** | note when the pin moves | silent | silent | silent | n/a |
| 7. `refuses:` and `withholds:` spans | n/a | n/a | n/a | err for `refuses:`; note for `withholds:` | silent | n/a |
| 8. A computed number cited in prose | err through `regen --check` | note | n/a | silent where typed by hand | silent | n/a |
| 9. The commit's kind, epistemic or operational | n/a | n/a | n/a | n/a | **silent**; **note** for a verb outside the list | n/a |
| 10. The debt to re-read a superseded source | n/a | **note** | n/a | **silent**: any touch pays it | **silent**: any verb pays it | note: unknown in a shallow clone |
| 11. Ages: an open question, an uncited node | n/a | n/a | n/a | n/a | silent | silent: a squash shrinks every count |
| 12. A commit id in a record: baseline `since`, phase `input.commit` | n/a | n/a | n/a | n/a | n/a | **silent**; a code pin is err |
| 13. A decision record a claim rests on | **err** | silent when another record supersedes it | n/a | n/a | silent | n/a |
| 14. A question: `?` label, `open:` and `close:` | n/a | n/a | n/a | silent | silent | n/a |
| 15. Counts of standings: `status`, the corpus index | n/a | n/a | n/a | **note**: two counters disagree | n/a | n/a |

Three readings of the table:

- **The "source is removed" column is the first study again**, and it is mostly `err`. Structure
  is held.
- **The "standing is edited" and "verb is wrong" columns are mostly `silent`.** Nothing compares
  what a commit says it did with what it did.
- **Rows 10 to 12 are clocks and records that read history.** Each is quiet when history, or a
  verb, is not what it assumed.

### Recommendations, ranked

| # | Recommendation | Cost | Breaks for existing corpora | Surfaces touched |
|---|---|---|---|---|
| 1 | `lint --commits` reports a standing that changed under an operational verb | Small to medium | A warning on past commits; history cannot be repaired | `lint`, one new check. No SDK parity function |
| 2 | The debt to re-read is paid by an epistemic commit, not by any touch | Small | The `superseded` count rises where sweeps had cleared it | `catalog/superseded.rs`, `due` |
| 3 | A record that names a commit says when the commit is gone | Small | Nothing | `doctor` or `lint`; the baseline reader |
| 4 | Three defects fixed | Small each | Nothing | `lint`, `corpus-index`, `rename` |
| 5 | A node is told when a node it rests on is demoted | Medium | A new clock, gating nothing | `due`, `rests_on` |
| 6 | A claim resting on a superseded decision is reported | Small | A new warning | `lint` |
| 7 | Leave the sentence-to-source tie to RFC-0103 | None | Nothing | None |

Section 6 gives each in full. Section 7 drafts issue text for 1, 2, 3 and 4.

## 2. Method

**Read.** The prelude's sections on commits, the class contract and what an edge rests on.
RFC-0019, RFC-0034, RFC-0046, RFC-0058 and RFC-0103. The code under `yidam/cli/src/claims/`,
`cmd/lint/`, `cmd/catalog/superseded.rs`, `cmd/propose/`, `cmd/due/`, `cmd/log.rs`, `cmd/phase/`
and the vocabulary in `yidam/sdks/rust/src/git.rs`.

**Run.** The same release build, over `examples/streamflow`, `examples/obligations` and
`examples/genealogy`, and the private corpus **G** of the first study. Eleven breaks were made on
purpose, with `lint --warn`, `lint --commits`, `due` and `log` recorded after each.

**Not run.** Collective mode: positions, resolutions and electors were read only. A shallow clone.
`propose`. A real re-fetch.

## 3. The surfaces

### 3.1 Standings in corpus G

Counted with a script over the files [M]:

| What | Count |
|---|---|
| `[verified]` tags in prose | 4,939 |
| `[inference]` tags in prose | 2,685 |
| `[open]` tags in prose | 1,476 |
| Nodes with no tag at all | 0 of 1,752 |
| Nodes with a `[verified]` tag and no catalog link | 14 |
| Catalog links on a mean node | 3.7 |
| `[verified]` tags on a mean node that has one | 2.8 |
| Edges with a `claim_tag` | 3,038 |
| of which with a `source:` | 2,930 |

So the mean node makes about three verified claims and cites about four sources. Which source
carries which claim is written nowhere a tool reads. On an edge it is: 96% of tagged edges name
their source.

### 3.2 Where a standing is written

| Surface | Written as | Grain | Tied to a source by |
|---|---|---|---|
| Prose tag | `[verified]`, `[inference]`, `[open]`, `[open — unanswerable: …]` | a sentence | nothing; the node's links stand for all of them |
| Node property | `claim_tag:` where the class declares `type: claim` | the node | the node's links |
| Edge | `claim_tag:` and `source:` on a `links:` entry | one relationship | `source:`, a catalog stem or a decision id |
| List entry | `claim` and `source` fields (RFC-0050) | one entry | `source` |
| Quotation | `of:`, `span:`, `sha256:` | the quoted words | the artifact's bytes |
| Local citation | `cites: [{node, span, tag}]` | a span of another node | the cited node's own tag over that span |
| External citation | `cites: [{package, node, commit, span}]` | a span in a dependency | the installed copy |
| Refusal | `refuses: [{span}]`, `withholds: [{relationship, span}]` | a paragraph | the node's own prose |
| Computed number | a `yidam signal` REGEN block | one value | a run's receipt |

Rows are [R].

**A tag cannot name its source.** `[verified — Pearl 2009]` is not a tag: it is counted as nothing
and reported as `claim-tag-malformed` [R]. That is deliberate. A reference inside a tag is lifted
out to `references:` by `migrate references`, and nothing links it back to the sentence [I].

**Three surfaces are tied at a fine grain**: the edge, the list entry and the quotation. Each has
an error-severity check. The coarse one, the prose tag, holds most of the claims.

### 3.3 Where an epistemic act is recorded

A commit's subject begins with a verb from a closed list. Fifteen verbs are epistemic and fifteen
operational. The classifier is total: *"Operational is the explicitly marked case and everything
else is Epistemic"* [R].

| Record | Points at | By | Validated by |
|---|---|---|---|
| Commit subject | the kind of act | verb | `unrecognized-verb`, a warning |
| `yidam log`, `score`, the kuten measures | the commit's kind | verb | nothing |
| Age of a question or an orphan | a node | path, counted in commits | nothing; `moved-from:` carries it over a rename |
| Debt to re-read | citing nodes | path, and any later commit | reachability of the version commit |
| Baseline `since` | a commit | commit id | nothing |
| Phase record `input.commit` | a commit | commit id | nothing |
| Catalog code pin | a commit, a path, a symbol | commit id | `catalog-pin-*` |
| Decision record | itself | `id:` | `edge-source-unresolved`, `decision-uncited` |
| `declines:` in a decision | a finding on a node | check and path | a skipped row in `propose` |
| Finding record under a node | a commit | `opened_at` | at landing only |
| Resolution (collective mode) | elector tips | `ma/<e>@<hash>` | `resolution-scope-*` |

Rows are [R]. **The body of a commit message is read by nothing.** The prelude asks every commit
to say what prompted it and what it connects to. No check holds a commit to that [R].

Trailers that are parsed: `Proposed-from:`, `Co-authored-by:`, `Finding:` and `Baseline:` [R].

## 4. Drift, measured

### 4.1 A verified claim and its source

Over `examples/streamflow` [M]:

| Change | Finding |
|---|---|
| The node's only source is marked `obtained: false` | `catalog-unobtained-but-cited`, error |
| The node's only source link is removed | `verified-unsourced`, warning |
| The link is pointed at an unrelated catalog entry | none |
| One `[verified]` tag is deleted from its sentence | none |
| Every tag and the `claim_tag` property are deleted | `missing-property`, warning; `question-unsupported`, warning, from the bench set |

The third row is the structural one. `verified-unsourced` asks whether the node draws on any
source. It cannot ask whether the source says this. No check could, short of reading. RFC-0103
(Draft) starts from the same sentence: *"A `[verified]` tag says a source was read and says this.
Nothing in yidam helps a person check that."*

The fourth row matters for the same reason. An untagged sentence is not a claim to any counter, so
removing a tag removes the claim from every report and leaves the words.

### 4.2 A standing that rests on another node

| Setup | Change | Finding |
|---|---|---|
| An edge tagged `verified` into a node whose `claim_tag` is `inference` | none needed | `edge-standing-unheld`, warning [M] |
| A local `cites:` with `tag: verified` | the cited claim is demoted to `[open]` | `local-citation-tag-drift`, error [M, on `examples/genealogy`] |
| A local `cites:` with no `tag:` | the same | `local-citation-untagged`, info, before and after [R] |
| A plain `links:` entry or a prose link | the same | none [R] |

So a demotion reaches a dependent only where the dependent recorded the standing it relied on.
Nothing walks from a demoted node to the nodes that link to it. The one transitive walk,
`[due] rests_on`, starts from a source's new version and not from a node's demotion [R].

There is no mark for a withdrawn node or claim. The conduct guideline says to mark a superseded
node and link its successor, and nothing reads such a mark [R].

One defect met here [M]. The documented `tag: verified` on a `cites:` entry is itself reported:
`claim-property-undeclared` says the class did not declare `tag` as `type: claim`.

### 4.3 A commit whose verb is not what it did

Six commits were made over `examples/streamflow`, then `lint --commits` and `log` were run [M]:

| Subject verb | What the commit changed | `lint --commits` | `yidam log` |
|---|---|---|---|
| `regen:` | a node's property | nothing | operational |
| `establish:` | the README only | nothing | epistemic |
| `fix:` | a tag, from `[inference]` to `[verified]` | nothing | operational |
| `catalog:` | deleted a node | nothing | operational |
| `withdraw:` | a label | nothing | epistemic |
| `tidy:` | a label | `unrecognized-verb`, warning | epistemic |

`lint --commits` runs one check, and it reads the verb against the list [R]. The last row shows
the total classifier: a verb in no list is counted as testimony.

How often does this matter in practice? In corpus G's 10,966 commits that are not merges [M]:

| Verb | Commits | Touch a node | Touch the catalog | Touch a decision |
|---|---|---|---|---|
| `catalog` | 3,276 | 0 | 3,276 | 0 |
| `refresh` | 3,196 | 0 | 3,196 | 0 |
| `revise` | 1,301 | 1,301 | 2 | 0 |
| `establish` | 458 | 458 | 1 | 0 |
| `decide` | 307 | 0 | 0 | 306 |
| `close` | 49 | 49 | 0 | 0 |
| `fix` | 56 | 32 | 3 | 4 |
| `migrate` | 33 | 30 | 2 | 1 |

The verbs are honest here. Every `establish` and `revise` touched a node, and no `catalog` did.
The population worth a check is small: 68 operational commits that edited a node (`fix` 32,
`migrate` 30, `extract` 5, `reconcile` 1). Whether any of
those changed a standing was not measured.

A rule of this kind exists in one place. `propose` holds each of its drafts to *"which verb, one
path, and a change that is exactly the one the verb makes"* [R]. It covers four verbs, for drafts
the tool wrote.

### 4.4 A debt paid by any touch

Over `examples/obligations`, a second artifact record was added to one catalog entry [M]:

| Step | `due`, the `superseded` clock |
|---|---|
| Before | no source holds a second version |
| The new version is recorded | 4 nodes cite 1 source from before its latest version |
| A trailing space is added to one citing node's label, under `regen:` | 3 nodes |
| A blank line is appended to every citing node, under `fix:` | 0 nodes |

The module says so itself: the rule is *"the cheap one… easy to game"* [R]. A sweep that touches
every node, such as a `migrate`, clears every debt in the corpus [I].

`lint` still reported `quotation-unresolved` for the two unpinned quotations after the last step.
The fine-grained surface held. The coarse one was cleared.

### 4.5 History that was rewritten

Over `examples/streamflow`, a finding was baselined, then the history was squashed to one commit
[M]:

- The baseline's `since:` named a commit that was gone.
- `lint` printed `1 error(s), all baselined — no regression`, as before.
- `doctor` reported nothing about it.

By reading, such an entry never expires: its age cannot be counted, and a test pins that
(`an_entry_whose_commit_is_gone_does_not_expire`). The ratchet's clock stops without a word.

Three more, read and not run:

- A phase record's `input.commit` is rendered and never resolved.
- A catalog code pin is checked by `cat-file`, so a squashed-away commit passes on the machine
  that still holds the object, and fails in a fresh clone [I].
- Every age is a count of commits, so a squash makes every open question younger [I].

### 4.6 A decision a claim rests on

An edge may name a decision record as its `source:`. Deleting the record gave
`edge-source-unresolved`, an error [M].

A decision may say `supersedes:` another. Two things read that: `decision-uncited` and the list of
declined drafts. Nothing reports an edge that still rests on the superseded record, and nothing
reports a `supersedes:` naming a record that is not there [I].

### 4.7 Counters that disagree

The corpus index is a committed REGEN block. Its text form counts tags in prose only. Its JSON
form, and `status`, count `type: claim` properties as well. On one `examples/genealogy` node the
text read `2v / 0i / 1o` and the JSON `2 / 0 / 2` [M].

A standing written in an undeclared property, in a class file's prose, or in a bracket with a
citing detail is counted by nothing [R]. Each has an info or warning finding that says so.

### 4.8 What was not measured

- **`close:` against the `?` label.** By reading, the verb is tied to nothing, so a `close:` that
  leaves the `?` keeps the clock running, and a `fix:` that removes it stops the clock.
- **Collective mode.** A resolution's elector tips are held by `resolution-scope-unheld`. A stale
  pointer inside a sealed record is reported and never repaired, by design.
- **A shallow clone.** By reading, the re-read debt becomes "unknown" there, and ages read young.

## 5. Approaches, and how each fits

The constraints are the first study's. One more applies here: a tool must not assert a standing.
`lint --fix` says it plainly: *"nothing here proposes a promotion, ever."*

### 5.1 Tie each claim to its source

**Elsewhere.** Wikidata attaches references to one statement, not to an item. A Wikipedia footnote
sits at the end of the sentence it supports. The W3C Web Annotation model points a body at a
target with a selector.

**Here.** The fine grain exists three times over: an edge's `source:`, a list entry's `source`, a
quotation's `of:` and `span:`. Prose has none, by a decision: a tag with a citing detail is
malformed. RFC-0103 does not add one either. It ranks a node's sources for a reader and records a
failed claim as a `doubt`.

**Judgement.** Do not add an inline syntax. The corpus already has the precise form, the
quotation, for a claim that must be held to words. Recommendation 7.

### 5.2 Hold a commit to its verb

**Elsewhere.** Conventional Commits has the same weakness: a type is a label and tools check its
spelling.

**Here.** The verb is the only signal that separates testimony from pipeline work. `log`, `score`
and the kuten measures all read it. `propose` already holds its own four verbs to their diffs.

**Judgement.** A full verb-to-diff table would be noisy: `fix` legitimately edits nodes. The one
mismatch that changes what the corpus claims is narrow and decidable: a tag or a `claim_tag` that
differs across a commit with an operational verb. Recommendation 1.

### 5.3 Make a debt hard to pay by accident

**Elsewhere.** A review requirement is discharged by an approval, not by a push. Wikipedia's
"citation needed" stays until someone removes it on purpose.

**Here.** The re-read debt is discharged by a commit that touches the node. The verb is not read.

**Judgement.** Read the verb. An epistemic commit on the node is a claim that someone looked. An
operational one says they did not. This is still gameable by a false `revise:`, and that is a
person signing a statement, which is the system's own standard. Recommendation 2.

### 5.4 Propagate a demotion

**Elsewhere.** Build systems rebuild what depends on a changed input. Truth-maintenance systems
retract what rested on a retracted premise. Both need the dependency recorded.

**Here.** The dependency is recorded for edges and tagged citations, and those are checked. For a
plain link it is not known whether the linking node relied on the standing at all.

**Judgement.** Do not gate. Offer a clock, as `superseded` does for sources: these nodes link to a
node whose standing fell since they were last revised. Recommendation 5.

### 5.5 Pin a record to history

**Here.** Records name commits in five places. Only the code pin is checked. Git gives no stable
name across a rewrite, and the first study's answer applies: a pin is right for evidence, and it
must say when it has aged.

**Judgement.** Say when the commit is gone. Do not try to follow it. Recommendation 3.

## 6. Recommendations in full

### 1. A standing changed under an operational verb is reported [D]

`lint --commits` compares each commit's tags with its parent's, per node. Where a tag or a
`claim_tag` was added, removed, raised or lowered and the verb is operational, it warns. `yidam
diff` already computes tags by node.

- **Why first.** It is the one verb mismatch that changes what the corpus asserts, and it is
  decidable from the tree.
- **Cost.** Small to medium. It reads two trees per commit, so it belongs behind `--commits` with
  its range.
- **Breaks.** A warning on past commits that cannot be repaired. It should not be an error, since
  the baseline holds errors only and history cannot be rewritten.
- **Surfaces.** A new check: eight registrations. `classify_commit` is a parity function and does
  not change.
- **Not verified.** How many of corpus G's 68 operational commits on nodes changed a standing.
  `migrate references` rewrites tags by design and needs an exemption.
- **Open.** Whether a verb in no list should stop counting as epistemic in `log`.

### 2. The debt to re-read is paid by an epistemic commit [D]

A node's debt is discharged by a later commit that touches it and whose verb is epistemic.

- **Cost.** Small. One comparison where the touch is read.
- **Breaks.** The `superseded` count rises in a corpus where operational sweeps had cleared it.
  The clock gates nothing, so no gate fails.
- **Surfaces.** `catalog/superseded.rs`, the `due` report. No contract change by reading.
- **Not verified.** Whether a rename counts as a touch today. By reading it does.
- **Alternative.** Discharge only when the node's quotation pins or its text changed. That is
  stricter and penalises a re-read that found nothing to change.

### 3. A record says when its commit is gone [D]

Where a baseline entry's `since:` is not in history, `lint` says so and names the entry. The same
for a phase record's `input.commit`, as a `doctor` line.

- **Cost.** Small. The reader already returns "not found".
- **Breaks.** Nothing. The entry still does not expire; it now says why.
- **Open.** Whether such an entry should be restamped by `--bless`, or expire at once.

### 4. Three defects [D]

- `claim-property-undeclared` fires on the `tag:` of a `cites:` entry.
- The corpus index's text and JSON forms count standings differently.
- A catalog rename leaves the entry's `name:` on the old stem. No check compares them.

The rename of a node leaving a local `cites:` is already filed as #3253.

### 5. A node is told when what it links to is demoted [D]

A clock in `due`: nodes with an edge or a citation into a node whose weakest standing fell, since
the linking node's last epistemic commit.

- **Cost.** Medium. It needs the standing of a node at two commits, which the history fold does
  not hold today.
- **Breaks.** Nothing; a clock.
- **Not verified.** The cost at 16,000 nodes. This is the recommendation most likely to be too
  expensive as described.

### 6. A claim resting on a superseded decision is reported [D]

A warning where an edge's or entry's `source:` names a decision that another record supersedes,
and where a `supersedes:` names no record.

- **Cost.** Small. **Breaks.** A new warning. **Not verified.** Both gaps are from reading.

### 7. Leave the sentence-to-source tie to RFC-0103 [D]

No inline syntax, no new field. A claim that must be held to a source's words is a quotation
today. RFC-0103's page is where a person checks the rest.

## 7. Draft issue text

Filed on 2026-12-30 in the `cli/v0.39.0` milestone, as #3268, #3269, #3270 and #3271 in this order.

### 7.1 `lint --commits` does not notice a standing changed under an operational verb

> `lint --commits` checks that a commit's verb is in the vocabulary. It does not compare the verb
> with what the commit did.
>
> ## Reproduced
>
> On `main` at `7bb1d8d46`, over a copy of `examples/streamflow`: a commit
> `fix: …` that changes `[inference]` to `[verified]` in `reach/lower-canyon.yml`.
> `yidam lint --commits --warn` reports nothing about it, and `yidam log` lists it as operational.
>
> ## A possible shape
>
> - For each commit in the range with an operational verb, compare the tags of each touched node
>   with its parent's. `yidam diff` computes these.
> - Warn where a tag or a `type: claim` property was added, removed or changed.
> - Exempt `migrate references`, which rewrites a tag's detail and not its standing.
>
> ## Done when
>
> - The commit above is reported, with a test, and a `fix:` that corrects a typo in tagged prose
>   is not.

### 7.2 Any commit touching a node discharges its debt to re-read a superseded source

> When a catalog entry gains a new version, `due` counts the nodes that cite it as owing a
> re-read. Any later commit touching a node clears it, whatever the verb.
>
> ## Reproduced
>
> On `main` at `7bb1d8d46`, over `examples/obligations`, with a second artifact record added to
> `arts-grant-2026`: `due` reports 4 nodes. A blank line appended to each, committed as `fix:`,
> brings it to 0.
>
> ## A possible shape
>
> - Count a touch only where the commit's verb is epistemic.
>
> ## To decide
>
> A stricter rule is possible: discharge only where the node's text or a quotation pin changed.
>
> ## Done when
>
> - The sweep above leaves the count at 4, and a `revise:` on one node brings it to 3, with tests.

### 7.3 A baseline entry whose `since:` commit is gone never expires, and nothing says so

> After a squash or a rebase, a `lint-baseline.yml` entry's `since:` names a commit that is not in
> history. Its age cannot be counted, so `expire_after` never applies to it. `lint` prints the
> same line as before.
>
> ## Reproduced
>
> On `main` at `7bb1d8d46`, over `examples/streamflow`: baseline one `dangling-edge`, then replace
> the history with one commit of the same tree. `yidam lint` prints
> `1 error(s), all baselined — no regression`. `yidam doctor` reports nothing about the entry.
>
> ## Done when
>
> - `lint` names each entry whose `since:` is not in history.
> - The owner has said whether such an entry is restamped by `--bless` or expires at once.

### 7.4 Three small defects in the standing surfaces

> - `claim-property-undeclared` reports the `tag:` of a `cites:` entry, which RFC-0034 documents.
> - The `corpus-index` text block counts tags in prose only; its JSON form and `status` also count
>   `type: claim` properties. On one `examples/genealogy` node they read `2v / 0i / 1o` and
>   `2 / 0 / 2`.
> - `yidam rename catalog/<old> <new>` leaves the entry's `name:` field on the old stem.
>
> ## Done when
>
> - Each has a test, and the committed index agrees with `status`.

## 8. Questions for the owner

1. **Is a wrong verb a defect or a judgement?** Recommendation 1 treats one narrow case as
   checkable. A wider verb-to-diff table is possible and would be noisier.
2. **Should a verb in no list count as epistemic?** `log` counts it so today.
3. **What discharges a re-read?** An epistemic commit, a changed pin, or an explicit record that
   the source was read again and nothing changed?
4. **Should a baseline entry with a lost `since:` expire at once?** It is debt with no clock.
5. **Is a withdrawn node meant to carry a mark?** The conduct guideline asks for one and nothing
   reads it.
6. **Should a demotion reach the nodes that link to it?** Today only tagged citations hear it.
7. **Does a squash-merge belong in the supported branch model?** Ages, the baseline clock and
   phase records all assume commits are kept.
