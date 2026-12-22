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
`.yidam/consumption.json` gains those reasons, with keyed digests of the questions behind them.
It never holds a caller's words.

**Committed question digests are now keyed (#2552).**
A plain digest let anyone with the repository check a guessed question.
The first fold makes a secret at `.yidam/record/question.key`.
Keep that file: without it, a repeat question gets a new id and a new count.
Delete `calls.jsonl` if you need the space, and not the whole directory.
The same question served from two machines counts as two, unless you copy the secret.
Your next fold also keys the plain digests an older one committed.
Plain digests already in your git history stay there.
[The question secret](configuration.md#the-question-secret) has the details.

**Upgrade every machine that folds or runs `yidam record`.**
An older binary refuses `.yidam/consumption.json` once this release has counted a call into it.
Before that, an older binary that folds still commits plain digests.

**`[serve] record_words = true` keeps the words your corpus had no name for.**
It is off by default, because those words are your callers' own.
They stay in the gitignored `.yidam/record/calls.jsonl`.
[`record_words`](configuration.md#serve-record_words) says what is kept before you turn it on.
An older binary refuses a `config.toml` that holds this key.
