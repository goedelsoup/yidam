# RFC-0013 — Closing RFC-0002: the node-model open questions

- **Status:** Implemented
- **Track:** I8
- **Relates to:**
  - RFC-0002 (resolves its open questions)
  - RFC-0001 (blocked on this)
  - RFC-0006 (tag reconciliation)
- **Versioning layers touched:** SDK+parity / template / bootstrap protocol
- **Downstream reference case:** Project BOSC (watermark-directory)
- **Amended 2026-09-07 (#714):** this document was recorded `Implemented` for the whole time
  neither function it specifies existed. `parse_instance` now does, in three SDKs with
  fixtures. Two of its calls are corrected on the record rather than carried: **`project_markdown`
  is declined** — measured over eighteen derived corpora, there is not one Markdown node, so the
  ingestion path has no artifact anywhere — and **`deny_unknown_fields` is reversed**, because
  closing the node shape rejects 117 nodes of 117 in a real corpus. The parser also takes no
  `path`; see below.

## Summary

RFC-0002 recommended option **(A)** — the YAML instance is the canonical graph, Markdown is an
ingestion projection — but parked five open questions, and RFC-0001 cannot freeze report fixtures
until they close ("RFC-0001 is blocked on this", [`0002:148`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L148)). This RFC decides all
five: **one canonical model** (instances; Markdown is a doorway, not a second graph);
`project_markdown` runs at **authoring time** (one on-disk form — YAML — produced from ephemeral
prose); **generated nodes are instance-only**; **anchors are dropped** at the projection boundary,
not grown into the schema; **`properties:` is surfaced and typed with deny-unknown**; and the
**`[inferred]`/`[inference]` spelling is pinned** at the projection. Two of these ratify calls already
made; three take a position so the draft has something to disagree with.

## Problem

RFC-0002's five "Open questions" ([`0002:174-190`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L174-L190)) each block
a downstream decision:

1. **Two audiences, or one?** Is human Markdown authoring a workflow yidam commits to keeping, or is
   every node an instance with Markdown a convenience input?
2. **`Generated` nodes.** `NodeKind::Generated` is declared and never produced (`corpus.rs:40`);
   should generated nodes be instance-only?
3. **Anchor semantics.** Markdown links carry `#anchor` (`corpus.rs:81-90`); instance links have no
   anchor field. Drop, or grow the schema?
4. **`properties:` on the parity surface.** The free-form `properties:` map is
   "silently dropped" ([`0002:50`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L50)). Surface and type it, or keep it opaque?
5. **Tag spelling.** `[inferred]` (SDK) vs `[inference]` (conduct norms + CLI) — pin at the projection
   or defer entirely to RFC-0006?

Until these are answered, "parity" keeps certifying a Markdown model the products never touch
([`0002:27`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L27): "a shape the tool's own outputs never touch"), and BOSC keeps re-deriving an instance
parser no SDK offers.

## Proposal

### One model, Markdown is a doorway *(decides Q1)*

Ratify option (A) as a decision: every node is a `CorpusInstance` on disk; Markdown authoring is a
supported **ingestion path** (`project_markdown(path, text) → CorpusInstance`), not a co-equal graph
model.

> **Amended 2026-09-07 (#714): the doorway is declined, and the one model stands.** Eighteen
> derived corpora hold 2,762 instance nodes and **not one Markdown node** — every `.md` under
> `.yidam/corpus/` is a class `README.md` or `ACTIONS.md`, which is guidance. An ingestion path
> for an authoring style no corpus uses is the same mistake as the Markdown parser this RFC was
> written to retire, one function later, so `project_markdown` is not built. `parse_instance`
> also takes no `path`: its only use was deriving a node's kind from its directory, which is the
> move RFC-0002 rejected by name, and a parameter carried in so it can be ignored is that model
> surviving as a signature. "Two audiences" collapses to **one graph, two input styles.** The parity surface certifies the
instance the products use.

### Authoring-time projection, one on-disk form *(decides the timing sub-question)*

`project_markdown` runs when a node is **authored**: the canonical YAML instance is what lands in the
commit; the Markdown prose is *ephemeral input*, not a second on-disk artifact. This is explicitly
**not** option-B-with-better-paperwork (two on-disk forms reconciled at read time) — there is one
on-disk form. The elector's raw prose is not carried into the permanent record as a parallel shadow
of the instance; its substance lives in the instance's `description`. A repo that genuinely wants the
raw prose preserved commits it as its own authored node, not as a hidden twin of the instance.
*(Position, not a prior call — the softest of the three; see open questions.)*

### Generated nodes are instance-only *(decides Q2)*

The only path to a `Generated` node is projection/pipeline emission into an instance. There is no
Markdown `Generated` node. This matches how a projecting consumer actually operates — BOSC emits
instances, "never authors Markdown corpus nodes" ([`0002:107`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L107)).

### Anchors dropped at the boundary *(decides Q3)*

`project_markdown` drops `#anchor`; the instance link schema does **not** grow an anchor field. A node
is atomic — decompose past a screen, and "One concept per file; one file per concept"
([`directories.md:371`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/guidelines/directories.md#L371)) — so an
intra-node anchor is a Markdown-document affordance with nothing to bind to in a node graph. A link
that needs to target a sub-part is a signal to make that sub-part its own node.
*(Position — the one most likely to draw pushback; flagged below.)*

### `properties:` surfaced, typed, deny-unknown *(ratifies the standing call)*

~~`parse_instance` surfaces and types `properties:`, and the parser sets `deny_unknown_fields` so an
unspecced key is an **error**, not a silent drop.~~ **Reversed 2026-09-07 (#714).** `properties:`
is surfaced and stays untyped — the ontology is the type, and a struct here would be a second,
weaker declaration of it. Deny-unknown is not merely unratified but wrong: closing the node shape
rejects **117 nodes of 117** in one derived repository, which writes `summary`, `findings`,
`revisions` and `unfilled` at the top level, and the same for a projecting consumer. The
silent-loss ethic this clause invoked is served the other way round — every unnamed top-level key
is *kept*, in `extra`, because dropping them made one corpus measure 21 lines where it had written
118 (#674). The open question below asking whether deny-unknown needs a grace period is answered:
it needed not to ship. This applies the silent-loss ethic the whole RFC
set is built on — the same ethic that flags "silently dropped"
([`0002:50`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L50)) as the cardinal sin throughout RFC-0001/0005/0007. "Settled in
direction, unratified" becomes ratified: surface and deny-unknown.

### Tag spelling pinned *(ratifies the standing call)*

Pin **`[inference]`** as the canonical on-disk spelling — it is the conduct-norm and CLI spelling
already ([`agent-conduct.md:53`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/guidelines/agent-conduct.md#L53): *"`[inference]` — a reasonable conclusion drawn from verified facts; not directly witnessed"*, `diff.rs:209`).
`project_markdown` maps the SDK's legacy `[inferred]` → `[inference]` on ingest; the SDK's
`EvidenceTag::Inference` reads the canonical spelling. The broader marker reconciliation stays in
RFC-0006, per RFC-0002's recommendation ("keep the broader reconciliation in RFC-0006",
[`0002:189-190`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L189-L190)).

## Migration & compatibility

- **SDK + parity (`parity/VERSION` 0.3.0 → 0.4.0).** Add `parse_instance` and `project_markdown` to
  the parity surface with real Python/TS implementations and fixtures (not directory stubs — the gate
  "only checks that a fixture directory exists per name", [`0002:133-136`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L133-L136)).
  `parse_instance` sets `deny_unknown_fields` and types `properties:`.
- **Template (minor).** Collapse `information-architecture.md`'s two "corpus node" sections into one
  canonical instance model plus an ingestion note.
- **Bootstrap protocol.** Rewrite rubric S1/S2 to check instance files and instance `links` rather
  than `.md` files and markdown links ("restated against instance files and instance `links`",
  [`0002:141-142`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0002-node-model-unification.md#L141-L142)).
- **Unblocks RFC-0001**, which can now freeze report fixtures against the settled model.
- **BOSC** drops its hand-rolled instance walk/parse for the SDK's `parse_instance`; its artifacts
  already write `[inference]`, so the pinned spelling costs it nothing.

## Alternatives considered

- **Keep two on-disk forms (option B).** Rejected: it is the split with paperwork. A tested projection
  is necessary either way; making YAML canonical is the part that ends the drift.
- **Read-time projection.** Rejected: it implies either two on-disk forms or re-projecting Markdown on
  every read — cost and ambiguity for no gain over authoring-time.
- **Grow an anchor field on instance links.** Rejected: it imports a document affordance into an
  atomic-node graph; decomposition is the node-native answer.
- **Keep `properties:` opaque.** Rejected: silent loss, the exact failure this set exists to end.

## Open questions

- **Prose fidelity (the soft call).** Is `description` a sufficient home for authored prose, or do some
  repos need the raw prose as a first-class artifact? If the latter, is that just "commit it as its own
  authored node," or does the instance schema need a `source_prose` field? This is where I most expect
  disagreement.
- **deny-unknown migration cost.** Turning unknown keys into errors may break derived repos relying on
  free-form `properties:`. Does `parse_instance` need a one-release warn-then-deny grace period?
- **Anchor escape hatch.** If dropping anchors proves too strict for a real corpus, the fallback is a
  named-node decomposition — but is there a case where an anchor genuinely cannot be a node?
