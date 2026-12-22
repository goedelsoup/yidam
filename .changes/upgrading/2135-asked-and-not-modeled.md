### `yidam fit` says what was asked for and is not modeled

**`yidam fit` ends with a new section, read from the record `[serve] record` keeps (#2135, RFC-0095).**
It lists what callers asked for more than once and did not find.
Each row names its questions, by tool and digest.
A corpus that keeps no record is told that nothing is known.
[`fit`](cli-reference.md#measuring-the-corpus) describes the four lists.

**If your corpus sets `[serve] record`, each line now also says why an answer was empty.**
The new keys are `reason`, `class`, `relationship` and `words`.
A reader that rejects unknown keys must accept them.
`class` and `relationship` only ever hold names your corpus already has.
`words` stays null unless you set the key below.

**Your next `yidam record --fold` commits more than the last one did.**
`.yidam/consumption.json` gains those reasons, with the digests of the questions behind them.
It never holds a caller's words.
Fold with one release: an older binary that folds drops the new counts.

**`[serve] record_words = true` keeps the words your corpus had no name for.**
It is off by default, because those words are your callers' own.
They stay in the gitignored `.yidam/record/calls.jsonl`.
[`record_words`](configuration.md#serve-record_words) says what is kept before you turn it on.
An older binary refuses a `config.toml` that holds this key.
