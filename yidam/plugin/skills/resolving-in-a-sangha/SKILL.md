---
name: resolving-in-a-sangha
description: Use in a repository with a .yidam/ directory when two or more electors on separate ma/ branches disagree about a question or an axiom and the corpus needs one settlement, or when asked to state a position, carry one, answer one, or call a resolution. The resolution is a loop of git steps, each with its own commit verb, and the CLI reads the result but performs none of them. Triggers on "sangha", "elector", "resolve this disagreement", "rigpa", "transport a position", "state my position", "call a resolution", "two branches disagree".
---

# Resolving in a sangha

A sangha is the set of electors, each holding a `ma/<elector>` branch, who explore one corpus
apart. A resolution is how they come back together: the settlement lands on a `rigpa/<evolution>`
branch, with a record of what was read and what stayed open.

Resolving is not merging. Merging picks a side by recency; resolving reads every position, lets
each be answered, and writes down what could not be settled. Everything here is git and files,
under `.yidam/sangha/`. The server has no act for it, and `yidam sangha` only reports.

## Whether to resolve at all

Resolve when a question has been explored on at least two `ma/*` branches and the positions want
synthesis, when a contested axiom keeps dependent nodes from being trusted, or when a new phase
needs a common baseline. A divergence is not itself a reason. Any elector may call one and any
may execute it; the caller and the executor often differ.

Start from `yidam sangha`: it lists the electors, the positions filed, and the settled
resolutions. Read it before proposing anything, so you do not open a question already settled.

## The loop, and what each step commits

Steps one to three repeat until a round adds nothing. One round is a complete cycle: if everyone
states a position and nobody has anything to add on reading the others, it ended correctly after
one pass. It is not a quota, and a tension still moving is not ready.

1. **State** your position to `.yidam/sangha/positions/<elector>-<question>.md` on your own
   branch. The verb is `open:`, or `revise:` when answering a round already held. If the position
   withdraws a ground your seat stood on, update your commitments file in the same commit.
2. **Transport** each new position onto the baseline, unmodified. The verb is `transport:`, and
   the message names the `ma/<elector>@<hash>` it was read from. The carriage is a checkout of the
   one file, not a merge: `git checkout ma/<elector> -- <path>` from the baseline branch.
3. **Read and answer.** Merge the baseline into your branch with `git merge --no-ff --no-edit
   main`, leaving git's own merge subject. Do not write `adopt:` for it; nothing is settled
   mid-loop. Read what the others filed, and your own commitments, before answering. A concession,
   a refutation or a withdrawal returns you to step 1.
4. **Synthesize** when a round adds nothing. Then name open tensions and commit with `resolve:` on
   a new `rigpa/<evolution>` branch, and write the record. After it, each elector takes the new
   tip with `adopt:`.

An agent seat can be run for step 1 with `yidam dispatch <question> --seat <name>`. It writes a
proposal on a `propose/elector/...` branch and nothing else: it does not move `ma/*`, transport,
or resolve. Taking the proposal onto the seat's branch is still the act of whoever answers for
that seat.

## The traps

- **A transport that improves the position is a resolution by one reader.** Carry the file as
  written. If it is wrong, answer it from your own branch, under your own name.
- **Synthesis may only introduce what an elector held.** Article V: a node or edge in the
  resolution must stand in the corpus at a read tip, or be named in a filed position. A class is
  not its instances; adopting a class and seating its first instances in one commit introduces
  nodes no one held. `yidam lint` reads this as `resolution-scope-unheld`.
- **A disagreement that cannot be settled becomes an open-question node, titled as the question
  and labelled with a leading question mark.** Name it under the record's "What remains open";
  that is what licenses it. Do not collapse two positions into one claim.
- **The executor settles nothing in their own favour.** Holding the pen is no tiebreak. If your
  own position is in tension with another's, that tension is an open question like any other.
- **State what the registry can show.** The record carries `independence:`, one of three values
  derived from the electors file: distinct seats, shared configuration, or unrecorded. When it is
  shared configuration, several branches held one position, and the record must not call itself
  a synthesis of positions. `yidam lint` flags a stated value the registry disagrees with.
- **Record every position the loop read, and the round count.** A record without them is flagged
  as `resolution-deliberation-unrecorded`; `rounds: 1` is a fine number.

## Checking your work

`yidam lint` is the check, and the sangha checks it runs read the `ma/*` branches, so they need
a clone that has them. A shallow or single-branch checkout reports the seats it cannot see as
unrecorded; do not treat that as a finding about the resolution. Validate each subject with
`yidam vocabulary --check "<subject>"` before committing.

## Where the reasoning is

[The sangha resolution flow](https://goedelsoup.github.io/yidam/sangha-resolution-flow/) for
the seven steps, and `sadhana/sangha/PROTOCOL.md` in the template for the git mechanics, the
record format and the baseline declaration. The constitution's Articles II, III and V say why
synthesis is bounded the way it is.
