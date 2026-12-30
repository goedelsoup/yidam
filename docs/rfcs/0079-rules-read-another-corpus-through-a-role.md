# RFC-0079 — A corpus's rules read another corpus through a role (`intersect`)

- **Status:** Implemented
- **Commands:** `intersect check`, `intersect run`
- **Surface:** `path examples/fleet-controls`
- **Track:** I62
- **Relates to:**
  - RFC-0018 (the query grammar `selects` is written in, and the `check` and `execute` pair a
    translated query runs through, once inside the subject's own graph)
  - RFC-0024 (the embedded Rego engine, its denied builtins and its time limit, and the
    `_test.rego` convention in which an undefined test is a failure)
  - RFC-0026 (a Rego family's composition is declared in the Rust that owns it, and a policy
    does not decide what a run may say; §8's `gather`, whose one-step limit names the
    relationship correspondence this RFC authors)
  - RFC-0042 (the typed calculator arm: the `Corpus -> Computed` entry point, the closed
    prelude, and the feature that keeps the engine out of the default build)
  - RFC-0056 (an output is read back before it is committed). Nothing in v1 uses it. Phase 8
    inherits it (§12, and the amendment).
  - RFC-0063 (a pinned path dependency and its `export_sha256`, the model for the lock field
    in §11)
  - RFC-0032 (the `class/name` reference the report writes a node as, and `because` is
    written in)
  - RFC-0001 (the report contract `intersect run --format json` emits on)
- **Versioning layers touched:**
  - **CLI.** One command group, `intersect`, with `check` and `run` (§8, §9). No existing
    command changes. No lint check is added (§8).
  - **Reports.** One new report schema, the `intersect` report (§9). `report.schema.json` and
    the editor types generated from it gain it.
  - **Directories.** Two new directories under `.yidam/`: `roles/` in a rule corpus (§1) and
    `intersections/` in a host (§3). A repository with neither is read exactly as today.
  - **Bundle format and lock.** Phase 7 only (§11). The archive gains `roles/**`, less its
    dot-named files, and the lock gains one hash field. Both are additions.
  - **Prelude.** `guidelines/directories.md` gains a section for each new directory in
    Phase 2. Phase 7 edits the sentence in `guidelines/agent-conduct.evidence.md` that lists
    what a bundle carries.
  - **MCP contract, SDKs, parity functions, class schema.** None. No `.ont.yml` key is added.
    The three rule-form properties are ordinary properties a norm class declares (§2).
  - **Phase 8 (the amendment).** `intersect run` gains `--land`. The report gains `landed`.
    `.yidam/runs/` gains `intersect/<name>/record.json`. `[[derive.records]]` gains `package`,
    and `derive check` gains one finding, `derive-record-stale`.
  - **Landing from a cluster run (the second amendment).** `cluster step` accepts
    `intersect/<name>`, and `cluster land` lands what it builds. `cluster workflow` adds one
    step per binding. The record, the report and `derive check` do not change.
  - **Path dependencies stay off a cluster (the third amendment).** `cluster workflow` warns on
    stderr for each binding it does not make a step. Nothing else changes.
  - **A name that is gone is a verdict (the fourth amendment).** The CLI exits 1 where a binding
    names something its corpora do not hold, and 2 where the binding does not load.
  - **A binding may fail on a `violated` verdict (the fifth amendment).** A binding gains
    `fail_on_violated`, and the `intersect run` report gains `violations`.
  - **The bump.** Minor for the CLI in each phase. A derived repository owes nothing on
    upgrade (Migration).
- **Parent epic:** #2116 — this RFC is #2117, and specifies #2118 through #2124, one per phase
- **Downstream reference case:** an in-repo pair. `examples/cloud-inventory` is the host and
  the subject, and a new `examples/fleet-controls` is the rule corpus (Roadmap, Phase 5).
  `examples/fleet-controls` does not exist yet. No external consumer has asked for this.
  The request is the design conversation #2116 records.

## Summary

A corpus that holds rules, and a corpus those rules are about, are two corpora today with
nothing between them. This RFC proposes the thing between them. A rule corpus declares a
**role**: the classes, properties and relationships its rules are written against. Its rules
are ordinary nodes called **norms**. A host authors a **binding** that says which of a subject
corpus's classes, properties and relationships fill the role. `yidam intersect run` evaluates
every norm against the subject through that binding and prints a report.

A norm never names the subject's vocabulary, and it never sees a subject node's name. It sees
the subject as a **reduct**: the bound classes and properties under the role's names, links
resolved, node ids replaced by opaque tokens. One law says what that buys: rename or reorder
the subject, and the results are renamed and reordered the same way and are otherwise equal.
`yidam intersect check` tests the law on every norm, and a norm that fails it yields no rows.

Three rule forms are in the first version, because one of them alone would not show the
design holds. A typed query says which nodes a norm applies to. A Rego module gives a verdict
on each. A gluon script computes a quantity. A fourth output, the gap report, says what the
binding left unbound. The first version prints the report and commits nothing. Phase 8 adds
`intersect run --land`, which commits the rows as a receipt (the amendment at the end).

## Problem

### Two corpora, and nothing that reads one against the other

The running example is a controls corpus and an inventory. The controls corpus says what must
be true of a fleet: every asset has one owner, an asset older than a date is due a review.
The inventory says what the fleet is. The same shape is a style guide and a manuscript, or a
business's rules and a description of its code. A statute and a business is one more
instance, and nothing here is specific to it.

In each pair the rules are written once and read against many subjects, and each subject
names its own classes. An inventory calls a machine `compute-instance`. Another calls it
`vm`. The controls corpus cannot name either.

### What crosses a corpus boundary today, and where each stops

**`query --across`** runs one query once per corpus, each against its own schema. The reason is
stated where the dependency's graph is built:
*"no execution ever holds two corpora's nodes at once"*
([`mod.rs:112`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/query/mod.rs#L112)). The query text is the same for
every corpus, so it only asks what every corpus happens to spell alike.

**`gather`** adds an authored map.
[`Correspondence`](https://github.com/goedelsoup/yidam/blob/3eead35df59b54e0b69093636421335dcb09a8d8/yidam/cli/src/cmd/gather/mod.rs#L174) carries two flat maps, class to
class and property to property, and the loader stops at one step, because
*"a hop would need a relationship correspondence nobody has authored"*
([`mod.rs:147-148` at `3eead35`](https://github.com/goedelsoup/yidam/blob/3eead35df59b54e0b69093636421335dcb09a8d8/yidam/cli/src/cmd/gather/mod.rs#L147-L148)). RFC-0086 later lifted that limit.
A gather asks a peer a question. It does not evaluate a rule.

**Rego** reads a document the binary builds from the local repository. Each family is
declared in Rust, and its input is local. `cmd/lint/articles.rs`'s `input` hands a rule the
sangha report and the local corpus's nodes, and nothing else. No family loads a
dependency's module, and none is handed another corpus's nodes.

**Gluon** reads `gluon_arm::marshal::Corpus`, built from the local corpus for a capability
the local `capabilities.toml` declares.

**Rule files do not travel.** The bundle layout documented at the top of `cmd/bundle.rs` lists
a manifest, the corpus, skills, decisions and the index.
[`read_corpus_at`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/tonpa/pinned.rs#L48) materialises a pinned path
dependency from `.yidam/corpus` alone, and
[`tree_digest`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/deps.rs#L733) hashes the same tree. A dependency's Rego or
gluon file is in no archive and under no hash.

### Why the names are the whole problem

A rule that names `compute-instance` is a rule about one inventory. The conduct norms say why
matching strings is not a way round that:
*"A shared class name is not agreement."*
([`agent-conduct.md:311`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/guidelines/agent-conduct.md#L311)).

Class names are the visible half. A rule that can read a node's id, its label or its prose
can single out one subject's node, and then its answer depends on what that subject called
something. A rule corpus is only reusable if its rules cannot do that. The requirement is the
one the summary states as a law, and it needs two things nothing provides today: a vocabulary
the rules are written in that belongs to the rule corpus, and a view of the subject with the
subject's own names removed.

## Proposal

Three terms are used throughout. The **rule corpus** holds a role and its norms. The
**subject** is the corpus the norms are read against. The **host** is the repository that
authors the binding and runs the command. The subject is the host's own corpus or one of its
dependencies. A rule corpus is one of the host's dependencies, or from Phase 6 the host
itself.

Nothing below exists. Every command, file, key and report field is proposed.

### 1. The role

A role is a directory in the rule corpus, `.yidam/roles/<role>/`, holding `role.toml` and the
rule files beside it. The directory name is the role's name.

`role.toml` declares what a subject must have for the norms to mean anything. It declares
abstract classes, each with typed properties, and relationships between them. It also names
the local class whose nodes are the norms, and the property on that class that carries each
rule form.

```toml
# examples/fleet-controls/.yidam/roles/fleet/role.toml
description = "A fleet of assets, each answered for by an owner."

[norms]
class = "control"
selects = "selects"
judges = "judges"
measures = "measures"

[classes.asset]
description = "Something the fleet runs, or routes through."

[classes.asset.properties]
placement = { type = "string", description = "Where it runs." }
commissioned = { type = "date", description = "When it entered service." }

[classes.owner]
description = "Whoever answers for an asset."

[classes.owner.properties]
reference = { type = "string", description = "How the owner is known outside the fleet." }

[relationships.holds]
from = "owner"
to = "asset"
description = "The owner answers for the asset."
```

Property types are RFC-0018's: the types a class file may declare, and so the types the
query's operators are checked against. A relationship has one authoring end, `from`, as an
edge in a class file does.

A role is enough to check a norm with no subject in sight. `intersect check` synthesises a
schema from the role and passes each norm's `selects` through the same `query::check` a local
query goes through. A rule corpus therefore learns that a norm names a property the role does
not declare when it commits the norm, not when some host binds it.

A class may be named as the norm class by one role only. A second role naming it is a load
error.

**Fixtures.** A role may carry `fixtures/*.toml`: small subjects written directly in the
role's vocabulary, so they need no binding. `intersect check` evaluates every norm against
every fixture, which is how a rule corpus tests the law with no subject installed (§8).

```toml
# examples/fleet-controls/.yidam/roles/fleet/fixtures/orphan.toml
[[nodes]]
id = "a1"
class = "asset"

[[nodes]]
id = "a2"
class = "asset"

[[nodes]]
id = "o1"
class = "owner"
links = [{ relationship = "holds", to = "a1" }]
```

Fixtures are `.toml` and not `.yml`. `walk_linkable_files` in `yidam/cli/src/walk.rs` reads
every `.md` and `.yml` under `.yidam/` for lint's link checks, and a fixture written as a
`.yml` node would be scanned as corpus prose it is not. A `.yml` beside real nodes also reads
as a node to a person.

### 2. The norm, and its three rule forms

A norm is an ordinary node of the class the role names. It is authored, tagged, linked and
reviewed like any other node in the rule corpus. Three of its properties are rule forms, and a
norm carries any subset of the last two:

| Property | Holds | Gives |
|---|---|---|
| `selects` | an RFC-0018 query in the role's vocabulary | which subject nodes the norm applies to |
| `judges` | the name of a Rego module beside `role.toml` | a verdict on each selected node |
| `measures` | the name of a gluon script beside `role.toml` | a quantity on each selected node |

`selects` is required. A norm with only `selects` is an applicability rule: it says what is in
scope and nothing more. The three properties are declared in the norm class's own `.ont.yml`
as strings. No class-schema key is added.

A norm with a rule may also list the role properties the rule reads of a node it selects. The
role names the property that holds the list, beside the three forms, as `reads = "reads"`
under `[norms]`. The norm then writes `reads: [placement]`, or `reads: placement` for one. The
names are bare, because they are properties of one class, the one at the last step of
`selects`. One list covers both `judges` and `measures`. §4 says what it does.

One norm per form, as the reference case would carry them. Each is written in the role's
vocabulary and names nothing an inventory would recognise.

A norm with a query alone:

```yaml
# examples/fleet-controls/.yidam/corpus/control/commissioning-review.yml
class: control
label: commissioning-review
description: |
  An asset that entered service before the review date is in scope of the review. [inference]
properties:
  selects: asset[commissioned<2025-06-01]
  claim_tag: inference
links:
  - target: ../control.ont.yml
    relationship: instance-of
  - target: ../objective/accountability.yml
    relationship: serves
```

A norm with a verdict:

```yaml
# examples/fleet-controls/.yidam/corpus/control/single-owner.yml
class: control
label: single-owner
description: |
  Every asset is held by exactly one owner. [verified]
properties:
  selects: asset
  judges: single-owner.rego
  claim_tag: verified
```

```rego
# examples/fleet-controls/.yidam/roles/fleet/single-owner.rego
package norm

holders(asset) := {o.id |
	some o in input.nodes
	o.class == "owner"
	some l in o.links
	l.relationship == "holds"
	l.to == asset
}

satisfied contains id if {
	some id in input.selected
	count(holders(id)) == 1
}

violated contains id if {
	some id in input.selected
	count(holders(id)) != 1
}
```

A norm with a quantity:

```yaml
# examples/fleet-controls/.yidam/corpus/control/holdings.yml
class: control
label: holdings
description: |
  How many assets each owner answers for. [verified]
properties:
  selects: owner
  measures: holdings.glu
  claim_tag: verified
```

```text
\corpus ->
    // holdings: how many assets each owner holds. A sketch. The file Phase 5 landed,
    // examples/fleet-controls/.yidam/roles/fleet/holdings.glu, is the one that typechecks.
    let held node =
        foldable.foldl
            (\k link ->
                if link.relationship == "holds" then
                    match link.resolved with
                    | Some _ -> k + 1
                    | None -> k
                else k)
            0
            node.links

    { signals =
        foldable.foldl
            (\rows node ->
                if node.class == "owner" then
                    array.append rows
                        [{ node = node.id,
                           values = [{ name = "assets_held", value = Int (held node) }] }]
                else rows)
            []
            corpus.nodes,
      summary = [] }
```

### 3. The binding

A binding is a file the host authors, `.yidam/intersections/<name>.toml`. It is never
inferred. It names the subject, then one or more layers. A layer is a rule corpus, one of its
roles, and the maps that say how the subject fills that role.

```toml
# examples/cloud-inventory/.yidam/intersections/controls.toml
[subject]
corpus = "."

[[layers]]
corpus = "fleet-controls"
role = "fleet"

[layers.classes]
asset = ["compute-instance", "network"]
owner = ["account"]

[layers.properties.asset.compute-instance]
placement = "zone"
commissioned = "created"

[layers.properties.owner.account]
reference = "account_id"

[layers.relationships.holds]
relationship = "owned-by"
direction = "reversed"
```

`corpus` is `"."` for the host's own corpus or the name of a dependency in `.yidam/tonpa.toml`.
The subject and a layer may not name the same corpus. A layer may also carry `name`. Without
one it is named by its corpus. The report and `[[precedence]]` (§10) call a layer by its
name, so two layers reading one corpus need a name each.

The three maps are not `gather`'s `Correspondence`, which is one name to one name in both of
its maps. The inventory shows why that does not fit.

**A role class maps to a set of subject classes.** In `examples/cloud-inventory` a
`compute-instance` and a `network` are each owned by an `account`. Both are assets. A query
over `asset` is the union of the two (§4). A subject class may sit under one role class per
layer, so every subject node has one role class in the reduct.

**Properties are mapped per pair of role class and subject class.** `compute-instance`
declares `zone` and `created`. `network` declares neither. So `placement` and `commissioned`
are bound for one of `asset`'s two subject classes and unbound for the other. The declared
type of the subject property must be the role's. A mismatch is a load error and not a gap,
because it is a mistake in the binding rather than something the subject lacks.
([Amended](#amendment--a-name-that-is-gone-is-a-verdict-2026-12-24): it exits 1.)

**A relationship is mapped with its direction.** The role says an owner `holds` an asset. The
inventory writes the edge from the other end: an instance is `owned-by` an account.
`direction` is `same` or `reversed`. It has to be stated, because a link lives on the node
that wrote it, and `check_hop` in `yidam/cli/src/cmd/query/check.rs` licenses a hop from the
authoring class's `edges:`. The loader holds the binding to that: for `reversed`, every
subject class under `asset` must declare an `owned-by` edge to a subject class under `owner`.

A role relationship that takes two subject hops, an asset in a project in an account, is not
bindable in the first version. It is left unbound and reported as a gap (§9).

Every name on the right of a map is checked against the subject's schema when the binding
loads. An unknown subject name is a load error
([amended](#amendment--a-name-that-is-gone-is-a-verdict-2026-12-24): a verdict). A role name left out of a map is not an error.
It is a gap, and the report says what it cost.

A role may give a class and a relationship one name. A gap names a term by its name alone, so a
binding must bind one of the two. One that binds neither is a load error (#2829). Where one is
bound, the text report says whether the class or the relationship is not.

### 4. Translating `selects`

`selects` is written against the role. Applicability is computed by translating it into the
subject's vocabulary and running it with the existing executor, inside the subject's own
graph. This is the path RFC-0026 §8 describes for `gather`, extended by the two things the
binding has that `Correspondence` lacks.

**Union.** A step over a role class becomes one query per subject class under it. A
multi-step query becomes one query per combination. `asset` in the inventory is two queries,
`compute-instance` and `network`, and the selection is the union of what they match.

**Direction.** A hop over a role relationship becomes a hop over the bound subject
relationship, turned round when the binding says `reversed`. The role's
`owner -holds-> asset[placement?]` becomes `account <-owned-by- compute-instance[zone?]`.

**Gaps.** A predicate on a property that is unbound for one subject class cannot be put to
that class. That combination is dropped, the norm is marked `partial`, and the report names
the class under the norm's `unasked`. The second half of the example above,
`account <-owned-by- network`, is dropped for that reason: `placement` has no reading on a
`network`. A step over a role class or a relationship with no binding at all cannot be
translated anywhere. The norm is `unaligned` and is not evaluated.

**What a rule reads.** A `judges` module or a `measures` script is not translated, so nothing
in it says which properties it needs. A norm that lists them under `reads` (§2) is held to the
list as it is to a predicate on its last step. A subject class that leaves a listed property
unbound is not put to the norm: the norm is `partial`, the class is under `unasked`, and the
`unbound-term` gap names the norm. The class's nodes are not selected, so no rule judges them.
They stay in the reduct, as any bound node does. With both rules on one norm, the class is
left out of both.

A norm that lists nothing is evaluated over every class its `selects` reaches. Its rule is
handed a node with the unbound property dropped (§5), and cannot tell that from a node that
carries none. The `unbound-term` gap is reported, and does not name the norm. The binary cannot
tell that a list is missing or leaves a property out. Nor does a list cover a property the
rule reads of some other class, on a node a selected one links to.

A listed name the role does not declare on the class the norm selects is refused as the same
name in a `selects` is: a failure, `undeclared-property`, in `check` and in `run`. A `reads`
that is not a name or a list of names is a load error, and so is a list on a norm with neither
rule. (Added for #2511. A role that declares `reads` does not load in a CLI before v0.35.0.)

A query row may carry more than nodes. The selection is the set of nodes at the query's last
step.

Two parts of the grammar are load errors in a `selects`: the `*` class, and a semantic anchor.
An anchor ranks by an embedding, and the rule corpus did not compute the subject's.

Each translated query passes the subject's own `check` before it runs. No hop crosses a
corpus, for the reason `query --across` already gives, and no new executor is written.

### 5. The reduct

Applicability needs only names translated. A Rego rule and a gluon script need the subject
itself, and they must not see its names. The reduct is what they are handed. One function
builds it, from a subject and one layer of a binding, and both rule forms read its output.

| Part of a subject node | In the reduct |
|---|---|
| class | the role class it is bound under |
| a bound property | kept, under the role's property name, value as written |
| an unbound property | dropped. §4 says how a norm keeps such a node from its rule |
| a link over a bound relationship, landing on a bound node | kept under the role's name, on the role's `from` end, pointing at a token |
| any other link | dropped |
| the node's id | replaced by a token |
| label, description | blank |
| a link's `target:` as written | blank |
| `references` | empty |
| a node of an unbound class | absent |

**Why each blank is a blank.** A label is the subject's own name for the node. A description is
the subject's prose, and it carries the subject's class names and its tags. A written
`target:` is a path, `../account/workloads-prod.yml`, which spells a subject class and a node
name. `references` are citations in the subject's terms. Any one of them handed to a rule
would let the rule tell one subject from another by its spelling.

**Tokens.** A token is the first sixteen hex digits of SHA-256 over a seed and the node's id.
It has a fixed width and no order that follows the subject's. Two seeds are constants in the
binary, so a run is reproducible and so is `check` (§8). The binary keeps the map from token to
node and uses it once, to write the report's rows in the subject's names.

**Links are re-homed.** A `reversed` relationship is written by the asset in the subject and
by the owner in the role. The reduct puts the link where the role says it is authored, so a
rule reads `holds` on an owner whatever the subject did.

**Values pass through.** A bound property's value reaches the rule as the subject wrote it.
The reduct renames, and does not translate values. A norm that compares `placement` to a
string is reading the subject's spelling of a zone. That is a real limit on what the law
covers, and it is stated again in §8 and in the open questions.

The reduct has two serialisations of the same content. For Rego it is a JSON document:

```json
{
  "selected": ["5d0c41a9e2b7f316", "9e77a02c4b1d8f50"],
  "nodes": [
    {
      "id": "5d0c41a9e2b7f316",
      "class": "asset",
      "properties": { "placement": "eu-west-1b", "commissioned": "2025-01-14" },
      "links": []
    },
    {
      "id": "c3a1f08e6d9b2274",
      "class": "owner",
      "properties": { "reference": "111122223333" },
      "links": [{ "relationship": "holds", "to": "5d0c41a9e2b7f316" }]
    }
  ]
}
```

For gluon it is the `marshal::Corpus` the typed arm already takes. `NodeView::id` is the
token, `NodeView::class` the role class, `Link::resolved` the token the link lands on, and
`label`, `description`, `Link::target` and `references` are empty. `classes` holds the role's
classes. No field is added to any of those types.

### 6. `judges`: the verdict family

A verdict comes from a new Rego family, declared in Rust as every family is. RFC-0026 gives
the reason a family's rule of composition is
*"declared in the Rust that owns the family"*
([`RFC-0026:368-369`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0026-orchestrator-layer.md#L368-L369)): written anywhere else, it can be
edited out. This family's rule is that norms do not compose at all.

**One engine per norm.** Each norm's module is loaded alone, with its `_test.rego` and nothing
else, through [`Policies::sealed`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/policy/mod.rs#L281). No module from
`.yidam/policy/`, no default, and no other norm is in scope. That is why every module can
declare the same package, `norm`, and why one norm cannot read or override another.

**The builtin scan is called explicitly.** `sealed` does not run it.
[`Policies::disallowed_builtins`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/policy/mod.rs#L445) is reached through
`Policies::load`, and the verdict family calls it on each engine before evaluating. A
module that names a denied namespace is a rule failure. This matters more here than for any
existing family, because the module was written by another repository.

**Two sets.** The family asks the engine for `data.norm.violated` and `data.norm.satisfied`,
through a `members` method that sits beside `Policies::refusals` and returns a set where that
one returns messages. The input is the reduct of §5. Each set holds tokens.

| A selected node is in | Verdict |
|---|---|
| `satisfied` only | `satisfied` |
| `violated` only | `violated` |
| neither | `undetermined` |
| both | no verdict. A rule failure. |

A set that holds a token outside the selection, a result that is not a set of strings, and an
evaluation that runs past the engine's existing time limit are rule failures too. A rule
failure withholds every verdict of that norm and is listed under the report's `failures`. It
is never written as a verdict, because a broken rule has not judged anything.

`undetermined` is an answer and not an error. A rule that needs `placement` to judge a node,
and is handed a node with no `placement`, should put that node in neither set. A norm that lists
`placement` under `reads` is not asked about a class that leaves it unbound (§4). The gap
report says whether the value was missing from the node or unbound for its class.

**Tests.** A `_test.rego` beside the module is run by `intersect check` under the convention
`yidam policy test` already has: every `test_*` rule runs, and an undefined one fails.

**What the family does not do.** It refuses nothing and gates nothing. RFC-0026 draws the
line this stays behind:
*"policy decides whether a run happens; it does not decide what a run may say"*
([`RFC-0026:379-380`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/docs/rfcs/0026-orchestrator-layer.md#L379-L380)). A verdict is a row in a report.

### 7. `measures`: the quantity

A quantity comes from a gluon script with the entry point the typed arm already has,
`Corpus -> Computed`, run through
[`gluon_arm::evaluate`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/gluon_arm/mod.rs#L199). The corpus it is applied to
is the reduct. The closed prelude, the refusal of the import macro and the call budget are
RFC-0042's and are unchanged.

**How a script learns the selection.** `Corpus` has no field for it, and none is added.
`Corpus::signals` carries one row per selected token, with one signal, `selected`, set true.
That field already means what a step was told before it ran. A script whose `selects` is a
bare class can ignore it and filter by class, as the sketch in §2 does.

**What comes back.** Each returned row is keyed by a token and carries named values. A row
keyed by a token outside the selection is a rule failure, as it is for a verdict. A text
value that is exactly a token is read back as the node it names, so a measure may answer with
a node. `Computed::summary` is carried into the report as the norm's summary.

A row the report cannot hold is the rule failure `malformed-row`: a second row for one token,
a signal with no name or a name said twice, or a value that is empty, unrepresentable or not
finite. The same holds for a summary entry.

Signal names are scoped to the norm in the report. Nothing is committed in the first version,
so the corpus-wide uniqueness `Signals::load` enforces on `.yidam/computed/` does not apply.

**A build without the engine.** `calculators-gluon` is outside the default feature set. A
binary built without it reports the measure as `declined`, with the reason naming the
feature, in the way `yidam run` already declines a gluon step. A declined measure is not a
failure and yields no rows. The norm's row carries the reason in a `declined` field, in place
of `quantities`. `intersect check` prints it on its own line, so a rule corpus
that checks its measures in a light build can see that it did not.

### 8. The law

Write `evaluate(S, B)` for the applicability, verdict and quantity rows that a subject `S` and
a binding `B` produce.

```text
For every g that renames S's classes, properties, relationships and node ids,
and reorders its nodes, properties and links:

    evaluate(g·S, g·B) = g·evaluate(S, B)

For every set U of nodes whose classes B does not bind, with any links:

    evaluate(S ∪ U, B) = evaluate(S, B)
```

`g·B` is the binding with the same renaming applied to the subject names on the right of its
maps. `g` acts on a row by renaming the node the row is about. The law says nothing about
property values. `g` does not act on them (§5).

**What holds by construction.** A rule is handed the reduct and nothing else. The reduct is
built from role names, and the subject's class, property and relationship names are not in
it. A renaming of those, with the binding renamed to match, produces the same reduct. One
suite test holds the binary to that on a scratch pair: it renames a subject's classes and
its binding together and compares the reports.

**What `check` tests, per norm and per subject.** Three things reach a rule that the names do
not cover, and `intersect check` varies each.

1. **Tokens.** The reduct is built again under the second seed, so every node has a different
   token. A rule that compares, sorts or pattern-matches ids answers differently.
2. **Order.** Nodes, properties and links are emitted in a second order. A rule that takes
   the first element of anything answers differently.
3. **Unbound nodes.** Nodes of a class the layer does not bind are added in memory, linked to
   and from bound nodes by a relationship the layer does not bind. Nothing is written.

The norm is evaluated under each. Its rows are mapped back through the token map and compared
as sets with the first evaluation's. Any difference is the finding
`intersection-not-equivariant`, which names the norm, the variation and the first row that
differs.

The first two variations test the rule. The third tests the binary: an added node can only
change a row if the reduct or the translation let it through.

**The planted pair.** A law that has never failed has not been shown to test anything. The
suite carries a scratch rule corpus with two norms written to break it. One marks an asset
`violated` when its id sorts first. One reads `input.nodes[0]`. `intersect check` must report
both, and the test fails if either passes.

**`run` applies it too.** `check` on a role's fixtures shows a norm holds the law on those
fixtures. It does not show it for a host's subject. `intersect run` evaluates under the same
three variations, and a norm that fails is a rule failure whose rows are withheld. `check` is
the same evaluation with no report, for a rule corpus's fixtures and for CI.

With no argument `intersect check` covers everything the repository has: each role under
`.yidam/roles/` against its fixtures, and each binding under `.yidam/intersections/` against
its subject.

**Why this is not a lint check.** `lint` runs on every commit and reads files. Evaluating a
norm runs code another repository wrote. That code is bounded: no denied builtin, a time
limit, a closed prelude, a call budget. It is still a different act from reading, and the
host should choose it by running a command whose name says so. Authoring a binding is that
choice. `lint` never evaluates a norm.

### 9. The four outputs, and the report

| Output | From | A row says |
|---|---|---|
| Applicability | `selects` (§4) | this norm applies to this node |
| Verdict | `judges` (§6) | `satisfied`, `violated` or `undetermined` for this norm and node |
| Quantity | `measures` (§7) | a named value for this norm and node |
| Gap | the binding and the subject | what could not be asked, and why |

A gap has one of five kinds:

| Kind | Meaning |
|---|---|
| `unbound-term` | A role class or relationship, or a role property for one subject class, has no entry in the binding. |
| `unaligned-norm` | A norm's `selects` names a role class or relationship with no binding. It was not evaluated. |
| `missing-property` | A selected node carries no value for a property that is bound for its class. |
| `unbound-subject-class` | A subject class sits under no role class. Its nodes are invisible to every norm of the layer. |
| `empty-norm` | A norm was evaluated and selected nothing. |

`intersect run controls --format json`, in `examples/cloud-inventory` as Phase 5 would leave
it. The envelope RFC-0001 gives every report is omitted, and hashes are cut short.

```json
{
  "intersection": "controls",
  "subject": { "corpus": ".", "pin": "local" },
  "layers": [
    {
      "name": "fleet-controls",
      "corpus": "fleet-controls",
      "role": "fleet",
      "pin": "unpinned",
      "files": [
        { "path": ".yidam/roles/fleet/role.toml", "sha256": "9c1e…" },
        { "path": ".yidam/corpus/control/single-owner.yml", "sha256": "77a0…" },
        { "path": ".yidam/roles/fleet/single-owner.rego", "sha256": "41b7…" },
        { "path": ".yidam/roles/fleet/holdings.glu", "sha256": "e03a…" }
      ]
    }
  ],
  "norms": [
    {
      "layer": "fleet-controls",
      "norm": "control/commissioning-review",
      "alignment": "partial",
      "unasked": ["network"],
      "applies_to": ["compute-instance/api-host", "compute-instance/build-runner"]
    },
    {
      "layer": "fleet-controls",
      "norm": "control/single-owner",
      "alignment": "aligned",
      "applies_to": [
        "compute-instance/api-host", "compute-instance/build-runner",
        "network/platform-default", "network/workloads-main"
      ],
      "verdicts": [
        { "node": "compute-instance/api-host", "verdict": "satisfied" },
        { "node": "compute-instance/build-runner", "verdict": "satisfied" },
        { "node": "network/platform-default", "verdict": "satisfied" },
        { "node": "network/workloads-main", "verdict": "satisfied" }
      ]
    },
    {
      "layer": "fleet-controls",
      "norm": "control/holdings",
      "alignment": "aligned",
      "applies_to": ["account/platform-prod", "account/workloads-prod"],
      "quantities": [
        { "node": "account/platform-prod", "name": "assets_held", "value": 2 },
        { "node": "account/workloads-prod", "name": "assets_held", "value": 2 }
      ]
    }
  ],
  "gaps": [
    {
      "kind": "unbound-term", "layer": "fleet-controls",
      "term": "asset.commissioned", "subject_class": "network",
      "norms": ["control/commissioning-review"]
    },
    {
      "kind": "unbound-term", "layer": "fleet-controls",
      "term": "asset.placement", "subject_class": "network", "norms": []
    }
  ],
  "failures": []
}
```

The inventory satisfies `single-owner` everywhere, which is what its own `account` class says
of it. The violated and undetermined cases are in the role's fixtures: `orphan.toml` in §1
has an asset nobody holds.

**What the report records about its inputs.** `files` lists every file the layer contributed
to the evaluation, with its SHA-256 as read: `role.toml`, each norm's node file, and each
rule and test file. Only four are shown above. `pin` is the locked revision of a pinned
dependency, `unpinned` for a live path dependency, and `local` for the host's own corpus. A
reader of a report can tell from it alone whether the same inputs can be had again.

**Exit status.** `intersect check` exits non-zero on a load error, a failing test, or any
finding. `intersect run` exits non-zero on a load error or a rule failure, because the report
is then incomplete
([amended](#amendment--a-name-that-is-gone-is-a-verdict-2026-12-24): 1 or 2). A `violated` verdict does not change the exit status in the first version
(open question 1, [settled](#amendment--a-binding-may-fail-on-a-violated-verdict-2026-12-25)).

The text format prints the same content as tables, one per norm, then the gaps.

### 10. Layers and precedence

Phase 6 (#2122). Before it, a binding had one layer.

A subject may be read against several rule corpora at once: a group's controls and a site's,
a house style and a series style. Each is a `[[layers]]` entry with its own role and its own
maps, because two rule corpora need not share a vocabulary. The host's own corpus may be a
layer, with `corpus = "."`, when the host holds rules about a dependency.

Each layer is evaluated alone. Its norms see its reduct. No layer's rule can read another
layer's rows, and no verdict is merged with another.

Two layers will sometimes judge one node differently. This RFC does not settle that, and the
conduct norms say why it should not:
*"Two corpora may contradict each other permanently, and both records stand"*
([`agent-conduct.md:355-356`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/guidelines/agent-conduct.md#L355-L356)). What
the host can do is say which one it follows, in its own name:

```toml
[[precedence]]
over = "group-controls"
by = "site-controls:rule/shared-custody"
because = "ruling/site-custody-prevails"
```

`over` and `by` each name a layer, or one norm in a layer as `<layer>:<norm>`. A layer named alone
stands for the norm of the same name as the other side's ([amended](#amendment--a-bare-layer-name-pairs-norms-by-name-2026-12-25)). They must name
two different layers, and entries may not form a circle ([amended](#amendment--precedence-may-not-form-a-circle-2026-12-25)). `because` names a node in the host's own corpus, and a missing node is a
load error ([amended](#amendment--a-name-that-is-gone-is-a-verdict-2026-12-24): a verdict). The host's reason is then a local
node, tagged at the host's standard and open to the host's review, like anything else the
host asserts.

Precedence changes no verdict. Both rows are emitted. Where two norms an entry pairs have a verdict on one
node, the row on the `over` side gains `preempted_by`, carrying the `by` side and the
`because` node. A reader who disagrees with the host still has both answers.

Nodes selected by norms of more than one layer, with no `[[precedence]]` entry between them,
are listed under the report's `overlaps`. They are listed and not judged. Whether two norms
about one node disagree is not something the binary can know.

The order of `[[layers]]` is the order of the report and nothing else. It never decides
between two rows (open question 8).

### 11. How rule files travel

A rule corpus is a dependency, and a dependency arrives in one of three forms. Each needs the
role directory to arrive with the corpus.

| Form | First version | Phase 7 |
|---|---|---|
| Live path dependency | Roles are read in place, from the dependency's own `.yidam/roles/`. Reported `unpinned`. | Unchanged. |
| Pinned path dependency | A load error as a layer. Materialisation carries `.yidam/corpus` only. | Materialisation carries `.yidam/roles/**`, and the lock records its hash. |
| Fetched bundle | A load error as a layer. The archive has no entry for a role. | The archive gains `roles/**` but for dot-named files and directories, and `DomainModel` gains a field for it. |

The load error names the form and says why. It does not fall back to reading the role from
somewhere unpinned, because the report would then claim a pin it does not have.

Any form may fill the **subject** seat from Phase 2. A subject needs its corpus and its class
files, and every form already carries both. A subject is held to its pin as a layer is (#2285):
an installed copy that is not the one `tonpa.lock` pins is refused, and so is one with no entry.

**The bundle.** A new archive entry is an addition, by the format's own rule:
*"Consumers MUST ignore unknown fields and unknown archive paths."*
([`bundle.rs:214`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/bundle.rs#L214)). An older CLI unpacks the corpus and
skips the role. The conduct norms' evidence page lists what a bundle carries, and Phase 7
edits that sentence.

**The lock.** `tree_digest` is defined over the corpus tree, and nothing else goes into it. A
role's files need a hash of their own. RFC-0063's `export_sha256` is the model: an optional
field on `LockedPackage`, absent when the dependency has no role. Phase 7 names it `roles`,
a table of one hash per role, so a drift names the role that moved (question 9). RFC-0063 also records the hazard that comes
with an optional lock field. A CLI from before the change rewrites the lock without it.

**The reference case is unpinned.** `examples/cloud-inventory` would depend on
`../fleet-controls` as `examples/journalism` depends on `../property`, a live path inside one
repository. That cannot be pinned, so the in-repo pair reports `unpinned` and exercises the
first row of the table only. Pinned seats, a dependency as the subject, and two layers are
covered by suite tests over scratch repositories.

### 12. Why the first version commits nothing

`intersect run` prints a report and writes no file. Three things would have to be decided
before it wrote one, and none of them is decided here.

**Whose assertion a row is.** `.yidam/computed/` is committed because
*"a computed quantity is an assertion this repository is making"*
([`directories.md:904`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/prelude/guidelines/directories.md#L904)). A quantity from
`holdings.glu` was computed by a rule the host did not write. When the subject is a
dependency, the row is also about a node the host does not own, and `computed.rs` already
turns away a signal that names another corpus. When the subject is the host, the row is about
a local node, and the difficulty is only the first one. Neither case is the assertion that
directory was built for.

**What it would rest on.** With a live path dependency the rule is whatever the sibling's
working tree held that minute. The report says `unpinned` and gives hashes, which is honest
for a printed report and too little for a committed one. The conduct norms ask for more of
anything taken from a dependency: a local node, in this corpus's terms, at this corpus's
standard, saying where it came from.

**How it would be checked later.** A committed row needs a reader that can tell it has gone
stale: the rule file changed, the binding changed, or the subject did.

Phase 8 is where those are answered, and it is the riskiest phase. Its outline is a record
under `.yidam/runs/intersect/<name>/`, as `gather` keeps its runs, written only when every
seat is pinned or is the local corpus at `HEAD`, and read back before it is committed, as
RFC-0056 requires of a calculator's output. A row would carry the rule file's hash and each
seat's pin, so `derive check` could hold it to them. The sections above do not specify that
record. The amendment at the end of this RFC does, and it answers the three questions in the
order they are asked here. A plain `intersect run` still writes nothing.

## What this does not touch

- **No edge crosses a corpus.** The binding maps names. It creates no link from a host node
  to a dependency's node, and a foreign node is still not an edge target.
- **No merged graph.** Each translated query runs inside one corpus. The reduct is built
  from one subject, and no evaluation holds two subjects.
- **`gather` is unchanged.** Its `Correspondence` and its one-step limit stay. Converging the
  two is the template shape in the roadmap, not this RFC.
- **`query --across` is unchanged.**
- **The existing Rego families are unchanged.** `.yidam/policy/` is not consulted by the
  verdict family, and the verdict family is not consulted by `policy` or by the domain
  articles.
- **`yidam run` and `.yidam/computed/` are unchanged.** A measure is not a capability, has no
  entry in `capabilities.toml`, and commits nothing. A landed record (the amendment) is a
  file under `.yidam/runs/`, and no signal reader opens it.
- **`lint` is unchanged.** No check is added, and none evaluates a norm.
- **No class-schema key, no MCP tool, no SDK function, no parity function.**
- **A dependency's standing does not transfer.** A norm tagged `[verified]` in the rule
  corpus is verified by that corpus's electors. The report does not restate the tag as the
  host's.

## Migration & compatibility

A derived repository owes nothing on upgrade. Both directories are new, and a repository with
neither is read exactly as it is today. No existing file, report, lock or bundle changes
before Phase 7.

Phase 7 adds an archive entry and a lock field. An older CLI ignores the entry and drops the
field when it rewrites the lock, as RFC-0063 found for `export`. A host that pins a rule
corpus therefore pins its CLI at that release or later. Phase 7 states that in its upgrade
note.

## Alternatives considered

- **Do nothing.** A rule corpus can be read by a person against a subject, and an agent can
  be asked to. That is what happens today. It produces prose, no two readings are held to
  agree, and nothing says what the rule corpus could not see. The gap report alone is worth
  the binding.
- **Extend `gather`.** `gather` already translates one step through a correspondence. Adding
  relationships to it gives applicability. It gives neither verdicts nor quantities, its
  correspondence is one to one, and it has no notion of a rule. The binding is a different
  type, and the roadmap carries the question of folding `gather` onto it.
- **Let the rule corpus name the subject's classes.** This is the cheapest design: a
  dependency's Rego reads the host's nodes as they are. It makes a rule corpus a rule corpus
  for one subject, and it makes every rule a reader of the host's ids and prose. The law
  could not be stated, let alone tested.
- **Infer the binding.** Class names, descriptions and embeddings could propose a map. A
  proposal is useful and could be a later tool. An inferred binding that is then evaluated is
  an agreement nobody made, about two vocabularies neither side controls.
- **One rule form.** A query alone gives applicability and gaps and is the smallest first
  version. It would not test the design. The reduct exists for the two forms that run code,
  and the law exists for the reduct. A first version without them would defer the part most
  likely to be wrong.
- **A new rule language.** A language with no way to mention an id would hold the law by
  construction. The repository already has two embedded languages with their engines, tests
  and bounds. The reduct and the law get the same property from them, with one function and
  one check.
- **A lint check for the law.** Rejected in §8.
- **Resolve precedence in the binary.** A rule that later layers win, or that `violated`
  beats `satisfied`, would make the report shorter. It would also make the binary the forum
  between two corpora that the conduct norms say should not be built.
- **Commit the rows from the start.** Rejected in §12. The amendment commits them in Phase 8,
  behind a flag, once the three questions have answers.

## Falsifier

This RFC is wrong if either of two things is found.

The first is a reference norm that cannot be written without a subject class name. The check
is Phase 5. Each of the three norms in `examples/fleet-controls` must be written in the
`fleet` role's vocabulary alone, and must yield rows against `examples/cloud-inventory`
through a binding that changes no inventory class and no inventory node. If one of them
needs `compute-instance` in the rule corpus, the role is not an interface and the design
fails.

The second is the law passing a norm it should fail. The check is the planted pair in §8. If
`intersect check` accepts the norm that sorts ids, or the one that reads the first node, the
law tests nothing and the claim in the summary is unsupported.

A weaker result would also count against the design without sinking it: if most real norms
turn out to compare enumerated values, then the reduct renames what matters least, and value
crosswalks (open question 3) are the feature rather than a follow-up.

## Roadmap

Each phase is one change with its own tests. Phases 1 to 5 are the first version.

| Phase | Issue | What lands |
|---|---|---|
| 1 | #2117 | This RFC, as a Draft. |
| 2 | #2118 | The role and binding loaders, `selects` and its translation, `intersect check` and `intersect run`, the report schema, applicability and gaps. The RFC moves to Accepted, which needs #2128 first. |
| 3 | #2119 | `judges`: the reduct, the verdict family, the law and the planted norms. |
| 4 | #2120 | `measures`: the reduct as a `Corpus`, and the declined measure in a light build. |
| 5 | #2121 | The reference case: `examples/fleet-controls`, the two files in `examples/cloud-inventory`, and a walkthrough. The RFC moves to Implemented. |
| 6 | #2122 | Layers, the host as a layer, `[[precedence]]` and the overlap listing. |
| 7 | #2123 | Rule files travel pinned: the bundle entry, the pinned materialisation and the lock field. |
| 8 | #2124 | The landed record: `intersect run --land`, and `package` in `[[derive.records]]`. The decision is the amendment at the end. |

The status follows the two header lines. This RFC is a Draft while nothing its header
declares exists. Phase 2 builds both commands, and a Draft may declare nothing that exists, so the status moves to Accepted there. It stays Accepted through
Phases 3 and 4, because the reference case is the one declared entry still unbuilt. The
status gate does not allow that today. Once every declared command is in the binary it fails
Accepted, and it fails Implemented while a declared path is missing. #2128 makes the first
of those read the Surface line as well, and Phase 2 depends on it. Phase 5 lands the last
thing the header names, and the status moves to Implemented with the first version. Phases
6 to 8 then extend an Implemented RFC. #2116 records what is still open.

Phase 3 builds the reduct function and Phase 4 reuses it. If Phase 4 has to change it, that
is a sign §5 was wrong about the two serialisations sharing one content.

This RFC is one of four shapes an intersection between corpora can take. All four are
tracked, and only the first is specified.

| Shape | What meets what | Tracked | What it adds beyond this RFC |
|---|---|---|---|
| Norm × subject | one corpus's rules, another's nodes | #2116, Phases 1 to 8 | Nothing. This RFC. |
| Formula × subject | one corpus's parameters, another's quantities | #2125, [RFC-0087](0087-a-formula-reads-its-parameters-from-its-norm.md) | A norm's own properties as a calculator's parameters, and precedence between quantities from two layers. |
| Template × fillers | one role, many subjects | #2126, [RFC-0086](0086-a-role-is-read-against-many-subjects.md) | One role read against several subjects and collated, and `gather`'s `Correspondence` folded onto the binding. |
| Change × standing state | one corpus's change, another's rules, at two pins | #2127, [RFC-0085](0085-a-change-is-read-at-two-revisions.md) | Node identity between corpora, and evaluation at two revisions. The hardest of the four. Nothing here assumes it. |

Four smaller items are tracked on #2116 and specified nowhere yet: value crosswalks for
enumerated properties, relationship bindings of two hops, whether `intersect run` may exit
non-zero on a `violated` verdict, and an MCP tool.

## Open questions

1. **Should `intersect run` be able to fail on `violated`?** Not in the first version. The
   position is a config key that is absent by default, so a host opts in. A default of
   failing would make a dependency's rule a gate on the host's CI the day it is installed.
   Settled in [the fifth amendment](#amendment--a-binding-may-fail-on-a-violated-verdict-2026-12-25):
   `fail_on_violated`, per binding, exits 1.
2. **Can a relationship bind to two hops?** Not in the first version, and it is reported as
   a gap. It needs a rule for what the reduct's single link stands for when two paths reach
   one node.
3. **Should values be crosswalked?** Open, and the question most likely to change the
   design. The law covers names and ids and says nothing about values (§5, §8). A binding
   could map a role's enumerated values to a subject's. Whether it should is unclear before
   the reference norms are written.
   Phase 5 wrote them, and none of the three compares an enumerated value. They select by
   class and by a date, and count and judge links. That is weak evidence for the follow-up
   reading of the Falsifier's third paragraph and not a settlement of it: three norms from one
   policy is a small sample.
4. **Where does a landed record live, and what does a landed row assert?** Phase 8 decided,
   in the amendment: `.yidam/runs/intersect/<name>/record.json`, and a row is a receipt.
5. **How is overlap between layers with no declared precedence shown?** §10 lists the nodes.
   Whether the list is useful, or only long, needs two real layers.
   Phase 6 built the list, as `overlaps`, with each node's norms. It is still open: the
   reference case has one layer, and scratch layers in a suite are not real ones.
   RFC-0087's reference case read it over two real layers: `examples/cloud-inventory` bound to
   `examples/fleet-controls` and `examples/site-controls`, in
   [Two ceilings over one inventory](../walkthroughs/two-ceilings-over-one-inventory.md). With
   one entry between the two ceilings, the list is two lines, one per account. Each names the
   pair the host left unranked, a count and the site's spare, which answer different questions.
   It reads as a record of where the binding said nothing, and it is short because the host
   wrote the entry that mattered. With no entry it would list each account against three norms.
   Whether it stays useful at six layers is still open.
6. **Should a fixture carry its expected rows?** §1's fixtures are inputs only, and the law
   is what is tested on them. Expected rows would make a fixture a test of the norm as well.
   The `_test.rego` beside a module already does that for a verdict, and nothing does for a
   measure.
   Phase 5 left the fixtures as inputs. The reference case's expected rows are asserted in
   the CLI suite instead, which is the gap this question names: a rule corpus with no suite has
   no test of its measure's number.
7. **Should a rule be able to tell an unbound property from a missing value?** In §5 it
   cannot. Both are a node with no value, and the gap report tells them apart for the reader.
   A marker in the reduct would let a rule answer `undetermined` on purpose, at the cost of
   one more thing every rule must handle.
8. **Does the order of layers ever matter?** §10 says no. If it never does, `[[layers]]`
   need not be described as ordered at all.
   Phase 6 decided: it never does. The list's order is the report's order and nothing else.
   A suite test reverses two layers and finds the same rows.
9. **What is the lock field called, and what does it cover?** One hash over `roles/**`, or
   one per role. One per role lets a host see which role moved. Phase 7 decided: `roles`, one
   hash per role.
10. **Is a declined measure a pass?** §7 says `check` exits zero and prints it. A rule
    corpus that runs `check` only in a light build has then never tested its measures.

## Amendment — the landed record (2026-12-05)

§12 left three questions open and said Phase 8 owed a decision before any code. This is the
decision. It was taken on #2124, with #2118, #2119, #2120 and #2123 merged and #2121 and #2122
open. So a binding has one layer here, and the reference case is still a scratch repository.

**1. A landed row is a receipt, and it is nobody's claim.** It says one thing: the named rule
files at the named pins, read through the named binding, returned this. It is not the host's
assertion about its subject, and it is not the rule corpus's. So it does not go under
`.yidam/computed/`, it is not a node, and it carries no standing tag. Nothing in the corpus
reads it: no query, no signal reader, no lint check. A host that wants to assert what a row
says writes a node of its own that says so, at its own standard, as the conduct norms ask of
anything taken from a dependency.

**2. The record is one file per binding.** It is
`.yidam/runs/intersect/<name>/record.json`, beside the receipts `gather` and `yidam run`
keep. Each landing overwrites it, and its history is the file's git log. It is JSON because
`[[derive.records]]` reads JSON. It holds no clock and no absolute path, so two landings of
the same inputs write the same bytes.

```json
{
  "format_version": 1,
  "intersection": "evidence",
  "version": "0.29.0",
  "rows": [
    {
      "layer": "controls",
      "norm": "control/encrypt-at-rest",
      "alignment": "aligned",
      "applies_to": ["volume/db-1"],
      "verdicts": [{ "node": "volume/db-1", "verdict": "satisfied" }],
      "rests_on": [
        {
          "corpus": ".",
          "pin": "local",
          "digest": "9c1e…",
          "files": [{ "path": ".yidam/intersections/evidence.toml", "sha256": "41aa…" }]
        },
        {
          "corpus": "controls",
          "pin": "5b0c…",
          "files": [
            { "path": ".yidam/roles/fleet/role.toml", "sha256": "77d0…" },
            { "path": ".yidam/corpus/control/encrypt-at-rest.yml", "sha256": "e2f9…" },
            { "path": ".yidam/roles/fleet/encrypt.rego", "sha256": "0b61…" }
          ]
        }
      ]
    }
  ],
  "gaps": []
}
```

A row is one norm row of the report (§9) with `rests_on` added. `gaps` is the report's.
`version` is the CLI that evaluated the rows.

**3. A row rests on packages.** `rests_on` is a list, and each member is a **package**: a
corpus, its pin, and the files read from it, each with its SHA-256.

- The host's package is always there. Its `corpus` is `.` and its `pin` is `local`. It lists
  the binding file. When the subject is the host it also carries `digest`, one content digest
  over `.yidam/corpus`. A file or directory whose name opens with a dot is left out of it, so
  a `.DS_Store` one machine wrote does not make the record stale on another.
- A dependency that is the subject is a package with its lock pin and no files. Its pin
  covers its corpus.
- The layer's package lists `role.toml` and the files this one norm used: its node, its
  `judges` module and the test beside it, and its `measures` script. A file another norm
  uses is not in it, so a stale row names the rule that moved.

A path in a dependency's package is written from that corpus's own root, as the report writes
it. A pin is the lock's `commit`, or its `sha256` where it has no commit.

**4. `--land` is opt-in and refuses unless every seat is pinned.** `intersect run <name>`
prints and writes nothing, as before. `intersect run <name> --land` evaluates the same way
and then commits the record. It stops, and writes nothing, in each of these cases. The
message names the seat.

| what is found | why it stops |
|---|---|
| the repository is a projection | its files are another command's output |
| the subject or the layer is a live path dependency | a working tree is not a pin, so the row could not say what it read |
| a dependency seat is not the copy `tonpa.lock` pins | the pin would name files that were not the ones read |
| the binding, `tonpa.toml` or `tonpa.lock` differs from `HEAD` | the record would name a file no commit holds |
| the subject or a layer is the host, and `.yidam/corpus` or that layer's `.yidam/roles/<role>` differs from `HEAD` | the same, for what the host was read from |
| a norm failed, or a measure was declined | a record with a row missing reads as a record of all of them |
| no norm yielded a row | there is nothing to record |

A light build declines every measure (§7), so it cannot land a binding whose role has one.

**5. The record is read back before it is committed.** RFC-0056 asks that of a calculator's
output, and the reason holds here. The bytes are parsed as JSON, and then every row is put
through the check in decision 7, against the files on disk. If a file changed between the
evaluation and the landing, the hash in the row no longer matches and the landing stops. A
record that would fail `derive check` the moment it lands is not written.

**6. The commit is operational and goes to the current branch.** Its subject opens with
`compute:`, and its author is `yidam intersect`, not the person at the keyboard. RFC-0026
lets a run author such a commit directly, and the row is a receipt of a computation, which
is what the verb is for. The commit holds the record and no other path. When the committed
record already holds the same bytes, nothing is committed, and the command says so and exits
zero. The report gains `landed`, with the record's `path` and the `commit`, which is `null`
when nothing changed.

**7. `derive check` holds a row to its packages.** `[[derive.records]]` (RFC-0063 §3) gains
one key, `package`: a relative pointer from each record to one package, or to a list of
them.

```toml
[[derive.records]]
paths = [".yidam/runs/intersect/**"]
records = ["/rows/*"]
package = "0/rests_on"
```

A mapping with `package` reads this repository's own files, so it takes `paths` and not
`export`. It takes none of `node`, `span`, `governing` and `tier`, because a row held to its
packages quotes no span. Each package is checked this way.

| the package names | what must hold |
|---|---|
| `.` | each file hashes to its `sha256`, and `digest`, when given, is the digest of `.yidam/corpus` now |
| a dependency | it is locked and installed as locked, its lock pin is the row's `pin`, and each file hashes to its `sha256` in the installed copy |

A difference is one finding, **`derive-record-stale`**, at Error. Its message says what
moved: the pin, a named file, or this repository's corpus. A changed rule file, a changed
binding, a changed subject and a moved pin each produce it. A pointer that finds no package,
or finds a value that is not one, is `derive-record-unmatched`, as a record that names no
node is. So is a package whose dependency is not installed, with the instruction to run
`yidam tonpa install`.

The mapping is not written for the repository. `derive check` reads what `config.toml`
declares and nothing else, so a landed record is held only once the mapping is there.
`--land` prints the mapping when no declared one covers the record.

**8. Landing again is the repair.** A stale row is not wrong; it is a receipt for inputs that
have since moved. `intersect run <name> --land` evaluates against the inputs as they are and
commits the new record. `derive check` then passes.

**What this does not decide.**

- **`derive check` does not evaluate a norm.** It shows the inputs are the ones the row
  names. It does not show the row is what those inputs yield. A CLI with a different engine
  could answer differently from the same files, which is why `version` is recorded. Nothing
  compares it.
- **Any committed change to a local subject makes every row stale.** One digest covers
  `.yidam/corpus`, so a node no norm selected moves it too. A digest per selected node would
  be narrower, and it would miss a node that newly matches a `selects`.
- **Landing from a cluster pod.** The
  [second amendment](#amendment--landing-from-a-cluster-run-2026-12-06) specifies it.
- **Two layers.** Phase 6 gives a binding more than one. Each row then names its own layer's
  package, and nothing here changes.
- **Nothing reads a landed row as evidence.** That would need the host's own node, and
  decision 1 leaves that to a person.

**Falsifier.** This amendment is wrong if a host has to hand-edit a record to keep `derive
check` green, or if a row goes stale with nothing in its message a person can act on. The
suite tests land a record, move each of the four things in turn, and read the message.

## Amendment — landing from a cluster run (2026-12-06)

`intersect run <name> --land` commits on the current branch of a working tree. A cluster pod
has no working tree, and `cluster land` knew only a capability's receipt and a gather's
branch. So a cluster run could not land a record (#2286). This amendment lets it. It changes
nothing about the record, so `derive check` reads a record landed this way as it reads one
landed from a checkout. RFC-0026 §8.2 states the lander's side.

**1. An intersection is a step, not a capability.** A cluster step named `intersect/<name>`
builds the record for `.yidam/intersections/<name>.toml`. No manifest entry wraps it.
`cluster workflow` adds one such step per binding, after every capability, so the record
reads what the chain landed. Each is a `step` pod and a `land` pod, like any other step. A
binding with a seat no pod can install is not a step, since its pod would refuse on every run
and stop the chain behind it. That is a live path dependency, a pinned path dependency or an
unlocked one. The workflow's header names it, and its record lands from a checkout.

**2. "Local at `HEAD`" means the pin the pod was handed.** The pod clones that commit and
calls the code `--land` calls, so every refusal in decision 4 holds in the pod. A clean clone
holds nothing that differs from `HEAD`. A dependency seat must still be locked and verify as
installed. The pod installs it first, from the vault when the vault holds the bundle the lock
hashes, and from the lock's url when it does not, as a gather's asker does. A pinned path
dependency has no bundle a pod can fetch, so the pod refuses it by name. A live path
dependency is refused as `--land` refuses it. A binding with a dependency seat runs in a pod
that may reach the internet. One without runs in a pod that reaches only the vault.

**3. One commit, one path, and the lander reads it off the commit.** The pod writes the
record through the detached writer, on the pin, and ships it through the vault. The step
record names the record as its receipt. The lander lands it only when every one of these
holds:

| what the lander reads | what must hold |
|---|---|
| the commit's parents | exactly one, and it is the pin |
| the subject | its verb is `compute`, and the step record says `operational` |
| the author | `yidam intersect` |
| the change from the pin | one path, added or modified, and it is `.yidam/runs/intersect/<name>/record.json` |

Anything else is refused, and nothing lands.

**4. It goes to the branch, and moves only over what it does not rest on.** `compute:` is
operational, so the target is the branch, written with a lease. If the branch moved since the
pin, the lander rebuilds the commit on the new tip, with the same author and message. It does
this only when every path the record rests on has the same blob in both commits. Those paths
are the ones decision 4 holds to `HEAD`: the binding, `tonpa.toml`, `tonpa.lock`, each local
role, and `.yidam/corpus` when the host is a seat. The binding at the pin says which. If any
of them moved, the record would be stale the moment it landed, so nothing lands. The next run
builds it again.

**5. Unchanged bytes are not a commit.** When the pin already holds the record the pod
builds, the step reports `unchanged`, carries no commit, and the lander lands nothing. This
is decision 6's `null`.

**What this does not decide.**

- **A pinned path dependency on a cluster.** It would need the dependency's repository in
  the pod. The [third amendment](#amendment--path-dependencies-stay-off-a-cluster-2026-12-06)
  decides it: a host that wants cluster landing depends on a fetched bundle instead.
- **The record beside other receipts.** Each step lands its own commit, so a record never
  shares one with a capability's receipt.

**Falsifier.** This amendment is wrong if a record landed from a pod and one landed with
`--land` from a checkout of the same pin differ in a byte, or if the lander lands a commit
that writes anything but the record. The cluster suite lands a record from a pod, runs
`--land` in a checkout of the branch and finds nothing to commit, and forges a commit for
each row of decision 3's table.

## Amendment — path dependencies stay off a cluster (2026-12-06)

The second amendment left a binding over a path dependency out of a cluster run, and left
open whether it should stay out (#2326). This amendment keeps it out. It changes no record,
no step and no refusal. It decides what a host depends on when it wants cluster landing, and
how a skipped binding is said.

**1. A path dependency is never a cluster step, live or pinned.** A live path is a working
tree, and a working tree is not a pin. `--land` refuses it in a checkout. A pod would have to
pin it at dispatch, and its record would then name a pin `--land` never could, which breaks
the second amendment's falsifier. A pinned path is materialised from a checkout of the path at
`rev`. Every cluster task starts from a clone of the host's remote alone, `cluster pin`
included, so no task has that checkout.

**2. A host that wants cluster landing depends on a fetched bundle.** `yidam tonpa add <url>`
or `org/repo` locks one. The pod installs it from the vault or its lock url, as the second
amendment's decision 2 says.

**3. The skip is said twice.** The workflow's header names each skipped binding, and
`cluster workflow` prints the same line on stderr. Each says why and what to do instead:

| the seat | what to do instead |
|---|---|
| a live path dependency | pin it, so `--land` lands the record from a checkout, or depend on a fetched bundle |
| a pinned path dependency | land the record from a checkout with `--land`, or depend on a fetched bundle |
| a dependency the lock does not name | run `yidam tonpa install` |

When a skipped binding was the only work, `cluster workflow` refuses to write an empty
workflow, and the refusal carries the same lines.

**4. `examples/cloud-inventory` stays a live path.** Its `controls` binding reads
`fleet-controls` where it sits, which keeps the walkthrough re-runnable. It is the worked
example of the skip, and the cluster suite holds its header line and its warning.

**Alternatives considered.**

- **A second remote the pod may read.** Each path dependency would need its own read
  credential and egress rule, for a seat a fetched bundle already serves.
- **Seeding the vault from a checkout.** A pinned path is locked by a digest of its
  materialised tree, so a host-side command could put that tree in the vault under the digest.
  That is a new command, and a run whose host forgot to run it fails in the pod.
- **Pinning a live path at dispatch.** Decision 1 rejects it: the record would differ from
  `--land`'s.

**Falsifier.** This amendment is wrong if a host needs a record over a path dependency to land
from a cluster run, and a fetched bundle of that dependency cannot give it.

## Amendment — a name that is gone is a verdict (2026-12-24)

§3, §9 and §10 call every mismatch between a binding and its corpora a load error, and say only
that it exits non-zero. RFC-0099 decision D7 (#2596) gives a failed gate and a command that could
not run different codes, so a load error needs one. The owner decided it on 2026-12-24: a binding
that names something missing is a verdict, and exits 1.

**Exit 1.** The binding loads, and a corpus does not hold what it names:

- a role the layer's corpus does not carry;
- a class, property or relationship the role or the subject does not declare, or a property whose
  type is no longer the role's;
- a norm a `[[precedence]]` side names that its layer does not have, or a `because` that is not a
  node in the host's corpus.

A rename or a deletion in either corpus causes each of these, with no edit to the binding. A
collation already reported one in a seat's maps as `seat-not-read`, and exited 1.

**Exit 2.** The binding does not load, or it is wrong on its own: it does not parse, names no
layer, puts one subject class under two role classes, or has a `[[precedence]]` naming no layer of
its own or entries that [form a circle](#amendment--precedence-may-not-form-a-circle-2026-12-25). A role or a norm that does not load is the same, and so is a subject or a layer whose
corpus cannot be read.

`check`, `run`, `collate`, `diff` and `--land` share one resolution, so each gives the same code.
`check` reads every binding first, prints the report of those that resolved with `passed: false`,
and names what is missing on stderr. A binding that does not load ends it with 2 instead. The
others have no rows to report, so they print the message alone in both formats.

The message is not a row in the report. `failures` holds a norm that could not be evaluated, and
requires the `norm` and its `query`, which a binding that did not resolve has not reached.

## Amendment — a binding may fail on a `violated` verdict (2026-12-25)

Open question 1 asked for a key a host opts in with. This is it (#2624):

```toml
fail_on_violated = true

[subject]
corpus = "."
```

It is a key of the binding, above its tables, because the host authors the binding and the rule
corpus does not. Absent or `false`, no exit status and no report changes. `true`, `intersect run`
prints the whole report and exits 1 where a verdict is `violated`.

**The code is 1.** RFC-0099 decision D7 gives 1 to a gate that ran and that the repository
failed, and the key is what makes this run a gate. The code is shared: a rule that failed exits 1
too, and so does a binding that names something gone. The report holds what the code does not.
`failures` holds a norm that could not be evaluated, and `violations` holds each verdict the run
failed on, by `layer`, `norm` and `node`. `violations` is empty where the binding opted in and
nothing was violated, and absent where it did not opt in.

Two of the paths that exit 1 print no report: a binding that names something gone, and `--land`
where a rule failed. So a host reads a violation as exit 1, a stdout that parses as JSON, and a
`violations` that is not empty.

**What could not run wins.** `run` reads one binding, so the mix is between its layers. Where a
rule of one layer failed and another layer's verdict is `violated`, the report holds both and the
code is 1. Where a layer or the subject cannot be read, there is no whole report to give a
verdict on, and the code is 2 whatever violations the other layers hold. That is a rule about
violations only. Layers are resolved in order, so an earlier layer that names something gone
exits 1 before a later one that does not load is reached. A CI step that runs several bindings
runs the command once for each, and a report names its binding in `intersection`.

**A preempted verdict does not count.** The host has declared that it follows the other side
there. That holds whatever the other side says, `undetermined` included: a node the followed
layer cannot decide is not a violation. The side it follows does count. A binding whose entries preempt each other
in a circle followed neither side, and [is now refused](#amendment--precedence-may-not-form-a-circle-2026-12-25).

**`--land` lands first.** A record says what the rules returned, and `violated` is something they
returned. So the record is committed, and then the command exits 1. The commit is local, and
`intersect run x --land && git push` never pushes it. A cluster step that builds
the record is not `intersect run`, and the key does not fail it.

`check`, `diff` and `collate` do not read the key. `check` asks whether a binding is sound, and a
sound one may find violations. A collation is not a binding, and one that sets the key is refused
as it is for any key it does not have.

## Amendment — precedence may not form a circle (2026-12-25)

§10 lets the host say which layer it follows, and did not say what happens where the entries
lead back to where they began (#2761):

```toml
[[precedence]]
over = "group-controls"
by = "site-controls"
because = "ruling/site-custody-prevails"

[[precedence]]
over = "site-controls"
by = "group-controls"
because = "ruling/group-policy-prevails"
```

Each verdict on a node both layers judge was `preempted_by` the other. The report then named no
verdict the host follows, and a binding with `fail_on_violated = true` passed over every violation
there.

**Such a binding is refused, and exits 2.** It is wrong on its own, like a binding that puts one
subject class under two role classes. The message names each entry in the circle. The same holds for
a longer circle, such as `a` over `b`, `b` over `c` and `c` over `a`. `check`, `run`, `--land` and
`diff` all read a binding this way, and `diff` names the commit whose binding holds the circle. A
collation has one template and no `[[precedence]]`, so it is refused for the key itself.

**A circle is read from the names, not from the rows.** One entry leads to the next where the
first's `by` and the second's `over` could be the same norm. A layer's bare name stands for the norm
of the same name as the other side's, and two bare names stand for every name
([amended](#amendment--a-bare-layer-name-pairs-norms-by-name-2026-12-25)). So the binding is refused even where no node is judged by every layer in the circle, because
a new node could be. Two entries that name different norms of a layer do not meet there.

**A narrower entry is not an exception to a wider one.** Both entries mark their rows, so a general
rule with one exception on the same norm is a circle too:

```toml
# Refused: "follow the site, except the group on retention".
[[precedence]]
over = "group-controls"
by = "site-controls"
because = "ruling/site-custody-prevails"

[[precedence]]
over = "site-controls:rule/retention"
by = "group-controls:control/retention"
because = "ruling/group-retention-prevails"
```

The first entry pairs `control/retention` with `rule/retention` as well, and marks the group's
verdict where the second marks the site's. A host that wants this writes one entry per norm:

```toml
[[precedence]]
over = "group-controls:control/custody"
by = "site-controls:rule/custody"
because = "ruling/site-custody-prevails"

[[precedence]]
over = "site-controls:rule/retention"
by = "group-controls:control/retention"
because = "ruling/group-retention-prevails"
```

The cost is that a norm added to either corpus later is in no entry. It is listed under `overlaps`
where both layers select a node, until the host writes one for it.

Entries that end somewhere are followed to the end. Every node a chain reaches keeps at least one
verdict that nothing preempts.

`cluster workflow` reads a binding this way too (#2770). It writes no step for one that is wrong on
its own, with a circle or in another way. It exits 2 with the message `check` gives. The pod and the
lander keep the same refusal, because a workflow can be older than the binding it runs.

## Amendment — a bare layer name pairs norms by name (2026-12-25)

§10 let an entry name a whole layer, and marked a verdict of the `over` layer wherever any norm of
the `by` layer had one on the node. The two norms need not have asked the same question. A
`violated` from `group:retention` was then preempted by a `satisfied` from an unrelated
`site:tagged`, and a binding with `fail_on_violated = true` exited 0 over it (#2769). The owner
decided on 2026-12-25 that a bare layer name reaches the same norm in the other layer and no other.

| `over` | `by` | What is paired |
|---|---|---|
| `group` | `site` | Each norm of the group with the site's norm of the same name. |
| `group` | `site:rule/retention` | The group's `retention` with the site's. |
| `group:control/retention` | `site` | The same pair. |
| `group:control/custody` | `site:rule/shared-custody` | Those two, whatever their names. |

**The same norm is the one with the same name, whatever its class.** A norm's id is `<class>/<name>`.
A role declares one class for its norms, and the word is the rule corpus's own: `control` in one,
`rule` in another. So the class says which corpus wrote the norm and not what it asks. The name is
the only part two corpora can share, and it is unique within a layer. Comparing whole ids would pair
nothing between two corpora that chose different words.

The name is all that follows the class, so a norm at `control/custody/shared` is named
`custody/shared`. Names are compared exactly, by case and by separator: `Retention` is not
`retention`, and `shared-custody` is not `shared_custody`.

A shared name is still a claim the host makes, not one the binary checks. A host that finds two
norms of one name asking different questions names a norm on each side of each entry it wants.

**A mixed entry is about the norm it names.** The bare side is that norm in its own layer. Read the
other way, as every norm of the bare layer, `group` over `site:rule/tagged` would hide the violation
this amendment is about.

**An entry that pairs nothing warns.** Two layers may share no norm name, and then a bare entry
between them does nothing. `run`, `check` and `--land` say so on stderr. The binding still loads, no
exit status changes and the report has no field for it. `diff` compares verdicts and not what
preempts them, so it says nothing. An entry that pairs one norm of ten does not warn: the other nine
are preempted by nothing, and `overlaps` lists them where both layers select a node. A refusal was
the other choice. It would stop a binding that
loads today, and would break a host's CI when either corpus renamed a norm.

**`overlaps` follows.** It lists norms with no entry between them, so two norms of different names
under a bare entry are listed again. Quantities are paired the same way
([RFC-0087 §5](0087-a-formula-reads-its-parameters-from-its-norm.md#5-precedence-annotates-a-quantity)).

**A circle is what this pairing sends back to where it began.** `group` over `site`, beside
`site:rule/retention` over `group:control/retention`, is still refused, because both entries reach
`retention`. Beside `site:rule/retention` over `group:control/custody` it now loads. The group's
`retention` leads to the site's, which leads to the group's `custody`, then the site's, and there it
ends. #2761 refused that binding, because it took a bare name for every norm at once.

A preempted verdict still does not count, `undetermined` included. What changed is which verdicts
are preempted.
