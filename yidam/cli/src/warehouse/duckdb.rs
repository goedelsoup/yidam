//! RFC-0074: the RFC-0049 contract in DuckDB's dialect.
//!
//! The same plan as [`super::bigquery`], in DuckDB's SQL: double-quoted identifiers,
//! single-quoted strings, `COMMENT ON` for descriptions, and each load script one
//! transaction. DuckDB runs in-process, so the suite runs every file this module writes.

use std::fmt::Write as _;

use super::contract::{Column, ColumnType, Contract, Table, TableKind, PRECISION_SUFFIX};
use super::corpus::TableRows;
use super::evolution::{Additive, Breaking, Diff};
use super::feeds::{ClassLoad, EdgeLoad, Feed, Mode, CORPUS_ORIGIN};
use super::MARKER;

pub(crate) fn type_name(ty: ColumnType) -> &'static str {
    match ty {
        ColumnType::String => "VARCHAR",
        ColumnType::Float => "DOUBLE",
        ColumnType::Date => "DATE",
        // DuckDB's instant: what BigQuery's TIMESTAMP holds, and what current_timestamp is.
        ColumnType::Timestamp => "TIMESTAMPTZ",
    }
}

/// A standard SQL string literal: single-quoted, a quote doubled, nothing else escaped.
pub(crate) fn string_literal(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// A double-quoted identifier, a quote doubled.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn column(c: &Column) -> String {
    let not_null = if c.required { " NOT NULL" } else { "" };
    format!("{} {}{not_null}", quoted(&c.name), type_name(c.ty))
}

/// The `COMMENT ON COLUMN` that carries a column's description, if it has one.
fn comment_column(out: &mut String, table: &str, c: &Column) {
    if !c.description.is_empty() {
        let _ = writeln!(
            out,
            "COMMENT ON COLUMN {}.{} IS {};",
            quoted(table),
            quoted(&c.name),
            string_literal(&c.description)
        );
    }
}

fn create_table(out: &mut String, t: &Table) {
    let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {} (", quoted(&t.name));
    for c in &t.columns {
        let _ = writeln!(out, "  {},", column(c));
    }
    let key: Vec<String> = t.primary_key.iter().map(|k| quoted(k)).collect();
    // DuckDB enforces the key. The feed SQL's duplicate check runs first and names the row.
    let _ = writeln!(out, "  PRIMARY KEY ({})", key.join(", "));
    let _ = writeln!(out, ");");
    if !t.description.is_empty() {
        let _ = writeln!(
            out,
            "COMMENT ON TABLE {} IS {};",
            quoted(&t.name),
            string_literal(&t.description)
        );
    }
    for c in &t.columns {
        comment_column(out, &t.name, c);
    }
}

/// Insert the declared values a vocab table does not already hold, so a re-run adds nothing.
fn seed_vocab(out: &mut String, table: &str, values: &[String]) {
    let list: Vec<String> = values
        .iter()
        .map(|v| format!("({})", string_literal(v)))
        .collect();
    let _ = writeln!(
        out,
        "INSERT INTO {name} (\"value\")\nSELECT v FROM (VALUES {list}) AS s(v)\n\
         WHERE v NOT IN (SELECT \"value\" FROM {name});",
        name = quoted(table),
        list = list.join(", ")
    );
}

/// The initial DDL: every table, then every value set's rows.
///
/// Identifiers are unqualified, so the script writes into the database's default schema, the
/// way the BigQuery file writes into the job's default dataset.
pub(crate) fn render_init(contract: &Contract) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "-- {MARKER}");
    out.push_str(
        "--\n\
         -- The RFC-0049 warehouse contract, DuckDB dialect (RFC-0074). Identifiers are\n\
         -- unqualified: run this against the database the contract lives in, for example\n\
         --   duckdb -bail warehouse.duckdb < 0001_init.sql\n",
    );
    for t in &contract.tables {
        out.push('\n');
        create_table(&mut out, t);
    }
    for t in &contract.tables {
        if let TableKind::Vocab { values, .. } = &t.kind {
            out.push('\n');
            seed_vocab(&mut out, &t.name, values);
        }
    }
    out
}

/// An additive migration (RFC-0049 §6): each statement guarded, so a second run adds nothing.
pub(crate) fn render_migration(name: &str, diff: &Diff) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "-- {MARKER}");
    let _ = writeln!(
        out,
        "--\n-- Migration {name}: run it after every earlier file in this directory, in order.\n\
         -- What changed in the ontology since the last export:"
    );
    for change in &diff.additive {
        let _ = writeln!(out, "--   {}", change.describe());
    }
    for change in &diff.additive {
        out.push('\n');
        match change {
            Additive::CreateTable(t) => {
                create_table(&mut out, t);
                if let TableKind::Vocab { values, .. } = &t.kind {
                    seed_vocab(&mut out, &t.name, values);
                }
            }
            Additive::AddColumn { table, column: c } => {
                let _ = writeln!(
                    out,
                    "ALTER TABLE {} ADD COLUMN IF NOT EXISTS {};",
                    quoted(table),
                    column(c)
                );
                comment_column(&mut out, table, c);
            }
            Additive::DropNotNull { table, column } => {
                let _ = writeln!(
                    out,
                    "ALTER TABLE {} ALTER COLUMN {} DROP NOT NULL;",
                    quoted(table),
                    quoted(column)
                );
            }
            Additive::AddValues { table, values } => seed_vocab(&mut out, table, values),
        }
    }
    out
}

/// The breaking statements `--allow-breaking` writes for review. yidam never runs them, and
/// nothing in a pipeline should: each one alters or discards rows somebody loaded.
pub(crate) fn render_breaking(name: &str, breaking: &[Breaking]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "-- {MARKER}");
    let _ = writeln!(
        out,
        "--\n-- Breaking changes {name}, written because the export was run with \
         --allow-breaking.\n\
         -- Review each statement against the rows the table holds before running any of it.\n\
         -- A rename arrives as a removal here and an addition in the migration of the same\n\
         -- number; to keep the data, copy the old column into the new before dropping it."
    );
    for change in breaking {
        let _ = writeln!(out, "\n-- {}", change.describe());
        match change {
            Breaking::DropTable { table } => {
                let _ = writeln!(out, "DROP TABLE IF EXISTS {};", quoted(table));
            }
            Breaking::DropColumn { table, column } => {
                let _ = writeln!(
                    out,
                    "ALTER TABLE {} DROP COLUMN IF EXISTS {};",
                    quoted(table),
                    quoted(column)
                );
            }
            Breaking::TypeChange {
                table, column, to, ..
            } => {
                let _ = writeln!(
                    out,
                    "-- DuckDB casts every value, and fails on the first that does not cast,\n\
                     -- changing nothing.\n\
                     ALTER TABLE {} ALTER COLUMN {} SET DATA TYPE {};",
                    quoted(table),
                    quoted(column),
                    type_name(*to)
                );
            }
            Breaking::Tightened { table, column } => {
                let _ = writeln!(
                    out,
                    "-- This fails while any row holds no value for the column. Those rows:\n\
                     -- SELECT count(*) FROM {table} WHERE {column} IS NULL;\n\
                     ALTER TABLE {table} ALTER COLUMN {column} SET NOT NULL;",
                    table = quoted(table),
                    column = quoted(column)
                );
            }
            Breaking::RequiredAdded { table, column: c } => {
                let mut nullable = c.clone();
                nullable.required = false;
                let _ = writeln!(
                    out,
                    "-- The rows already loaded have no value for it, so it is added nullable.\n\
                     -- Once a feed has supplied one for every row, make it required:\n\
                     -- ALTER TABLE {table} ALTER COLUMN {name} SET NOT NULL;\n\
                     ALTER TABLE {table} ADD COLUMN IF NOT EXISTS {};",
                    column(&nullable),
                    table = quoted(table),
                    name = quoted(&c.name)
                );
                comment_column(&mut out, table, c);
            }
            Breaking::ValueRemoved { table, value } => {
                let _ = writeln!(
                    out,
                    "DELETE FROM {} WHERE \"value\" = {};",
                    quoted(table),
                    string_literal(value)
                );
            }
            Breaking::MetricRemoved { .. } | Breaking::MetricRedefined { .. } => {
                let _ = writeln!(
                    out,
                    "-- A metric is a query over the table, not a column of it, so there is no \
                     statement.\n-- Review the queries and dashboards that read it under \
                     this name."
                );
            }
            Breaking::BoundLoosened { .. } => {
                let _ = writeln!(
                    out,
                    "-- DuckDB holds no constraint for a bound, so there is no statement.\n\
                     -- Review the joins that relied on it: a lost ceiling lets a join fan \
                     out,\n-- and a lost floor lets an inner join drop rows."
                );
            }
            Breaking::AcyclicRemoved { .. } => {
                let _ = writeln!(
                    out,
                    "-- A declaration of no loops is not held by the table, so there is no \
                     statement.\n-- Review the recursive queries that dropped their depth \
                     guard because of it."
                );
            }
        }
    }
    out
}

/// The header every load script opens with, ending in the `BEGIN` its `COMMIT` closes: what
/// it loads, and what must be substituted.
fn feed_header(out: &mut String, feed: &Feed, what: &str) {
    let _ = writeln!(out, "-- {MARKER}");
    let _ = writeln!(out, "--");
    let _ = writeln!(out, "-- Feed `{}`: {what}.", feed.name);
    if !feed.description.is_empty() {
        let about = feed
            .description
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(out, "-- {about}");
    }
    let mode = match feed.mode {
        Mode::Snapshot => "snapshot: rows of this origin that landing no longer holds are deleted",
        Mode::Append => "append: rows are upserted and never deleted",
    };
    let _ = writeln!(out, "-- Mode: {mode}.");
    if feed.parameters.is_empty() {
        let _ = writeln!(out, "-- Parameters: none.");
    } else {
        let _ = writeln!(
            out,
            "-- Parameters, to substitute before running (nothing else here is a template):"
        );
        for (name, about) in &feed.parameters {
            let about = about.split_whitespace().collect::<Vec<_>>().join(" ");
            let _ = writeln!(out, "--   ${{{name}}}  {about}");
        }
    }
    let _ = writeln!(
        out,
        "-- Run against the contract's database, as 0001_init.sql is. It is one transaction: a\n\
         -- failed check rolls the whole load back, and every row it writes has one _loaded_at."
    );
    out.push_str("\nBEGIN TRANSACTION;\n\n");
}

fn from_clause(c: &ClassLoad, edge: Option<&EdgeLoad>) -> String {
    let mut s = format!("FROM {}", c.from);
    if let Some(unnest) = edge.and_then(|e| e.unnest.as_deref()) {
        let _ = write!(s, ",\n  unnest({unnest})");
        // DuckDB names an unnested column by the alias's column list, not the table alias.
        if let Some(alias) = edge.and_then(|e| e.alias.as_deref()) {
            let _ = write!(s, " AS _unnest({alias})");
        }
    }
    if let Some(filter) = &c.filter {
        let _ = write!(s, "\nWHERE ({filter})");
    }
    s
}

/// What a check's `error()` is selected into. A bare `SELECT` would print an empty result for
/// every check that passes. Written into a table, a check prints nothing unless it fails.
const CHECK: &str = "CREATE OR REPLACE TEMP TABLE _checked AS";

/// Fail the load if any key in `_staged` occurs twice, naming it. The enforced key would
/// refuse the insert anyway, without saying which row.
fn duplicate_check(out: &mut String, table: &str, key: &[&str]) {
    let cols: Vec<String> = key.iter().map(|k| quoted(k)).collect();
    let message = format!(
        "{table}: landing holds {} more than once ({})",
        key.iter().map(|_| "'{}'").collect::<Vec<_>>().join(", "),
        key.join(", ")
    );
    let _ = writeln!(
        out,
        "{CHECK}\nSELECT error(format({}, {}))\nFROM _staged\nGROUP BY {}\nHAVING count(*) > 1\nLIMIT 1;\n",
        string_literal(&message),
        cols.join(", "),
        cols.join(", "),
    );
}

fn merge(out: &mut String, feed: &Feed, table: &str, key: &[&str], set: &[&str], source: &str) {
    let origin = string_literal(&feed.name);
    let on: Vec<String> = key
        .iter()
        .map(|k| format!("T.{k} = S.{k}", k = quoted(k)))
        .collect();
    let mut update: Vec<String> = set
        .iter()
        .map(|c| format!("{c} = S.{c}", c = quoted(c)))
        .collect();
    update.push("\"_loaded_at\" = current_timestamp".into());
    update.push(format!("\"_source\" = {source}"));
    let mut insert: Vec<String> = key.iter().chain(set).map(|c| quoted(c)).collect();
    insert.extend(["\"_origin\"", "\"_loaded_at\"", "\"_source\""].map(String::from));
    let mut values: Vec<String> = key
        .iter()
        .chain(set)
        .map(|c| format!("S.{}", quoted(c)))
        .collect();
    values.extend([
        origin.clone(),
        "current_timestamp".into(),
        source.to_string(),
    ]);

    let _ = writeln!(out, "MERGE INTO {} AS T\nUSING _staged AS S", quoted(table));
    let _ = writeln!(out, "ON {} AND T.\"_origin\" = {origin}", on.join(" AND "));
    let _ = writeln!(out, "WHEN MATCHED THEN\n  UPDATE SET {}", update.join(", "));
    let _ = writeln!(
        out,
        "WHEN NOT MATCHED THEN\n  INSERT ({})\n  VALUES ({})",
        insert.join(", "),
        values.join(", ")
    );
    if feed.mode == Mode::Snapshot {
        // RFC-0049 §3.3, step 4: delete this origin's rows that landing no longer holds.
        let _ = writeln!(
            out,
            "WHEN NOT MATCHED BY SOURCE AND T.\"_origin\" = {origin} THEN\n  DELETE"
        );
    }
    out.truncate(out.trim_end().len());
    out.push_str(";\n");
}

/// Drop the staging tables and commit: the end of every load script that staged rows.
fn finish(out: &mut String) {
    out.push_str("\nDROP TABLE _staged;\nDROP TABLE IF EXISTS _checked;\n\nCOMMIT;\n");
}

fn class_script(feed: &Feed, c: &ClassLoad) -> String {
    let mut out = String::new();
    feed_header(
        &mut out,
        feed,
        &format!("class `{}` into `{}`", c.class, c.table),
    );

    // 1. Cast each expression to its contract type.
    let mut select = vec![format!("  CAST({} AS VARCHAR) AS \"id\"", c.id)];
    for m in &c.columns {
        select.push(format!(
            "  CAST({} AS {}) AS {}",
            m.expr,
            type_name(m.ty),
            quoted(&m.column)
        ));
    }
    let _ = writeln!(
        out,
        "CREATE OR REPLACE TEMP TABLE _staged AS\nSELECT\n{}\n{};\n",
        select.join(",\n"),
        from_clause(c, None)
    );
    duplicate_check(&mut out, &c.table, &["id"]);

    // 2. Fail on a value outside its declared set, naming it.
    for m in &c.columns {
        value_check(
            &mut out,
            &c.table,
            &m.column,
            m.values.as_deref(),
            m.precision,
        );
    }

    // 3. Merge on (id, _origin); 4. under snapshot, delete what landing no longer holds.
    let set: Vec<&str> = c.columns.iter().map(|m| m.column.as_str()).collect();
    merge(&mut out, feed, &c.table, &["id"], &set, &constant_source(c));
    finish(&mut out);
    out
}

/// A feed's `_source`: the one catalog slug its class mapping names, for every row.
fn constant_source(c: &ClassLoad) -> String {
    c.source
        .as_deref()
        .map_or("NULL".to_string(), string_literal)
}

/// Fail the load on a staged value outside the column's declared set, naming it. A column
/// with no set, `values` or `precision`, is not checked.
fn value_check(out: &mut String, table: &str, column: &str, values: Option<&str>, precision: bool) {
    let allowed = if let Some(vocab) = values {
        format!("(SELECT \"value\" FROM {})", quoted(vocab))
    } else if precision {
        "('year', 'month', 'day')".to_string()
    } else {
        return;
    };
    let _ = writeln!(
        out,
        "{CHECK}\nSELECT error(format({}, v))\nFROM (SELECT DISTINCT {} AS v FROM _staged)\n\
         WHERE v IS NOT NULL AND v NOT IN {allowed}\nLIMIT 1;\n",
        string_literal(&format!("{table}.{column}: '{{}}' is not a declared value")),
        quoted(column),
    );
}

fn edge_script(feed: &Feed, c: &ClassLoad, e: &EdgeLoad) -> String {
    let mut out = String::new();
    feed_header(
        &mut out,
        feed,
        &format!(
            "edge `{}` of class `{}` into `{}`",
            e.relationship, c.class, e.table
        ),
    );
    // A row whose `dst_id` is null links to nothing, so it is not a link.
    let _ = writeln!(
        out,
        "CREATE OR REPLACE TEMP TABLE _staged AS\nSELECT DISTINCT * FROM (\nSELECT\n  CAST({} AS \
         VARCHAR) AS \"src_id\",\n  CAST({} AS VARCHAR) AS \"dst_id\"\n{}\n)\nWHERE \"src_id\" IS \
         NOT NULL AND \"dst_id\" IS NOT NULL;\n",
        c.id,
        e.dst_id,
        from_clause(c, Some(e))
    );
    merge(
        &mut out,
        feed,
        &e.table,
        &["src_id", "dst_id"],
        &[],
        &constant_source(c),
    );
    finish(&mut out);
    out
}

/// Every feed's load scripts, as output-relative path and text: one per mapped class and one
/// per mapped edge, under `feeds/<feed>/<table>.sql`.
pub(crate) fn render_feeds(feeds: &[Feed]) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for feed in feeds {
        for c in &feed.classes {
            files.push((
                format!("feeds/{}/{}.sql", feed.name, c.table),
                class_script(feed, c),
            ));
            for e in &c.edges {
                files.push((
                    format!("feeds/{}/{}.sql", feed.name, e.table),
                    edge_script(feed, c, e),
                ));
            }
        }
    }
    files
}

/// The load script for one table of the `corpus` feed (RFC-0049 §3.4): the table's NDJSON,
/// read where it lies, through the feed SQL's checks and `MERGE`, as a snapshot. A table the
/// corpus holds no rows for reads nothing and deletes its `corpus` rows.
pub(crate) fn corpus_script(table: &Table, commit: &str, has_rows: bool) -> String {
    let feed = Feed {
        name: CORPUS_ORIGIN.to_string(),
        dialect: super::Dialect::DuckDb,
        description: format!(
            "The corpus's own nodes, read at commit {commit}. Run by load.sh, from this \
             directory, since it reads {}.ndjson beside it.",
            table.name
        ),
        mode: Mode::Snapshot,
        parameters: Default::default(),
        classes: Vec::new(),
    };
    let (what, key): (String, &[&str]) = match &table.kind {
        TableKind::Edge {
            class,
            relationship,
            ..
        } => (
            format!(
                "edge `{relationship}` of class `{class}` into `{}`",
                table.name
            ),
            &["src_id", "dst_id"],
        ),
        TableKind::Class { class } | TableKind::Vocab { class, .. } => {
            (format!("class `{class}` into `{}`", table.name), &["id"])
        }
    };
    let mut out = String::new();
    feed_header(&mut out, &feed, &what);
    if !has_rows {
        let _ = writeln!(
            out,
            "-- The corpus holds no rows for this table, so nothing is read and every row of \
             this origin goes.\nDELETE FROM {} WHERE \"_origin\" = {};\n\nCOMMIT;",
            quoted(&table.name),
            string_literal(CORPUS_ORIGIN)
        );
        return out;
    }
    let columns: Vec<String> = super::corpus::staged_columns(table)
        .map(|c| format!("{}: '{}'", string_literal(&c.name), type_name(c.ty)))
        .collect();
    let _ = writeln!(
        out,
        "CREATE OR REPLACE TEMP TABLE _staged AS\nSELECT * FROM read_json(\n  {},\n  \
         format = 'newline_delimited',\n  columns = {{{}}}\n);\n",
        string_literal(&format!("{}.ndjson", table.name)),
        columns.join(", ")
    );
    duplicate_check(&mut out, &table.name, key);
    let set: Vec<&str> = super::corpus::staged_columns(table)
        .filter(|c| !key.contains(&c.name.as_str()) && c.name != "_source")
        .map(|c| c.name.as_str())
        .collect();
    for c in super::corpus::staged_columns(table) {
        let precision = c.property.is_some()
            && c.name.ends_with(PRECISION_SUFFIX)
            && c.ty == ColumnType::String;
        value_check(
            &mut out,
            &table.name,
            &c.name,
            c.values.as_deref(),
            precision,
        );
    }
    merge(&mut out, &feed, &table.name, key, &set, "S.\"_source\"");
    finish(&mut out);
    out
}

/// `load.sh`: run each table's script against the database. Class tables come before link
/// tables, in the contract's order.
pub(crate) fn corpus_runner(tables: &[TableRows]) -> String {
    let mut out = String::from("#!/bin/sh\n");
    let _ = writeln!(out, "# {MARKER}");
    out.push_str(
        "#\n\
         # Loads the corpus's own rows, the feed `corpus`, into the contract's tables. Run it from\n\
         # anywhere, after ddl/duckdb/ has been applied, with DATABASE naming the database file:\n\
         #\n\
         #   DATABASE=warehouse.duckdb sh load.sh\n\
         #\n\
         # Each table's .sql reads the NDJSON beside it and merges it in one transaction. A table\n\
         # with no .ndjson has no corpus rows, and its .sql deletes them.\n\
         set -eu\n\
         : \"${DATABASE:?set DATABASE to the database file the contract lives in}\"\n\
         case \"$DATABASE\" in /*) ;; *) DATABASE=\"$PWD/$DATABASE\" ;; esac\n\
         cd \"$(dirname \"$0\")\"\n",
    );
    for t in tables {
        let _ = writeln!(out, "\nduckdb -bail \"$DATABASE\" < {}.sql", t.table.name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::warehouse::contract::{derive, tests::class};
    use crate::warehouse::feeds::{resolve, tests as feed};

    fn cai(text: &str) -> Vec<(String, String)> {
        let feeds = resolve(
            &[feed::source("gcp-cai", text)],
            &feed::contract(),
            &feed::catalog(),
        )
        .unwrap();
        render_feeds(&feeds)
    }

    #[test]
    fn each_contract_type_has_its_duckdb_name() {
        assert_eq!(type_name(ColumnType::String), "VARCHAR");
        assert_eq!(type_name(ColumnType::Float), "DOUBLE");
        assert_eq!(type_name(ColumnType::Date), "DATE");
        assert_eq!(type_name(ColumnType::Timestamp), "TIMESTAMPTZ");
    }

    #[test]
    fn a_string_literal_doubles_a_quote_and_nothing_else() {
        assert_eq!(string_literal(r"it's \n"), r"'it''s \n'");
        assert_eq!(quoted("a\"b"), "\"a\"\"b\"");
    }

    #[test]
    fn a_description_is_a_comment_and_the_key_is_enforced() {
        let sql = render_init(
            &derive(&[class(
                "thing",
                "description: It's a thing.\nproperties:\n  - name: size\n    type: number\n    \
                 required: true\n    description: Disk size in 'GB'\n",
            )])
            .unwrap(),
        );
        assert!(sql.contains("  \"size\" DOUBLE NOT NULL,\n"), "{sql}");
        assert!(
            sql.contains("  PRIMARY KEY (\"id\", \"_origin\")\n);\n"),
            "{sql}"
        );
        assert!(
            sql.contains("COMMENT ON TABLE \"thing\" IS 'It''s a thing.';"),
            "{sql}"
        );
        assert!(
            sql.contains("COMMENT ON COLUMN \"thing\".\"size\" IS 'Disk size in ''GB''';"),
            "{sql}"
        );
        assert!(!sql.contains("NOT ENFORCED"), "{sql}");
        assert_eq!(sql.lines().next(), Some(format!("-- {MARKER}").as_str()));
    }

    #[test]
    fn a_vocab_seed_is_idempotent_by_construction() {
        let sql = render_init(
            &derive(&[class(
                "thing",
                "properties:\n  - name: s\n    type: string\n    values: [a, b]\n",
            )])
            .unwrap(),
        );
        assert!(
            sql.contains(
                "INSERT INTO \"vocab_thing__s\" (\"value\")\nSELECT v FROM (VALUES ('a'), ('b')) \
                 AS s(v)\nWHERE v NOT IN (SELECT \"value\" FROM \"vocab_thing__s\");"
            ),
            "{sql}"
        );
    }

    #[test]
    fn a_load_script_is_one_transaction_that_stages_checks_and_merges() {
        let (_, sql) = &cai(feed::CAI)[0];
        let begin = sql.find("BEGIN TRANSACTION;").unwrap();
        let staged = sql.find("CREATE OR REPLACE TEMP TABLE _staged").unwrap();
        let check = sql.find("SELECT error(format(").unwrap();
        let merge = sql.find("MERGE INTO \"compute_instance\" AS T").unwrap();
        let commit = sql.find("COMMIT;").unwrap();
        assert!(begin < staged && staged < check && check < merge && merge < commit);
        assert!(
            sql.ends_with("DROP TABLE IF EXISTS _checked;\n\nCOMMIT;\n"),
            "{sql}"
        );
        assert!(!sql.contains("DECLARE"), "{sql}");
        assert!(sql.contains("\"_loaded_at\" = current_timestamp"), "{sql}");
    }

    #[test]
    fn a_snapshot_feed_deletes_and_an_append_feed_does_not() {
        for (_, sql) in cai(feed::CAI) {
            assert!(sql.contains("WHEN NOT MATCHED BY SOURCE AND T.\"_origin\" = 'gcp-cai'"));
        }
        let append = feed::CAI.replacen("mode: snapshot", "mode: append", 1);
        for (path, sql) in cai(&append) {
            assert!(!sql.contains("NOT MATCHED BY SOURCE"), "{path}");
            assert!(!sql.contains("DELETE"), "{path}");
        }
    }

    #[test]
    fn a_value_set_column_is_checked_against_its_vocab_table() {
        let (_, sql) = &cai(feed::CAI)[0];
        assert!(
            sql.contains(
                "WHERE v IS NOT NULL AND v NOT IN (SELECT \"value\" FROM \
                 \"vocab_compute_instance__provider\")"
            ),
            "{sql}"
        );
        assert!(
            sql.contains("'compute_instance.provider: ''{}'' is not a declared value'"),
            "{sql}"
        );
    }

    #[test]
    fn an_unnested_element_is_named_by_the_column_alias() {
        let (_, sql) = &cai(feed::CAI)[1];
        assert!(sql.contains(",\n  unnest("), "{sql}");
        assert!(sql.contains(") AS _unnest("), "{sql}");
    }

    #[test]
    fn each_breaking_change_has_its_statement_or_its_reason_for_none() {
        use crate::warehouse::evolution::diff;
        let old = derive(&[
            class(
                "thing",
                "properties:\n  - name: a\n    type: string\n  - name: b\n    type: number\n\
                 \x20 - name: c\n    type: string\n    values: [x, y]\n\
                 \x20 - name: t\n    type: string\n\
                 edges:\n  - relationship: part-of\n    target: other\n    cardinality: one\n",
            ),
            class("gone", "{}\n"),
            class("other", "{}\n"),
        ])
        .unwrap();
        let new = derive(&[
            class(
                "thing",
                "properties:\n  - name: a\n    type: string\n    required: true\n\
                 \x20 - name: c\n    type: string\n    values: [x]\n\
                 \x20 - name: d\n    type: date\n    required: true\n\
                 \x20 - name: t\n    type: number\n\
                 edges:\n  - relationship: part-of\n    target: other\n    cardinality: many\n",
            ),
            class("other", "{}\n"),
        ])
        .unwrap();
        let sql = render_breaking("0002", &diff(&old, &new).breaking);
        for want in [
            "ALTER TABLE \"thing\" ALTER COLUMN \"a\" SET NOT NULL;",
            "ALTER TABLE \"thing\" ADD COLUMN IF NOT EXISTS \"d\" DATE;",
            "-- ALTER TABLE \"thing\" ALTER COLUMN \"d\" SET NOT NULL;",
            "ALTER TABLE \"thing\" DROP COLUMN IF EXISTS \"b\";",
            "-- column `thing.t` changes type from string to float\n",
            "ALTER TABLE \"thing\" ALTER COLUMN \"t\" SET DATA TYPE DOUBLE;",
            "DELETE FROM \"vocab_thing__c\" WHERE \"value\" = 'y';",
            "DROP TABLE IF EXISTS \"gone\";",
            "-- DuckDB holds no constraint for a bound, so there is no statement.",
        ] {
            assert!(sql.contains(want), "missing {want:?} in\n{sql}");
        }
    }

    #[test]
    fn a_corpus_script_reads_its_ndjson_with_the_contract_types() {
        let contract = derive(&[class(
            "thing",
            "properties:\n  - name: n\n    type: number\n  - name: d\n    type: date\n",
        )])
        .unwrap();
        let table = contract.tables.iter().find(|t| t.name == "thing").unwrap();
        let sql = corpus_script(table, "abc123", true);
        assert!(sql.contains("read_json(\n  'thing.ndjson',"), "{sql}");
        assert!(sql.contains("'n': 'DOUBLE'"), "{sql}");
        assert!(sql.contains("'d': 'DATE'"), "{sql}");
        assert!(sql.contains("\"_source\" = S.\"_source\""), "{sql}");
        let empty = corpus_script(table, "abc123", false);
        assert!(
            empty.contains("DELETE FROM \"thing\" WHERE \"_origin\" = 'corpus';\n\nCOMMIT;"),
            "{empty}"
        );
        assert!(!empty.contains("read_json"), "{empty}");
    }
}
