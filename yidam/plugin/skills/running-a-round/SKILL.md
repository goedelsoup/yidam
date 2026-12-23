---
name: running-a-round
description: Use in a yidam repository — one with a .yidam/ directory — when asked to work the loop rather than one task, or after a session brief from `yidam hook` lists acts to take. Runs one round at a time — read where the loop stands, take the first act a tool can take, verify it, record it — and hands back when only a person's acts are left. Triggers on "work the loop", "run a round", "do what is owed", "keep going until it is clean", "what can you do on your own here", "act on the brief".
---

# Running a round

A round is six steps: orient, choose, act, verify, settle, record. Repeat it while there is an act a
tool can take, and stop when there is not. A round is small on purpose: one act, checked, and
written down, so the next round starts from a fact and not from a memory.

## Orient

Call `cycle`. If the session opened with a brief from `yidam hook session-start`, that brief is
the same report cut short, plus what moved since the last round; call `cycle` anyway for the
full `next` list.

## Budget

The brief says what this run may spend: a number of rounds, a number of minutes, both, or that
none was set. Read it before the first round. Do not start a round you cannot act on, verify
and record inside what is left; a round cut off halfway leaves the gate unchecked. Without a
budget, rounds and time are uncapped, and you still say what you used. The Record step's last
line is the count: the round's number and the minutes spent, each against its cap.

## Choose

Take the **first** `next` item whose `kind` is `tool`. Not the easiest and not the one you
would have ranked first: the order is the server's argument, and a round that picks its own
order is a round nobody can compare with the last.

Starting a session, `next` is an argument you may disagree with, because a person is there to
hear the disagreement. Working the loop unattended, nobody is: a round that reordered the list
would leave the next round, and the person reading the hand-back, nothing to compare it with.
So here the order binds.

An item with no `kind` is a `person` act. So is one whose `kind` is `person`. Neither is yours
to take, however clear the remedy looks — deciding a question is answered is a resolution
event, and no tool performs one.

Then run `yidam cycle acts` from a terminal. It lists first the acts that failed the last time
they were tried. If yours is there and marked as this commit, nothing committed has changed since
it failed. Do not run it again. It is a `person` act now, and the ledger's reason goes in your
hand-back.

## Act

A `tool` act carries `argv`. Run exactly it, from the `root` the report names. Do not edit the
command, add flags, or run a neighbour that looks equivalent: `argv` is the act, not a hint
at one. If the act is drafting commits, `propose` writes them to a proposal branch and nothing
lands on the baseline.

## Verify

Run the gate the act was meant to move:

- `yidam lint` — every finding against the committed baseline. A new one is the act's.
- `yidam graph-check` — the links still resolve.

If either reddened, the act made it so. Settle it first, as below, while its result is still
there to measure. Undo it, say what happened, and stop: a round that leaves the gate worse than
it found it is not followed by another.

If the command itself failed or refused, there is nothing to undo. Settle it as refused, and hand
back: the same act is still the first one, and it will refuse again.

## Settle

Write down what became of the act as soon as you know, before you undo or commit anything:

```bash
yidam cycle settle undone --reason "why, in one line" -- yidam index build
```

Say kept when the result stands, undone when you are about to take it back, and refused when the
command would not run or changed nothing. After the two dashes goes the act's `argv`. The command
reads both gates itself and compares them with the last round recorded.

The entry goes to a branch of its own, `yidam/acts`, and your checkout is left alone. So the next
run can read it even if this session ends here.

The reason is published when that branch is pushed. Write it in your own words. Never put in it a
command's output, a secret, or anything a person said to you.

Do not push the branch. The command prints the push, and running it is a person's decision.

## Record

Run `yidam cycle --since-last --record` from a terminal. It says what arrived and what left
since the last round, then remembers this one under `.yidam/loop/`, which is never committed.
Read the `+` lines: anything there that the act did not intend is a finding, and it is yours to
report.

When the repository runs the loop's Stop hook, the turn's end records too, and tells the person
what moved. Recording by hand as well does no harm.

Commit what the act produced as its own knowledge event, with a subject `check_subject`
accepts. An operational change — a rebuilt index, a refreshed block — is an operational
commit, never mixed with an epistemic one.

## Hand back

Stop when the first `next` item is a `person` act, or `next` is empty. Stop, too, when the
budget the brief names is spent. Report:

- the rounds and minutes used, against the budget when there was one;
- each act taken, and the round delta it left;
- each `person` act still waiting, with the finding or clock behind it, worded as a request;
- anything a verify step undid, with the reason you settled it with;
- the push `yidam cycle settle` printed, if you settled anything. Until a person runs it, the
  ledger is in this checkout alone.

A list of `person` acts is not a failure. Being owed is not being broken, and the acts a person
must take are the reason the loop has a person in it.

## If `cycle` is not there

The server lists it only where the repository declared it may write (`act`). Without it, run
`yidam cycle --format json` from a terminal: the same report, and the same steps apply.

If `yidam cycle settle` is not a command there, the binary is older than this skill. Skip that
step, and say in the hand-back what you would have settled.
