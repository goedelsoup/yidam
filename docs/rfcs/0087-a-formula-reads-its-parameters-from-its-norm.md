# RFC-0087 — A formula reads its parameters from its norm

- **Status:** Implemented
- **Surface:** `path examples/site-controls`, `path docs/walkthroughs/two-ceilings-over-one-inventory.md`
- **Track:** I70
- **Relates to:**
  - RFC-0079 (the role, the norm, the binding, the reduct and the law. This RFC adds one
    table to the role file and one field to two report rows, and changes none of the rest).
  - RFC-0042 (the typed calculator arm a `measures` script runs on, and its entry point
    `Corpus -> Computed`, which §3 leaves as it is)
  - RFC-0056 (a calculator's signals, the table a parameter rides in)
  - RFC-0085 (the sibling shape, change × standing state. It reads this report twice and
    needs nothing from this RFC).
  - RFC-0001 (the report contract `intersect run --format json` emits on)
- **Versioning layers touched:**
  - **Role file.** One optional table, `[norms.parameters]` (§1). A role that declares it is
    refused by an older CLI, because the role file admits no unknown key (Migration).
  - **Reports.** Two optional fields on the `intersect` report: `parameters` on a norm's row
    (§4) and `preempted_by` on a quantity's row (§5). The landed record carries both inside
    the row.
  - **CLI.** No command and no flag. `intersect check` and `intersect run` print more.
  - **Node files, binding file, directories, bundle format, lock, prelude, MCP contract,
    SDKs, parity functions, class schema.** None. A parameter's value is an ordinary
    property of an ordinary node.
  - **The bump.** Minor for the CLI in each phase.
- **Parent epic:** #2116 — this RFC answers #2125, and specifies #2345 through #2347, one per
  phase
- **Downstream reference case:** `examples/fleet-controls` with a ceiling on what one owner
  may answer for, a second rule corpus `examples/site-controls` with a lower one, and
  `examples/cloud-inventory` bound to both (Roadmap, Phase 4). No external consumer has asked
  for this. The request is #2125.

## Summary

RFC-0079 gives a norm a `measures` script, and the script computes a quantity for each node
the norm selects. The script is handed the subject, seen through the role, and nothing about
the norm that named it. So a number the rule corpus owns, such as a ceiling, a rate or a
threshold, has to be written into the script's text. Two norms that differ only in that
number need two scripts, and the number is reviewed as code and not as a claim.

This is the second intersection shape RFC-0079's roadmap lists, formula × subject: one
corpus's parameters, another's quantities. This RFC specifies it in two parts.

**A norm holds parameters, and the role says which.** The role file declares each parameter
by name. Its value is an ordinary property of that name on the norm's node. The script reads
it from the signal table it already reads the selection from. The entry point does not
change, and neither does the law.

**Precedence annotates a quantity as it annotates a verdict.** When two layers each measure
one node, both quantities are in the report. Where the host has declared which layer it
follows, the other layer's quantity rows on that node say so. No row is removed and no value
changes.

The first version carries numbers only. A parameter that is a word, compared with a word the
subject wrote, is a value crosswalk, and that stays where #2116 has it.

## Problem

### A norm cannot hand its script anything

A norm is read for its rule forms and the rest of its node is dropped.
[`NormsDecl`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/decl.rs#L36-L52) names the properties that are rule
forms: `selects`, `judges` and `measures`. [`Norm`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/role.rs#L20-L41)
keeps the node's id, its file, its hash, the parsed `selects`, and the two files the other
forms name. No other property of the node is kept.

What a script is told is written in one place.
[`to_corpus`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/reduct.rs#L112) builds the script's argument from
the reduct: the bound nodes, the role's classes, and one signal row per selected token with
one signal, `selected`. A test holds that to be all of it:
`the_signals_a_measure_reads_are_exactly_the_selection`.

The reference norm shows the cost. `control/holdings` counts the assets each owner answers
for, and its own description says the policy sets no ceiling. A policy that did set one
would have two choices today. It could write the number into `holdings.glu`, where it is
reviewed as a line of code, carries no tag and has no source link. Or it could leave the
number in the norm's prose, where the reader subtracts by hand.

### Two layers can measure one node, and the report says nothing between them

RFC-0079 §10 lets a host bind several rule corpora over one subject and declare, with
`[[precedence]]`, which it follows where two disagree. That annotation reaches verdicts
only. [`preempt`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/precedence.rs#L339-L343) reads each norm's verdicts
and marks the `over` side's row. [`QuantityRow`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/report.rs#L85-L95)
has a node, a name and a value, and no field the annotation could go in.

So a group that allows three assets per owner and a site that allows one give one account
two headrooms. The host may have written down that it follows the site. The report prints
both numbers and does not say which the host goes by.

### What RFC-0079 left for this

RFC-0079's roadmap names what this shape adds: a norm's own properties as a calculator's
parameters, and precedence between quantities from two layers. #2125 lists four questions as
not decided. Each is settled here.

| Question in #2125 | Decision | Where |
|---|---|---|
| Whether parameters are declared on the role or on the norm | Both, in two halves. The role declares the name and the type. The norm holds the value. | §1, §2 |
| Whether precedence between two layers' quantities picks one or annotates | It annotates. Both rows are emitted and the `over` side's gains `preempted_by`. | §5 |
| Whether a parameter may itself need a crosswalk | Not in the first version. A parameter is a number, and a number needs no crosswalk. | §1, Open question 2 |
| Whether `Corpus -> Computed` changes, or a second signature is added | Neither. A parameter rides in `Corpus::signals`, beside `selected`. | §3 |

## Proposal

The running example is RFC-0079's reference pair with a ceiling added. The group's policy
says one owner may answer for at most three assets. A site has its own rule, written in its
own words, that allows one. The inventory has two accounts, and each owns two assets.

### 1. The role declares a parameter

`role.toml` gains one optional table under `[norms]`:

```toml
# examples/fleet-controls/.yidam/roles/fleet/role.toml
[norms]
class = "control"
selects = "selects"
judges = "judges"
measures = "measures"

[norms.parameters.ceiling]
type = "number"
description = "The most assets one owner may answer for. A count."
```

Each key under `[norms.parameters]` is a parameter's name, and it is also the name of the
property that holds it on a norm. An entry has the shape a role class's property already
has, [`RolePropDecl`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/decl.rs#L73-L77): a `type`, and a
`description` that may be left out.

Two things are load errors, and each message names the parameter:

- a `type` other than `number`. The message says the first version carries numbers only;
- a parameter named `selected`, which is the signal §3 already writes.

The declaration is on the role for the reason the role exists. The role is the rule
corpus's statement of what its scripts read: which classes, which properties, which links.
A parameter is one more thing a script reads. Declaring it there gives `intersect check` one
list to print, and it gives a script's author one place to learn what arrives. It also
keeps a norm's other properties out of the script. `claim_tag`, a review date and a free
note are the rule corpus's own business, and only a declared name is passed.

The description is the only place a unit is written. Nothing checks it (open question 3).

### 2. The norm holds the value

The value is an ordinary property on the norm's node:

```yaml
# examples/fleet-controls/.yidam/corpus/control/holding-ceiling.yml
class: control
label: holding-ceiling
description: |
  One owner answers for at most three assets. The quantity is what is left. [verified]
properties:
  selects: owner
  measures: headroom.glu
  ceiling: 3
  claim_tag: verified
links:
  - target: ../control.ont.yml
    relationship: instance-of
  - target: ../../catalog/fleet-ownership-policy.md
    relationship: sourced-from
```

Nothing about the node is special. The property is declared in the norm class's own
`.ont.yml`, as `selects` is. It is linted, reviewed and tagged with the node. The node's
source link is the parameter's source link.

- A value must be a finite number: an integer or a decimal. Anything else is a load error
  that names the norm and the property, as a norm with no `selects` is.
- A norm with no value for a declared parameter is passed nothing for it. Whether a control
  must carry a ceiling is a question about the rule corpus's own class, and its ontology
  answers it with a required property. The role does not say it a second time.
- A property the role does not declare is never passed.

Two norms may name one script and hold different values. That is the point: one formula,
reviewed once, and a number per norm.

### 3. How it reaches the script

The entry point stays `Corpus -> Computed`. RFC-0079 §7 already tells a script its selection
through `Corpus::signals`: one row per selected token, with one signal, `selected`. A
parameter is written on the same rows. Each selected token's row carries `selected` and one
signal per parameter the norm holds:

```text
signals = [
  { node = "<token of account/platform-prod>",
    values = [ { name = "selected", value = Flag True },
               { name = "ceiling",  value = Int 3 } ] },
  { node = "<token of account/workloads-prod>",
    values = [ { name = "selected", value = Flag True },
               { name = "ceiling",  value = Int 3 } ] }
]
```

An integer arrives as `Int` and a decimal as `Number`, which is how a signal's number is
already read. Every row carries the same parameters with the same values.

The script joins as it does today. It already finds a node's row to learn that the node is
selected, and the parameter is on that row:

```text
\corpus ->
    // headroom: the ceiling less the assets held. A sketch. The file Phase 4 lands,
    // examples/fleet-controls/.yidam/roles/fleet/headroom.glu, is the one that typechecks.
    let same : String -> String -> Bool = \a b -> a == b

    let ceiling_of : String -> Option Int = \id ->
        foldable.foldl
            (\found row ->
                if same row.node id then
                    foldable.foldl
                        (\f v ->
                            if same v.name "ceiling" then
                                match v.value with
                                | Int n -> Some n
                                | _ -> f
                            else f)
                        found
                        row.values
                else found)
            None
            corpus.signals

    let held node =
        foldable.foldl
            (\n link -> if same link.relationship "holds" then n + 1 else n)
            0
            node.links

    let rows =
        foldable.foldl
            (\acc node ->
                match ceiling_of node.id with
                | Some c ->
                    array.append
                        acc
                        [{ node = node.id,
                           values = [{ name = "headroom", value = Int (c - held node) }] }]
                | None -> acc)
            []
            corpus.nodes

    { signals = rows, summary = [] }
```

A script that reads no parameter is unaffected. `holdings.glu` asks only whether a row
exists for a node, and a row with a second signal is still a row.

Two consequences follow from where the parameter rides, and both are accepted.

- **A norm that selects nothing passes nothing.** There is no row to carry the parameter.
  There is also no node to give a quantity to. A summary that would have been computed from
  the parameter alone cannot be.
- **A norm whose parameter is missing looks, to the script, like a node that is not
  selected**, unless the script reads `selected` as well. The sketch above yields no row for
  such a node. The report then shows a norm that applies to nodes and measures none of them.
  Its `parameters` field (§4) lists what it was passed, and the missing name says why.

**The same parameters for `intersect check`.** `check` evaluates each norm over the role's
fixtures. It passes each norm its own parameters there, exactly as `run` does over a
subject.

**A build without the engine.** Unchanged. A light build reports the measure as `declined`
and hands no parameter to anything. It still reads the declaration and each value, so a
`type` other than `number` and a value that is not a number are load errors in every build.

### 4. The report, and the law

**The report.** A norm's row gains `parameters`, absent when the norm was passed none:

```json
{
  "layer": "fleet-controls",
  "norm": "control/holding-ceiling",
  "alignment": "aligned",
  "applies_to": ["account/platform-prod", "account/workloads-prod"],
  "parameters": [{ "name": "ceiling", "value": 3 }],
  "quantities": [
    { "node": "account/platform-prod", "name": "headroom", "value": 1 },
    { "node": "account/workloads-prod", "name": "headroom", "value": 1 }
  ]
}
```

A quantity is then read beside the number it was computed with, in the report and in
anything that keeps the report. `intersect run` prints the parameters above the norm's
quantities, and `intersect check` prints them with the norm. A landed record's row is the
report's row, so it carries the field. The row's package already lists the norm's node file
with its hash, so a ceiling that moves makes the landed row stale with no new mechanism.

**The law.** RFC-0079 §8 states it over a group that acts on the subject and the binding: a
renaming of the subject's classes, properties, relationships and node ids, a reordering of
its nodes, and the addition of nodes the binding does not reach. None of the three touches
the norm. A parameter is part of the norm, as the script's text is. So the law keeps its
form. Write `N` for the norm: its `selects`, its script and its parameters.

```text
evaluate(g·S, g·B, N) = g·evaluate(S, B, N)

evaluate(S ∪ U, B, N) = evaluate(S, B, N)
```

`g` does not act on `N`. The same parameters, with the same values, are on both sides of each
line.

Numbers are what keep it that simple. RFC-0079 §7 reads a returned text that is exactly a
token back as the node it names. A text parameter could collide with a token, and it could
be compared with a subject's own text, which the law says nothing about. A number is never
a token, and a script may return its parameter untouched.

A number can still be misused, in one way the suite plants. A formula that reads its
parameter as a position in `corpus.nodes`, and answers about the node at that position,
gives a different answer when the nodes are reordered. The `order` variation refuses it as
`intersection-not-equivariant`, as it refuses any script that reads the order. Phase 2
plants that formula and asserts the refusal. The three existing variations otherwise run
with parameters present and unchanged.

The law does not make a parameter mean anything. A ceiling compared with a count is sound
because both are counts. A threshold in gigabytes compared with a subject's property in
bytes is a wrong number that every variation agrees on (open question 3).

### 5. Precedence annotates a quantity

The site's rule corpus is its own, with its own words:

```yaml
# examples/site-controls/.yidam/corpus/rule/custody-limit.yml
class: rule
label: custody-limit
description: |
  A custodian at this site keeps one resource. [verified]
properties:
  selects: custodian
  measures: spare.glu
  limit: 1
  claim_tag: verified
```

The host binds both as layers, and says which it follows:

```toml
# examples/cloud-inventory/.yidam/intersections/ceilings.toml
[[precedence]]
over = "fleet-controls:control/holding-ceiling"
by = "site-controls:rule/custody-limit"
because = "ruling/site-limit-prevails"
```

The binding's format is RFC-0079 §10's and does not change. What changes is what an entry
marks. Today it marks a verdict where both sides have a verdict on one node. It now also
marks a quantity where both sides have a quantity on one node. The two norms' rows, cut
down to one account:

```json
[
  {
    "layer": "fleet-controls",
    "norm": "control/holding-ceiling",
    "parameters": [{ "name": "ceiling", "value": 3 }],
    "quantities": [
      { "node": "account/platform-prod", "name": "headroom", "value": 1,
        "preempted_by": [{ "layer": "site-controls", "norm": "rule/custody-limit",
                           "because": "ruling/site-limit-prevails" }] }
    ]
  },
  {
    "layer": "site-controls",
    "norm": "rule/custody-limit",
    "parameters": [{ "name": "limit", "value": 1 }],
    "quantities": [
      { "node": "account/platform-prod", "name": "spare", "value": -1 }
    ]
  }
]
```

The rules, each with its reason:

- **Both rows are emitted and no value changes.** #2116 settled that precedence never
  settles anything, and RFC-0079 §10 says of verdicts that a reader who disagrees with the
  host still has both answers. The same holds for a number. A report that printed only the
  site's `-1` would be the binary taking the host's side on a question two corpora answer
  differently.
- **Matching is by node, not by quantity name.** The group calls its number `headroom` and
  the site calls its number `spare`. A name is scoped to its norm, and two rule corpora
  agree on none. Where the `by` side has any quantity on a node, each of the `over` side's
  quantity rows on that node is marked.
- **The host names two norms with `<layer>:<norm>` on each side.** A layer named alone stands
  for the norm of the same name as the other side's, as it does for a verdict. Until
  2026-12-25 it stood for every norm of the layer, so an entry marked quantities that answer
  another question
  ([RFC-0079, amended](0079-rules-read-another-corpus-through-a-role.md#amendment--a-bare-layer-name-pairs-norms-by-name-2026-12-25)).
- **A verdict is preempted only by a verdict, and a quantity only by a quantity.** A `by`
  side that judges a node and measures nothing there marks no quantity. A verdict and a
  number are not two answers to one question.
- **`overlaps` does not change.** It lists nodes that norms of more than one layer select,
  with no entry between them. It is computed from selections, so it already covers a
  measured norm.
- **The order of `[[layers]]` decides nothing**, as before.

`intersect run` prints the annotation on a quantity's line as it does on a verdict's.

This part needs no parameter. Two layers that each count something about one node are
enough, so Phase 3 does not wait for Phase 2.

## What this does not touch

- **The entry point.** `Corpus -> Computed`, and both records, are RFC-0042's and unchanged.
  No script in the tree is edited by Phases 2 or 3.
- **`judges`.** A Rego module is handed no parameter in the first version. Open question 1.
- **`selects`.** A query is not parameterised. A norm that applies above a threshold writes
  the threshold in its `selects`, as `commissioning-review` writes its date.
- **The binding.** A host supplies no parameter and overrides none. The number is the rule
  corpus's claim.
- **The reduct and the tokens.** A parameter is not a node, has no token, and is in neither
  `nodes` nor `classes`.
- **The law's three variations.** None is added. One planted case is.
- **`[[precedence]]`.** Its three keys, and the rule that `over` and `by` name two different
  layers, are unchanged.
- **Values.** No value of the subject's is mapped, converted or compared by the binary. The
  value crosswalk is still #2116's.
- **`.yidam/computed/`.** A parameter is a signal in the script's argument and in no file.
  Nothing is committed that was not before.

## Migration & compatibility

Additive for a reader of rules. A role that declares no parameter behaves as it does today,
and its report is byte for byte the same.

Two things are worth knowing.

A role that declares `[norms.parameters]` is refused by a CLI from before Phase 2. The role
file admits no unknown key ([`RoleFile`](https://github.com/goedelsoup/yidam/blob/e814108b78b35a489c2e2549a2f0262ab9484575/yidam/cli/src/cmd/intersect/decl.rs#L22-L23)), so
the older binary stops at the table and says so. A rule corpus that adds a parameter is
therefore asking its hosts for the newer CLI, and Phase 2's upgrade note says that.

A binding that already declares `[[precedence]]` between two layers that both measure gains
`preempted_by` on some quantity rows after Phase 3. Nothing is removed and no value moves. A
consumer that compares reports byte for byte sees the new field, and a landed record lands
once more.

## Alternatives considered

- **A second entry point, `Parameters -> Corpus -> Computed`.** It is the honest type. It
  also makes two kinds of script, and the typed arm would have to learn which one a file is
  before it could typecheck it. Every existing script would stay on the old kind for good.
  The gain is a named argument in place of a lookup in a table the script already reads.
- **A new field on `Corpus`.** Adding a field breaks no script, because a script selects
  from `Corpus` by name. But `Corpus` is the typed arm's argument for every calculator, and a
  `yidam run` calculator has no norm. The field would be empty everywhere but here.
- **The norm as a node in `corpus.nodes`.** The script could then read any property of its
  norm. The norm is not in the subject, so it would be a node with no token and a class the
  role does not declare. The law's group acts on every node in the reduct, and it would need
  an exception for this one.
- **One signal row keyed by the norm.** It would carry the parameter once, and it would
  reach a script whose selection is empty. Every row in the table is keyed by a token today.
  A row keyed by something else is a second kind of row, which a script that folds over the
  table must know to skip.
- **Declare parameters on the norm alone.** A norm could list which of its properties are
  parameters. Then nothing says what a script may expect, `check` has nothing to check a
  value against, and each norm repeats the list.
- **Pass every property of the norm.** No declaration at all. The script would then read
  `claim_tag` and whatever else the rule corpus keeps on its norms, and a rename of an
  unrelated property could change a quantity.
- **Parameters supplied by the binding.** The host would set the ceiling. That is the host
  writing the rule corpus's rule. A host that holds a different number holds a different
  rule, and writes it as a norm in a layer of its own, where it is tagged and sourced.
- **Precedence removes the `over` side's quantity.** A shorter report, and a decision made
  by the binary. Rejected by #2116's settled decision and by RFC-0079 §10.
- **Precedence matched by quantity name.** It would mark only numbers with the same name.
  Two rule corpora do not share names, so in the usual case it would mark nothing. Open
  question 4 keeps a narrower form of it.
- **Text and enumerated parameters now.** They are the first thing a second formula will
  want. They are also where a parameter meets a subject's value, and whether values are
  crosswalked is RFC-0079's open question 3, which nothing has settled.

## Falsifier

This RFC is wrong if either of two things is found.

The first is the reference formula. Phase 4 writes a ceiling, a formula and a second
authority over real example corpora. If that formula cannot be written with number
parameters alone, and needs a word, a date or a table to say what the policy says, then the
first version shipped the wrong restriction and the crosswalk question had to come first.

The second is the annotation. If, in the reference case, an entry marks quantity rows that
are not answers to the same question, and naming the norm on either side cannot narrow it,
then matching by node is too coarse and an entry has to be able to name a quantity.

A weaker result would count against the first version's scope without sinking the design: if
the first real formula wants its parameter in a `judges` module and not in a `measures`
script, the rule form that got parameters first was the wrong one.

**What Phase 4 found.** Neither thing, and not the weaker result. The walkthrough,
[Two ceilings over one inventory](../walkthroughs/two-ceilings-over-one-inventory.md), reads
the report line by line.

- **The formula needed numbers and nothing else.** `headroom.glu` in `examples/fleet-controls`
  and `spare.glu` in `examples/site-controls` each subtract a count of links from the one
  parameter their norm holds. Neither policy states its ceiling as a word, a date or a table.
  Neither wanted it in a `judges` module: each says what its ceiling is and not what follows
  from passing it, so a headroom is what each can honestly report, and a verdict would have
  been invented.
- **Matching by node did mark rows that were not the same quantity, and naming the norm
  narrowed it.** An entry with `over = "fleet-controls"` marks `holdings`' `assets_held` as
  well as `holding-ceiling`'s `headroom`, because both measure the accounts the site's rule
  measures. A count is not an answer to the site's question. The reference binding names
  `fleet-controls:control/holding-ceiling`, and only the headroom rows are marked. The
  walkthrough runs both entries. Since each reference norm returns one quantity, nothing here
  needs open question 4's `<layer>:<norm>:<name>`.

## Roadmap

Each phase is one change with its own tests. Phases 1 to 4 are the first version.

| Phase | Issue | What lands |
|---|---|---|
| 1 | #2125 | This RFC, as a Draft. |
| 2 | #2345 | Parameters: the declaration in `role.toml`, the value on the norm, the signals a script reads, `parameters` on the norm's row, and the planted `order` case. The RFC moves to Accepted. |
| 3 | #2346 | Precedence over quantities: `preempted_by` on a quantity's row. |
| 4 | #2347 | The reference case: the ceiling in `examples/fleet-controls`, `examples/site-controls`, both bound from `examples/cloud-inventory`, the rows asserted in the suite, and the walkthrough. The RFC moves to Implemented. |

The status follows the header, as RFC-0079's did. This RFC declares no command, because it
adds none. It declares two paths, and both are Phase 4's. It is a Draft while nothing it
specifies is built, Accepted from Phase 2, and Implemented when Phase 4 lands both paths.

Phases 2 and 3 do not depend on each other. Phase 4 depends on both.

The reference case's second authority is a rule corpus of its own, and not the inventory
acting as a layer over itself. A binding whose subject and layer are one corpus is refused
at load, since a corpus's rules are read against another corpus. The host's own corpus may
be a layer only when the subject is a dependency.

## Open questions

1. **Should a `judges` module read parameters?** Not in the first version. "At most three"
   is as much a verdict as a quantity, and a Rego module's input could carry
   `input.parameters` with no change to its package. It is left out because the issue is
   about formulas, and because the reference policy can state its ceiling as a headroom. The
   Falsifier's third paragraph says what would show that was the wrong order.
2. **Should a parameter be a date or a flag?** Not in the first version. Both are values no
   token can equal, so the law would hold as it does for a number. A date wants a comparison
   with a subject's date, which is a value compared with a value. A word is the crosswalk
   question itself, RFC-0079's open question 3.
3. **Should a parameter carry a unit?** Nothing checks one. The `description` is where it is
   written, and a script cannot read it. A `unit` key on the declaration and on the role's
   property would let `check` compare the two, and it would need the binding to say what
   unit a subject's property is in.
4. **Should a `[[precedence]]` entry be able to name a quantity?** §5 matches by node and
   narrows by norm. A norm that returns two quantities, only one of which the other side
   answers, cannot be split. `<layer>:<norm>:<name>` would split it. Nothing in the
   reference case needs it.
5. **Should a report be able to show only the rows the host follows?** A reader with six
   layers wants the governing number first. It would be a view over the report, built from
   `preempted_by`, and it must not be the default: §5's first rule is that both rows stand.
6. **Should a fixture carry the rows a measure is expected to give?** RFC-0079's open
   question 6, sharper now. A formula with a parameter is arithmetic a reviewer can check by
   hand, and a rule corpus with no suite has nowhere to write the expected number. Phase 4
   asserts the reference rows in the CLI suite, which is the same gap.
