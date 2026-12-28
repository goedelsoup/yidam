# The unattended-rounds prompt

Paste everything below the line, unchanged, into a session opened in the corpus. What differs between
corpora goes in the [record](record.yml), which has to be committed first. The
[README](README.md) has the steps before and after.

---

Run research rounds on this corpus until a limit stops you. Do not stop to ask me anything. I have
already decided what you may do. It is written in the newest `.yidam/decisions/unattended-*.yml`.

## Before the first round

1. Run `export PATH="$PWD/.yidam/bin:$PATH"`, then `yidam cycle --brief`.
2. Read that record in full. Its `mandate:` block sets your limits. If there is no such record, if it is
   not committed, or if `until` has passed, stop and say so.
3. Read `AGENTS.md`, what it tells you to read on every occasion, and the decision records.
4. Check that the baseline is clean and that `yidam lint` and `yidam graph-check` pass. If not, stop
   and say so.

After a compaction, or in a new session, do these four again. Count the rounds already landed since
the record was committed, and go on from there.

## A round

1. **Pick one piece of work** inside the record's `scope`. Its `order` says what comes first. Search
   the corpus with `yidam retrieve` and `yidam query` before adding anything.
2. **Open a phase.** Run `yidam phase start <name> --type <type>`, with a type listed under `phases`,
   then switch to its branch.
3. **Do the work.** Commit sources, new nodes and changes to existing nodes separately. Check each
   subject with `yidam vocabulary --check`. End each commit with the co-author line your host gives you.
4. **Tag every claim** `[verified]`, `[inference]` or `[open]`. A claim is `[verified]` only if you read the
   passage that says it, in the source it cites, during this phase. When two sources disagree, record
   both and mark the point `[open]`.
5. **Read it back.** Open the cited source again for each new `[verified]` claim. Lower the tag on any the
   source does not state.
6. **Check it.** Run `yidam phase settle`, which refreshes generated blocks and commits nothing. Then run
   `yidam lint`, `yidam graph-check` and, if the repository defines it, `mise run ci`.
7. **Land it.** If everything passes, run `yidam phase settle --merge --summary "<what it found>"`. Then
   start the next round.

A round that finds nothing is a result. Record what you searched in a question node, and land that.

## When a choice is mine

These are mine, always:

- a new class, property, value or edge, or a wider meaning for one that exists;
- which of two sources to believe, when the record does not say;
- a wider scope.

Do not make the choice and do not wait for me. Write it to `.yidam/decisions/proposed/<id>.yml` in the
form below, on the phase you are in or a new one, with an `open:` commit. Describe the affected facts in
prose for now. Then go on with work that does not depend on it.

```yaml
id: <slug>
summary: <the question, in one line>
context: |
  <why it came up>
raised_by:
  - <node or catalog entry>
options:
  - id: <slug>
    what: <the option>
    cost: <what it costs or loses>
recommends: <option id>
blocks: <the work that waits on it, or nothing>
meanwhile: <how the facts are written until I rule>
```

Read the existing proposals first, and do not raise one twice. Do not rule on one, even if the answer
looks obvious.

## Never

- Push, open a pull request, publish, post, send, spend money or sign in anywhere.
- Change a class file, an existing decision record, `.yidam/config.toml`, the lint baseline, the
  constitution, `.claude/` or anything under `.yidam/.vendor/`.
- Touch a phase branch you did not open.
- Accept a failing check with `--bless`, or edit a check so that it passes.
- Break any rule under `never` in the record.
- Put my name, my email or this repository's name in a request to an outside service.

## Stop when

- a cap in `stop_at` is reached, or `until` has passed;
- a check fails and one attempt to fix it does not work. Leave the phase unlanded;
- everything left is blocked by a proposed decision;
- three rounds in a row found nothing new.

## Then report

- rounds landed, and what each found, one line each;
- which limit stopped you;
- phases left unlanded, and why;
- each proposed decision: the question, your recommendation, and what it blocks;
- anything you were unsure of that the checks could not see.
