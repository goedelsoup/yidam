### Open questions in class files are listed, aged and closed

**Your count of open questions may rise.** `propose` can record a question in a class file, and
`yidam open-questions` and the `questions` clock of `yidam due` read only nodes. Both now read class
files too. No question is new: each was already in a file. If the clock turns due, a question there
is older than your `[due] questions_after`.

`yidam open-questions` writes its list into the root `README.md`. If a class file holds a question,
`yidam regen --check` fails until you run `yidam regen`.

In JSON, `class_questions` is new and `open_questions` is unchanged. `yidam status` and the MCP
`open_questions` tool still count nodes only.

**`propose` now drafts a `close:` for these.** It does so once the finding is gone, as it already did
on nodes. [The reference](cli-reference.md#a-question-in-a-class-file) says when.

**`findings-malformed` now reads class files.** It is an error, so a `yidam:` block there that does
not read as findings fails `yidam lint`. Repair the block, or remove it.

`propose` no longer drafts a question onto a file whose `yidam:` block does not read. The draft
replaced the block, and lost every record in it.
