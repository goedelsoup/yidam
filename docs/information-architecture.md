# Information architecture

## Top-level directories (in a derived repo)

| Directory | Role | Lifecycle |
|-----------|------|-----------|
| `agents/` | Domain agent definitions | Permanent |
| `crates/` | Rust domain computer — connectors, calculators, index | Permanent |
| `packages/` | Other-language packages (Python, TypeScript) | Permanent |
| `web/` | Web interface layer (optional) | Permanent |
| `docs/` | Repo-level documentation | Permanent |
| `.yidam/corpus/` | The knowledge graph nodes | Permanent |
| `.yidam/catalog/` | Data source provenance nodes | Permanent |
| `.yidam/decisions/` | Structured records of choices made at bootstrap and beyond | Permanent |
| `.yidam/sangha/` | Governance protocol and resolution records | Permanent |
| `.yidam/skills/` | Domain-specific reusable agent capabilities | Permanent |
| `.yidam/.vendor/` | Inherited yidam prelude; read-only in derived repos | Permanent |
| `samudaya/` | Pre-bootstrap seed layer | Consumed at genesis |
| `sadhana/` | Scaffold templates | Consumed at genesis |

## Corpus node structure

Keep one concept per file. Two to ten sentences usually suffice. If the class declares
`max_lines:`, the limit applies to prose fields. There is no default limit.

- Choose a stable, descriptive filename in kebab case. Moving the file alone breaks incoming edges.
  [`yidam rename`](cli-reference.md#the-corpus-and-its-history) updates those edges, and the links and citations that name the node. It leaves the changes unstaged.
- Add an outgoing link unless the class declares `outgoing: optional`.
- For a question node, start the quoted label with `?`, as in `label: "? Which gage moved?"`.
  For an unresolved claim within a node, use [`[open]`](vocabulary.md#claim-confidence-markers).

**Authored nodes** — written through deliberate knowledge work. Permanent, non-regenerable.

**Generated nodes** — produced by a pipeline from a primary source. Regenerable. Committed as
operational events, not epistemic events.

## Catalog node structure

[Follow a link through a query](inside-a-query.md) or [trace a museum object’s custody](walkthroughs/museum-provenance.md).

- One file per data source
- Filename: `author-year.md` for papers, `slug.md` for datasets/APIs
- Content: source name, type, location, one-sentence description, access constraints
- No list of what cites it: `yidam catalog audit` derives that from the citations

## Ontology class definitions

During bootstrap, the schema layer is written to `.yidam/corpus/<class>.ont.yml`.
[What an ontology is](ontology/what-an-ontology-is.md) explains what a class declares and why. If
a foundational ontology was chosen (BFO or UFO) — see
[choosing an alignment](ontology/choosing-an-alignment.md) — each class carries a
`foundational_type` field;
omit it entirely for "none" alignment:

```yaml
class: <name>
label: <Human-Readable Label>
foundational_type:           # omit if alignment is "none"
  ontology: bfo | ufo
  type: <bfo or ufo type value>
  iri: <url>                 # optional; exported as skos:exactMatch
description: |
  <one sentence>
properties:
  - name: <field>
    type: string | date | ref | text
    description: <one line>
edges:
  - relationship: <verb phrase>
    target: <class name>
    direction: out | in
    cardinality: one | zero-or-one | one-or-more | many   # optional
    acyclic: true              # optional; or a group name, walked as one order
    description: <one line>
metrics:                     # optional; figures over this class's instances
  - name: <figure>
    aggregate: count | sum | avg | min | max
    over: <number property>  # every aggregate but count
    by: <string property>    # optional
    description: <one line>
```

`metrics:` declares how the class's instances are aggregated. It is not a class named
`metric`. [Configuration](configuration.md#yidamcorpusclassontyml) has the rules for both
keys.

**BFO type values** (partial): `material-entity`, `occurrent`, `process`, `quality`,
`disposition`, `role`, `function`, `site`

**UFO type values**: `kind`, `subkind`, `role`, `phase`, `relator`, `mode`, `quality`,
`event`, `situation`

## Corpus instance objects

```yaml
class: <class-name>
label: <Human-Readable Instance Name>
description: |
  <one or more sentences>
properties:
  <field>: <value>
links:
  - target: ../<other-class>/<other-instance>.yml
    relationship: <verb phrase>
  - target: ../<class>.ont.yml
    relationship: instance-of
```

## Decision records

`.yidam/decisions/<slug>.yml`:

```yaml
id: <slug>
summary: <one line>
context: |
  <what the choice was about>
decision: |
  <what was chosen>
rationale: |
  <why this, not alternatives considered>
```

One record is also read by a tool. `.yidam/decisions/kuten.yml` records which
[kuten](../yidam/prelude/kuten/README.md) this corpus adopted, and the revision vendored with
it. It carries two extra fields on top of the shape above:

```yaml
id: kuten
summary: <one line>
kuten: inquiry
revision: 2
```

`yidam kuten`, `kuten check` and `doctor` read `kuten:` and `revision:`; the rest of the
record is for a person and for `decisions-log`. The bootstrap writes it at genesis when the
user adopts a profile. A repository with no such record holds no kuten, which is a supported
state and is reported as one.

## Resolution records

`.yidam/sangha/resolutions/<evolution>.md`:

```markdown
---
evolution: <name>
date: <YYYY-MM-DD>
synthesized-by: ma/<elector>
rounds: <how many times the loop ran>
independence: <distinct-seats | shared-configuration | unrecorded>
tips:
  - ma/<elector>@<short-hash>
positions:
  - positions/<elector>-<question>.md
---

## What was resolved
## What changed
## What remains open
```
