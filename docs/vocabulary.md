# Vocabulary

Use this page to interpret a command report or a repository file. For example, `lint` compares
findings with the lint baseline. A phase starts from a baseline branch.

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

## Checks and revisions

| Term | Meaning |
|------|---------|
| **finding** | A single result from a check. Its severity tells you whether it can block a change |
| **lint baseline** | The findings a repository has accepted in [`.yidam/lint-baseline.yml`](configuration.md#yidamlint-baselineyml). An entry can expire or become stale |
| **ratchet** | A rule that allows existing problems while preventing new ones. For example, `lint` can fail on a new error even when older errors are accepted |
| **baseline branch** | The shared branch that supplies the starting point for an inquiry. In a [single-elector repository](git-branch-model.md), this is usually `main` |
| **clock** | A rule `yidam due` uses to decide when work needs attention. For example, the catalog clock checks whether sources need review. See [the practice commands](cli-reference.md#the-practice) |
| **template pin** | The exact template commit recorded in `.yidam.toml`. It identifies the version of the prelude the repository inherits |
| **dependency pin** | The revision a repository has selected for an external corpus. [Updating a dependency](sharing-derivations.md) can move this pin without changing the template pin |
| **reference** | A name for a resource, such as `issue/362` or `catalog/log`. See [References and evidence](anatomy-of-a-tag.md#references-and-evidence) |
| **evidence standing** | The confidence a claim carries. A report’s `standing` field can describe a claim as `verified`, `inference` or `open`. See [claim confidence markers](#claim-confidence-markers) |

## The ontology

| Term | Meaning |
|------|---------|
| **ontology** | The classes and relationships the corpus declares in `.ont.yml` files. See [what an ontology is](ontology/what-an-ontology-is.md) |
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
| **governance standing** | The right to participate in a [resolution](sangha-resolution-flow.md) as an elector. A draft on a `propose/*` branch carries no governance standing |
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
| **bootstrap** | The [process of setting up a derived repository](bootstrap-flow.md). You and an agent agree on the initial classes and relationships before the agent writes them |
| **genesis commit** | The commit that records the initial domain model and bootstrap decisions. An existing repository can have earlier commits |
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

An **evidence tag** records the evidence standing of a statement, a node or a relationship.
A **qualifier** limits what the author asserts at that standing.
See [Anatomy of a tag](anatomy-of-a-tag.md) for syntax, scope and worked examples.

Inline tags that annotate epistemic status within a corpus node:

| Marker | Meaning |
|--------|---------|
| `[verified]` | Supported by a committed primary source |
| `[inference]` | A reasonable conclusion from verified facts; not directly witnessed |
| `[open]` | A live question; unknown, contested, or under investigation |
