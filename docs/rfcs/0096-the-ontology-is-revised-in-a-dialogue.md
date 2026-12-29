# RFC-0096 — The ontology is revised in a dialogue

- **Status:** Implemented
- **Surface:** `path yidam/cli/src/cmd/propose/ontology.rs`
- **Track:** I79
- **Relates to:**
  - #2134, which this answers.
  - #2130 (parent epic, the ontology is written once).
  - RFC-0080 (the ontology fit report), which is what the dialogue reads. This adds one list
    to it.
  - RFC-0020 (`propose`). §2 adds a fourth act, and amends it.
  - RFC-0093 (restructurings), which is how the dialogue moves what belongs elsewhere. Its
    commands are unchanged.
  - RFC-0094 (the ontology clock). A dialogue over the whole ontology is the review that
    discharges it.
  - RFC-0044 (closed value sets), whose `values:` one draft writes.
  - #1468, which holds the phase types at four.
- **Versioning layers touched:**
  - **Config.** `.yidam/config.toml` gains `[propose] revise_class_after`, absent by default.
  - **CLI.** `yidam propose` drafts a fourth verb. No flag is added.
  - **Reports.** `fit` gains `classes[].prose_sets`. `propose` gains `withheld` and
    `revise_class_after`, and `verb` may be `revise`. No field is removed or retyped.
  - **MCP contract.** 0.62.0: the `propose` tool answers with the same two fields.
  - **Decision records.** `propose` reads one new key, `declines:`.
  - **Prelude and plugin.** `GRAPH.md` says when to revisit a class. The plugin gains a skill,
    `revising-a-class`.
  - **Lint, class schema, phase types.** None. Nothing gates.
- **Downstream reference case:**
  - `yidam/cli/tests/suite/ontology_dialogue.rs`: a corpus with three undeclared relationships
    runs one dialogue and ends with one declared, one migrated and one declined.

## Summary

`yidam propose` can now draft a change to a class: declare a relationship its instances author,
turn a set its description lists into `values:`, or state `edge_policy: characteristic`. **It
drafts one only when the corpus has said how many instances make a case.** Each is a `revise:`
commit on the proposal branch, which a person takes or leaves.

A person who declines one writes it in a decision record under `declines:`. It is then not
drafted again, and `propose` lists it with the record that settled it.

A plugin skill runs the whole dialogue: read the report, put each candidate to the person, and
end each in a declaration, a migration or a recorded decline.

## Problem

#2130 measured nineteen derived repositories. The ontology was written at genesis and seldom
again, while instances kept arriving. RFC-0080 made the gap readable, RFC-0094 made it come due,
and RFC-0093 made the change one command. Nothing joined them. An agent that read the report had
no instruction to act on it, a person had each edit to write by hand, and a coinage somebody had
looked at and kept was reported again the next time as if nobody had.

## Proposal

### 1. The threshold is the corpus's

```toml
[propose]
revise_class_after = 5
```

It counts instances. One node that needed a word is a coinage, however many links it wrote. A
word five nodes each reached for is a kind the class has not named.

Absent, no class change is drafted. This is `withdraw_uncited_after`'s rule and its reason: how
many instances make a kind depends on how many the corpus holds, and a number in the binary
would be one repository's judgement arriving as a proposed commit in another. `yidam fit`
prints every count, so a person has something to choose from.

One key holds for all three drafts. Three keys would ask a corpus for three judgements before it
had seen one draft.

### 2. `propose` drafts a fourth act

RFC-0020's test is that a proposal's content is already in the finding, or in a declaration the
corpus wrote. Three rows of `fit` pass it.

| Row | Draft | What it carries |
|---|---|---|
| `fit/undeclared` | an `edges:` entry per class the relationship lands on | the relationship and the classes, as authored |
| `fit/prose_sets` | `values:` on the property | the set the description already lists |
| `fit/edge_policy` | `edge_policy: characteristic` | that the instances coin, which is what the policy says |

The verb is `revise`, since a class is committed understanding and this corrects it. The licence
is for a class declaration only. `propose` still never revises a node.

**A drafted edge says what was counted and not what it means.** Its description quotes the row and
ends by asking for the meaning. A tool that wrote one would be composing.

**`characteristic` counts only what the run leaves undeclared.** If declaring two relationships
answers every coinage on the class, there is no case for the policy. A declined relationship still
counts, since it is a coinage the corpus means to keep.

**`exhaustive` is never drafted.** It says a vocabulary is finished. Use cannot show that.

**A set is not drafted while an instance holds a value outside it.** `values:` gates, so the draft
would fail the build of whoever took it. The row is listed as skipped with the values. Whether
the set or the instance is wrong is a question for a person.

The edit is a line inserted in the file, so comments and wrapping survive. The result is parsed
and compared with the same change made to the parsed original. Where they differ, nothing is
drafted and the report says so. A file with CRLF endings keeps them.

Each draft starts from the text the commit before it left in that file. The file may already hold
a finding an `open:` commit recorded on the same branch, and both have to reach the tip.

### 3. A decline is recorded, in the decision record

```yaml
id: well-near-stays-a-coinage
summary: "`near` on a well is a remark about one site and not a kind of link."
declines:
  - class: well
    edge: near
```

An entry names a class with `edge:`, `values:` or `edge_policy:`. `propose` then drafts nothing
for it, and reports it under `withheld` with the record's path. An entry that names none of the
three is reported as skipped, because the person who wrote it expects it to hold.

**A decline stands until another record supersedes that one.** It does not lapse when the count
grows. A person who kept a coinage at five instances has not changed their mind at nine, and
raising it again would be the tool arguing. `withheld` keeps it in sight, and the review RFC-0094
asks for is when it is looked at again.

The other choice was to record nothing and draft it on every run. Deleting the branch is how a
proposal is rejected elsewhere, and that is enough where the finding then changes. A coinage that
is meant to stay never does.

### 4. `fit` lists a set held in prose

`classes[].prose_sets` names each `string` property with no `values:` whose description lists a
set, as `a | b | c`. It gives the set, the instances holding one of its values, and any value held
outside it. RFC-0080 dropped a pattern over descriptions because it was a guess that had to be
re-read to believe. This one is narrower: only that delimiter is read, and a row is shown only with
the instances that bear it out.

### 5. The dialogue

The skill `revising-a-class` sets the order, and the order matters.

1. Commit everything, then read `yidam fit` and `yidam propose --dry-run`.
2. Put each candidate to the person.
3. Commit the decision record, with what was declined.
4. Run `yidam propose`. The drafts now hold only what was accepted.
5. The person takes the commits.
6. Migrate what belongs somewhere else: a dry run, the migration, a commit, once per change.

**Declines come before drafts** because commits on one class file stack. Dropping the second of
three from the branch conflicts with the third.

**A relationship is declared before it is migrated.** `migrate move-edge` moves a declaration and
its instances together, and refuses a relationship no class declares. So a relationship that
belongs to another class is declared where it stands, then moved.

## What this does not touch

- **The gate.** No check is added and no severity changes. An undeclared relationship under
  `characteristic` is as legal after a dialogue as before it.
- **The phase types.** #1468 holds them at four. A dialogue is a conversation that ends in commits
  the vocabulary already has.
- **The `migrate` commands.** They are used as they are.
- **A dependency's classes.** They are its own.
- **Unused declarations.** `fit` reports them and nothing is drafted. That nothing uses an edge
  does not show that nothing will.

## Migration

None is owed. A corpus that does not set the key sees no draft it did not see before.

Set it only once every reader of the repository has this release. An older binary refuses a
`config.toml` that holds a key it does not know. `declines:` is safe on any release: decision
records have always allowed keys no tool reads.

**Declaring the first edge of a class can raise warnings.** `unlicensed-edge` skips a class that
declares no edges. Once it declares one and states no policy, its other undeclared relationships
are reported. They warn and do not gate. The dialogue settles them in the same sitting.

## Alternatives considered

- **A default threshold.** It would start drafting in every corpus on upgrade. §1.
- **A share of the instances rather than a count.** Three of four instances would pass 50% and show
  very little, and three hundred of two thousand would not.
- **A command, `yidam revise`.** The branch, the review and the cluster's bound on open proposals
  all exist in `propose`. A second surface would need each again.
- **Drafting migrations.** A move picks which instance owns each link, and a dry run shows where
  the pick is not obvious. That is a person's to read, not a draft's to assume.
- **Declines in the class file.** A comment there is lost to the next edit, and a key would add to
  the class schema something that is not about the class.
- **A decline that lapses at a higher count.** It would need a second number, and it would treat a
  decision as a delay.

## Open questions

1. **What threshold do corpora choose?** Nothing here measures one. If most settle near one share
   of their size, the key could be offered with a suggestion.
2. **Does a decline need a date by which to look again?** The ontology clock is the answer until a
   corpus shows a decline that stood too long.
3. **Is `a | b | c` the only shape worth reading?** A description that writes *one of a, b or c* is
   not seen. Reading it means parsing prose, which RFC-0080 measured as a guess.
4. **Does the skill hold up with a person in it?** Not measured as of 2026-12-23. The test runs the
   commands of one dialogue over a small corpus, with the answers fixed in advance. No run of
   `revising-a-class` in a live agent session is recorded, so nothing shows whether its order suits
   the person answering. The first run on a real corpus would also answer RFC-0094's question 3.
