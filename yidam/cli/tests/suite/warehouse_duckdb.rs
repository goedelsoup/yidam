//! `yidam export --format warehouse --dialect duckdb`, run (RFC-0074 §8, #1912).
//!
//! `warehouse_export.rs` reads the BigQuery files as text, since BigQuery has no local engine.
//! DuckDB runs in-process, so here every file the export writes is run by the `duckdb` CLI
//! that mise.toml pins, against a fresh database: the DDL twice, the feeds twice, a migration,
//! a breaking file, a failed check and the corpus's own load.
//!
//! The test fails when `duckdb` is not on the path. A skip would read as a pass.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::common;

/// One class with a value set, a number and a date, one edge read from a nested list, and the
/// class it reaches. One node of each, linked, so the corpus has a row in every table.
const CORPUS: &[(&str, &str)] = &[
    (
        "instance.ont.yml",
        "class: instance\nlabel: Instance\ndescription: A virtual machine, as it's billed.\n\
         properties:\n\
         \x20 - name: provider\n    type: string\n    required: true\n    values: [gcp, aws]\n\
         \x20 - name: vcpus\n    type: number\n\
         \x20 - name: created\n    type: date\n\
         edges:\n\
         \x20 - relationship: attached-to\n    target: network\n    direction: out\n",
    ),
    (
        "network.ont.yml",
        "class: network\nlabel: Network\nproperties:\n  - name: cidr\n    type: string\n",
    ),
    (
        "instance/web-1.yml",
        "class: instance\nlabel: web-1\nproperties:\n  provider: gcp\n  vcpus: 4\n  \
         created: 2026-01-05\nlinks:\n  - target: ../network/default.yml\n    \
         relationship: attached-to\n",
    ),
    (
        "network/default.yml",
        "class: network\nlabel: default\nproperties:\n  cidr: 10.0.0.0/8\n",
    ),
];

/// Two DuckDB feeds, a snapshot and an append, and one BigQuery feed the export lists and
/// does not render.
const FEEDS: &[(&str, &str)] = &[
    (
        "inventory.yml",
        "feed: inventory\ndialect: duckdb\nmode: snapshot\nclasses:\n  instance:\n    \
         from: landing_instances\n    where: \"status != 'TERMINATED'\"\n    id: name\n    \
         columns:\n      provider: provider\n      vcpus: vcpus\n      \
         created: CAST(created AS DATE)\n    edges:\n      attached-to:\n        \
         unnest: nics\n        as: nic\n        dst_id: nic.network\n",
    ),
    (
        "networks.yml",
        "feed: networks\ndialect: duckdb\nmode: append\nclasses:\n  network:\n    \
         from: landing_networks\n    id: self_link\n    columns:\n      cidr: range\n",
    ),
    (
        "cai.yml",
        "feed: cai\nmode: snapshot\nclasses:\n  network:\n    from: \"`landing.networks`\"\n    \
         id: name\n",
    ),
];

/// What the inventory and networks feeds read, as their source systems would land it.
const LANDING: &str = "\
CREATE TABLE landing_instances AS SELECT * FROM (VALUES
  ('web-1', 'gcp', 4, '2026-01-05', 'RUNNING', [{'network': 'default'}]),
  ('web-2', 'aws', 2, '2026-02-01', 'RUNNING', [{'network': 'default'}, {'network': 'dmz'}]),
  ('old', 'gcp', 1, '2025-01-01', 'TERMINATED', [{'network': 'default'}])
) AS t(name, provider, vcpus, created, status, nics);
CREATE TABLE landing_networks AS SELECT * FROM (VALUES
  ('default', '10.0.0.0/8'),
  ('dmz', '192.168.0.0/16')
) AS t(self_link, range);";

/// The fixture corpus, committed, so `--with-corpus` has a genesis to name its rows by.
fn corpus() -> tempfile::TempDir {
    let src = tempfile::tempdir().unwrap();
    let write = |rel: PathBuf, body: &str| {
        std::fs::create_dir_all(rel.parent().unwrap()).unwrap();
        std::fs::write(rel, body).unwrap();
    };
    for (rel, body) in CORPUS {
        write(src.path().join(".yidam/corpus").join(rel), body);
    }
    for (rel, body) in FEEDS {
        write(src.path().join(".yidam/warehouse/feeds").join(rel), body);
    }
    common::stage(src.path(), "genesis: inventory")
}

fn export(root: &Path, out: &Path, extra: &[&str]) -> common::Run {
    common::run(
        root,
        &[
            &[
                "export",
                "--format",
                "warehouse",
                "--dialect",
                "duckdb",
                "--out",
            ][..],
            &[out.to_str().unwrap()],
            extra,
        ]
        .concat(),
    )
}

/// The `duckdb` CLI against `db`, with `stdin` as its script. `-bail` stops at the first
/// error, which is how a load script's failed check ends the run.
fn duckdb(db: &Path, args: &[&str], stdin: Stdio) -> Output {
    Command::new("duckdb")
        .args(["-no-agent", "-bail"])
        .arg(db)
        .args(args)
        .env("DUCKDB_AGENT_MODE", "0")
        .stdin(stdin)
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "could not run `duckdb` ({e}). `mise run ci-cli` provisions the version \
                 mise.toml pins; running the suite outside it needs `duckdb` on PATH"
            )
        })
}

/// Run the file at `sql`, and return what it printed and whether it succeeded.
fn run_file(db: &Path, sql: &Path) -> Output {
    let file = std::fs::File::open(sql).unwrap_or_else(|e| panic!("{}: {e}", sql.display()));
    duckdb(db, &[], Stdio::from(file))
}

/// Run the file at `sql`, asserting it succeeded and printed nothing.
#[track_caller]
fn run_ok(db: &Path, sql: &Path) {
    let o = run_file(db, sql);
    assert!(
        o.status.success(),
        "{}:\n{}",
        sql.display(),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(
        o.stdout.is_empty(),
        "{} printed:\n{}",
        sql.display(),
        String::from_utf8_lossy(&o.stdout)
    );
}

/// The rows `sql` selects, one line each, comma-separated, a null as an empty field.
#[track_caller]
fn query(db: &Path, sql: &str) -> Vec<String> {
    let o = duckdb(
        db,
        &["-csv", "-noheader", "-nullvalue", "", "-c", sql],
        Stdio::null(),
    );
    assert!(
        o.status.success(),
        "{sql}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout)
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

fn one(db: &Path, sql: &str) -> String {
    let rows = query(db, sql);
    assert_eq!(rows.len(), 1, "{sql}: {rows:?}");
    rows[0].clone()
}

/// Every file of a DuckDB export runs, and runs again without adding a row.
#[test]
fn every_file_the_duckdb_export_writes_runs_and_runs_again_unchanged() {
    let root = corpus();
    let out = tempfile::tempdir().unwrap();
    let run = export(root.path(), out.path(), &["--with-corpus"]);
    run.ok();
    assert!(
        run.stdout.contains("migration: ddl/duckdb/0001_init.sql"),
        "{}",
        run.stdout
    );
    assert!(
        run.stdout
            .contains("feeds for another dialect, not rendered: cai (bigquery)"),
        "{}",
        run.stdout
    );
    assert!(!out.path().join("ddl/bigquery").exists());
    assert!(!out.path().join("feeds/cai").exists());
    assert!(!out
        .path()
        .join("feeds/corpus/instance.schema.json")
        .exists());

    let db_dir = tempfile::tempdir().unwrap();
    let db = db_dir.path().join("warehouse.duckdb");
    let init = out.path().join("ddl/duckdb/0001_init.sql");
    run_ok(&db, &init);
    run_ok(&db, &init);
    assert_eq!(
        query(
            &db,
            "SELECT \"value\" FROM vocab_instance__provider ORDER BY 1"
        ),
        ["aws", "gcp"]
    );
    assert_eq!(
        one(
            &db,
            "SELECT comment FROM duckdb_tables() WHERE table_name = 'instance'"
        ),
        "\"A virtual machine, as it's billed.\""
    );

    query(&db, LANDING);
    let feeds = out.path().join("feeds");
    let scripts = [
        "inventory/instance.sql",
        "inventory/edge_instance__attached_to.sql",
        "networks/network.sql",
    ];
    let snapshot = "SELECT * EXCLUDE (_loaded_at) FROM instance ORDER BY ALL";
    for pass in 0..2 {
        for rel in scripts {
            run_ok(&db, &feeds.join(rel));
        }
        if pass == 0 {
            assert_eq!(
                query(&db, snapshot),
                [
                    "web-1,inventory,,,gcp,4.0,2026-01-05,day",
                    "web-2,inventory,,,aws,2.0,2026-02-01,day"
                ]
            );
        }
    }
    assert_eq!(query(&db, snapshot).len(), 2, "a second run added rows");
    assert_eq!(
        query(
            &db,
            "SELECT src_id, dst_id FROM edge_instance__attached_to ORDER BY ALL"
        ),
        ["web-1,default", "web-2,default", "web-2,dmz"]
    );
    assert_eq!(
        one(
            &db,
            "SELECT count(DISTINCT _loaded_at) FROM instance WHERE _origin = 'inventory'"
        ),
        "1",
        "one load is one timestamp"
    );

    // The corpus's own rows, through load.sh, which finds `duckdb` on PATH as a person's
    // shell would. A relative DATABASE is read from where load.sh was started.
    let load = out.path().join("feeds/corpus/load.sh");
    for _ in 0..2 {
        let o = Command::new("sh")
            .arg(&load)
            .current_dir(db_dir.path())
            .env("DATABASE", "warehouse.duckdb")
            .env("DUCKDB_AGENT_MODE", "0")
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "load.sh:\n{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    let corpus_rows = |table: &str| {
        one(
            &db,
            &format!("SELECT count(*) FROM {table} WHERE _origin = 'corpus'"),
        )
    };
    assert_eq!(corpus_rows("instance"), "1");
    assert_eq!(corpus_rows("network"), "1");
    assert_eq!(corpus_rows("edge_instance__attached_to"), "1");
    assert_eq!(
        one(
            &db,
            "SELECT created || ' ' || created_precision FROM instance WHERE _origin = 'corpus'"
        ),
        "2026-01-05 day"
    );
    assert_eq!(
        query(&db, snapshot).len(),
        3,
        "the corpus touched a feed's rows"
    );
}

/// A snapshot deletes only its own origin's rows, and a failed check leaves every row as it was.
#[test]
fn a_snapshot_deletes_only_its_own_rows_and_a_failed_check_changes_none() {
    let root = corpus();
    let out = tempfile::tempdir().unwrap();
    export(root.path(), out.path(), &[]).ok();
    let db_dir = tempfile::tempdir().unwrap();
    let db = db_dir.path().join("warehouse.duckdb");
    run_ok(&db, &out.path().join("ddl/duckdb/0001_init.sql"));
    query(&db, LANDING);
    let instances = out.path().join("feeds/inventory/instance.sql");
    run_ok(&db, &instances);
    query(
        &db,
        "INSERT INTO instance (id, _origin, _loaded_at, provider) \
         VALUES ('web-2', 'manual', now(), 'aws')",
    );

    query(&db, "DELETE FROM landing_instances WHERE name = 'web-2'");
    run_ok(&db, &instances);
    let rows = "SELECT id, _origin, vcpus FROM instance ORDER BY ALL";
    assert_eq!(query(&db, rows), ["web-1,inventory,4.0", "web-2,manual,"]);

    // One good change and one undeclared value: the check fails, and neither lands.
    query(
        &db,
        "UPDATE landing_instances SET vcpus = 8 WHERE name = 'web-1'; \
         INSERT INTO landing_instances VALUES \
         ('web-3', 'azure', 2, '2026-03-01', 'RUNNING', [{'network': 'default'}])",
    );
    let failed = run_file(&db, &instances);
    assert!(!failed.status.success());
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(
        stderr.contains("instance.provider: 'azure' is not a declared value"),
        "{stderr}"
    );
    assert_eq!(query(&db, rows), ["web-1,inventory,4.0", "web-2,manual,"]);

    // A key landing holds twice is named, and nothing lands either.
    query(
        &db,
        "DELETE FROM landing_instances WHERE name = 'web-3'; \
         INSERT INTO landing_instances VALUES \
         ('web-1', 'gcp', 16, '2026-03-01', 'RUNNING', [{'network': 'default'}])",
    );
    let failed = run_file(&db, &instances);
    assert!(!failed.status.success());
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(
        stderr.contains("instance: landing holds 'web-1' more than once (id)"),
        "{stderr}"
    );
    assert_eq!(query(&db, rows), ["web-1,inventory,4.0", "web-2,manual,"]);
}

/// A migration runs against the database the last export made, and the breaking file makes a
/// column required only once every row has a value for it.
#[test]
fn a_migration_and_a_breaking_file_run_against_the_database_they_follow() {
    let root = corpus();
    let out = tempfile::tempdir().unwrap();
    export(root.path(), out.path(), &[]).ok();
    let db_dir = tempfile::tempdir().unwrap();
    let db = db_dir.path().join("warehouse.duckdb");
    let ddl = out.path().join("ddl/duckdb");
    run_ok(&db, &ddl.join("0001_init.sql"));
    query(&db, LANDING);
    run_ok(&db, &out.path().join("feeds/inventory/instance.sql"));

    let class = root.path().join(".yidam/corpus/instance.ont.yml");
    let text = std::fs::read_to_string(&class).unwrap();
    let zone = "  - name: zone\n    type: string\n    values: [east, west]\n";
    let with_zone = text.replace("edges:\n", &format!("{zone}edges:\n"));
    std::fs::write(&class, &with_zone).unwrap();
    let run = export(root.path(), out.path(), &[]);
    run.ok();
    assert!(
        run.stdout.contains("migration: ddl/duckdb/0002_evolve.sql"),
        "{}",
        run.stdout
    );
    let migration = ddl.join("0002_evolve.sql");
    run_ok(&db, &migration);
    run_ok(&db, &migration);
    assert_eq!(
        query(&db, "SELECT \"value\" FROM vocab_instance__zone ORDER BY 1"),
        ["east", "west"]
    );

    // Required, and `vcpus` a string: refused, then written for review.
    let breaking = with_zone
        .replace(
            "values: [east, west]\n",
            "values: [east, west]\n    required: true\n",
        )
        .replace(
            "name: vcpus\n    type: number\n",
            "name: vcpus\n    type: string\n",
        );
    std::fs::write(&class, breaking).unwrap();
    // A required property every feed of the class has to map, or the export is refused first.
    let feed = root.path().join(".yidam/warehouse/feeds/inventory.yml");
    let mapped = std::fs::read_to_string(&feed).unwrap().replace(
        "      vcpus: vcpus\n",
        "      vcpus: vcpus\n      zone: \"'east'\"\n",
    );
    std::fs::write(&feed, mapped).unwrap();
    let refused = export(root.path(), out.path(), &[]);
    assert!(!refused.success());
    assert!(
        refused.stderr.contains("ddl/duckdb/breaking/0003.sql"),
        "{}",
        refused.stderr
    );
    export(root.path(), out.path(), &["--allow-breaking"]).ok();
    let review = ddl.join("breaking/0003.sql");

    // The loaded rows have no zone, so SET NOT NULL fails, and the type change before it in
    // the same file has already run: the file is reviewed and run a statement at a time.
    let failed = run_file(&db, &review);
    assert!(!failed.status.success());
    let stderr = String::from_utf8_lossy(&failed.stderr);
    assert!(stderr.contains("NOT NULL"), "{stderr}");
    query(&db, "UPDATE instance SET zone = 'east'");
    run_ok(&db, &review);
    assert_eq!(
        query(
            &db,
            "SELECT column_name, data_type, is_nullable FROM information_schema.columns \
             WHERE table_name = 'instance' AND column_name IN ('vcpus', 'zone') ORDER BY 1"
        ),
        ["vcpus,VARCHAR,YES", "zone,VARCHAR,NO"]
    );
    assert_eq!(
        query(&db, "SELECT vcpus FROM instance ORDER BY 1"),
        ["2.0", "4.0"]
    );
}

/// A folder holds one dialect's history: an export of the other is refused, naming both.
#[test]
fn a_folder_holds_one_dialect() {
    let root = corpus();
    let out = tempfile::tempdir().unwrap();
    export(root.path(), out.path(), &[]).ok();
    let other = common::run(
        root.path(),
        &[
            "export",
            "--format",
            "warehouse",
            "--out",
            out.path().to_str().unwrap(),
        ],
    );
    assert!(!other.success());
    assert!(
        other
            .stderr
            .contains("holds a duckdb contract's history under ddl/duckdb/"),
        "{}",
        other.stderr
    );
    assert!(
        other.stderr.contains("this export is bigquery"),
        "{}",
        other.stderr
    );
    assert!(!out.path().join("ddl/bigquery").exists());
}
