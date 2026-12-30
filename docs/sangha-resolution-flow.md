# The sangha resolution flow

Use this procedure when two or more electors want to settle a question across their `ma/*` branches.
If you work alone, [merge your phase into `main`](git-branch-model.md).

[When agents disagree](when-agents-disagree.md) follows a disputed claim through two rounds and a resolution record.

[Revisit an earlier settlement](new-evidence.md) when new evidence undermines its premise.

## When to resolve

Consider a resolution when any of these conditions holds.

- A shared question has been sufficiently explored across at least two `ma/*` branches
- An axiom is contested and dependent nodes cannot be trusted until it is settled
- A new phase of inquiry requires a common baseline

## Resolution procedure

[Follow three officers through a disagreement](walkthroughs/rulebook-under-amendment.md#three-officers-and-one-disagreement)
to see how individual positions become a shared resolution.

Repeat steps 1–3 until a round adds nothing. One round can be enough.
Each elector reads the others’ arguments before the group decides what to keep.

1. **State positions.** Each elector writes `.yidam/sangha/positions/<elector>-<question>.md` on their own `ma/*` branch.
   Commit the first position with `open:` and later answers with `revise:`. Link to any position you contest.
2. **Transport each position.** Copy the file unchanged onto the shared baseline branch.
   Name the source `ma/<elector>@<hash>` in the `transport:` commit.
3. **Read and answer.** Each elector merges the baseline branch into their own branch and reads every position.
   Return to step 1 for any concession, refutation or withdrawal.
4. **Synthesize.** Once a round adds nothing, write the corpus that represents the shared understanding at the participating branch tips.
5. **Keep disagreements visible.** Create an open-question node for each unresolved tension.
6. **Commit the resolution.** Create `rigpa/<evolution>`. In the `resolve:` commit, name the settlement and the `ma/*` tips you read.
   Include the round count, the final round’s effect, what changed and what remains open.
7. **Record the outcome.** Write [the resolution record](information-architecture.md#resolution-records) in `.yidam/sangha/resolutions/<evolution>.md`.
   Include every position you read, even those you rejected.

If the loop cannot converge, record the disagreement as an open question.
See the [resolution protocol](https://github.com/goedelsoup/yidam/blob/main/sadhana/sangha/PROTOCOL.md) for the git commands and stopping conditions.

## Elector registration

A participant becomes a recognized elector by:

1. Opening a `ma/<name>` branch with at least one committed position
2. Having an existing elector add them to `.yidam/sangha/electors.md` on their own `ma/*` branch
3. Including the registration in the first resolution they participate in

The first elector registers themselves.
