# citations

This corpus is a lint positive-case fixture for yidam/cli/tests/suite/findings_corpus.rs; never an example.

Each file below is broken for one reason, and is named after the check it trips.

| File | Check |
| --- | --- |
| `.yidam/corpus/concept/external-citation-unresolved.yml` | external-citation-unresolved |
| `.yidam/corpus/concept/external-citation-span-drift.yml` | external-citation-span-drift |
| `.yidam/corpus/concept/external-citation-pin-moved.yml` | external-citation-pin-moved |
| `.yidam/corpus/concept/external-citation-unpinned.yml` | external-citation-unpinned |
| `.yidam/corpus/concept/local-citation-unresolved.yml` | local-citation-unresolved |
| `.yidam/corpus/concept/local-citation-span-drift.yml` | local-citation-span-drift |
| `.yidam/corpus/concept/local-citation-tag-drift.yml` | local-citation-tag-drift |
| `.yidam/corpus/concept/local-citation-untagged.yml` | local-citation-untagged |
| `.yidam/corpus/concept/quotation-unresolved.yml` | quotation-unresolved |
| `.yidam/corpus/concept/quotation-span-drift.yml` | quotation-span-drift |
| `.yidam/corpus/concept/quotation-unchecked.yml` | quotation-unchecked |
| `.yidam/corpus/concept/refusal-span-drift.yml` | refusal-span-drift |
| `.yidam/corpus/concept/refusal-undeclared.yml` | refusal-undeclared |
| `.yidam/corpus/concept/prose-commit-unpinned.yml` | prose-commit-unpinned |
| `.yidam/asks/stranger/ask-unresolved.md` | ask-unresolved |
| `.yidam/asks/sibling/ask-malformed.md` | ask-malformed |
| `.yidam/corpus/README.md` | malformed-table |
| `docs/malformed-regen-block.md` | malformed-regen-block |
| `docs/broken-prose-link.md` | broken-prose-link |
| `crates/broken-object-link/README.md` | broken-object-link |
| `docs/imported/unauthored-prose-link.md` | unauthored-prose-link |
| `.yidam/authorship.yml` | authorship-region-stale |
| `docs/dead-line-citation.md` | dead-line-citation |
| `docs/slid-line-citation.md` | slid-line-citation |
| `docs/citation-label-not-cited.md` | citation-label-not-cited |
| `docs/unverified-line-citation.md` | unverified-line-citation |
| `docs/citation-range-stated-twice.md` | citation-range-stated-twice |
| `.yidam/skills/skill-status-unstated.md` | skill-status-unstated |
| `.yidam/bench/questions.yml` | question-cite-unresolved, question-unsupported (one question each) |
| `.yidam/bench/goals.yml` | goal-node-missing |

The supporting files are sound: `concept/cited.yml` is the local cite target,
`docs/traversal.md` is the five-line target of the line-citation pages,
`.yidam/tonpa/` holds the installed `upstream` (pinned) and `bare` (unpinned)
dependencies, and `.yidam/catalog/` holds the two quoted entries.

quotation-span-drift needs the quoted bytes in a vault cache. `vault-cache/`
holds them; the run must set `YIDAM_CACHE_DIR` to that directory, or the node
reports quotation-unchecked instead.

## Incidental findings

One: claim-property-undeclared (info) on `local-citation-tag-drift.yml`. Tag
drift needs a `tag:` on the cite, and the class does not declare `tag` as a
claim property. Declaring it would change what the other local cites report.
