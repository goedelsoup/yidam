# rulebook

*A worked yidam corpus: the standing rules of a small association, kept as wordings with dates,
by three officers who had to settle how to record a rule that was backdated.*

Twelve instances across three classes, six catalogued sources, three decision records and one
skill. It is the one example with a **sangha**: electors on `ma/*` branches, a resolution on
`rigpa/*`, and **two articles with Rego rules** sealed at genesis. The walkthrough is
[`docs/walkthroughs/rulebook-under-amendment.md`](../../docs/walkthroughs/rulebook-under-amendment.md).

## The domain, in one paragraph

An association amends its rules by motion at a general meeting and hands out a sheet of the
current ones. The sheet is right about today and cannot say which wording held last February, or
what the officers had on record when they acted on it. Those are different questions about time.
They come apart the first time a meeting adopts a rule and dates it earlier than the meeting.

## What is illustrative and what is real

The **sources of procedure are real**: Iowa Code chapter 501B, the Revised Uniform Unincorporated
Nonprofit Association Act, and *Robert's Rules of Order Newly Revised*, 12th edition. Each
catalog entry says what was read. For Robert's Rules that is the publisher's questions and
answers, not the book.

The **association is not**. There is no Quarry Lane Tool Library. Its members, meetings, minutes,
rule sheet and tallies were written for this example.

## The shape of it

```text
.yidam/
  corpus/
    rule.ont.yml            provision.ont.yml          resolution.ont.yml
    rule/                   provision/                 resolution/
      quorum                  quorum-2019                2025-05-revision
      loan-period             quorum-2025                2026-03-collection-mileage
      collection-mileage      loan-period-2019           2026-04-collection-mileage
      effect-before-adoption  loan-period-2025
                              collection-mileage-2026
  catalog/        the act, the rules of order, the 2019 rule sheet, three sets of minutes
  constitution/   two articles, each with its Rego rule and the rule's cases
  sangha/         the electors, their positions, and one resolution
  decisions/      ontology.yml   a-vote-is-not-a-class.yml   a-rule-outlives-its-wordings.yml
  skills/record-an-amendment.md
history.toml      the order and the branches it was all written on
```

## What each piece is here to demonstrate

**Two questions about time.** `provision[in_force_from<=D, in_force_until>?D]` asks which wordings
were in force on a date. `yidam query --at <commit>` asks what the corpus held. Rule 11 was
adopted in April 2026 and is in force from January, so the two disagree about February.

**An interval over a rule.** `provision` is `exclusive_over: words`: two wordings of one rule may
follow each other and may not overlap.

**A resolution.** [`backdated-provisions`](.yidam/sangha/resolutions/backdated-provisions.md) reads
three positions, settles one question and leaves another open as a node whose label starts with
`?`. The branches it read are in the repository, so `yidam lint` checks the record against them.

**Two articles that can refuse.** One reads the sangha: no resolution concludes below quorum. One
reads the corpus: a provision in force names the resolution that adopted it. The 2019 wordings
name none, because the founding minutes are lost, and the article does not ask it of a wording
that has been replaced.

**The class that was rejected.**
[`decisions/a-vote-is-not-a-class.yml`](.yidam/decisions/a-vote-is-not-a-class.yml). A vote is in the
minutes, and the tally is properties of the resolution.

**The class that was argued for.**
[`decisions/a-rule-outlives-its-wordings.yml`](.yidam/decisions/a-rule-outlives-its-wordings.yml). An
overlap is two wordings of one thing, and `rule` is the thing.

## Running it

The history is part of this example, so write it out and do not copy it:

```sh
git init -q rulebook && cd rulebook
yidam init --example rulebook
yidam sangha
yidam lint
```

A directory copied and committed once has no `ma/*` branches, and `lint` then says it cannot
read the commits the resolution names. `commitments/` is on the electors' own branches and not
on `main`, as the protocol asks.
