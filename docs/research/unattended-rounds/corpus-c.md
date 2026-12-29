# Corpus C operator worksheet

Keep the filled copy outside this repository and away from the blind reader.
Follow the [pilot](README.md) and [audit](AUDIT.md). This worksheet grants no
authority. Leave the prompt and the existing decision criteria unchanged.

## Before starting

- Corpus kind and eligibility checks, pinned version, lint and graph-check results —
- Start and baseline commits A and B, date period 1 transcripts were counted —
- Operator's record commit, expiry, stop limits and push restriction —
- Person available for blinded rulings, separate from the research session —

## Period log

| Measure | Usual A..B | Prompt B..C | Usual C..D |
|---|---|---|---|
| Merged phases | | | |
| Messages by kind and total | | | |
| Messages per merge | | | |
| New claims by tag and per merge | | | |
| Proposals and recommendations accepted | | | |
| Operator minutes ruling | | | |
| Stop reason or breach | | | |

Record each early stop immediately. Keep any excluded batch's range and rate
separate. If period 3 restarts, use its actual starting commit in both scripts.
Record any changes in how work was selected or batched.

## Before revealing the key

- Draw location and ranges, copied sources verified —
- Independent reading complete, key withheld from reviewer —
- Human rulings complete, held checks overturned out of ten —
- If two or more overturned, full human reread or audit dropped —
- Audit minutes and departures from protocol —

## After revealing the key

Record errors, readable totals and exclusions for each arm from `draw.py --score`.
For a usable audit run the following from the template root with those four counts.

```sh
python3 docs/research/unattended-rounds/pooled.py --c "$usual_errors" "$usual_readable" "$prompt_errors" "$prompt_readable"
```

Use the pooled line with the [decision table](README.md#decide). Report the
period 3 trajectory, phase size and review time alongside it. Keep transcripts,
source text, commit IDs and the draw private. Publish only lettered aggregates.
