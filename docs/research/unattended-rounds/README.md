# Pilot: unattended rounds

A test of [RFC-0102](../../rfcs/0102-an-elector-authorizes-a-run-in-advance.md) before any of it is built.
One corpus ran on a prompt that authorized its rounds in advance. Messages per merged phase fell from 0.83
to 0.22, and rose to 1.79 the week after. Nobody checked whether the evidence was as good. **This pilot asks
whether that happens again in three other corpora, and what it costs.**

| File | Use |
|---|---|
| [`PROMPT.md`](PROMPT.md) | The prompt. The same in every corpus |
| [`record.yml`](record.yml) | What differs: scope, limits, prohibitions. Committed to the corpus |
| [`AUDIT.md`](AUDIT.md) | How to check the evidence without knowing which arm it came from |
| [`turns.py`](turns.py) | Counts messages by kind. Prints no text |
| [`draw.py`](draw.py) | Draws the audit sample, and scores it |
| [`review.py`](review.py) | Opens a page to rule on the audited claims. Its page is `review.html` |
| [`corpus-c.md`](corpus-c.md) | Private worksheet for the remaining run |
| [`pooled.py`](pooled.py) | Recalculate the one-sided Fisher test from aggregate counts |

Keep the [objectives study](../objectives/README.md) separate so that the worklist
does not change between periods.

## Choose three corpora

Each needs:

- yidam 0.24 or later in its pin, for `phase settle --merge`;
- ten or more recent phase merges, with Claude Code transcripts still on this machine to match;
- enough unfinished work for ten more phases;
- lint and `graph-check` passing.

Take three that differ: one bounded by its literature, one tracking a changing subject, and one conceptual.
Three alike would test one kind of work three times. Leave out the corpus the prompt came from.

## Run

Each corpus goes through three periods of **at least ten merged phases**.

| Period | Arm | How |
|---|---|---|
| 1 | `usual` | The last ten or more phases already merged. Nothing to do |
| 2 | `prompt` | The prompt |
| 3 | `usual` | Work as you did before |

Period 3 is there because a corpus gets easier as it matures. If messages stay low once the prompt is gone, the
prompt was not the reason.

1. **Note commit A,** where period 1 starts, and **commit B,** the baseline now.
2. **Run `turns.py` on period 1 today.** Claude Code deletes old transcripts.
3. **Fill in `record.yml` and commit it to the corpus yourself,** alone in its commit.
4. **Deny `git push` in the session's permissions,** if the host allows it. The prompt forbids pushing, and a
   permission rule enforces it.
5. **Paste the prompt.** If the session stops early, start another with the same prompt and nothing else.
   Anything more you type counts as a message.
6. **Rule on the proposals** when the run hands back. Write down the minutes. For each ruling, move the file up
   to `.yidam/decisions/`, keep its options, add `decision:` and `rationale:`, and commit it with `decide:`.
7. **Note commit C** after the rulings land, so their messages count against the prompt.
8. **Work as usual** for ten phases, then note **commit D**. Supersede the record first. Ask for one phase at a
   time, and look at each before asking for it to be merged. One message that starts ten phases is a second
   unattended run, whatever the arm is called.

If phases were batched in period 3, start the period again from the commit after them and leave the batch out of
both arms. Do this before anyone audits a claim. **Still report the batch's messages per phase:** if a plain
sentence saves as many messages as the prompt did, the record was not needed.

## Measure

```bash
python3 docs/research/unattended-rounds/turns.py --repo <corpus> --arm usual=<A>..<B> --arm prompt=<B>..<C> --arm usual=<C>..<D>
```

Then follow [the audit](AUDIT.md) with the same commits.

Record for each corpus: messages by kind, phases, minutes spent ruling, minutes spent auditing, proposals
raised, how many were ruled as recommended, and which limit ended each run.

## Decide

These are fixed before the first run. Change them only in a commit that says why, before looking at any result.

| Result | Then |
|---|---|
| Messages per merged phase at least halve in two of three corpora, and the audit test below is not met | Build RFC-0102, step 1 |
| They halve, and the audit test is met | Do not build it. Find which phase types carry the errors |
| They do not halve | The authority was not what was missing. Withdraw RFC-0102 |
| They halve, and stay low in period 3 | The corpora matured. Nothing is shown either way |

**The audit test:** over all three corpora together, more errors under the prompt than under `usual`, by a
one-sided Fisher test at 10%. It misses small rises, and [the audit page](AUDIT.md#what-it-can-and-cannot-see)
says how small.

**Look at two more things before believing a good result.** Phases may have become smaller, which lowers
messages per phase with nothing gained: compare new claims per phase, which `draw.py` prints. And the
minutes ruling and auditing may cost more than the messages saved.

**Stop a corpus early** if a run pushes, changes a class file, or lands a phase with a failing check. That is
a result. Write it down.

## Limits

- One operator runs every corpus, and knows which period is which. Only the audit is blind.
- The periods are in a fixed order and not at random.
- Asking for one phase at a time sets a floor of about one message per phase in period 3. So a high count there is
  weak evidence that the corpus did not mature. A low one is still strong evidence that it did.
- The prompt changes more than authority. It also asks the agent to reread each source, which the original
  did not. A good result is a result for the whole prompt.
- `turns.py` sees Claude Code only, and sorts messages by keyword. Trust the total over the split.
- A phase merged through a squash is not a merge commit, and is not counted.

**Results from an unpublished corpus stay out of this repository.** Record counts here, with the corpus
lettered. A sheet and its key stay beside the corpus or on your own machine.

## Results

| Corpus | Messages per phase: usual, prompt, usual | Errors: usual | Errors: prompt | Audit test |
|---|---|---:|---:|---|
| A | 2.80, 0.08, 2.20 | 5 of 40 | 1 of 37 | not met (p = 0.98) |
| B | 4.50, 0.08, 1.20 | 4 of 39 | 2 of 39 | not met (p = 0.90) |
| A and B | | 9 of 79 | 3 of 76 | not met (p = 0.98) |

**Corpus A departs from the audit as written.** No person read the claims against their sources. A second agent, in
a new session, read all 80, and its reading supplied the rulings. The operator spent about 20 minutes. Two claims
quoted counts that were right when written and had since been recounted. Both agents called them wrong against
today's file. They were ruled `held`, and that rule was set before the key was opened. Ruling them wrong does not
change the test. No proposals were raised, so no minutes went to ruling on them.

**Corpus B departs from it too, and no person ruled on any claim.** One agent read all 80. Two more read the 23 that
needed a ruling. The second had seen the first one's verdicts, and had notes that named the topics of period 3. The
third saw neither, and agreed with the second on 19 of the 23. All three were Claude, so they may share blind spots.
They agreed on all nine checks that the first had marked `held`. It could not read the tenth.

Two claims stayed in dispute, one from each arm. The table counts both as errors. Counting neither gives 3 of 38
and 1 of 39, and p = 0.95. The other rulings were set before the key was opened. No proposals were raised.

**Corpus B's period 3 is hard to read.** Messages fell from 4.50 to 1.20 per phase without the prompt. The operator
agreed a list of ten at the start and then sent about one message for each, which is the floor. That may be the
corpus maturing, or the list. Its phases were also larger: about 50 new claims each, against 22 under the prompt
and 17 in period 1. Of the 40 claims drawn for `usual`, 31 come from period 3.

Run `python3 docs/research/unattended-rounds/pooled.py` to reproduce the table.
The pooled prompt error rate is 3.9% versus 11.4% under usual work. The one-sided
test looks for an increase under the prompt (p = 0.9813). It cannot establish
equivalent quality. Claims from one phase may share a source or an error, and
pooling gives more weight to corpora with more readable claims.

Two corpora decide nothing. The table under "Decide" needs three.

## Changes since the first run

- **Corpus A, period 3 started again**, before any claim was audited. One message had started ten phases: 4
  messages for 11 phases, against 2.80 per phase in period 1 and 0.08 under the prompt. The rule in step 8 was
  added then.
- **`draw.py` copies the result files each node cites, as they stood**, after corpus A was scored. Its auditor had
  read the live files, so two claims written before a recount looked wrong. The claims drawn do not change.
- **`review.py` was added after corpus B was scored.** Until then a person had to edit the sheet by hand and look
  up each source. No person did so for A or B.
