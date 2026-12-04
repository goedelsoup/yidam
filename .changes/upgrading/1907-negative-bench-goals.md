### `bench` goals can expect an absence

**A goal in `.yidam/bench/goals.yml` can now have "nothing" as its correct answer (#1907).**

Before, `bench` refused a goal with an empty `expect`, so a goal set could only ask answerable questions.
A negative goal carries no `expect`.
It carries `expect_absent:` with one of the absence codes `yidam query` reports.
The anchored arm passes when it returns nothing and gives that code.
The flat arm has no verdict on the index route, and is scored under `--keyword`.
These goals are in none of the means, and the summary counts them on their own line.
See [Measuring the corpus](cli-reference.md#measuring-the-corpus).

**What changes for you: nothing to do.**
A goal set with no negative goal reads and scores as before.
The JSON report gains `expect_absent` on each goal and `negative` in the summary, both null there.
A goal set that uses `expect_absent` fails to parse on an older build.
