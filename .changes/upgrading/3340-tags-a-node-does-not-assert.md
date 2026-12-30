### A tag the node does not assert is no longer a claim

**This affects anyone who compares claim counts between releases (#3340).** `yidam status`,
`yidam claims`, `yidam lint` and the MCP tools counted some tags that no sentence of the node asserts.
These four are not counted now:

- a tag in a YAML comment;
- a tag that is the label of a markdown link, such as `[open](register.md)`;
- the brackets of a YAML list, such as `grade: [verified]`, as a sentence. A property declared
  `type: claim` still counts once for each value;
- a tag in the `span` or `tag` of a node's own `cites` entry. It belongs to the node you quoted.

For the same reason, `claim-property-undeclared` no longer asks you to declare the `tag` of a citation.

**A tag written as a link now warns.** `[verified](source.md)` reads as a claim with its source, and
it is a link. `claim-tag-malformed` reports it. Write `[verified]` and put the link beside it. An
`[open](…)` in the middle of a sentence is an ordinary link and does not warn.

**A qualified open claim is now an open question.** `[open — for the second period]` was a claim, and
`yidam open-questions` missed it. It is now listed there, counted by `yidam status`, and owed on the
questions clock in `yidam due`.

MCP contract 0.72.0 says the same of `open_questions` and `claims`.

**What to do.** Nothing in most corpora. If a count you publish moved, compare the output of
`yidam claims --format json` from both releases. A new open question needs an answer, or a reason from
the `unanswerable` list.
