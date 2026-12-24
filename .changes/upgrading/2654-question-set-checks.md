### `lint` holds a question set to its corpus

**Three new checks read `.yidam/bench/questions.yml` (#2654).** A repository without that file gets no
new finding.

`question-set-malformed` and `question-cite-unresolved` are errors and gate. The first is a file that is
not a question set. The second is a question citing a node the corpus does not have.

`question-unsupported` is a warning. The cited nodes no longer show the value, the standing or the
links the question needs. Reread the question against them.

**If you keep a question set, run `yidam lint` before you upgrade CI.** Correct each question an error
names, or remove it. `yidam lint --bless` records the errors you mean to keep for now. A recorded
error is held by its line, so record it again if you add lines above it.

`yidam rename` and `yidam migrate` do not edit the set. After either, `lint` may name questions to
correct.

[What `lint` holds a question set to](cli-reference.md#what-lint-holds-a-question-set-to) says what
each check reads.
