# RFC-0073 — A profile drafts a table's declaration

- **Status:** Implemented
- **Commands:** `catalog profile`
- **Track:** I56
- **Relates to:**
  - #1908 (a dataset entry's `columns:` and `key:` are written by hand, and nothing drafts
    them), whose three questions this answers
  - RFC-0059 (a table is a catalog entry that declares its columns), whose declaration the
    command drafts and whose reader it reuses
  - RFC-0044 (a declared value set), the `values:` a low-cardinality column is offered
  - RFC-0020 (the proposal surface), weighed as the draft's channel and declined (§"Alternatives")
  - RFC-0032 (the reference grammar), the resolution a `ref` column is held to
  - #2033 (a table that opens with `#` lines cannot be declared), which covered 127 of the 281
    measured tables. RFC-0059's amendment answered it: every reader skips a leading `#`
    prelude, and this command's refusal is gone.
- **Versioning layers touched:**
  - **CLI.** One new top-level command, `yidam catalog-profile`. It reads and prints; it
    writes nothing. No lint check, report field or flag of another command changes.
  - **Prelude, report schemas, MCP contract, SDKs.** None.
  - **The bump.** Minor: a new read-only command, and nothing an existing corpus holds reads
    differently.
- **Downstream reference cases:**
  - Measured read-only on 2026-12-03 at `origin/HEAD` (or `HEAD`, where a repository has no
    remote) of 18 derived repositories on the measuring machine, through git and never a
    working tree. The tables sit in five of them: matt-huffman (119 files),
    allen-county-ohio-affordability-2026 (80), ohio-education-funding (64),
    ohio-campaign-finance-2025-2026 (17) and ohio-legislation-tracker (1). The other 13 track no
    `.tsv` or `.csv` file.

## Summary

`yidam catalog-profile <entry>` opens the table a `dataset` catalog entry names, reads every
row, and prints a draft of the entry's `columns:` and `key:`. Each line of the draft carries its
evidence as a YAML comment: rows read, distinct values, empty cells, and a note where a column
almost took a stricter type. A person checks the draft, pastes it into the entry and commits it
with a `catalog:` commit. The command writes nothing.

The draft is held to the reader that will judge it. Before it is printed, it is parsed back
through RFC-0059's declaration reader and checked against the same rows by `table::shape` and by
the resolution `table-ref-unresolved` uses. A draft `lint` would reject is never printed.

RFC-0059 shipped a declaration that nobody has used. Across the 604 `dataset` entries in the
local corpora, none declares `columns:`. This command makes the first declaration cost one
command and a review, not a reading of the file by hand.

## Problem

### 1.1 The declaration has no adopter

RFC-0059 lets a `dataset` entry whose one `file` location names a tracked `.tsv` or `.csv`
declare its columns and key. Three lint checks then hold the file to it. The declaration is
written by hand, by a person reading the file. Nothing opens the file and drafts it.

| Measure | Count |
|---|---|
| `type: dataset` catalog entries | 604 |
| entries carrying `columns:` | 0 |
| entries carrying `key:` | 0 |
| tracked `.tsv`/`.csv` files | 281, in 5 of 18 repositories |
| bytes | 62.4 MB |
| data rows | 649,970 |
| columns | 3,391 |

RFC-0059's own falsifier counts `dataset` entries with `columns:` ninety days after its release.
At the time of this measurement the count is zero. The files are there, and they are wide: 3,391
columns is 3,391 type decisions, each made by reading cells.

### 1.2 What the files hold

Each column was classified by the strictest type every non-empty cell takes, with RFC-0059's
cell grammar: a `number` parses as a number, and a `date` is `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.

| Type, if every non-empty cell must parse | Columns |
|---|---|
| `number` | 1,900 |
| `string` | 1,312 |
| `date` (and not a number) | 56 |
| every cell empty | 123, in 19 files |

109 columns read as both a number and a date. They are years, such as `plan_year`. A number is
the stricter reading of a year, and a year column compares as a number.

The near misses are where a draft helps most, because each is a column a person would type
differently after one look. All are `string` today.

| Near miss | Columns |
|---|---|
| numeric but for sentinel cells (`NA`, `Exempt`, `-`, `(D)`) | 159 |
| at least 95% numeric cells | 47 |
| numeric but for thousands separators | 3 |
| numeric but for `%` | 3 |
| numeric but for `$` | 3 |
| dates in a form a date cell does not take (`MM/DD/YYYY`, ISO date-times) | 21, under 18 column names |

### 1.3 Columns that name nodes

A `ref` column names a corpus node in RFC-0032's grammar, and `table-ref-unresolved` warns on a
cell that names none. Its resolution, in `checks` in `yidam/cli/src/cmd/lint/tables.rs`, reads a
cell through `node_reference` in `yidam/cli/src/computed.rs`. A cell resolves when it is a
`<class>/<name>` reference and `.yidam/corpus/<class>/<name>.yml` is a node of the corpus.

**The first measurement was wrong.** It collected node names only from `.md` files under the
corpus directory. Derived corpora hold their nodes as `.yml` instance files, so it saw the
directories' README files and almost no nodes, and it reported that no column names a node.
The corrected pass reads 11,293 node files, 11,287 of them in the `<class>/<name>.yml` form the
lint resolution reads. Over the 3,268 columns that hold any value:

| Columns whose cells name nodes | Columns |
|---|---|
| every non-empty cell resolves as `table-ref-unresolved` resolves it | 3 |
| some cells resolve, and others do not | 1 |
| every non-empty cell names a node by its bare name only (`lima`, `ohio-governor-2026-general`) | 11 |
| some cells name a node by its bare name only | 5 |

The three resolving columns are in matt-huffman's `crates/dossier/data/`.
`refusal-candidates.tsv`'s `node` column names 57 distinct nodes, all of which exist. All three
files open with `#` lines (§1.4). The eleven bare-name columns include
ohio-campaign-finance-2025-2026's `crates/sos-calculators/data/results-2026.tsv` `node` (61
distinct, every one a node's name) and allen-county-ohio-affordability-2026's
`crates/hud/data/chas_allen_2018_2022.tsv` `place_node`. RFC-0032's grammar does not resolve a
bare name. A `ref` declared on those columns would warn on every cell.

So the columns exist, and the issue's rule for a reference fits them: propose it, then keep it
only if the data agrees. Applied inside one corpus, the data agrees when every cell resolves.

### 1.4 Tables that open with `#` lines

127 of the 281 files (45%) open with `#` lines, 3,533 lines in all. They hold provenance, column
notes and digests. 24 of them have `#` lines inside the body as well. RFC-0059's reader in `table::read`
took line 1 as the header and had no notion of a comment, so none of these files could take a
declaration when this was measured. #2033 recorded this and asked whether the reader should skip
them. Until it was answered, a draft for such a file would have described columns named
`# Adjudicated corpus paragraphs…`, and the profiler refused it. RFC-0059's amendment answered
it: every reader now skips a leading `#` prelude, and the header is the first line after it.

### 1.5 Keys

A `key:` must be unique over every row, because `table-shape` reports each repeat. Among the 281
files:

| Key found by exact search | Files |
|---|---|
| one or more single columns unique over all rows | 138 |
| no single column, and a first unique pair | 58 |
| neither | 85 |

Uniqueness does not choose a key. 83 files have more than one unique column. 40 of the single
unique columns are numbers with names such as `total`, `employment` and `rank`, unique by
accident of a small table. 19 of the 138 single keys are in files under five rows. The columns a
person would choose have names such as `irn`, `fips`, `geoid`, `zip5` and `master_key`.

### 1.6 Closed value sets

RFC-0044's `values:` closes a `string` column to a list. The 1,312 string columns, by distinct
values:

| Distinct | 1 | 2 | 3–5 | 6–10 | 11–20 | 21–50 | >50 |
|---|---|---|---|---|---|---|---|
| Columns | 109 | 176 | 254 | 142 | 98 | 151 | 382 |

A ceiling of N distinct values, with at least two rows per value, offers `values:` on 475 columns
at N=5, 588 at N=10, 602 at N=12 and 649 at N=20. The two-rows-per-value rule removes 12–17% of
the candidates, which are mostly row labels in small tables. Between 10 and 25 the columns are
mixed. `committees.office` has 13 values and is closed. `appropriation-lines.source` has 19 and
is open. Free-text notes have 14 to 19. Cardinality cannot tell a closed set from this year's
values, and a person decides.

### 1.7 Cost

The largest file is ohio-campaign-finance-2025-2026's `receipts.tsv`: 4.6 MB, 74,988 rows and
10 columns. A whole-file profile, with the key and pair search, took about 1.2 seconds in plain
Python. At this scale there is no reason to sample.

## Proposal

### 2.1 The command

```
yidam catalog-profile <entry>
```

`<entry>` is a catalog entry's stem, as a node links to it, or its repository-relative path. The
command reads and prints. It exits 0 with a draft on stdout, and non-zero with a reason on a
refusal. It has no `--format`: the output is text for a person (Open questions, 1).

### 2.2 Refusals

Each refusal names its reason and the rule behind it.

- No catalog entry has that stem or path.
- The entry's `type:` is not `dataset`. RFC-0059 reads `columns:` only on a dataset.
- The entry does not have exactly one `kind: file` location, or the file is missing, untracked,
  or does not end `.tsv` or `.csv`. A vaulted artifact and a Parquet file are refused here, with
  the reason that RFC-0059 declares only a tracked TSV or CSV.
- The self-check fails (§2.6). The refusal prints the first departures.

Four refusals guard the reading itself: a stem that two entries share (the refusal lists their
paths), frontmatter that does not parse, a file that is not UTF-8, and a file `table::read`
cannot read.

### 2.3 Reading

The whole file is read through `table::read`, with the format `Format::of` gives its path. That
is the reader `lint`, `yidam run` and the `#row=` citation use, so the profile sees the rows they
see. Nothing is sampled. Every count is exact, so a drafted key is unique over every row, which
is what `table-shape` requires.

### 2.4 Each column

Columns are drafted in header order. Cells are trimmed, as `table::shape` trims them.

- **`type:`** The first of these that holds, in this order:
  1. `number`, when at least one cell is non-empty and every non-empty cell parses as a number
     cell does in `table::shape`, through `numeric_value`. A number wins over a date, so a year
     is a number.
  2. `date`, when every non-empty cell parses as a date cell does, through `iso_date_parts`.
  3. `ref`, when every non-empty cell resolves to a node of the corpus by the resolution
     `table-ref-unresolved` uses. The command reuses that resolution and does not write a
     second one.
  4. `string`.
- **`required: true`**, when the table has rows and no cell of the column is empty. Omitted
  otherwise.
- **`values:`**, on a `string` column with between 1 and 10 distinct values and at least two
  rows per value. Sorted.
- **`unit:`** is never drafted. Nothing in a cell says what it counts.

Each column's line ends with its evidence as a YAML comment: rows, distinct values, empty cells.
Where one applies, it adds one note, the first of these that holds:

- every cell is empty;
- numeric but for K cells, when more than half the non-empty cells are numbers, naming up to
  three of the distinct values that failed (`NA`, `Exempt`);
- every non-empty cell also reads as a date, on a `number` column that holds years;
- the cells look like dates in a form a date cell does not take, such as `MM/DD/YYYY`. The note
  is given only when at least two thirds of the non-empty cells match `M/D/YYYY`, `YYYY/M/D`
  or an ISO date followed by a time;
- K of N non-empty cells name a node, on a column left `string` because the rest do not;
- every non-empty cell is the bare name of exactly one node, on a column left `string`. The note
  says that a `ref` cell is written `<class>/<name>` and gives one cell's form, such as
  `lima → place/lima`. Where a bare name names nodes in two classes, or only some cells match,
  the note gives the count instead. The cells are never rewritten.

### 2.5 The key

A key is drafted only on a table of 10 rows or more. Below that, uniqueness is an accident of
size (§1.5). Key cells compare as `table::shape` compares them, trimmed.

- A candidate is a column with no empty cell whose values are all distinct.
- One candidate: `key: <name>`, with its evidence.
- More than one: no `key:` line. A comment lists them: "3 columns are unique over all 412 rows:
  irn, name, total — declare one". Uniqueness alone does not choose.
- None: the pairs of columns with no empty cell are searched in header order. One unique pair
  gives `key: [a, b]`. More than one gives a comment with the count and the first three. None
  gives a comment saying that no column or pair is unique. The pair search is skipped on a table
  wider than 40 columns, and the comment says so.

### 2.6 The self-check

Before anything is printed, the draft is rendered as YAML and parsed back through the path
`lint` uses for a catalog entry's frontmatter, into `table::declaration`. That catches what
`shape` does not check: a duplicate or empty column name, a refused type. The parsed declaration
is then run through `table::shape` against the same rows, and each `ref` column's cells through
the ref resolution. Any departure refuses the draft and prints the first departures. A draft
`lint` would reject is never printed.

Scalars are emitted so that the fragment is valid YAML whatever a cell holds, so a value such as
`007`, `yes` or `a: b` survives the round trip as written.

### 2.7 The output

Illustrative, not literal:

```
# yidam catalog-profile sos-receipts — crates/ohio-sos-bulk/extract/receipts.tsv
# 74,988 rows read, whole file. A draft: check each line, then paste it into the entry.
key: [filing_id, line]   # the one column pair unique over all 74,988 rows
columns:
  - { name: filing_id, type: string, required: true }   # 74,988 rows, 12,004 distinct, 0 empty
  - { name: amount, type: number }                        # 74,988 rows, 9,310 distinct, 14 empty
  - { name: status, type: string, required: true, values: [active, closed] }   # 2 distinct
```

When the entry already declares `columns:`, the profile is still printed. A header comment says
that the entry declares a table and that `lint` compares the file with the existing declaration.

When the file opens with a `#` prelude, a header comment says which line the header is and how
many prelude lines sit above it, which every reader skips. A file whose real header is
commented out shows a data line there, and the person uncomments the header.

### 2.8 Tests

- Each refusal of §2.2 exits non-zero with its reason: no entry, a non-`dataset` entry, two
  `file` locations, a missing file, an untracked file, a `.parquet` file and a vault location.
- A file that opens with a `#` prelude is profiled from the header after it, the draft passes
  its self-check, and a header comment names the header's line.
- A column of years drafts `number` with the date note. A column of `YYYY-MM-DD` drafts `date`.
  A column of numbers and `NA` drafts `string` with the note naming `NA`.
- A column whose every cell is a `<class>/<name>` of a node in the fixture corpus drafts `ref`.
  A column where one cell names no node drafts `string`, with the K-of-N note. A column of bare
  node names drafts `string` with the `<class>/<name>` note. A column whose bare names match
  nodes in two classes drafts `string` with the count.
- A low-cardinality column drafts sorted `values:`. A column with 11 distinct values does not,
  and neither does one with fewer than two rows per value.
- One unique column drafts `key:`. Two unique columns draft no key and name both. A unique pair
  drafts `key: [a, b]`. A table of 9 rows drafts no key. A table of 41 columns says the pair
  search was skipped.
- The printed fragment parses back through the catalog frontmatter path into the same
  `Declaration`, for every fixture, and `table::shape` on that declaration reports nothing.
- A value holding `: `, `#`, a leading zero or `yes` survives the round trip.
- An entry that already declares `columns:` prints the profile with the header comment.
- The command writes nothing: the working tree and the index are unchanged after a run.
- The registration gates for a new command pass.

## What this does not touch

- **The catalog entry.** The command prints. A person pastes, reviews and commits.
- **`propose`.** No branch, no commit, no finding (§"Alternatives").
- **Keys between two datasets.** RFC-0059 has no grammar for one, so a found key would have
  nowhere to go.
- **Parquet and vaulted artifacts.** RFC-0059 declares only a tracked TSV or CSV, and a draft
  for another format would describe a declaration that cannot exist.
- **`#` comment lines.** RFC-0059's amendment decides how the reader treats them (#2033). This
  command reads the file as every reader does.
- **A missing-value token.** 159 columns are numeric but for sentinels. RFC-0059 has no token
  that says "this cell is absent", so the draft types them `string` and says why (Open
  questions, 2).
- **The MCP surface.** No tool profiles a table.
- **`unit:`.** Never drafted.

## Migration & compatibility

The command is new and read-only. No corpus file reads differently, and no check, report or
contract changes, so the bump is minor and no upgrade note owes anything. An old binary does not
have the command and says so. A declaration pasted from a draft is plain RFC-0059 YAML, and the
binary that printed it already reads it.

## Alternatives considered

### 4.1 Filing the draft through `propose`

The issue suggests an `open:` draft a person accepts. `propose` is RFC-0020's surface, and
`yidam/cli/src/cmd/propose/mod.rs` states its rule: "nothing merges itself, and nothing
synthesizes". Each of its three acts asserts only what a finding or the corpus's own
declarations already assert. A profile asserts neither. It is a reading of the data, and its
hardest lines are judgements a reading cannot make: whether 13 values are a closed set or this
year's values, which of three unique columns is the key. Filing it as a proposal would give a
synthesis the standing of a finding. Printing it keeps the judgement with the person who pastes
it. Declined.

### 4.2 Sampling 1,000 rows, with a 95% distinct ratio for a key

auto-ontology samples up to 1,000 rows and treats a column as unique at 95% distinct. A key that
is 95% distinct is a key `table-shape` reports on the first repeat: it requires 100% over every
row. A sample cannot show 100%. And the whole file is cheap: 1.2 seconds for the largest table
measured (§1.7). Declined: the profile reads every row.

### 4.3 Never inferring `ref`

A cell can name a node by chance. A `geography` column holding `ohio` matches a node named
`ohio`, and a person reading the draft could take the match for a declaration. Leaving `ref` to
the person would avoid that.

It is declined, for two reasons. The rule is all cells, not most: one cell that names no node
leaves the column `string`, with a note. And the inference uses the reference grammar, which
reads only `<class>/<name>`, so a bare name like `ohio` never resolves (§1.3). Beyond that, the
draft is reviewed before it is pasted, as every other line is.

### 4.4 `ref` by value overlap with another dataset

The issue's foreign-key test checks that two datasets' values overlap and that a join returns a
row. Inside one corpus the test has a sharper form, applied here: every cell resolves to a node.
Between two datasets there is no grammar to hold the result. RFC-0059's `ref` names a node, not
a row of another table, and a candidate key across tables has no declaration to land in. Out of
scope until one exists.

### 4.5 Parquet

The issue names CSV and Parquet. RFC-0059 declares a tracked TSV or CSV, and none of the 18
measured repositories tracks a `.parquet` file. A Parquet profile would draft a declaration no entry can carry.
Declined.

### 4.6 Profiling a vaulted artifact

The issue names a vaulted artifact. RFC-0059 declares only tracked bytes, and a calculator still
cannot read the vault as a table. A profile of vaulted bytes would draft a declaration `lint`
rejects. Declined, with the refusal saying why.

### 4.7 Skipping a leading `#` run in the profiler alone

The profiler could skip the comment lines and draft the columns below them. `lint` would then
read the same file with the `#` line as its header and reject the declaration. The skip belongs
in `table::read`, where every reader gets it, and that is #2033's decision. It is where the skip
went: RFC-0059's amendment puts it in `table::read` and both kits, and the profiler gained
nothing of its own.

## Expected effect, and the falsifier

**Expected.** The 154 measured files that open with a header line can each be profiled in one
command, and since RFC-0059's amendment so can the 101 whose header follows a `#` prelude. One of them has rows of the wrong width, and the self-check refuses it with the lines. ohio-campaign-finance-2025-2026, whose calculators read 17 tables, declares them from
drafts. Since RFC-0059's amendment (#2033) the reader skips a leading `#` prelude, so the three
columns of §1.3 that name nodes in RFC-0032's grammar draft as `ref` with no further change.

**The falsifier.** Ninety days after the release, count `dataset` entries with `columns:` across
the local corpora. If the count is still zero, the cost of writing a declaration was not what
kept corpora from declaring, and the command is removed in the next major. If declarations
exist, count how many lines of each differ from the draft for its file. If most drafted `values:`
lists were removed, the ceiling of 10 is wrong.

## Open questions

1. **JSON output.** A `--format json` would let a script or an agent read the draft. Written: text
   only, because the draft's consumer is a person, and the evidence comments are the part a
   script would drop.
2. **A missing-value token.** 159 columns are numeric but for sentinels. Should RFC-0059 gain a
   per-column token that reads as an empty cell, so that `NA` in a `number` column passes?
   Written: no. The draft says which cells failed, and the decision is RFC-0059's.
3. **Bare node names.** Eleven columns name a node in every cell by its bare name. Should the
   draft say so? Answered: yes, in a note, and only where each bare name names exactly one node,
   so the note never chooses between two classes. The column stays `string`: whether to rewrite
   the cells as `<class>/<name>` is the person's call.
4. **The `values:` ceiling.** 10 distinct values with two rows each is a guess drawn from §1.6.
   Written: 10, revisited by the falsifier's second count.
