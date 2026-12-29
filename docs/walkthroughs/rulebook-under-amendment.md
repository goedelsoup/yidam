# Rulebook under amendment walkthrough

*A body that votes on its own rules asks two questions about time. What was in force on that day?
And what did we have on record then? A rule sheet answers neither, and they have different
answers the first time somebody backdates a motion.*

The corpus is [`examples/rulebook/`](../../examples/rulebook/README.md): twelve instances across
three classes, kept by three electors who had to settle how to record one of them. It is the
example with a **sangha**, and with two **domain articles** that have something to refuse. Every
transcript is output from a run against it.

[Browse this corpus as a page](https://goedelsoup.github.io/yidam/main/corpora/rulebook/), with nothing installed.

<details>
<summary>Runnable example · Set up rulebook locally</summary>

[Install the CLI](../installation.md). Start in a new, empty directory outside your projects. Use a shell with Git identity configured.

```sh
git init -q -b main rulebook && cd rulebook
yidam init --example rulebook
```

The CLI restores the branches and meeting history used by the voting and date queries. Run the walkthrough commands from `rulebook`.

</details>

## The work, before a corpus

A tool library has fifty-eight members, a page of numbered rules and a minute book. Once or twice
a year a general meeting changes a rule. Somebody types the new wording over the old one and hands
out the sheet again.

The sheet is right about today. In February a member drove across the county to collect a donated
table saw. In April a meeting adopted a rule paying mileage for such trips, "from 1 January 2026".
Was there a mileage rule in February? By the words of the rule, yes. Did the treasurer have one to
apply in February? No, and nothing on the sheet shows that the answer changed.

The association is invented, and so are its minutes. The procedure around it is real: Iowa's
[chapter 501B](https://www.legis.iowa.gov/docs/code/501B.pdf), which governs unincorporated
nonprofit associations, and *Robert's Rules of Order Newly Revised*, read through its publisher's
[questions and answers](https://robertsrules.com/frequently-asked-questions/).

## The ontology dialogue

Two classes were there from the start. A `provision` is one wording of one rule, with the dates it
was in force. A `resolution` is a motion, and what a meeting did with it.

> **Proposed:** a `vote` class. A body that decides by voting is made of votes.
>
> **Rejected.** A vote is in the minutes, and the minutes are a source. They record a count and
> not who voted which way, so vote nodes would be invented until they added up to a number the
> minutes already give. The tally is properties of the resolution. See
> [`decisions/a-vote-is-not-a-class.yml`](../../examples/rulebook/.yidam/decisions/a-vote-is-not-a-class.yml).

The third class took an argument. Members say "rule 4" and mean the thing that was fifteen members
and is now ten, which is neither wording. So `rule` is a class, and a provision `words` one. That
is what lets a check see a contradiction: an interval is exclusive over a *link*, and two wordings
can only be found to overlap if they are wordings of the same node. The number as a property would
have left them two nodes that both happen to say 4. The case is in
[`decisions/a-rule-outlives-its-wordings.yml`](../../examples/rulebook/.yidam/decisions/a-rule-outlives-its-wordings.yml).

An amendment is a new provision that `replaces` the old. The old one gets an end date and is
otherwise left alone, because it stays true of the years it covered.

## The corpus

Four rules, five wordings, three motions.

```console
$ yidam graph-check
Checked 12 instances across 3 classes — all clean.
```

The [catalog](../../examples/rulebook/.yidam/catalog/) holds the act as a `statute`, the rules of
order as a `standard`, and each meeting's minutes as a `document`. A wording is `[verified]` by the
minutes that record its adoption. The two founding wordings are `[inference]`: their rule sheet
survives and the minutes of the meeting that adopted it do not.

```console
$ yidam query 'provision -adopted-by-> resolution' --select label,properties.decided_on,properties.outcome
2 result(s)
  Revision of rules 4 and 7, May 2025  ()  properties.decided_on=2025-05-13  properties.outcome=carried
  Mileage for collections, carried in April 2026  ()  properties.decided_on=2026-04-14  properties.outcome=carried
2 step(s), 3 edge(s) walked, 7 of 12 node(s) read, ~61 token(s)

$ yidam query 'provision[#adopted-by=0]' --select label,properties.in_force_until
2 result(s)
  Rule 7 as first written: seven days  ()  properties.in_force_until=2025-05-13
  Rule 4 as first written: fifteen members  ()  properties.in_force_until=2025-05-13
1 step(s), 0 edge(s) walked, 5 of 12 node(s) read, ~46 token(s)
```

## Three officers, and one disagreement

[Compare a two-round disagreement](../when-agents-disagree.md) or [look up the resolution procedure](../sangha-resolution-flow.md#resolution-procedure).

The April motion was carried on the 14th and says 1 January. Which date goes in `in_force_from`?
The clerk, the auditor and the treasurer each keep a seat in this corpus, and they did not start
out agreeing. Each wrote a position on their own `ma/*` branch:

- the [clerk](../../examples/rulebook/.yidam/sangha/positions/clerk-backdated-provisions.md)
  enters what the meeting did, and the meeting put a date in the rule;
- the [auditor](../../examples/rulebook/.yidam/sangha/positions/auditor-backdated-provisions.md)
  came to argue for April, and withdrew it: the April date is already on the resolution, and
  copying it would lose the date the members voted for;
- the [treasurer](../../examples/rulebook/.yidam/sangha/positions/treasurer-backdated-provisions.md)
  agrees on the field, and would pay a February trip under it. The auditor would not.

Each position was carried to `main` unchanged by a `transport:` commit, and each officer merged
`main` back and read the others. Nobody had anything to add, so the loop ended at one round. The
clerk wrote the settlement on `rigpa/backdated-provisions` with `resolve:`, and the three branches
took it with `adopt:`.

```console
$ yidam sangha
Electors (3)
  clerk — ma/clerk, 1 position(s)
      human
  auditor — ma/auditor, 1 position(s)
      human
  treasurer — ma/treasurer, 1 position(s)
      human

Positions (3)

Resolutions (1)
  backdated-provisions — 2026-04-24, 3 tip(s) read, by ma/clerk
```

`yidam log` separates commits that changed what is believed from commits that moved data:

```console
$ yidam log --epistemic
7cfba195  [E]  Merge branch 'rigpa/backdated-provisions'
f8b0b55a  [E]  resolve: a backdated provision is in force from the date its motion states
1f85283f  [E]  transport: the treasurer would pay a February trip, from ma/treasurer@538d8610
1b18a16c  [E]  transport: the auditor would not let it reach back, from ma/auditor@9f7c7240
343ad100  [E]  transport: the clerk enters the date the motion states, from ma/clerk@75cc5c0c
1aa9a732  [E]  genesis: rulebook — the standing rules of a tool library, under amendment

11 commit(s): 6 epistemic, 5 operational — showing epistemic
```

**What the resolution settled is narrow.** The field holds the date the motion states. What it did
not settle is what that date *does*, because the auditor and the treasurer disagree and no source
decides it. The act says who approves an amendment and is silent on one dated earlier than its
approval. So
[the record](../../examples/rulebook/.yidam/sangha/resolutions/backdated-provisions.md) leaves it
open, and the question is a node:

```console
$ yidam open-questions
- [? Whether a backdated wording governs what members did before the meeting adopted it](.yidam/corpus/rule/effect-before-adoption.yml)
```

It is an instance of `rule`, with no number and no wording, because that is what it is: a rule the
rulebook does not have.

The record names the `ma/*` commits it read, and `yidam lint` reads them too. It checks that every
node the settlement brought in stood on one of those branches or was named in a position. The
clerk's branch held rule 11, so the resolution could seat it.

## Two articles, sealed at genesis

The [constitution](../../examples/rulebook/.yidam/constitution/) of this repository has two articles
of its own, each with a Rego rule and the rule's cases beside it:

- **no resolution concludes below quorum.** It reads the sangha, and refuses a record that read
  half the registered seats or fewer;
- **a provision in force names the resolution that adopted it.** It reads the corpus. A wording with
  no end date has to have an `adopted-by` link that reaches a resolution. The 2019 wordings have
  ended, so it does not ask it of them.

`yidam lint` evaluates both as the genesis commit holds them, so neither can be loosened later by
an edit. Here is the clean state, with the cases run, both rules evaluated and the resolution
checked against its branches:

```console
$ yidam lint
lint: 0 finding(s), no errors
```

## Breaking it, and what each break says

**Let two wordings overlap.** Move the end of the old quorum from May to September 2025, which is
what a clerk does who closes the old rule on the day the sheet was reprinted.

<!-- transcript-setup -->
```sh
perl -pi -e 's/in_force_until: 2025-05-13/in_force_until: 2025-09-01/' .yidam/corpus/provision/quorum-2019.yml
```

```console
$ yidam lint

ERROR [interval-overlap] More holders of one target at once than it seats, or an interval ending before it starts — 1 finding(s)
  .yidam/corpus/provision/quorum-2025.yml: overlaps `.yidam/corpus/provision/quorum-2019.yml` over `words` `.yidam/corpus/rule/quorum.yml`, from 2025-05-13 to 2025-09-01

not in the baseline — introduced by this change:
  [interval-overlap] .yidam/corpus/provision/quorum-2025.yml

run `yidam lint --bless` to record the current state as the new baseline.
Error: lint: 1 introduced, 0 expired, 0 stale
```

`interval-overlap` names the two wordings, the rule they both word and the days on which the
association had two quorums. Neither wording is wrong read alone.

<!-- transcript-setup -->
```sh
git checkout -- .
```

**Settle it alone.** Take the auditor and the treasurer out of the record's tips, as if the clerk
had resolved the question from one branch:

<!-- transcript-setup -->
```sh
perl -ni -e 'print unless m{- ma/(auditor|treasurer)\@}' .yidam/sangha/resolutions/backdated-provisions.md
```

```console
$ yidam lint

ERROR [domain-article-violated] The corpus breaks a domain article this repository was born with — 1 finding(s)
  .yidam/constitution/no-resolution-below-quorum.rego: .yidam/sangha/resolutions/backdated-provisions.md reads 1 of 3 registered seat(s), and a quorum is more than half (as sealed at 1aa9a732e261)

not in the baseline — introduced by this change:
  [domain-article-violated] .yidam/constitution/no-resolution-below-quorum.rego

run `yidam lint --bless` to record the current state as the new baseline.
Error: lint: 1 introduced, 0 expired, 0 stale
```

The message is the article's own words, and the commit it was sealed at. This is not one of
yidam's checks. The repository was born with it.

<!-- transcript-setup -->
```sh
git checkout -- .
```

**Forget who adopted a rule.** Drop the `adopted-by` link from the quorum in force:

<!-- transcript-setup -->
```sh
perl -0pi -e 's/  - target: [^\n]*\n    relationship: adopted-by\n//' .yidam/corpus/provision/quorum-2025.yml
```

```console
$ yidam lint

ERROR [domain-article-violated] The corpus breaks a domain article this repository was born with — 1 finding(s)
  .yidam/constitution/a-provision-in-force-names-its-resolution.rego: .yidam/corpus/provision/quorum-2025.yml is in force and names no resolution that adopted it (as sealed at 1aa9a732e261)

WARN [question-unsupported] Question whose cited nodes may no longer support its answer — 1 finding(s)
  .yidam/bench/questions.yml:69: question `wordings-the-2025-motion-brought-in`: it is `multi-hop`, and no links between the nodes of `cites` join them all

not in the baseline — introduced by this change:
  [domain-article-violated] .yidam/constitution/a-provision-in-force-names-its-resolution.rego

run `yidam lint --bless` to record the current state as the new baseline.
Error: lint: 1 introduced, 0 expired, 0 stale
```

The warning is about this repository's question set. One question is answered by following the link
that was dropped.

<!-- transcript-setup -->
```sh
git checkout -- .
```

## The question a folder cannot answer

*Which wordings were in force on 15 February 2026?*

A wording holds on a date if it began by then and had not ended. `>?` is the comparison that a
wording with no end date also satisfies:

```console
$ yidam query 'provision[in_force_from<=2026-02-15, in_force_until>?2026-02-15]' --select label,properties.in_force_from
3 result(s)
  Rule 11 as adopted in 2026: forty cents a mile  ()  properties.in_force_from=2026-01-01
  Rule 7 as amended in 2025: fourteen days  ()  properties.in_force_from=2025-05-13
  Rule 4 as amended in 2025: ten members or a fifth  ()  properties.in_force_from=2025-05-13
1 step(s), 0 edge(s) walked, 5 of 12 node(s) read, ~73 token(s)
```

Three, and rule 11 is one of them. Now ask the same question of the corpus as it stood after the
March meeting. `:/March 2026 meeting` is git's own way to name a commit by its message:

```console
$ yidam query --at ':/March 2026 meeting' 'provision[in_force_from<=2026-02-15, in_force_until>?2026-02-15]' --select label,properties.in_force_from
2 result(s) at 70de8df7 (2026-03-12T14:00:00Z)
  Rule 7 as amended in 2025: fourteen days  ()  properties.in_force_from=2025-05-13
  Rule 4 as amended in 2025: ten members or a fifth  ()  properties.in_force_from=2025-05-13
1 step(s), 0 edge(s) walked, 4 of 8 node(s) read, ~49 token(s)
```

Two. **The query did not change and neither did the date in it.** The first answer is about the
rules: by the words the members adopted, rule 11 has been in force since January. The second is
about the record: on 12 March nobody could have found it, because the meeting that adopted it was a
month away. The March corpus is not wrong about February. It holds the motion, and what became of
it:

```console
$ yidam query --at ':/March 2026 meeting' 'resolution[decided_on>=2026-01-01]' --select label,properties.outcome
1 result(s) at 70de8df7 (2026-03-12T14:00:00Z)
  Mileage for collections, postponed in March 2026  ()  properties.outcome=postponed
1 step(s), 0 edge(s) walked, 2 of 8 node(s) read, ~23 token(s)
```

The treasurer asked whether to pay needs the first answer. The auditor asked whether the treasurer
was right to refuse a claim in March needs the second. A rule sheet kept in a folder gives whichever
one it was last edited to say, and does not say which.

Neither answer says whether the February trip is owed. That is the open question above. The corpus
can say what the rule states and when it was known, and those are the two facts anybody deciding it
would want.

## What this example does not show

**It does not show a deliberation that moved.** The loop ran once and nobody revised. A real sangha
goes round more than once, with `revise:` commits answering what others filed. The replay that
builds this example commits each file with one content, so a file here never has an earlier version.

**So it does not show the old wording being closed.** The 2025 amendments were entered together
with the wordings they replaced. In a rulebook kept as it changes, setting `in_force_until` on the
old wording is an edit, and `--at` before it would show the old wording still open.

**The electors are three names and one author.** Every commit is by one identity, fixed so that the
hashes in the record hold in every copy. The registry says three people. No seat binds a key, so
nothing here verifies that.

**The quorum article is about the keepers.** It reads the sangha and refuses a settlement by one
seat out of three. It does not check that a general meeting had its quorum. That is in the minutes,
and the corpus holds how many were present without comparing it to the rule in force that day.

**It does not read the book.** What the corpus says of *Robert's Rules* comes from the publisher's
questions and answers. The book may address a backdated motion. The open question says nobody here
has looked.

**It is not legal advice, and nobody in it exists.** The act and the rules of order are real. The
tool library, its meetings and its votes are not. See the corpus README.
