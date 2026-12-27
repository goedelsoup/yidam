# Vocabulary

These terms carry specific meaning throughout the system and should be treated as design
tokens in their own right. One term carries one meaning; where English gives a word several
senses, each sense is named separately below and the docs use the qualified form. The
[style guide](style-guide.md) states the rule.

## The graph

| Term | Meaning |
|------|---------|
| **yidam** | *The chosen form* — this kind of repository, whose git history is the knowledge rather than a record kept about it. See [what yidam is](what-yidam-is.md) |
| **corpus** | The living knowledge graph — all domain nodes and their edges |
| **catalog** | Provenance layer — one node per external data source |
| **node** | A single file; one concept, relation, artifact node, or open question |
| **edge** | A typed, directional `links:` entry from one node to another. A link in prose cites; it is not an edge |
| **corpus node** | An authored or generated domain knowledge claim |
| **catalog node** | A source descriptor (dataset, paper, API) |
| **artifact node** | A corpus node describing a thing produced or found in the domain. Distinct from an **artifact**, which is bytes in a vault |
| **claim** | A single assertion inside a node, carrying an inline confidence marker |
| **gate** | The checks a corpus must pass before a commit counts — `graph-check`, `lint`, and the commit-vocabulary rule. What makes an edge a commitment rather than a hyperlink |
| **traversal** | Walking edges from a starting node to answer a query, as opposed to retrieving by similarity |
| **drift** | Divergence between the corpus and something derived from it — a stale index, an aged-out catalog source, a regenerated block no longer matching its source |
| **paths** | The typed paths `yidam query --paths <from> <to>` prints between two nodes, shortest first. Each is a query that returns `<to>`. Unrelated to `cohort --paths`, which names repositories |

## The ontology

| Term | Meaning |
|------|---------|
| **ontology** | The corpus's schema layer: what kinds of things exist in this domain and how they may connect. Declared in `.ont.yml` files, confirmed during the bootstrap dialogue |
| **class** | One kind of thing, defined in `<class>.ont.yml`. Declares the properties its instances carry and the edges they may bear |
| **instance** | One node of a class, stored at `<class>/<instance>.yml` |
| **BFO** | Basic Formal Ontology — foundational alignment organized around the continuant/occurrent axis |
| **UFO** | Unified Foundational Ontology — foundational alignment organized around kinds, roles, and relators |
| **foundational type** | The BFO or UFO type assigned to an ontology class; encoded in `foundational_type:` in `.ont.yml`, carrying `ontology:`, `type:`, and an optional `iri:` |
| **alignment IRI** | The `iri:` inside `foundational_type:` — the identifier that type has in BFO or gUFO. Optional; `export-rdf` emits it as `skos:exactMatch`. Replaces the retired `bfo_anchor:` |

## Governance

| Term | Meaning |
|------|---------|
| **agent** | A participant (human or AI) who commits to the graph |
| **elector** | A recognized sangha participant; maintains a `ma/*` branch |
| **sangha** | The collective of all participants; the governance layer |
| **position** | One elector's current understanding, carried on their `ma/<elector>` branch. Positions are expected to diverge |
| **rigpa** | *Clear seeing* — a settled collective understanding; a named branch `rigpa/<evolution>` |
| **ma** | *Voice, position* — one elector's working branch `ma/<name>` |
| **propose** | A branch `propose/<head>` of commits `yidam propose` drafted, awaiting a person. Named in plain English deliberately: unlike `ma/` and `rigpa/` it carries no standing |
| **evolution** | One settled synthesis of positions, named and carried on a `rigpa/<evolution>` branch. The unit a position is measured against |
| **resolution** | The act of synthesizing divergent positions into an evolution, under the constitution |

## Layers and lifecycle

| Term | Meaning |
|------|---------|
| **prelude** | Inherited yidam infrastructure: identity, graph model, constitution, conduct norms |
| **samudaya** | *Arising* — pre-bootstrap seed material; consumed at genesis |
| **sadhana** | The scaffold template layer; also consumed at genesis |
| **kuten** | *The form a practice takes* — what a corpus's work is for. A profile under `.yidam/.vendor/prelude/kuten/`, selected with its revision in `.yidam/decisions/kuten.yml`. Binds nobody |
| **tonpa** | *The one who shows* — a corpus built by another sangha, installed under `.yidam/tonpa/` as a dependency. Cited, never edited |
| **genesis commit** | The first commit in a derived repo; names domain, seeds ontology |
| **phase** | A bounded unit of agent inquiry: Investigation, Extraction, Synthesis, or Assessment |
| **derivation** | A repository bootstrapped from this template. Its corpus is its own; the prelude is inherited |
| **gather** | One question put to every installed tonpa peer, declared in `.yidam/gathers/<name>.toml`. The answers land as one cited question node on a `propose/*` branch. Nothing merges |
| **cohort** | A set of derivations read together by `yidam cohort`, to ask how each norm of their inherited prelude fared. A report about the prelude, not about a corpus |
| **accretion** | How fast a corpus adds nodes per authored commit. `cohort` tests RFC-0028's two candidates for measuring it — a trailing window and a decay curve — against every member's history |

## Cluster runs

| Term | Meaning |
|------|---------|
| **admit** | The gate before a cluster run: `yidam cluster admit` decides whether anything is owed. Its record says `admitted` either way, and a run with nothing owed submits no step |
| **lander** | The one pod that may update a ref, `yidam cluster land`. It reads the commit's class off the commit, then pushes to the branch or to `propose/*`. See [cluster runs](cluster-runs.md) |

## The domain computer

| Term | Meaning |
|------|---------|
| **connector** | An external-facing async adapter that fetches data into the corpus |
| **calculator** | A pure, deterministic domain computation |
| **pack** | A context bundle built to a token budget from a query's answer, reporting what did not fit |

## Storage and distribution

| Term | Meaning |
|------|---------|
| **artifact** | Bytes too large, too derived, or too licensed to live in git. Held in a vault, referenced by a committed pointer. Distinct from an **artifact node** |
| **vault** | The store an artifact lives in. Git holds the record of which bytes and which vault; the vault holds the bytes |
| **store** | The backing service a vault is configured against — S3, a local directory, or another supported target |
| **bundle** | A `.yiz` archive publishing a corpus for another repository to consume |
| **knowledge artifact** | A derived repository as a whole — the sense used in "living knowledge artifacts" |

## Sources

| Term | Meaning |
|------|---------|
| **identifier location** | A catalog location of `kind: identifier`, valued `scheme:local-id` — `doi:10.1167/tvst.8.5.14`. It names a source by what it is, not where it is |
| **source pack** | A directory declaring how identifier schemes resolve to addresses, and how to fetch them. Authored in `.yidam/sources/` or pinned in `prelude_sources`. See [source packs](source-packs.md) |
| **transform** | A `.glu` file a pack's scheme names, `describe` or `extract`. It runs in the calculator arm's closed prelude over the response the scheme resolves to |
| **reading** | What an `extract` transform, or a PDF's text, takes from an artifact. `catalog extract` caches it and records it under the artifact's `readings:` |

## Claim confidence markers

Inline tags that annotate epistemic status within a corpus node:

| Marker | Meaning |
|--------|---------|
| `[verified]` | Supported by a committed primary source |
| `[inference]` | A reasonable conclusion from verified facts; not directly witnessed |
| `[open]` | A live question; unknown, contested, or under investigation |
