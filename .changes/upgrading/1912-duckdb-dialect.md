### The warehouse export writes DuckDB too

**`export --format warehouse --dialect duckdb` writes the contract in DuckDB's SQL (#1912, RFC-0074).**

It writes the DDL, each migration, the breaking file, the feeds and the corpus load.
Without `--dialect`, the export writes what it wrote before.

**What changes for you: nothing, unless you want DuckDB.**
A feed file may now carry `dialect: duckdb`, and a feed without it is BigQuery's.
A DuckDB export lists a BigQuery feed as not rendered, and the reverse.

Each export folder holds one dialect, under `ddl/bigquery/` or `ddl/duckdb/`.
An export of the other dialect into a folder is refused, naming both.
Use a second `--out` folder to try DuckDB beside BigQuery.

A refused type change now names the contract's types, `float` and `string`, not BigQuery's.
