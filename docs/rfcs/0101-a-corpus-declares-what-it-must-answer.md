# RFC-0101 — A corpus declares what it must be able to answer

- **Status:** Draft
- **Commands:** `objectives`
- **Track:** I84
- **Relates to:**
  - RFC-0102 (mandates). It says who may land the work this RFC names. Each is useful alone.
  - #1438 and its children #1442, #1443 and #1444, which gave the loop its acts, its memory and
    its hooks. The Problem section says what they left out.
  - RFC-0035 (class extent, a Draft) and `[[due.coverage]]`. Both ask whether a node that should
    exist does. §6 draws the line between them and this.
  - RFC-0018 and RFC-0084 (typed traversal and degree predicates). They are the whole
    measuring instrument here. No query syntax is added.
  - #2718, which made `rename` and `migrate class` rewrite the queries in `goals.yml`. §1 needs
    the same for a new file.
  - RFC-0099, decision D3. A published value set may grow in a minor. §4 relies on it.
- **Versioning layers touched:**
  - **The bump.** None while this is a Draft. Minor, when built.
  - **CLI.** One read-only command, `objectives`. `cycle` gains a source of acts.
  - **Lint.** One error check, `objective-malformed`.
  - **Reports.** One new report. `$defs/act_kind` gains `agent`, and an act's `source` gains
    `objective`.
  - **MCP contract.** Minor. `cycle` carries the two new values. No tool is added.
  - **Template.** One optional file, `.yidam/objectives.yml`.
  - **Plugin.** `running-a-round` changes which acts it takes and when it stops (§5).
  - **Class schema, node files, SDK parity functions, bundle, index.** None.
- **Downstream reference case:**
  - `examples/rulebook`, in this repository. §2 runs it.
  - A legislative tracker, counted in the Problem section.

## Summary

A corpus may declare **objectives**. Each is a question, a query for the subjects it is about, and
one query for each thing a subject needs before the question can be answered for it.

yidam subtracts one set from the other. What is left is the work. Nothing is stored, so nothing
can drift, and the same arithmetic gives progress, the next act and the end.

`cycle` lists that work as a third kind of act: one an agent may do, on a phase branch. A corpus
that declares no objective sees no change.

## Problem

### The loop runs out of acts when research should start

`cycle` ranks what to do next in this order: a red gate, a due clock, a stale step, a phase in
flight, and last the corpus's practice. Every one is upkeep except the last. That one says "open a
question" and names none.

One derived corpus has 964 open questions. On 2026-12-27 `cycle` told it to rebuild its index and
to open a question.

An act today is `tool`, a command to run, or `person`, a judgement. Research is neither. The round
skill takes only `tool` acts, so an agent following it hands back as soon as the upkeep is clean.

### So a person supplies the next act

Agent transcripts were read for the 14 derived corpora that still have them, from 2026-11-19 on:
83 sessions with ten or more tool calls, and 1,347 messages a person sent.

| What the person sent | Share |
|---|---:|
| Picked or approved an option the agent had offered | 31% |
| Land it: push, merge, open a pull request | 25% |
| A direction they wrote | 15% |
| Continue | 13% |
| Upgrades, index, vault | 8% |
| What's next? | 6% |
| Tooling output | 2% |

"Continue" and "what's next?" are 19%, and some of the picks are the same request in the form of a
button. This RFC is about those. RFC-0102 is about landing.

One corpus supplies half the messages, and one person sent all of them. The
[review](../research/rfc-0101-review.md) gives the method, the split without that corpus and the
limits.

### Nothing says when a question is answered

The legislative tracker holds 1,570 bills. Its `coverage` clock reads 1,566 of 1,566 listed
measures, 0 missing. That is true, and it is a statement about the list. Of the same bills, 1,541
have no recorded version, so nothing can be said about what they would change.

Queries can already show this. Nobody is told to ask, and nothing keeps the answer:

| Query | Result |
|---|---:|
| `bill[stage=sent-to-governor, #^version-of=0]` | 50 of 53 |
| `bill[stage=enacted, #^version-of=0]` | 23 of 26 |
| `bill[stage=effective, #^version-of=0]` | 99 of 103 |

### What this replaces

An earlier, uncommitted draft held this number: "Catching up a new corpus while the subject keeps
changing". It saw correctly that an inventory is not a comparison. It proposed a larger seed, a
prelude guideline and a handoff file kept by hand.

Three measurements argue for another mechanism:

- **Seed size predicts little.** Across 22 corpora, its rank correlation with first-day growth is
  0.12.
- **Prose was already tried.** The round skill was loaded in none of the 83 sessions. The plugin
  that carries it may not have been installed.
- **A list kept by hand drifts.** That draft says so itself.

## Proposal

### 1. The declaration

Objectives live in `.yidam/objectives.yml`.

```yaml
objectives:
  - id: what-each-new-law-changed
    question: What did each bill sent to the governor change in the Code?
    priority: 1
    cohort: bill[stage=sent-to-governor]
    requires:
      - name: a recorded version
        met: bill-version -version-of-> bill
      - name: at least one recorded change
        met: code-change -made-by-> bill-version -version-of-> bill
    except:
      - node: bill/hb-12
        decision: resolutions-change-no-code
```

| Key | Meaning |
|---|---|
| `id` | A slug, unique in the file |
| `question` | What the corpus will be able to answer. Printed wherever the objective is |
| `cohort` | A query. Its last step names one class, and the nodes it returns are the subjects |
| `requires` | One or more entries. Each `met` is a query whose last step names the cohort's class |
| `priority` | Optional whole number, lowest first. Ties go in file order |
| `cohort_at` | Optional commit. §3 |
| `except` | Optional. Subjects left out, each naming the decision record that argues it |

**A subject meets a requirement when the `met` query returns it.** The gap is the cohort minus that
set. Both are ordinary queries, so anyone can run either by hand and get the same nodes.

**An exception needs a decision record**, as `[due.declined]` does and for its reason. If the
record is missing, the exception is not honoured, and the report says so.

**The file is YAML beside the corpus, not a table in `config.toml`.** An objective is a statement
about the research and not a setting of the tool. There is a practical reason too. `rename` and
`migrate` already rewrite the class names and node ids in `goals.yml`. Neither touches a class named
in `config.toml`. An objective whose class was renamed would otherwise go to zero in silence.

**The word is "objective" because "goal" is taken.** `goals.yml` is `bench`'s fixed question set,
which scores retrieval.

### 2. The report

`yidam objectives` reads and never writes. This is the shape for `examples/rulebook`, whose
cohort is `rule` and whose one requirement is `provision -words-> rule`:

```
which-wording-governs — Which wording of each rule is in force?
  3 of 4 structurally complete
  a recorded wording   3 of 4
    rule/effect-before-adoption.yml
```

The counts are real. The query for the cohort returns four nodes and the `met` query returns three.

The one left over is worth a look. It is an open question, filed under `rule`, and it will never
have a wording. **A gap is a prompt to look, not a defect.** Here the right answer is a narrower
cohort. A report that called it a missing wording would be wrong, and it does not.

**The word is "structurally complete", and never "answered".** The queries see that a change is
recorded. They cannot see that it is the right change, or that every change was found. Of 19 bills
in the tracker with a complete path to a section, 5 record every section their own titles name.

`yidam objectives <id>` lists every unmet subject. `--format json` carries the same facts.

### 3. A cohort that moves

A tracked subject keeps growing, so a gap can hold still while real work is done. A corpus may name
a commit:

```yaml
    cohort_at: 4f1c09ab
```

The cohort query is then also run at that commit. The report prints two lines, with made-up
figures here:

```
  start (4f1c09ab)   31 of 53
  since               2 of 9
```

*Start* is the set the query returned then, checked against today's corpus. A bill that has since
moved from `sent-to-governor` to `effective` is still in it. *Since* is what the query returns today
and did not return then.

A subject of the start set that no longer exists is listed as gone. It is not counted as met.

Where the commit cannot be read, as in a shallow clone, both lines say `unmeasurable`.

### 4. The act

`cycle` turns each unmet requirement into one act:

```json
{
  "source": "objective",
  "kind": "agent",
  "act": "a recorded version, for 50 subjects of what-each-new-law-changed",
  "why": "3 of 53 have a recorded version",
  "targets": ["…"],
  "total": 50
}
```

One act per requirement, and not one per subject, for the reason a gate with forty findings is one
act.

**`agent` is a third kind.** It means: this is research, and an agent may do it on a phase branch.
Landing the phase is still a person's act. That is the existing invariant, and RFC-0102 is where
it would change.

| `kind` | Who does it | Who lands it |
|---|---|---|
| `tool` | Running `argv` is the act | the tool |
| `agent` | An agent, on a phase branch | a person |
| `person` | A person. An agent may draft it | a person |

**A client that does not know `agent` must read it as `person`.** That is the rule it has for an act
with no kind, and it stops a loop instead of starting one.

**The order.** Objective acts come after a phase in flight and before the practice act. Among
themselves they go by `priority`, then by the order of `requires`. So the first requirement is
worked across the cohort before the second. A corpus that wants one subject finished end to end
first can declare a small cohort with a lower priority number.

`targets` holds the first 20 subjects by id and `total` holds the count. `yidam objectives` has the
rest.

### 5. What the round skill does with it

Two rules in `running-a-round` change.

**It takes the first act that is `tool` or `agent`.** For an `agent` act it opens a phase, picks a
batch it can check inside its budget, and records what it finds.

**An owed act that needs a person no longer ends the run.** Nine of the ten clocks are a person's
to discharge. Today, one such act at the head of the list ends the run, so objectives would
never be reached in a corpus with one due clock. The skill carries those acts to the hand-back and
goes on.

Two things still end it:

- **A red gate** that no tool act repairs.
- **A finished phase waiting to be landed.** Without a mandate, an agent does one phase of research
  and hands back. That is the intended behaviour, and not a gap in this RFC.

### 6. Three questions about completeness

| Question | Asked by | A miss is |
|---|---|---|
| Is every member of a published list here? | `[[due.coverage]]` | a node to create |
| Is every member of a closed domain here? | RFC-0035, a Draft | a node to create |
| Does each subject have what the question needs? | An objective | work on a node that exists |

An objective cannot see a subject that has no node. So where a `[[due.coverage]]` entry names the
cohort's class, the report prints that clock's state under the objective. "53 of 53 complete" beside
"12 listed measures missing" is a different sentence from "53 of 53 complete".

### 7. The check

`objective-malformed` is an error. It reports:

- a query that `yidam query` rejects;
- a `met` whose last step is not the cohort's class;
- a cohort or a `met` that uses similarity, whose answer depends on an index;
- an `except` naming no node or no decision record;
- a repeated `id`, an empty `requires` or a key it does not know.

**An unmet requirement is never a finding.** A gap is work, and no gate fails on it. A corpus that
wants a gate can compare the JSON itself.

A cohort that returns nothing is reported in the text and not by the check. It may be the
objective a corpus declares before its first import.

## What this does not touch

- **Whether a claim is right.** RFC-0102 §5 proposes a sampled audit.
- **The seed.** Bootstrap keeps its default. Two changes to its dialogue follow if this is
  accepted, in a change of their own: step 2 asks which question must be answerable first, and
  step 9 starts on it.
- **Extraction.** On the tracker's import day, 1,480 of its 1,534 House and Senate bills named the
  sections they would change, in the data being imported. None of it was kept. The cure is a rule
  that an extraction lists the fields it left out. It belongs with that skill.
- **`due`.** There are still ten clocks. A gap does not become due with age.
- **Corpora with no listable subject.** A conceptual corpus may never declare an objective, and
  nothing prompts it to.

## Migration & compatibility

Additive. A repository without the file has the same reports as before, apart from the version
stamp.

A strict client that validates `kind` or `source` against a closed list will reject the new values.
RFC-0099's D3 says such a set may grow. The upgrade note names both values.

`rename` and `migrate class` must rewrite `objectives.yml` as they rewrite `goals.yml`, in the
release that ships the file. Since #2934 a goal's query also follows a renamed property or value, and
a migration names each goal it strands. Objectives should do the same.

## Alternatives considered

- **A stored work queue.** Familiar, and a second record of what the graph already shows. Someone
  would have to close each item, and an item closed by mistake would stay closed.
- **Prose: a guideline and a handoff file.** The replaced draft. See Problem.
- **A lifecycle stage, such as "catching up".** A corpus can be finished on one question and new to
  another. The stage would have to be per objective, and there it is the count.
- **An eleventh clock.** A clock says something has waited too long. A gap on day one is not late.
- **Extending `coverage:` from RFC-0035.** It is keyed to a class and a property. An objective spans
  several classes, and two objectives may want different things of one class.
- **Rewriting each `met` as a degree predicate**, such as `bill[#^version-of=0]`. It is shorter and
  reaches one hop. The second requirement in §1 needs two.
- **Putting research under `person`, with better prose.** #1442 removed that: an agent had to parse
  English to learn whether an act was its own.

## Roadmap

1. **`objectives` and `objective-malformed`**, with the rename support. It is useful at once, by
   hand.
2. **The `agent` act in `cycle`, and the skill's two rules.** Only if step 1 is used: at least two
   derived corpora declare an objective and keep it for two weeks.
3. **A subject set from a computed file.** §Open questions, 1.

## Falsifier

- Corpora with an objective see "continue" and "what's next?" at the same rate per phase as before.
  Then the missing worklist was not why people typed them, and step 2 is withdrawn.
- Declared objectives are abandoned: the file goes unedited while the work moves elsewhere. Then
  this is a second handoff file.
- Agents fill requirements with thin nodes. If an audited sample of nodes made for an objective has
  more errors than nodes made without one, the count is being worked and not the question.

## Open questions

1. **Can a requirement read a computed set?** "Every section the bill names is modeled" compares
   the graph with a list a calculator writes. It is the requirement the tracker most needs, and a
   query over the graph cannot express it. Recommended: later, as `met_by:` naming a file under
   `.yidam/computed/`.
2. **Can a corpus order the subjects?** By id is arbitrary. The tracker would want bills that share
   a section with many others first. A numeric property could carry it, and would have to be
   computed too.
3. **Does `cohort_at` follow a rename?** A subject renamed since that commit would read as one gone
   and one new. `query --between` meets the same question.
4. **What does it cost?** Each query reads the graph once, and `cycle` runs at every session start.
   The limit should be measured on the largest corpus before step 2.
5. **Should `evidence` in RFC-0098 say this?** An answer about a subject with an unmet requirement
   could carry that fact with it. If both are built, probably yes.
