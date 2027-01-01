# Catalog findings corpus

A lint positive-case fixture for `yidam/cli/tests/suite/findings_corpus.rs`, deliberately broken; never an example to copy.

Each broken file is broken for one reason and is named for the check it is the positive case for. `retrieval.yml`, `traversal.yml` and `registered-survey.md` are the clean scaffolding: `traversal.yml` cites every catalog entry that must count as cited, and `registered-survey.md` holds the one `url` location that switches `source-unregistered` on.

`stipulation.yml` is clean too, and is the negative case for `verified-unsourced` (RFC-0091). Its one link is to the decision record `walk-depth.yml`, and it cites no catalog entry. It raises no finding because a `[verified]` claim may rest on a record this corpus holds.

| File | Positive case for |
| --- | --- |
| `.yidam/catalog/catalog-expired.md` | `catalog-expired` |
| `.yidam/catalog/catalog-location-malformed.md` | `catalog-location-malformed` |
| `.yidam/catalog/catalog-type-unknown.md` | `catalog-type-unknown` |
| `.yidam/catalog/catalog-uncited.md` | `catalog-uncited` |
| `.yidam/catalog/catalog-used-by-declared.md` | `catalog-used-by-declared` |
| `.yidam/catalog/catalog-artifact-malformed.md` | `catalog-artifact-malformed` |
| `.yidam/catalog/catalog-artifact-unroutable.md` | `catalog-artifact-unroutable` |
| `.yidam/catalog/catalog-unobtained-but-cited.md` | `catalog-unobtained-but-cited` |
| `.yidam/catalog/catalog-pin-unresolved.md` | `catalog-pin-unresolved` |
| `.yidam/catalog/catalog-pin-abbreviated.md` | `catalog-pin-abbreviated` (its commit is the staged first commit, 7 digits) |
| `.yidam/catalog/catalog-pin-symbol-missing.md` | `catalog-pin-symbol-missing` (its commit is the staged first commit, in full) |
| `.yidam/catalog/catalog-pin-unchecked.md` with `.yidam/tonpa.toml` | `catalog-pin-unchecked` |
| `.yidam/corpus/concept/verified-unsourced.yml` | `verified-unsourced` |
| `.yidam/corpus/concept/edge-untagged.yml` with `.yidam/corpus/universal.yml` | `edge-untagged` |
| `.yidam/corpus/concept/edge-verified-unsourced.yml` | `edge-verified-unsourced` |
| `.yidam/corpus/concept/edge-standing-unheld.yml` | `edge-standing-unheld` |
| `.yidam/corpus/concept/edge-source-unresolved.yml` | `edge-source-unresolved` |
| `.yidam/corpus/concept/entry-source-unresolved.yml` | `entry-source-unresolved` |
| `.yidam/corpus/concept/source-decision-superseded.yml` with `.yidam/decisions/walk-width.yml` | `source-decision-superseded` (`walk-depth.yml` replaces the record) |
| `.yidam/decisions/supersedes-unresolved.yml` | `supersedes-unresolved` |
| `.yidam/corpus/concept/source-unregistered.yml` | `source-unregistered` |
| the record under `.yidam/decisions` that is named for its check | `decision-uncited` |
| the record under `.yidam/decisions` whose name begins `3f9c1e07`, as `yidam backfill` writes one | `decision-uncited` (counted on the directory) |
| `.yidam/capabilities/calculator-script.glu` with `.yidam/capabilities.toml` | `calculator-script` |

This table names those two decision records without their directory prefix on purpose: a mention of the path from any file would cite the record and silence its finding.

There are no incidental findings. The `catalog-expired` detail counts days to today, so it changes daily; match its check and node, not its text. `catalog-pin-ambiguous` has no case here: it needs two commits sharing a 7-digit prefix, which only a brute-forced commit could provide, and that would break on any edit to this directory.
