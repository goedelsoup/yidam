# Genealogy walkthrough

*A genealogist can hold four records naming the same person and no way to say that two of them
disagree — because the software asked for a birth year and took the last one typed.*

The corpus is [`examples/genealogy/`](../../examples/genealogy/README.md) — nine instances
across three classes, two catalog sources, two decisions, a skill, and a domain article sealed
at genesis. It is the seed set at
[`samudaya/examples/genealogy/`](../../samudaya/examples/genealogy/) after a bootstrap, and
every `console` block on this page is re-run against it by the test suite.

[Browse this corpus as a page](https://goedelsoup.github.io/yidam/main/corpora/genealogy/), with nothing installed.

<details>
<summary>Runnable example · Set up genealogy locally</summary>

[Install the CLI](../installation.md). Start in a new, empty directory outside your projects. Use a shell with Git identity configured.

```sh
git init -q -b main genealogy && cd genealogy
yidam init --example genealogy
```

Run the walkthrough commands from `genealogy`.

</details>

## The work, before a corpus

The material is records: parish registers, census schedules, vital records, headstones, a
family bible. Each was created at a particular time by somebody with a particular reason to
know, and that provenance is the whole of its evidentiary weight — an enumerator walking a
district in 1881 and a descendant answering a question in 1940 are not equally good witnesses
to a birth in 1849.

Genealogy software models a person with fields. Birth year is a field. So when the parish
register says 1849 and the census implies 1851 or 1852, the interface offers one box, and whoever is
typing picks. The disagreement — which is the actual state of the evidence, and often the most
interesting thing on the page — becomes a number with no history and no dissent.

The conventional workaround is a research log kept beside the tree: a prose document recording
what was searched, what was found, and what conflicts. It is written by the careful and it is
not machine-readable, so nothing built on the tree can see it.

## The ontology dialogue

Bootstrap asks what the irreducible kinds are, what relates them, and what is out of scope.
This domain's answers, and the argument that produced them.

**`person`.** Not a record. Two baptismal entries, a census line and a headstone may attest one
person or two people who shared a name in one parish, and deciding which is the research. A
person has to be something records point *at*.

**`record`.** The artifact, with its creator, date and reason to know. Separate from the person
and separate from the fact it asserts.

**`event`.** A birth, a marriage, a death, an enumeration. This is the class the dialogue has
to argue for, and the argument is below.

### The hard call: is a marriage a node or an edge?

The obvious model is an edge: `person -married-to-> person`. It reads correctly, it is what a
family tree draws, and it is wrong for a reason that has nothing to do with taste.

**An edge cannot be attested.** A marriage has a date, a place, a document that records it, and
frequently two documents that disagree about the date. An edge has nowhere to put any of that.
Modelling it as an edge does not simplify the corpus — it moves the evidence somewhere it
cannot be cited, and then loses it.

So a marriage is a node. Which node is the question a foundational alignment forces you to
answer out loud.

### Where `foundational_type` stops being a field

If the bootstrap dialogue chose an alignment, every class carries one
([choosing an alignment](../ontology/choosing-an-alignment.md) is the decision, and
[alignment in practice](../ontology/alignment-in-practice.md) is the field). This corpus did:
[`event.ont.yml`](../../examples/genealogy/.yidam/corpus/event.ont.yml) is a UFO `event`, and
`person` and `record` are `kind`s.

UFO's vocabulary makes a distinction the English word hides. **A wedding is an `event`** — an
occurrence, with a duration of an afternoon. **A marriage is a `relator`** — an entity whose
existence depends on two people and which is neither of them, with a duration of decades. They
have different start dates, different end conditions, and different records attesting them.

Naming the alignment is what surfaces that. Without it, "marriage" is one word in a class list
and nobody notices it is two things.

**This corpus models the event and entails the bond**
([`decisions/a-marriage-is-an-event-not-an-edge`](../../examples/genealogy/.yidam/decisions/a-marriage-is-an-event-not-an-edge.yml)),
and that is a decision with a cost worth
writing down. Every record attests an *occurrence* — a ceremony took place, an enumeration
recorded a household — and no record attests a bond directly. A `marriage` relator class would
therefore be a class whose instances no record supports, populated by inference and looking
exactly like the attested classes beside it.

The cost is real: "were they married in 1873" is answerable, and "were they married" is a
traversal and a judgement rather than a field. That is the same trade the
[property walkthrough](property-research.md) makes when it refuses an `owner` class, and for
the same reason — **a stored conclusion cannot fail visibly, and a computed one can.**

A different corpus could decide otherwise, and the point of the alignment is that it would have
to *decide*.

## The corpus

```console
$ yidam graph-check
Checked 9 instances across 3 classes — all clean.

$ yidam lint
lint: 0 finding(s), no errors
```

Three classes, and one direction for evidence to travel in: `record -attests-> event
-involves-> person`. A person carries a name and nothing else a record could contradict
([`decisions/a-person-carries-nothing-a-record-could-contradict`](../../examples/genealogy/.yidam/decisions/a-person-carries-nothing-a-record-could-contradict.yml)),
so everything assertable hangs off events, and every event hangs off the records attesting
it.

A person does make one claim, and it is the one no record makes: that the records linked to it
are about one person. That is `identified-by`, and it is tagged `[inference]`:

```console
$ yidam query 'person~"Ellen Marbury" -identified-by-> record' --select label,properties.record_type
2 result(s)
  1881 census schedule, the Dace household  ()  properties.record_type=census-schedule
  St Ivel's marriage register, entry of 11 June 1873  ()  properties.record_type=marriage-register
  anchored on person/ellen-marbury.yml (1.08) — keyword search, not similarity (no_index); run `yidam embed && yidam index build` to build one
2 step(s), 2 edge(s) walked, 5 of 9 node(s) read, ~51 token(s)
```

Two records, and they are two *lines*: the marriage entry names the bride's father as the
baptism does, and the census holds that father in the household. Either alone could be a second
family using the same names in the same parish.
[`skills/decide-an-identity.md`](../../examples/genealogy/.yidam/skills/decide-an-identity.md)
is the method, and the domain article below is what makes the method binding.

## Claims, honestly tagged — and the disagreement

This is the shortest argument for claim tags anywhere in these walkthroughs.

Two records disagree about a birth year. The parish register, written on the day by the
clergyman from the parents present, records a baptism on 4 March 1849. The 1881 census, taken
thirty-two years later from whoever filled in the household's schedule, gives Ellen's age as
29 — a birth between April 1851 and April 1852.

Genealogy software picks one. The corpus asks which records attest the event that is open:

```console
$ yidam query 'event[claim_tag=open] <-attests- record' --select label,properties.created
2 result(s)
  1881 census schedule, the Dace household  ()  properties.created=1881-04-03
  St Ivel's baptism register, entry of 4 March 1849  ()  properties.created=1849-03-04
2 step(s), 2 edge(s) walked, 5 of 9 node(s) read, ~46 token(s)
```

Both of them, on one node.
[`event/birth-of-ellen-marbury`](../../examples/genealogy/.yidam/corpus/event/birth-of-ellen-marbury.yml)
carries both attestations and is tagged `[open]`. It says the register is the stronger witness
and why, and that this is an argument for 1849 and not a resolution — a resolution requires a
third record, and none has been found.

```console
$ yidam open-questions
- [Birth of Ellen Marbury](.yidam/corpus/event/birth-of-ellen-marbury.yml)
```

**The disagreement is a first-class object.** It has a node, it carries both attestations, and
`yidam open-questions` lists it. A gate can see it. Somebody reviewing the work three years
later can see it, without reading a research log that may not exist.

And the tag says something precise: not *"we are unsure"* but *"two records disagree and no
third has been found."* The action item is legible from the claim.

## The article sealed at genesis

The seed set has one constitutional augmentation — **an identity is decided on two independent
lines of research** — and it ships a Rego rule and the rule's tests beside it. The bootstrap
copies all three into
[`.yidam/constitution/`](../../examples/genealogy/.yidam/constitution/identity-needs-two-lines.md)
in the genesis commit, and from then on `yidam lint` reads them from that commit, not from the
working tree:

- it **runs the rule's tests** on every lint, and a rule whose tests fail is reported as
  `domain-article-unproven`;
- it **evaluates the rule** against `yidam sangha --format json`, and a resolution read from
  fewer than two tips is `domain-article-violated`;
- an article **edited after genesis** is reported as `domain-article-edited`, not obeyed.

This corpus has no sangha yet, so the rule has nothing to refuse, and the clean `lint` above is
the tests passing. The suite adds a one-tip resolution to a copy of this corpus and checks
that the rule refuses it.

## What the seed set gives you

[`samudaya/examples/genealogy/`](../../samudaya/examples/genealogy/) holds seven files — the
commitments above, written as bootstrap input rather than as prose:

| Kind | What it seeds |
|---|---|
| `axiom` | `person`, `record` and `event` as irreducible kinds |
| `hint` | records attest in one direction; **a marriage is not an edge** |
| `constraint` | the corpus stops at the living |
| `augmentation` | a contradiction between records is `[open]`, not an error to fix |

Copy it into the repository being bootstrapped, not this one:

```sh
yidam clone ../my-genealogy
cp -R samudaya/examples/genealogy/* ../my-genealogy/samudaya/
cd ../my-genealogy && yidam samudaya-audit
```

Then run the bootstrap. **A seed set seeds the discovery dialogue and does not replace it** —
these files state what the domain's practitioners commit to before any dialogue happens, and
the bootstrap is still required to ask. Copy the ones that are true of your work and delete the
rest: a seed you did not mean is worse than one you did not write, because the dialogue will
argue for it and you will have to argue back.

## What this example does not show

**It does not model the relator.** The marriage-as-relator question is argued above and
resolved one way. A corpus that resolved it the other way would need a fourth class and a
different account of what its instances rest on, and that account is not written here.

**It does not automate identity.** *Are these two records about the same person* is the central
labour of genealogy. The corpus gives it a place to live — a `person` node — and the skill and
the article say what a decision needs. Making the decision is still a person reading records.

**No real person appears, living or dead.** Ellen Marbury is invented. The conventions are
real: the columns of an 1881 census enumerator's book and the fields of an English parish
register entry. St Ivel's parish does not exist. A real dead person has living descendants, and a corpus asserting
contested things about them ships here to be copied.
