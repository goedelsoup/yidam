# Link drift in a corpus yidam manages

Research, 2026-12-30. It covers how a corpus refers to things, how those references go stale, and
what yidam detects and repairs. It was read and run against `main` at `7bb1d8d46` (`yidam 0.37.0`).
No product code was changed. Three issues were filed afterwards, on the owner's word: see section 7.

The prompt was #2693, where this repository's own docs cited code by line number. That work is one
input here. PR #3251 answered it for the docs and merged on the day of this study; nothing below
was run again after it. The subject is the product: references inside a corpus.

Each finding carries a label:

- **[M]** measured in this study, by running the binary.
- **[R]** read in code, an RFC or an issue, and not run.
- **[I]** inferred from the two above.
- **[D]** a design recommendation.

## 1. Summary

**A reference in a corpus is a path, and almost every reference is checked.** Of sixteen kinds of
reference, twelve fail `lint` when their target goes away. The gaps are narrower than the #2693
experience suggests, and they are in three places:

1. **`yidam rename` repairs less than it finds.** It rewrites edges and leaves prose links, local
   citations and `references:` entries. Over the large corpus, renaming one node left nine broken
   prose links that the command neither rewrote nor reported [M].
2. **A merge is the event nothing reads.** A branch that renames and a branch that adds a link to
   the old name each pass `lint`. Their merge fails it, and the finding does not say where the node
   went, though the moved node declares it [M].
3. **Four kinds of reference are silent.** A `references:` entry, an edge written into another
   corpus by path, a class edge whose target names no class, and a published URL after a rename.

Evidence text is a different problem from naming. A quotation is held to exact bytes and is never
relocated, which is right. What is missing there is a report at re-fetch, not a fuzzier match.

### The table: event by kind of reference

Cells say what happens today. **Bold** cells were measured; the rest were read or inferred.

| Legend | Meaning |
|---|---|
| **fix** | the command repairs it |
| **err** | `lint` reports an error, so `gates run` and CI fail |
| **note** | reported as a warning, an info finding or a clock, and gates nothing |
| **silent** | nothing reports it |
| n/a | the event cannot touch this kind |

| Kind of reference | Renamed by `yidam rename` or `migrate class` | Renamed, moved or deleted by hand | Moved to another class | Two branches merged | Source changed or died upstream | Cited text or lines shifted | Dependency updated | History rewritten |
|---|---|---|---|---|---|---|---|---|
| 1. `links:` edge to a node | **fix** | **err** | **err** after `rename`; fix by `migrate class` | **err**, after the merge only | n/a | n/a | **silent** where the edge leaves the corpus | n/a |
| 2. `links:` edge to a catalog entry or class file | **fix** | **err** | **err** | err | n/a | n/a | n/a | n/a |
| 3. `source:` on an edge, `of:` on a quotation | **fix** | **err** | n/a | err | n/a | n/a | n/a | n/a |
| 4. Markdown link in prose | **err**: left broken for a node; fix for a catalog entry | **err** | **err** | err | n/a | silent for a heading anchor | n/a | n/a |
| 5. Local `cites:` (node and span) | **err**: left broken | err | err | err | n/a | err | n/a | n/a |
| 6. External `cites:` (package, node, span) | n/a | n/a | n/a | n/a | n/a | n/a | **err** on a live path; waits for the pin to move otherwise | n/a |
| 7. `references:` entry | **silent** | silent | silent | silent | n/a | n/a | silent | silent |
| 8. Quotation `span:` against artifact bytes | n/a | n/a | n/a | n/a | **err** if unpinned; **note** if pinned | **err**, exact match | n/a | n/a |
| 9. Catalog `location:` and artifact digest | n/a | n/a | n/a | n/a | silent until someone fetches; note by age | n/a | n/a | n/a |
| 10. Code pin (`commit`, `repo`, `symbol`) | n/a | n/a | n/a | n/a | note, by clock | note | note | err |
| 11. `#L` line citation | err, as a prose link | err | err | err | n/a | **fix** when quoted; **silent** when not | n/a | n/a |
| 12. Class edge `target:` and its mirror | fix by `migrate class` | **silent** | n/a | silent | n/a | n/a | silent | n/a |
| 13. Bench question and goal ids | **fix** | **err** | **fix** | err | n/a | n/a | n/a | n/a |
| 14. REGEN blocks, the index, computed outputs | **err** until `regen` runs | **err** | err | err | n/a | n/a | note | n/a |
| 15. `lint-baseline.yml` entries, decision prose | **err**: baseline goes stale | err | err | err | n/a | n/a | n/a | note |
| 16. Published ids: URIs, web paths, RDF subjects | silent | silent | silent | silent | n/a | n/a | n/a | n/a |

Three readings of the table:

- **The first column should be all `fix`, and it is not.** Rows 4, 5, 7, 14 and 15 are references
  the tool itself broke.
- **The merge column is all `err` after the fact.** Nothing is detected at the merge, and nothing is
  repaired.
- **`silent` clusters in rows 7, 12 and 16.** These are the cells a check would close.

### Recommendations, ranked

| # | Recommendation | Cost | Breaks for existing corpora | Surfaces touched |
|---|---|---|---|---|
| 1 | `rename` rewrites every reference that resolves to the node, and reports exactly | Small. One command, four pinned outputs | Nothing | `rename.rs`, `lsp.rs` through `rename::plan`. No SDK, no contract |
| 2 | A dangling reference names where the node went, from `moved-from:`, and `lint --fix` follows it | Small to medium | Nothing | `lint` checks and `fix.rs`. No SDK |
| 3 | `phase settle` and `propose accept` read the merged tree before they draft the merge | Small | A settle that passed may now stop | `cmd/phase`, `cmd/propose` |
| 4 | Three checks for the silent cells | Medium. Each check trips eight registrations | New findings on corpora that hold such references | `lint`, `checks.json`, conformance cases |
| 5 | Re-fetch reports what each quotation did in the new version | Medium | Nothing | `catalog fetch` report schema |
| 6 | `export web` writes a redirect page from `moved-from:` and `former` aliases | Small | Nothing | `export_web.rs` |
| 7 | Decide node identity before #3215 and #2801 land, in one RFC | An RFC | Depends on the answer | `yidam-core` URI, all three SDKs, the MCP contract |
| 8 | Do not build a persisted link index | None | Nothing | None |

Section 6 gives each one in full, with what was not verified. Section 7 drafts issue text for 1, 2
and 4.

## 2. Method

**Read.** The prelude's graph model, RFC-0014, RFC-0019, RFC-0032, RFC-0034, RFC-0046, RFC-0051,
RFC-0076, RFC-0085, RFC-0097 and RFC-0100. The code under `yidam/cli/src/cmd/` for `rename`, the
`migrate` family, `lint`, `lsp`, `regen` and `catalog`, and `yidam/cli/src/corpus/`. Issues #2689,
#2693, #2941, #2969, #2989, #3095, #3165, #3169, #3182, #3215 and #3250.

**Run.** A release build of `main` at `7bb1d8d46`, over scratch copies:

- `examples/streamflow`, `examples/obligations`, `examples/journalism` and `examples/property`, each
  as its own git repository.
- A copy of a private derived corpus, called **G** here: 1,752 instances in 10 classes, 3,288
  catalog entries, 11,879 commits.

Each experiment took a fresh copy, broke one thing, committed, and recorded `lint --warn`, the exit
code of `lint`, `graph-check` and `doctor`. About thirty breaks were run. The full `yidam` test
suite was not run.

**Not run.** A pinned dependency (only a live path dependency was tried). A history rewrite.
`catalog fetch` against a live URL. The language server. The Windows build.

## 3. What a corpus refers to, and how

### 3.1 The references in corpus G

Counted with a script over the files, not by `yidam` [M]:

| Kind | Count |
|---|---|
| `links:` entries | 12,280 |
| of which to a catalog entry | 6,504 |
| of which to a node of another class, or a class file | 5,653 |
| of which to a node of the same class | 123 |
| `source:` keys naming a catalog entry | 2,930 |
| Markdown links to a node inside a node's own prose | 809 |
| Markdown links in the generated corpus index | 1,753 |
| Catalog artifact digests | 3,338 |
| Class edge declarations | 73 |
| `aliases:` keys, `cites:` keys, `#L` citations | 0 |

Two things follow. Half of all edges are citations of a source. And prose links to nodes are not
rare: there is one for every fifteen edges.

In 11,879 commits, git's rename detection finds 23 moved files under the corpus and the catalog
[M]. Renames are rare here. Each one is expensive when it goes wrong, because the mean node writes
seven edges.

### 3.2 Identity is the path

A node's identity is its path under the corpus directory [R]. The prelude says so: *"their name and
path are the node's identity within the graph"*. There is no identifier apart from the path. A link
target is a file path relative to the file that writes it, and `resolve_target` in
`corpus/edges.rs` resolves it lexically, without the filesystem [R].

Three things sit near identity and are not identity:

- **`aliases:`** (RFC-0076) gives a node or class other names for retrieval. *"An alias is never an
  identity: an edge still resolves by path."* [R]
- **`moved-from:`** is written into a moved node by `rename` and `migrate class`. It carries the
  node's ages across the move. *"This is not an immutable ID: nothing resolves through it."* [R]
  It holds one hop: a second rename overwrites the first [M].
- **A node URI** (`yidam://<corpus>/node/<class>/<name>`, RFC-0032) is the path in another
  spelling. It has arity 2, so a nested instance has none (#3215) [R].

### 3.3 The kinds, one by one

| Kind | Written as | Resolved by | Detected by | Repaired by |
|---|---|---|---|---|
| Edge to a node | `target: ../class/name.yml` | lexical path | `dangling-edge`, `edge-target-class`; `graph-check` | `rename`, `migrate class` |
| Edge to a catalog entry | `target: ../../catalog/s.md` | lexical path | `dangling-edge` | `rename catalog/…` |
| Edge `source:`, quotation `of:` | catalog stem, or a path | stem lookup | `edge-source-unresolved`, `quotation-unresolved` | `rename catalog/…` |
| Prose link | `[label](../class/name.yml)` | path from the file's directory | `broken-prose-link` | `rename` for a catalog entry only |
| Local citation | `cites: [{node, span}]` | node id | `local-citation-unresolved`, `-span-drift` | nothing |
| External citation | `cites: [{package, node, commit, span}]` | the installed dependency | `external-citation-unresolved`, `-span-drift`, `-pin-moved` | nothing |
| `references:` entry | `node/class/name`, RFC-0032 grammar | nothing | `reference-not-in-the-grammar` (grammar only) | nothing |
| Quotation | `of:`, `span:`, optional `sha256:` | whitespace-normalised substring of the artifact | `quotation-span-drift`, `-unresolved`, `-unchecked` | nothing |
| Catalog location | `location: [{kind, value}]`, `artifacts: [{sha256, …}]` | `catalog fetch` | `catalog-expired` by age; the `superseded` clock | `catalog fetch` appends a record |
| Code pin | `commit:`, `repo:`, `symbol:` on a `file` location | git objects | `catalog-pin-unresolved`, `-symbol-missing` | `lint --fix` for an abbreviated id |
| Line citation | `[x](path#L4-L7)` beside a quote | the working tree | `dead-`, `slid-`, `unverified-line-citation` | `lint --fix`, when one window matches |
| Class edge | `target: <class>` with `direction:` | class name | `edge-target-not-a-string` only | `migrate class`, `migrate edge` |
| Bench ids | `class/name` in `bench/*.yml` | node id | `question-cite-unresolved`, `goal-node-missing` | `rename` |
| Generated blocks | `<!-- REGEN: yidam … -->` | the generator | `regen --check`, `doctor` | `regen` |
| Baseline entry | check id and node path | path | `lint` reports it stale | `lint --bless` |
| Published id | `<base>/node/<class>/<name>`, `urn:yidam:…` | the reader's browser | nothing | nothing |

Rows are [R] except where section 4 measures them.

**A Markdown link is not an edge.** The prelude says a link in prose cites. Three shipped pages
still say otherwise (#2969). The table above depends on the difference: `rename` treats the two
unequally, and that is finding 1.

**`graph-check` is a subset of `lint`.** It holds six of `lint`'s checks, and of the kinds above it
reads edges only [R]. A broken prose link passes it [M].

**Nothing keeps a list of who refers to a node.** Inbound edges are computed in memory on each
run. A stored back-reference list on catalog entries, `used-by:`, was retired because it *"can only
drift"* [R].

## 4. Drift, measured

### 4.1 A rename by the tool

`yidam rename` on a node rewrites inbound edges, the mover's own outbound edges, bench ids, and
writes `moved-from:`. It does not stage or commit [R].

Over corpus G [M]:

| Rename | Edges rewritten | Time | Prose links left broken | Of those, reported by `rename` |
|---|---|---|---|---|
| The most-linked node | 243 in 243 files | 0.34 s | 3 | 1 |
| A node cited often in prose | 5 in 5 files | 0.34 s | 10 | 1 |

After each rename `lint` failed with `broken-prose-link`. The nine unreported links in the second
row sit in other nodes' `description:` text. The command's prose scan matches file names as text
and skips every `.yml` file [R], so it cannot see them.

The scan also over-reports. For the most-linked node it listed seven lines "NOT rewritten". Six were other
nodes whose file names end in the renamed node's name [M].

Four more things a node rename leaves [M]:

- A local `cites:` naming the node. `lint` then reports `local-citation-unresolved`.
- A `references:` entry naming the node. Nothing reports it.
- The corpus index. `regen --check` fails, so `gates run` fails, until `regen` runs.
- A `lint-baseline.yml` entry for the node. `lint` fails with "1 introduced, 1 stale".

A move to another class is worse. `rename concept/hydropeaking reach/hydropeaking` moved the file
and left `class: concept` and the `instance-of` edge. `lint` then reported
`class-directory-mismatch` and two `edge-target-class` errors [M].

A catalog rename is more complete. It rewrote `target:`, `of:` and (by reading) `source:` and
Markdown links. It left the entry's own `name:` field on the old name [M].

### 4.2 A rename by hand

Every structural kind is caught [M]. A `git mv` of one node in `streamflow` produced
`dangling-edge`, four `question-cite-unresolved` and two `goal-node-missing`. `graph-check` failed
too. `doctor` reported nothing about the edges: it does not read links.

A class renamed by hand produced fifteen findings, and none on the class edge declarations that
still named the old class. That is #3165 [M].

### 4.3 A merge

| Case | git | `lint` on each branch | `lint` after the merge |
|---|---|---|---|
| A renames a node with `yidam rename`; B adds an edge to the old name | clean merge | pass, pass | `dangling-edge` |
| A renames a node; B edits the same node | clean merge; git follows the move | pass, pass | pass |
| A and B rename one node to different names | `CONFLICT (rename/rename)` and four content conflicts | pass, pass | not reached |

All three rows are [M]. The first is the one that matters. The finding reads
`target does not exist: ../gage/canyon-outlet.yml`. The node `gage/canyon-mouth.yml` in the same
tree holds `moved-from: ../gage/canyon-outlet.yml`. `lint` has the answer and does not give it.

`phase settle` drafts the merge and does not run `lint` or `graph-check` on the result [R]. The
branch model's page tells the person to. Detection is at the next `gates run`.

### 4.4 A source that changed

Quotations in `examples/obligations`, with the artifact bytes pulled into the cache [M]:

| Change | Finding |
|---|---|
| None | none |
| `span:` reworded | `quotation-span-drift`, error |
| `span:` differing only in the case of one letter | `quotation-span-drift`, error |
| The entry gains a second artifact record; the quotation has no `sha256:` | `quotation-unresolved`, error; `due` counts 4 nodes on the `superseded` clock |
| The bytes are not in this machine's cache | `quotation-unchecked`, info |

The last row is the weak one. On a CI runner every quotation is unchecked [R]. So the gate that
runs on every pull request holds no quotation to its bytes.

A quotation pinned to the old digest stays green when a new version arrives [R]. That is correct:
it says what was read. Whether the words survive in the new version is a question nothing answers
today. The `superseded` clock says a node is due a re-read, and any commit touching the node
discharges it [R].

A URL that died is found only when someone runs `catalog fetch` [R]. No check opens a connection.
`catalog-expired` is age against a declared `ttl_days`.

### 4.5 Lines that moved

`#L` citations inside a corpus behave as #2693 found for the docs [M]:

| Citation | Two lines inserted above the target |
|---|---|
| With quoted words beside it | `slid-line-citation`, error. `lint --fix` rewrites `L7` to `L9` |
| With nothing beside it | `unverified-line-citation`, info. It now points at other text |

Corpus G holds no `#L` citation. The product still offers a derived corpus only this form (#3250).

### 4.6 Another corpus

With `journalism` depending on `property` by path [M]:

| Change in `property` | Finding in `journalism` |
|---|---|
| None | `external-citation-unpinned`, info |
| The cited node is renamed there | `external-citation-unresolved`, error |
| The cited span is reworded there | `external-citation-span-drift`, error |

A fetched or pinned dependency is checked against the copy installed on disk [R]. So the consumer
finds out when it moves its pin, and not before.

One silent case [M]. A `links:` entry written as
`../../../../property/.yidam/corpus/parcel/lot-14-brightwater.yml` passes `lint` and `graph-check`.
The file exists, so the edge is not dangling. It is not a node of this corpus, so no class check
reads it. The prelude says an edge cannot cross a corpus (#2689). Nothing enforces that.

### 4.7 What was not measured

- **A history rewrite.** By reading: paths are unaffected; a code pin's `commit:` would become
  `catalog-pin-unresolved`; baseline `since:` commits and phase `input.commit` values would name
  commits that are gone.
- **A pinned dependency that updates.**
- **The index after a rename.** `doctor` reports stale nodes by reading.

## 5. Approaches, and how each fits

The constraints: plain files in git; no database; three SDKs in parity; a corpus readable without
the tool; `lint` cheap at 16,000 nodes.

For scale: `lint` over corpus G takes 4.4 s and `rename` 0.34 s [M]. The upgrade notes say a
64,000-node `lint` now takes a third of what it did [R].

### 5.1 A stable identifier apart from the path

**Elsewhere.** org-roam gives each node a UUID in a property drawer and links by `id:`. Dendron
keeps an `id` in frontmatter. MediaWiki keeps a `page_id`, though its links bind to titles.
Wikidata separates an opaque Q-id from the label. Zettelkasten.de argues the point directly:
*"file paths aren't stable"*.

**Cost.** A link stops being readable: `target: 4f2a…` says nothing to a person. Following one by
hand needs a lookup. A copied file duplicates its id.

**Here.** RFC-0014 rejected this *"for now"* on blast radius: *"it rewrites the node model and
every corpus. Deferred, not dismissed."* RFC-0085 §3 lists what identity is not read from.

**What has changed since.** Two things. #3215 will change the node URI's arity, which is already a
breaking release of `yidam-core` and a contract bump. And RFC-0100's seams (#2801, accepted, not
built) will write a node's path into another repository under a pinned commit. After seams, a path
is an interface between repositories.

**Judgement.** Not as an opaque id. A corpus read without the tool is a stated constraint, and
path targets meet it. But the question should be decided once, before #3215 and #2801, and not
twice by default. Recommendation 7.

### 5.2 A reference pinned to content or a commit

**Elsewhere.** A GitHub permalink names a commit. A Software Heritage identifier names a blob and
adds where it was seen:
`swh:1:cnt:<hash>;anchor=swh:1:rev:<hash>;path=/src/x.ml;lines=9-15`. Robust Links decorate a URL
with a snapshot and a date.

**Cost.** The reference never breaks and silently ages. It needs a second mechanism to say the
current version differs.

**Here.** yidam already does this for evidence, and does it well. An artifact is a `sha256` with
`retrieved:`. A code read is a `commit` and a `symbol`. An external citation carries a `commit`.
Each has a "the pin is behind" signal: the `superseded` clock, the catalog clock for code,
`external-citation-pin-moved`. PR #3251 applied the same idea to implemented RFCs.

**Judgement.** Keep. It is the right tool for evidence and the wrong one for edges between living
nodes, which should follow the node.

### 5.3 A symbol or anchor resolved when read

**Elsewhere.** Sphinx labels (`:ref:`) decouple an anchor from its file and heading. rustdoc
resolves a path at build and warns on a miss. SCIP names a symbol by a string that survives line
changes, such as `rust-analyzer cargo my_crate 0.1.0 MyType#new().`.

**Cost.** A resolve pass per build. A renamed symbol still breaks; it breaks loudly.

**Here.** PR #3251 did this for living docs. Inside a corpus, the code-pin check
`catalog-pin-symbol-missing` is the same idea, at whole-word presence [R].

**Judgement.** Offer it to derived corpora in place of bare `#L`. This is the open question in
#3250. It is ranked low here because corpus G holds no `#L` citation at all.

### 5.4 A redirect or tombstone left by a rename

**Elsewhere.** MediaWiki leaves a redirect at the old title, and bots flatten double redirects.
Wikidata never deletes a merged item's redirect. Antora and Hugo put the former names on the
surviving file:

```yaml
aliases:
  - /old-url
```

Antora's `:page-aliases:` makes the old id work in cross-references too, so no referrer is edited.

**Cost.** One line per rename, kept for good. Chains. A former name can never be reused.

**Here.** RFC-0076 §8 rejected resolving a link by alias: *"An alias that silently redirected a
link would make an edit to one node change what another node says."* That argument holds.

But the corpus already writes the tombstone. `moved-from:` is on the surviving file, as Antora's
alias is. Nothing reads it for references.

**Judgement.** Use `moved-from:` to **repair**, never to **resolve**. A dangling reference whose
old path one node declares as `moved-from:` has exactly one correct edit. That is the condition
`lint --fix` already sets for a repair. The link still resolves by path, the file is still plain,
and RFC-0076's objection does not apply, because nothing is redirected silently. Recommendation 2.

### 5.5 Rewriting at rename, or at merge

**Elsewhere.** Obsidian rewrites referrers on rename, and misses a rename made outside the app. An
LSP rename returns one workspace edit. Git's `merge-ort` follows a moved file and a moved directory
and never edits a reference inside a file. Refactoring-aware merge tools for Java help in about a
quarter of cases and make others worse.

**Here.** yidam rewrites at rename, incompletely (section 4.1). It does nothing at merge.

**Judgement.** Finish the rewrite at rename (recommendation 1). Do not build a merge driver.
Recommendation 2 gives the merge case a repair with no new mechanism: after the merge, `lint --fix`
follows `moved-from:`. Recommendation 3 moves detection to the merge.

### 5.6 A link index

**Elsewhere.** MediaWiki's `pagelinks` table, Obsidian's metadata cache and org-roam's SQLite file
are all derived, and all rebuildable from the files.

**Here.** A stored index is a second copy of the truth in a repository with no database. yidam
tried the smallest version, `used-by:`, and retired it. The in-memory computation is fast enough:
a rename with 243 referrers takes a third of a second.

**Judgement.** Do not persist one. If "who refers to this" is wanted as a command, answer it from
the load `lint` already does. Recommendation 8.

### 5.7 Anchoring a quotation by its text

**Elsewhere.** The W3C Web Annotation model anchors by quoted text with context:

```json
{"type": "TextQuoteSelector", "exact": "anotation",
 "prefix": "this is an ", "suffix": " that has some"}
```

Hypothesis tries position first and falls back to fuzzy search. When nothing matches, the
annotation becomes an *orphan*: kept, and shown as detached. Text Fragments
(`#:~:text=start,end`) take the first match and say nothing on a miss.

**Cost.** Ambiguity where a quote occurs twice. A fuzzy match can land on a similar passage.

**Here.** A quotation is already a text-quote selector with no position: `span:` against the bytes
of one digest. The match is exact after whitespace. The checks' own message forbids the easy
repair: *"do not re-quote it to make the check pass."*

**Judgement.** No fuzzy relocation. A quotation is evidence, and an approximate match is a
different claim. Two things from this family do fit:

- **The orphan.** At re-fetch, say for each quotation of the entry whether its exact span is in
  the new version, once, several times or not at all. Recommendation 5.
- **Context.** An optional `prefix:` and `suffix:` would settle a span that occurs twice. No
  corpus read here needs it yet. Not recommended now.

### 5.8 A resolver

DOI, PURL and ARK put an organisation between the reference and the location. *"Persistence is a
function of organizations, not of technology."* yidam has no such party and should not invent one.
It does keep the bytes, which is stronger than a resolver for evidence. Measured rot is why: Pew
found 38% of pages from 2013 gone by 2023.

## 6. Recommendations in full

### 1. `rename` rewrites every reference that resolves to the node [D]

A node rename should rewrite prose Markdown links in every file `lint` reads, node `description:`
text included, as a catalog rename already does. It should rewrite local `cites:` and
`references:` entries. A move to another class should set `class:` and the `instance-of` edge. It
should report by resolving links, not by matching file names.

- **Why first.** These are references the tool breaks itself, and one of them is unreported.
- **Cost.** Small. `plan_catalog` already holds the prose-link rewrite. The output is pinned in
  four places.
- **Breaks.** Nothing. A corpus gets fewer findings after a rename.
- **Surfaces.** `rename.rs`. `lsp.rs` builds F2 from `rename::plan`, so a new file in the plan must
  be placed there. No SDK, no MCP contract.
- **Not verified.** Whether rewriting inside a YAML block scalar is safe for every link the line
  scanner meets. The scanner refuses what it cannot place, which is the right failure.
- **Open.** Whether `rename` should also run `regen` and carry the baseline entry, or name both as
  the next step.

### 2. A dangling reference says where the node went [D]

When a reference's target is missing and exactly one node declares that path as `moved-from:`, the
finding names the new path. `lint --fix` writes it. This covers `dangling-edge`,
`broken-prose-link`, `local-citation-unresolved` and the bench checks.

- **Why.** It repairs the merge case, the cross-branch case and a rename by an older binary, with
  a record the corpus already holds.
- **Cost.** Small to medium. One map built from loaded nodes.
- **Breaks.** Nothing. Resolution is unchanged; only the message and the fix change.
- **Surfaces.** `lint` and `fix.rs`. A finding's text changes, which trips the report goldens.
- **Limits.** `moved-from:` holds one hop [M], so a node renamed twice answers only for its last
  name. A move by hand declares nothing. A deleted node has no successor.
- **Not verified.** How `moved-from:` behaves through `migrate split` and `merge` in every case.
- **Open.** Whether `moved-from:` should become a list, so a second rename keeps the first. That
  makes it a tombstone that only grows.

### 3. Read the merged tree before the merge is drafted [D]

`phase settle` and `propose accept` already compute a merge. Each should run the reference checks
on the result and stop on a new error, as `propose accept` does for its own drafts.

- **Cost.** Small. `git merge-tree` gives the tree without touching the work tree.
- **Breaks.** A settle that passed before may stop. That is the point.
- **Not verified.** Whether `lint` can read a tree that is not checked out. `--staged` reads the
  index, so there is precedent.

### 4. Three checks for the silent cells [D]

- **`references:` names a node that is not there.** Today only the grammar is checked.
- **An edge leaves the corpus.** A `links:` target that resolves outside the corpus and catalog
  directories.
- **A class edge names no class.** This is #3165, already filed. The mirror case, #3169, waits on
  the owner's reading of `direction: in`.

- **Cost.** Medium. A new check trips eight registrations, and each needs a conformance case.
- **Breaks.** New findings on corpora that hold such references. Severity is the owner's choice.
  A warning first costs nothing.
- **Surfaces.** `lint`, `checks.json`, the SDK conformance cases. No parity function.

### 5. Re-fetch says what each quotation did [D]

When `catalog fetch` records a new version, its report lists every quotation of that entry: the
span is present once, present several times, or absent in the new reading. It changes no node.

- **Why.** It turns "4 nodes are due a re-read" into "these 3 still say it, this 1 does not".
- **Cost.** Medium. The reading and the comparison exist (#2941's leftovers apply).
- **Breaks.** Nothing.
- **Not verified.** I did not run `catalog fetch`. The #2941 question on unpinned quotations after
  a `same_text_as` record is still open.
- **Related, not recommended yet.** CI checks no quotation, since the bytes are absent. A fix is a
  design question: either CI pulls from the vault, or a committed reading holds the text.

### 6. `export web` redirects an old address [D]

For each node with `moved-from:` or a `former` alias, write a page at the old path that points to
the new one. Hugo and Antora both do this.

- **Cost.** Small. **Breaks.** Nothing. **Not verified.** I read the exporter and did not run it.

### 7. Decide identity once, before #3215 and #2801 [D]

Three pieces of work each touch what a node's name is: nested instances (#3215), seams (#2801),
and RFC-0014's deferred question. Each alone will settle it by default. An RFC should say whether
identity stays the path, and what a consumer in another repository is promised when a node moves.

A middle option to weigh there: a bundle carries its `moved-from:` records, so a consumer's
`external-citation-unresolved` can name the new path. That is recommendation 2 across a repository
boundary.

### 8. Do not build a persisted link index [D]

Section 5.6. The measured cost of computing it is too low to justify a second copy.

## 7. Draft issue text

Filed on 2026-12-30 in the `cli/v0.39.0` milestone, as #3253, #3254 and #3255 in this order.

### 7.1 `rename` leaves prose links, local citations and `references:` to a renamed node

> `yidam rename` on a node rewrites edges and bench ids. It leaves three other kinds of reference
> to the node, and reports only some of them.
>
> ## Reproduced
>
> On `main` at `7bb1d8d46`, over a copy of `examples/streamflow` with a Markdown link to
> `../gage/valley-bridge.yml` added to `reach/lower-canyon.yml`'s description:
>
> - `yidam rename gage/valley-bridge gage/valley-span` rewrites the edge on line 19 and leaves the
>   link on line 5. It prints no "NOT rewritten" line for it.
> - `yidam lint` then fails with `broken-prose-link`.
>
> With a local `cites:` and a `references:` entry naming `concept/low-flow`, renaming that node
> leaves both. `lint` reports `local-citation-unresolved` for the first and nothing for the second.
>
> `yidam rename concept/hydropeaking reach/hydropeaking` leaves `class: concept` and the
> `instance-of` edge, and `lint` reports `class-directory-mismatch`.
>
> Over a corpus of 1,752 nodes, one rename left ten broken prose links and reported one. The
> report also listed six nodes whose file names end in the renamed node's name.
>
> ## A possible shape
>
> - Rewrite Markdown links that resolve to the node, as `plan_catalog` does for an entry.
> - Rewrite `cites[].node` and `references:` entries.
> - On a move between classes, set `class:` and the `instance-of` target.
> - Build the "not rewritten" list from links that resolve to the old path.
>
> ## Done when
>
> - A rename of a node leaves no reference that `lint` reports, with a test for each kind.
> - A reference `rename` cannot rewrite is named, and no line is named that does not refer to it.

### 7.2 A dangling reference does not say where the node went, though `moved-from:` records it

> After a merge of a branch that renamed a node and a branch that linked to its old name, `lint`
> reports `dangling-edge`. The renamed node carries `moved-from:` naming the old path. The finding
> does not use it.
>
> ## Reproduced
>
> On `main` at `7bb1d8d46`, over `examples/streamflow`: branch `a` runs
> `yidam rename gage/canyon-outlet gage/canyon-mouth`; branch `b` adds an edge to
> `../gage/canyon-outlet.yml`. Each passes `lint`. Merged, `lint` prints
> `target does not exist: ../gage/canyon-outlet.yml`.
>
> ## A possible shape
>
> - Where exactly one node declares the missing path as `moved-from:`, the finding names it.
> - `lint --fix` rewrites the reference, under its existing rule of exactly one correct edit.
> - The same for `broken-prose-link`, `local-citation-unresolved`, `question-cite-unresolved` and
>   `goal-node-missing`.
>
> ## To decide
>
> `moved-from:` holds one hop. A second rename overwrites it. Should it keep earlier names?
>
> ## Done when
>
> - The merge above is repaired by `lint --fix`, with a test.
> - Resolution is unchanged: a link to the old path is still dangling until it is rewritten.

### 7.3 Two references `lint` does not read

> ## `references:` is held to the grammar and not to the corpus
>
> A `references:` entry `node/concept/low-flow` stays after the node is renamed or deleted, and
> `lint` reports nothing. `reference-not-in-the-grammar` reads its shape only.
>
> ## An edge may be written into another corpus
>
> In `examples/journalism`, a `links:` entry with
> `target: ../../../../property/.yidam/corpus/parcel/lot-14-brightwater.yml` passes `lint` and
> `graph-check`. The prelude says an edge cannot cross a corpus.
>
> ## Done when
>
> - `lint` reports a `references:` entry of kind `node` that names no node of this corpus.
> - `lint` reports a `links:` target that resolves outside the corpus and catalog directories.

## 8. Questions for the owner

1. **May `moved-from:` be read for repair?** RFC-0014 says nothing resolves through it. Using it
   to propose an edit is short of resolving. Recommendation 2 depends on the answer.
2. **Should `moved-from:` keep every former path?** One hop is enough for a merge. A list makes it
   a permanent tombstone.
3. **Is a prose link to a node meant to follow a rename?** The module doc of `rename.rs` says it
   deliberately does not rewrite them. A catalog rename does. Which is the rule?
4. **Does identity get an RFC before #3215?** Or does #3215 proceed and set it by default?
5. **Should CI hold quotations to their bytes?** Today it cannot.
6. **Should a derived corpus get symbol citations and commit permalinks?** This is #3250's open
   question. No corpus read here cites by line.
7. **What severity for the new checks?** An error on `references:` would fail corpora that pass
   today.

## 9. Sources read for section 5

- MediaWiki: [moving a page](https://www.mediawiki.org/wiki/Help:Moving_a_page), [the pagelinks table](https://www.mediawiki.org/wiki/Manual:Pagelinks_table), [double redirects](https://en.wikipedia.org/wiki/Wikipedia:Double_redirects).
- Wikidata: [redirects](https://www.wikidata.org/wiki/Help:Redirects), [identifiers](https://www.wikidata.org/wiki/Wikidata:Identifiers).
- Git: [diff](https://git-scm.com/docs/git-diff), [log](https://git-scm.com/docs/git-log), [merge-tree](https://git-scm.com/docs/git-merge-tree), [directory rename detection](https://raw.githubusercontent.com/git/git/master/Documentation/technical/directory-rename-detection.adoc), [GitHub permalinks](https://docs.github.com/en/repositories/working-with-files/using-files/getting-permanent-links-to-files).
- Note tools: [Obsidian links](https://obsidian.md/help/links), [Obsidian aliases](https://obsidian.md/help/aliases), [the org-roam manual](https://www.orgroam.com/manual.html), [Zettelkasten.de on identity](https://zettelkasten.de/posts/add-identity/).
- Annotation: [the W3C Web Annotation Data Model](https://www.w3.org/TR/annotation-model/), [Hypothesis on fuzzy anchoring](https://web.hypothes.is/blog/fuzzy-anchoring/), [Hypothesis on orphans](https://web.hypothes.is/help/what-are-orphans-and-where-are-they/), [Text Fragments](https://wicg.github.io/scroll-to-text-fragment/).
- Code indexes: [the SCIP symbol grammar](https://raw.githubusercontent.com/sourcegraph/scip/main/scip.proto), [the LSP specification](https://microsoft.github.io/language-server-protocol/specifications/lsp/3.17/specification/), [rustdoc links by name](https://doc.rust-lang.org/rustdoc/write-documentation/linking-to-items-by-name.html).
- Persistent identifiers: [the DOI and Handle factsheet](https://www.doi.org/the-identifier/resources/factsheets/doi-system-and-the-handle-system), [Cool URIs don't change](https://www.w3.org/Provider/Style/URI), [the Robust Links specification](https://mementoweb.org/robustlinks/spec/), [Pew on link rot](https://www.pewresearch.org/data-labs/2024/05/17/when-online-content-disappears/).
- Content addressing: [SWHID qualified identifiers](https://www.swhid.org/swhid-specification/v1.2/6.Qualified_identifiers/).
- Documentation tools: [Sphinx cross-references](https://www.sphinx-doc.org/en/master/usage/referencing.html), [Antora page aliases](https://docs.antora.org/antora/latest/page/page-aliases/), [Hugo aliases](https://gohugo.io/content-management/urls/).
- Merge research: [RefMerge](https://arxiv.org/abs/2112.10370), [IntelliMerge](https://github.com/Symbolk/IntelliMerge).

Logseq and Roam were read from forum posts only and are left out. The figures for refactoring-aware
merging are from the RefMerge paper's abstract.
