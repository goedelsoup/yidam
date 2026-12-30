# RFCs

*Design documents for yidam architectural decisions. Each RFC is a proposal held open for
review before it becomes behavior — testimony about a change, not a changelog of one.*

These RFCs describe the yidam **template and tooling**, not any derived repo's domain. They
follow the register of the rest of [`docs/`](../README.md): precise, evidenced, and honest
about what is not yet settled.

- [**Browse the index** Find a proposal by number, title or status.](#index)
- [**Choose a reading order** Follow related proposals across tracks.](#reading-order)
- [**Check a status** See what each stage means.](#status-legend)
- [**Write a proposal** Start with the RFC template.](#rfc-template)

## Why this set exists

yidam's promise is that a derived repository can inherit a research instrument — the node
model, the reports that keep it honest, the index that makes it retrievable, the MCP surface
that lets an agent work it — and stay in parity with upstream as both evolve. In practice the
first real downstream consumer, **Project BOSC** (`watermark-directory`), could not inherit any
of that. It re-implemented ~1,600 lines of yidam in Python: the four reports, the MCP server,
and the vector index. It did so because everything a consumer actually integrates lives
*above* the parity line and is siloed per language — the reports are Rust-CLI-only, the node
model the reports run on is parsed by no SDK, the MCP surface exists in three mutually
incompatible forms, and the Python index layer is documented but unbuilt. The `cli_ref` pin
that was supposed to make drift visible is enforced by nothing, and a divergence already
exists in the wild.

The through-line of every RFC below: **yidam's parity surface certifies the wrong things
match.** It guarantees three SDKs parse *Markdown* identically while the products a consumer
depends on drift freely. These RFCs move the contract boundary to where integration actually
happens, so a downstream repo can *conform to* and *verify against* yidam instead of
re-deriving it.

## Index

| RFC | Track | Title | Status |
|---|---|---|---|
| [0001](0001-report-contract.md) | I1 | The report contract — reports as versioned rules with golden fixtures | Implemented |
| [0002](0002-node-model-unification.md) | I2 | Node-model unification — one graph model the reports and SDKs share | Implemented |
| [0003](0003-feature-gated-reports-binary.md) | I3 | Feature-gated builds and a publishable reports-only binary | Implemented |
| [0004](0004-drift-detection.md) | I4 | Drift detection — making `.yidam.toml` enforceable (`yidam sync`) | Superseded |
| [0005](0005-mcp-tool-contract.md) | I5 | One MCP tool contract across the Rust CLI, TS, and Python servers | Implemented |
| [0006](0006-correctness-reconciliation.md) | I6 | Correctness reconciliation — runtime-verifiable embeds + internal inconsistencies | Implemented |
| [0007](0007-python-index-layer.md) | I7 | The Python SDK index/feature layer — one canonical embed text, and the index layer retracted | Implemented |
| [0008](0008-emergent-claims.md) | G1 | Emergent claims and the scope of synthesis — the strict reading of Article V, and what "the same claim" means | Implemented |
| [0009](0009-resolution-executor.md) | G2 | Resolution execution authority and the `synthesized-by` record | Implemented |
| [0010](0010-evolution-lineage.md) | G3 | Evolution lineage — forking, parentage, and explicit baselines | Implemented |
| [0011](0011-partial-sangha.md) | G4 | Partial-sangha resolutions and participant-scoped binding | Implemented |
| [0012](0012-elector-attestation.md) | G5 | Elector identity and attestation — model/version/config + commit signing | Implemented |
| [0013](0013-node-model-close.md) | I8 | Closing RFC-0002 — the node-model open questions | Implemented |
| [0014](0014-node-rename.md) | I9 | Node rename as a sanctioned operation — dangling-edge gate + atomic `yidam rename` | Implemented |
| [0015](0015-epistemic-log.md) | I10 | An epistemic-only history view (`yidam log --epistemic`) | Implemented |
| [0016](0016-editor-surface.md) | I11 | An editor surface for derived repositories (`yidam` for VS Code) | Implemented |
| [0017](0017-assertion-surface.md) | I12 | Serving assertions, not documents (`claims` and the practice tools) | Implemented |
| [0018](0018-query-surface.md) | I13 | The query surface — typed traversal bounded by the ontology (`yidam query`) | Implemented |
| [0019](0019-external-citation.md) | I14 | Citing a corpus you cannot revise (`cites:`) | Implemented |
| [0020](0020-proposal-surface.md) | I15 | Proposing what a finding already says (`yidam propose`) | Implemented |
| [0021](0021-diff-alignment.md) | I16 | Code that names what the ontology has not (`yidam check-diff`) | Implemented |
| [0022](0022-semantic-alignment.md) | I17 | What a tool may say about code it cannot read (`check-diff`, Phase B) | Implemented |
| [0023](0023-remote-vaults.md) | I18 | Bytes the catalog fetched and never kept — remote vaults | Implemented |
| [0024](0024-policy-as-code.md) | I19 | The rule a repository writes about itself — policy as code | Implemented |
| [0025](0025-quality-surface.md) | I20 | The instrument, turned around — measuring the repository that measures | Implemented |
| [0026](0026-orchestrator-layer.md) | I21 | A run is a commit somebody can refuse — the orchestrator layer | Implemented |
| [0027](0027-openai-profile.md) | I22 | A profile is a projection, not a second contract — the `openai` profile | Accepted |
| [0028](0028-kuten-layer.md) | I23 | The form a practice takes — the kuten layer | Implemented |
| [0029](0029-write-tier.md) | I24 | A write is a capability a server declares, not a transport it happens to have — the MCP write tier | Accepted |
| [0030](0030-standalone-editor.md) | I25 | The surface is beside the binary, and earns a version (`yidam-edit`) | Implemented |
| [0031](0031-node-prose-model.md) | I26 | A node's prose is not one field, and a finding is not a sentence — the node prose model | Implemented |
| [0032](0032-reference-grammar.md) | I27 | One name for a thing, and one parser that reads it — the reference grammar | Accepted |
| [0033](0033-remote-vector-index.md) | I28 | A vector index a corpus is queried out of, not one it carries | Implemented |
| [0034](0034-local-citation.md) | I29 | A claim resting on a node beside it (`cites:` without a package) | Implemented |
| [0035](0035-class-extent.md) | I30 | What a class is meant to span, and what a hole in it is worth (`coverage:`) | Draft |
| [0036](0036-yidam-level-change.md) | G6 | An yidam-level change, and the two shapes a derivation's report takes | Implemented |
| [0037](0037-open-question-marker.md) | G7 | An open question is a node; `[open]` is a claim's standing | Implemented |
| [0038](0038-rules-and-evidence.md) | G8 | A rule is separable from the essay that justifies it | Implemented |
| [0039](0039-occasion-scoped-read.md) | G9 | A read is scoped to the occasion, not to the repository | Implemented |
| [0040](0040-numeric-property-type.md) | G10 | A numeric property type | Implemented |
| [0041](0041-typed-property-columns.md) | G11 | Typed property columns, and a predicate on a ranked answer (`retrieve --where`) | Implemented |
| [0042](0042-typed-calculator-arm.md) | I31 | A calculator whose purity is a closed scope and a typecheck, not a norm — a typed, effect-tracked arm on the capability manifest | Implemented |
| [0043](0043-inline-regen-and-count.md) | I32 | A figure published twice, computed once — an inline REGEN block and the `count` generator | Implemented |
| [0044](0044-declared-value-set.md) | G12 | A declared value set | Implemented |
| [0045](0045-derivation-check.md) | I33 | A refusal is declared, and a derivation is checked against it (`refuses:` and `yidam derive check`) | Implemented |
| [0046](0046-quotation-property-type.md) | G13 | A quotation property type | Implemented |
| [0047](0047-sealed-domain-articles.md) | I34 | A domain article is sealed by the genesis commit | Implemented |
| [0048](0048-source-packs.md) | I35 | A source is named by what it is, and fetched by something the corpus did not write (source packs) | Implemented |
| [0049](0049-warehouse-contract.md) | I36 | The ontology is the schema a pipeline loads, and the semantic layer reads (warehouse contract and the `textql` export) | Implemented |
| [0050](0050-list-property-type.md) | G14 | A list property type — scalar items, and records that carry their own standing | Implemented |
| [0051](0051-code-artifact-pin.md) | I37 | A read of code names the commit it was read at, and the repository that commit is in (the code-artifact pin) | Implemented |
| [0052](0052-receipt-revalidation.md) | I38 | A re-run that reproduces its outputs is recorded, not committed (receipt re-validation) | Implemented |
| [0053](0053-derived-used-by.md) | I38 | `used-by` is derived from the citations, not stored beside them | Implemented |
| [0054](0054-fold-derived-commits.md) | I38 | A derived update rides in the commit that caused it | Implemented |
| [0055](0055-watch-ledger-off-main.md) | I38 | The watch ledger lives on its own branch | Implemented |
| [0056](0056-calculator-kit.md) | I39 | A calculator reads the graph yidam wrote, and writes a file yidam has already read | Implemented |
| [0057](0057-claim-provenance.md) | I40 | A refusal is read without an argument, and a ruled non-refusal is declared once | Implemented |
| [0058](0058-signal-citations.md) | I41 | A signal quoted in prose is a block that `regen` refreshes | Implemented |
| [0059](0059-dataset-tables.md) | I42 | A table is a catalog entry that declares its columns | Implemented |
| [0060](0060-embed-passages.md) | I43 | A node is embedded as passages, and scored by its best one | Implemented |
| [0061](0061-unanswerable-open-claims.md) | I44 | An open claim may declare itself unanswerable, and the questions clock stops counting it | Implemented |
| [0062](0062-kuten-reads-the-corpus-register.md) | I45 | `kuten check` reads the corpus register, and no second profile ships | Implemented |
| [0063](0063-tonpa-pins-an-export.md) | I46 | tonpa pins a dependency's export, and `derive check` reads it at that pin | Implemented |
| [0064](0064-a-projected-corpus.md) | I47 | A projected corpus declares its producer and its id, and yidam stops assuming it was authored | Implemented |
| [0065](0065-template-age.md) | I48 | A pin names its release, and `due` counts the releases since | Implemented |
| [0066](0066-upgrade-offers.md) | I49 | An upgrade's offers take a written answer, and a repository's own argument survives the tools | Implemented |
| [0067](0067-one-landing-per-plan.md) | I50 | A plan lands once, as one commit per verb | Implemented |
| [0068](0068-a-spec-asset.md) | I51 | A release ships the spec a producer writes against | Implemented |
| [0069](0069-a-worktree-reads-the-main-index.md) | I52 | A worktree reads the main checkout's index, and says it did | Implemented |
| [0070](0070-a-gate-reads-the-staged-tree.md) | I53 | A corpus gate can read what is staged | Implemented |
| [0071](0071-a-class-declares-its-metrics.md) | I54 | A class declares its metrics | Implemented |
| [0072](0072-an-edge-declares-how-many.md) | I55 | An edge declares how many | Implemented |
| [0073](0073-a-profile-drafts-a-table-declaration.md) | I56 | A profile drafts a table's declaration, printed for a person to paste (`yidam catalog-profile`) | Implemented |
| [0074](0074-duckdb-is-the-second-warehouse-dialect.md) | I57 | DuckDB is the second warehouse dialect (`export --format warehouse --dialect duckdb`) | Implemented |
| [0075](0075-a-skill-declares-where-it-stops.md) | I58 | A skill declares where it stops | Implemented |
| [0076](0076-a-node-or-class-declares-other-names.md) | I59 | A node or a class declares other names (`aliases:`) | Implemented |
| [0077](0077-covers-names-the-words-a-corpus-lacks.md) | I60 | `covers` names the words a corpus lacks (`yidam covers`, MCP `covers`) | Implemented |
| [0078](0078-a-declaration-reads-its-review-from-history.md) | I61 | A declaration reads its review state from history (`review`) | Implemented |
| [0079](0079-rules-read-another-corpus-through-a-role.md) | I62 | A corpus's rules read another corpus through a role, and a law checks they cannot see past it (`yidam intersect`) | Implemented |
| [0080](0080-a-class-reads-its-fit-from-its-instances.md) | I63 | A class reads its fit from what its instances carry (`yidam fit`) | Implemented |
| [0081](0081-outbound-tls-prefers-a-hybrid-key-exchange.md) | I64 | Outbound TLS prefers a hybrid post-quantum key exchange | Implemented |
| [0082](0082-a-child-is-handed-an-allowlisted-environment.md) | I65 | A step or elector is handed an allowlisted environment (`pass_env`) | Implemented |
| [0084](0084-a-step-counts-its-links.md) | I67 | A step counts its links (`#rel` and `#^rel` in a query step) | Implemented |
| [0085](0085-a-change-is-read-at-two-revisions.md) | I68 | A change is read through a role at two revisions (`intersect diff`) | Implemented |
| [0086](0086-a-role-is-read-against-many-subjects.md) | I69 | A role is read against many subjects and collated (`intersect collate`) | Implemented |
| [0087](0087-a-formula-reads-its-parameters-from-its-norm.md) | I70 | A formula reads its parameters from its norm, and precedence annotates a quantity as it annotates a verdict | Implemented |
| [0088](0088-a-reader-records-a-doubt.md) | I71 | A reader records a doubt against a node (the MCP `doubt` tool) | Implemented |
| [0089](0089-an-edge-declares-it-never-loops.md) | I72 | An edge declares it never loops | Implemented |
| [0090](0090-a-date-a-node-carries-comes-due.md) | I73 | A date a node carries comes due: a ninth `due` clock over `[[due.dates]]` | Implemented |
| [0091](0091-a-verified-claim-rests-on-a-decision-record.md) | I74 | A `[verified]` claim may rest on a decision record | Implemented |
| [0092](0092-a-session-names-the-corpus-it-holds.md) | I75 | A session names the corpus it holds, and reaches another one by name | Draft |
| [0093](0093-a-restructuring-is-one-command.md) | I76 | A restructuring is one command, and names its decision | Implemented |
| [0094](0094-the-ontology-comes-due.md) | I77 | The ontology comes due: a tenth `due` clock, discharged by a recorded review | Implemented |
| [0095](0095-what-was-asked-for-and-is-not-modeled.md) | I78 | What was asked for and is not modeled: a section of `fit` over the call record | Implemented |
| [0096](0096-the-ontology-is-revised-in-a-dialogue.md) | I79 | The ontology is revised in a dialogue: `propose` drafts a class change, and a decline is recorded | Implemented |
| [0097](0097-an-edge-declares-a-link-qualifier.md) | I80 | An edge declares a link qualifier, and a query hop filters on it | Implemented |
| [0098](0098-a-question-is-answered-from-evidence.md) | I81 | A question is answered from evidence the toolchain computes, by a model that only routes and phrases (`yidam answer`) | Draft |
| [0099](0099-what-1-0-promises.md) | I82 | What 1.0 promises: fourteen decisions about tiers, versions and contracts | Accepted |
| [0100](0100-a-corpus-is-split-along-a-measured-cut.md) | I83 | A corpus is split along a measured cut, and an edge crosses it as a pinned seam (`tonpa split`, `seams:`) | Accepted |
| [0101](0101-a-corpus-declares-what-it-must-answer.md) | I84 | A corpus declares what it must be able to answer, and the work left is derived (`objectives`) | Draft |
| [0102](0102-an-elector-authorizes-a-run-in-advance.md) | I85 | An elector authorizes a run in advance: a mandate, a queue of proposed decisions and an audit (`mandate`) | Draft |
| [0103](0103-a-person-reads-claims-against-their-sources.md) | I86 | A person reads claims against their sources, and one that does not hold becomes a doubt (`yidam-edit`, `claims --between`) | Draft |
| [0104](0104-a-running-server-announces-itself.md) | I87 | A running server announces itself to its own user, and a reader asks it whether it is still there (`serve --list`) | Accepted |
| [0105](0105-an-organization-bounds-a-corpus-configuration.md) | I88 | An organization bounds what a corpus may configure, through properties its repository carries (`managed`) | Draft |

## Reading order

- Start with **0002** (the root: two disjoint node models with no bridge) and **0001** (the
  highest-leverage fix: make the reports a tested contract).
- **0003** removes the reason a consumer re-implements at all (a light, publishable binary);
  **0004** turns the version pin into an enforced check on top of it.
- **0005**, **0006**, **0007** reconcile the surfaces that already diverged (MCP, embeddings,
  the empty Python layer).

## Status legend

`Draft` — under review, not accepted. `Accepted` — agreed, implementation may begin.
`Implemented` — landed: the behaviour it specifies ships, in a released layer or in this
repository's own infrastructure where the RFC releases nothing. `Superseded` — replaced by a
later RFC (named in its header). `Rejected` — considered and declined, with the reason kept.

## The Commands line

A status is a claim about a design, and the one thing in an RFC that can be *checked* against
the tree is the command surface it specifies. So an RFC that specifies commands names them in
its header, machine-readably, one line:

```markdown
- **Commands:** `run`, `phase`
```

Top-level command names as `yidam --help-all` spells them, or `group sub` pairs, comma-separated,
and nothing else on the line — `rfc_status.rs` reads it and asks the built binary whether each
one exists. Once every
command an RFC names is in the binary, and every entry on its Surface line below is in the tree,
the RFC may not read `Draft` or `Accepted`: a design still under review does not have a shipped
command. #941 reported that combination three times; writing
the lines out found it in RFC-0033 as well, which nobody had noticed.

The line is for commands this RFC **specifies**, not ones it mentions. Every RFC below names
`lint` or `vault` somewhere; two thirds of them introduce no command at all and carry no line.
An RFC whose commands are unbuilt carries the line too — RFC-0098's `answer` is the example — and
that is the half of the check with a future: the day one of them ships, the status has to move
with it. A command that a later release removes comes off the line, and an `Amended` line in the
header says which release had it last. RFC-0051's `migrate pins` is the example.

A group can be named one subcommand at a time, as `group sub`, and the check then asks the
group's own `--help` for each one. RFC-0048 names `source check`, `source list`, `source search`
and `source add`. Had its line said only `source`, the RFC would have had to read `Implemented`
on the day `check` shipped alone (#1329). An RFC that lands across several PRs keeps its true
status this way until the last subcommand is built.

Commands can also land before the other surface an RFC names: every command in one PR, and a
path or check on its Surface line in a later one. Between the two the RFC reads `Accepted`, and
the check allows that, because an unbuilt Surface entry counts against *every* too (#2128).

## The Surface line

Most RFCs specify no command. They add a lint check, an export format, an MCP tool, a guideline
file or a parity fixture, and a status lagging behind any of those is the same stale copy (#1678
found six). So an RFC names what else it specifies on a second header line:

```markdown
- **Surface:** `check local-citation-unresolved`, `export warehouse`, `path yidam/cli/src/prose.rs`
```

Each entry is `<kind> <name>`, comma-separated, and nothing else on the line. `rfc_status.rs`
asks each kind of one record: `check` of the lint catalog golden
(`yidam/sdks/parity/fixtures/reports/checks.json`), `tool` of `yidam/cli/mcp-contract.json`,
`export` of the formats `yidam export --help` lists, and `path` of the working tree, relative to
the repository root. Three rules hold over the Commands and Surface lines together:

- A `Draft` RFC declares nothing that exists. One entry in the tree means the design was built,
  in part or in whole, and the status moves to `Accepted` or `Implemented`.
- An `Implemented` RFC declares nothing that does not exist. A renamed check or a moved file
  fails it until the line follows.
- An RFC with a Commands line that has built everything both lines declare reads `Implemented`.
  Built commands with a Surface entry still missing may read `Accepted`, not `Draft`.

An `Accepted` RFC may name surface that all exists, because the line names what can be named.
RFC-0032's check and parser ship and its §4.2 locator does not, and no entry could name a
locator before it is built. The status is the place to record that, and the body says which part
is open. An RFC whose unbuilt surface can be named should name it: RFC-0035's two checks are the
example, and the day one of them ships, `Draft` stops passing.

## RFC template

Every RFC in this directory follows this shape:

```markdown
# RFC-000X — <Title>

- **Status:** Draft
- **Commands:** `<name>`, `<name>`  — only where this RFC specifies commands; see above
- **Surface:** `<kind> <name>`, `<kind> <name>`  — only where this RFC specifies a check, tool, export or path; see above
- **Track:** I<n>
- **Relates to:**
  - RFC-000Y (what this takes from it, in a clause)
  - RFC-000Z (what this takes from it, in a clause)
- **Versioning layers touched:** template / SDK+parity / bootstrap protocol
- **Downstream reference case:** Project BOSC (watermark-directory)

## Summary
One paragraph: what changes and why it matters to a downstream consumer.

## Problem
The current shape, with concrete `file:line` evidence from the yidam tree and from the
BOSC consumer. State the drift or friction precisely.

## Proposal
The concrete design — schemas, command surface, fixture format, type changes. Name it
`Proposal`, not `Design`: six RFCs drifted to the latter and a reader looking for the
design should not have to know which word this one chose.

## What this does not touch
The adjacent surfaces this deliberately leaves alone, and the reader who might expect
otherwise. Optional, but ten RFCs found they needed it — a scope boundary stated once
here is a paragraph nobody has to argue in review.

## Migration & compatibility
Which versioning layer bumps; how existing derived repos and BOSC adopt; what breaks.

## Alternatives considered
The options weighed and why this one.

## Open questions
What is genuinely unresolved and needs a decision.
```
