# RFC-0074 — DuckDB is the second warehouse dialect

- **Status:** Implemented
- **Surface:** `path yidam/cli/src/warehouse/duckdb.rs`, `path yidam/cli/tests/suite/warehouse_duckdb.rs`
- **Track:** I57
- **Relates to:**
  - #1912 (a second warehouse dialect, DuckDB first)
  - RFC-0049 (the warehouse contract), whose open question Q4 this answers
- **Versioning layers touched:**
  - **CLI.** `export --format warehouse` gains `--dialect`, `bigquery` or `duckdb`, defaulting
    to `bigquery` (§1). A feed file may carry `dialect:` (§5). Both are new and optional, so
    the bump is minor.
  - **Contract.** `contract.json` does not change. Its format version stays 1.
  - **Messages.** A type change is described in the contract's own type names, `float` and
    `string`, where it used BigQuery's (§7).
  - **Tooling.** `mise.toml` pins the `duckdb` CLI, so the suite can run what it emits (§8).
- **Downstream reference case:**
  - The suite's DuckDB corpus, `warehouse_duckdb.rs`: one class with a value set, a date and a
    number, one edge read from a nested list, two feeds and the corpus's own nodes. Every file
    the export writes is run by the pinned `duckdb` CLI, twice where a re-run must add nothing.

## Summary

`yidam export --format warehouse --dialect duckdb` writes the contract RFC-0049 derives in
DuckDB's SQL: the initial DDL, each additive migration, the breaking statements for review,
each feed's load script and the corpus's load script. The contract, its diff and its feed plan
are shared with BigQuery. Only the text differs. DuckDB runs in-process, so the suite executes
every file it writes, which no test could do for BigQuery.

## Problem

RFC-0049 left Q4 open: "Should dialects beyond BigQuery follow?" It also claimed the contract
was dialect-free and the renderers per dialect. Nothing tested the claim, because only one
renderer existed. It also could not test the SQL itself: BigQuery has no local engine, so the
suite compared text against goldens and never ran any of it.

A second dialect answers both. If it can be added without reshaping the contract, the claim
holds. If the dialect runs in-process, the suite can run what it emits. DuckDB is the only
candidate that does both. Snowflake and Postgres need a server, and nobody has asked for
either.

## Proposal

### 1. The dialect is chosen at export

`--dialect` takes `bigquery` or `duckdb`, and `bigquery` is the default, so every existing
invocation writes what it wrote before. The flag applies to `--format warehouse` only. The
`textql` format stays BigQuery's: TextQL reads BigQuery, and its pages name BigQuery types.

The migrations live under `ddl/<dialect>/`, so a BigQuery export keeps `ddl/bigquery/` and a
DuckDB export writes `ddl/duckdb/`. The ownership rules of RFC-0049 §4 hold unchanged: what is
under the dialect's `ddl/` folder is history and is never removed.

### 2. Types

| Contract | BigQuery | DuckDB |
| --- | --- | --- |
| `string` | `STRING` | `VARCHAR` |
| `float` | `FLOAT64` | `DOUBLE` |
| `date` | `DATE` | `DATE` |
| `timestamp` | `TIMESTAMP` | `TIMESTAMPTZ` |

`TIMESTAMPTZ` is DuckDB's instant, which is what BigQuery's `TIMESTAMP` holds.
`current_timestamp` returns one, so `_loaded_at` needs no cast.

### 3. The DDL

Each table is `CREATE TABLE IF NOT EXISTS`, with identifiers double-quoted and unqualified.
The file runs against a database and writes into its default schema, the way the BigQuery file
runs against a default dataset. Descriptions become `COMMENT ON TABLE` and `COMMENT ON COLUMN`
statements, since DuckDB has no `OPTIONS`. Each statement is safe to run again.

The primary key is declared plainly. DuckDB enforces it where BigQuery only records it, so a
duplicate that BigQuery would hold is refused at the insert. The feed SQL's own duplicate check
(§5) runs first and names the key, so the refusal a person sees is the same in both dialects.

A value set is seeded from a `VALUES` list, guarded by `NOT IN` as BigQuery's is.

### 4. Migrations and breaking changes

The diff is RFC-0049 §6's and is not rendered differently. An additive migration adds a column
with `ADD COLUMN IF NOT EXISTS`, drops a `NOT NULL` and seeds new values. DuckDB can do two
things BigQuery cannot, and the breaking file uses both:

- **A column becomes required.** DuckDB has `SET NOT NULL`, which fails while any row is null.
  The statement is written, under the query that counts those rows.
- **A column changes type.** `SET DATA TYPE` casts every value, and fails on the first that
  does not cast. Nothing changes when it fails.

A required column added to a loaded table is added nullable in both dialects, since no value
exists for the rows already there. The breaking file says to run `SET NOT NULL` once a feed
has supplied one. Metrics and bounds write no statement in either.

### 5. Feeds

A feed's expressions are SQL its author wrote for one engine, so they do not translate. A feed
file therefore says which engine it targets:

```yaml
feed: gcp-cai
dialect: duckdb   # absent means bigquery
```

The export renders the feeds of its own dialect. A feed of another dialect is still checked
against the contract, and then listed as not rendered, by name and dialect. It is not refused:
trying a contract in DuckDB should not need every BigQuery feed rewritten first.

Each DuckDB load script is one transaction. It stages the landing rows in a temporary table,
fails on a duplicate key or an undeclared value with `error()`, and merges with `MERGE INTO`.
Each check writes its result into a temporary table, so a check that passes prints nothing and
a clean run is silent.
Under `mode: snapshot` it deletes, with `WHEN NOT MATCHED BY SOURCE`, the rows of its origin
that landing no longer holds. A failed check rolls the whole load back. `current_timestamp` is
fixed for the transaction, so every row of one run carries one `_loaded_at`, which is why the
BigQuery script declares a variable.

An edge's `unnest:` becomes a lateral `unnest()`. Its `as:` names the element, which a DuckDB
expression then reads by field, as `nic.network`.

The plan writes one expression of its own: a date's precision, `day` when the feed maps none.
It is quoted the way the feed's dialect quotes a string. DuckDB reads BigQuery's `"day"` as a
column name.

### 6. The corpus as a feed

`--with-corpus` writes each table's rows as NDJSON, as it does for BigQuery. The DuckDB script
reads that file itself, with `read_json` and the table's column types. It needs no schema file
and no staging table, so the DuckDB folder holds neither. `load.sh` runs each table's script
with `duckdb -bail "$DATABASE"`, classes before links, in the contract's order. `DATABASE` is
the database file, and a relative path is read from where `load.sh` was started.

### 7. What had to change, and what was only added

Q4's real question was whether the boundary RFC-0049 drew was clean. Three things crossed it:

- **The history folder** was a constant, `ddl/bigquery/`. It is now the dialect's.
- **A type change's message** named BigQuery's types. It now names the contract's, so the
  refusal reads the same whichever dialect is exported.
- **The corpus renderer** called BigQuery's script and schema writers by name. It now asks the
  dialect for the files beside the NDJSON.

Everything else was an addition: one renderer module, one flag and one optional key. The
contract, the diff, the feed plan and the ownership rules are untouched. The fourth crossing,
`contract.rs`'s reserved prefixes, is kept on purpose. The contract refuses every name any
dialect reserves, so one contract places in each.

### 8. The suite runs the SQL

`mise.toml` pins the `duckdb` CLI, the way it pins `kustomize` for the cluster tests. The suite
exports a small corpus to DuckDB and runs each file the export wrote against a fresh database:

- The init script, twice. The second run adds nothing.
- A migration after a property is added, and the breaking file after one is made required.
- Both feeds against landing tables the test creates, twice. The second run changes no row.
- A snapshot feed after a landing row is deleted. The row goes, and another origin's rows stay.
- A feed whose landing holds an undeclared value, then one that holds a key twice. Each script
  fails naming the value or the key, and no row changes.
- `load.sh` over `--with-corpus`. Every node is a row.

The test fails when `duckdb` is not on the path. Skipping would let a machine without it read
as a pass.

### 9. Not in v1

- **Dialect translation of feed expressions.** A feed is written for one engine (§5).
- **A database file.** The export writes SQL and runs none of it, as RFC-0049 says.
- **Postgres and Snowflake.** Both now cost one renderer module. Neither has a user.

## What this does not touch

- **`contract.json`.** It has no dialect, and its format version stays 1.
- **The `textql` export**, which stays BigQuery's.
- **The diff and the breaking-change refusal.** A change is breaking in both dialects or in
  neither.

## Migration & compatibility

Without `--dialect`, the export writes byte for byte what it wrote before, with one exception.
A refused type change names `float` and `string` instead of `FLOAT64` and `STRING`. No
generated file carries that message, so no file changes.

A folder holds one dialect. An export into a folder whose history is another dialect's is
refused, naming both. Without that, a DuckDB export over a BigQuery folder would number its
first file `0001_init` after a contract that already has a history.

## Alternatives considered

- **A dialect key in `contract.json`.** It would make the folder's dialect explicit. It would
  also change the format every reader parses, for a fact the folder layout already states.
- **Refusing a feed of another dialect.** Safer against a forgotten feed, and it makes DuckDB
  useless for a corpus whose feeds are BigQuery's. The skipped feed is printed instead.
- **The `duckdb` crate in the binary**, so `export` could run its own output. Rejected: the
  export runs nothing, and the crate is a C++ build in every release.

## Open questions

1. **Should a feed carry one set of expressions per dialect?** A team testing in DuckDB and
   loading in BigQuery keeps two feed files today. Written: one file per dialect.
2. **Should `--dialect` reach `textql`?** TextQL reads BigQuery today. Written: no.
