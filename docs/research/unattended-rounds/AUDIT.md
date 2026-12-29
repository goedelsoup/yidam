# The audit

This asks one thing: does work landed without anyone looking have more errors than work landed one
request at a time?

`draw.py` picks the claims and hides which arm each came from. An agent reads all of them against
their sources. A person rules on the doubtful ones and on a sample of the rest.

## 1. Draw

This needs yidam 0.32 or later on the `PATH`. The corpus may pin an older one.

Give each arm as a range of commits. An arm may have more than one range.

```bash
python3 docs/research/unattended-rounds/draw.py --repo <corpus> --out <folder outside the corpus> \
  --arm usual=<A>..<B> --arm prompt=<B>..<C> --arm usual=<C>..<D>
```

It writes four things. **`sheet.md`** has the claims in mixed order, with no arm. **`nodes/`** has a
copy of each claim's node as it stood then, because many claims mean nothing without the sentences around
them. **`results/`** has the result files each node cites, also as they stood then. A later recount
changes the live file, and would make a claim that was right look wrong. **`key.json`** says which arm each claim belongs to. Do not open the key before step 4.

The draw is computed from the commits, so running it again gives the same claims. Do not redraw because a
sample looks unlucky.

## 2. An agent reads every claim

Start a **new session that did none of the research**. Give it a copy of the folder without `key.json`, and
this prompt:

> Check each claim in `sheet.md` against its sources. First read the claim in its copy under `nodes/`, to
> see what it refers to and which source it cites. A tag closes the claim before it, and the citation
> often follows the tag. Where a claim cites a result file, read the copy under `results/`, not the live
> file, which may have been recounted since. The corpus is at `<path>`. Read its catalog entries, and the source text they point to. Change nothing in it.
>
> Do not read git history, `.yidam/phases/` or `key.json`. Do not guess when a claim was written.
>
> Fill in two lines for each claim. `verdict:` is one of:
>
> - `held`: a passage in a listed source states it.
> - `overstated`: the source says something weaker or narrower.
> - `wrong`: the source says otherwise.
> - `unsupported`: no listed source says it.
> - `unreadable`: you could not get to the source text. Say what stopped you.
> - `not-a-claim`: the sentence talks about a tag, or the sheet cut the text in the wrong place.
>
> `passage:` is where you found it, with the shortest quote that settles it. A summary in a catalog entry
> is not the source. When unsure between two verdicts, take the worse one.

## 3. A person rules

Work from the agent's folder, which has no key:

```bash
python3 docs/research/unattended-rounds/review.py <the agent's folder> --repo <corpus>
```

It opens a page in your browser, served from your own machine only. It asks about every claim whose verdict is not
`held`, and the ones marked **check**. `draw.py` marks ten of those, five from each arm, to test the agent.

1. Read the claim where it stands in its node, then read the source. The page lists the likeliest sources first.
2. Pick a verdict, or press 1 to 6. It is saved to `sheet.md` at once.
3. Only then does the page show what the agent said. You may change your ruling. Both are kept in `rulings.json`.

If you cannot find the passage, ask to see the agent's first. The page records that you did. It also counts your
minutes, and asks about any absence over ten. You can stop and come back.

If you overturn two or more `held` verdicts among the ten, the agent's reading is not reliable
enough. Read the rest yourself or drop this corpus's audit. Do not use the agent's numbers.

**A second agent is not a person.** If one supplies the rulings, say so with the result.

## 4. Score

Copy the ruled `sheet.md` over the one in the folder that has the key. Then:

```bash
python3 docs/research/unattended-rounds/draw.py --score <folder>
```

It opens the key and counts each arm. A ruling replaces a verdict. `overstated`, `wrong` and `unsupported`
are errors. `unreadable` and `not-a-claim` are left out of the rate.

## What it can and cannot see

With 120 claims in each arm across three corpora, and a normal error rate of 5%:

| True rate under the prompt | Chance the audit shows it |
|---:|---:|
| 25% | almost certain |
| 15% | 88% |
| 10% | 49% |

(One-sided Fisher test at 10%. The same test calls a false alarm about 6% of the time.) **So it can catch
a large loss of quality and not a small one.** Ten claims in each arm would catch a rise from 5% to 15% only
3% of the time.

It cannot see a fact that was missed, a claim tagged `[inference]` to avoid the check, or a poor choice of
what to work on. For the second, `draw.py` prints how each arm's new claims are tagged. A fall in the
`[verified]` share is worth asking about.

The blinding is imperfect. A claim that mentions a recent event gives its date away, and so can a copied result
file: two claims with the same copy may come from the same period.
