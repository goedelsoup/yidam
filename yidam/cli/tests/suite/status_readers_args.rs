//! The arguments of `status`, `open-questions`, `corpus-index`, `index-status`, `gates`,
//! `routes`, `agents-index`, `skills-index`, `native-skills`, `crates-index`, `packages-index`,
//! `bundle-status` and `vault-status` reach the command through the binary.
//!
//! Each command's arguments live in a `clap::Args` struct (#1629), and `run(self)` hands the
//! fields on to the command's function. A parser test holds that a flag lands in its field; it
//! cannot see `run` drop one. These tests read each value back out of what the command prints
//! or writes, in a staged repository the command is pointed at with `--root` and run from a
//! directory that holds no repository, so that a `--root` the struct dropped has nowhere to
//! fall back to and the command refuses instead of reporting.
//!
//! The four commands that take `--format` are run twice: once with `--format json`, read as a
//! report, and once without it, read as the prose it has always printed. A `run` that forced
//! either format fails one of the two.
//!
//! The nine that take a root only are generators: each prints the block it writes and then
//! writes it into a README the staged repository already holds, between the markers the
//! generator names. The test seeds that block with a placeholder and reads the whole block back.
//!
//! Nothing here reaches a network, a vault or a provider.

use crate::common;

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const PLACEHOLDER: &str = "_nothing any generator would write_";

fn put(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// A repository of the shape every command below reads from: two corpus nodes, one of them an
/// open question; one catalog entry naming an artifact; an agent, a skill, a crate, a package,
/// a workflow, a routes file and a bundle of twelve bytes. No git, because none of the twelve
/// asks git anything of a repository that has no history to read.
fn staged() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let r = tmp.path();
    put(
        r,
        ".yidam/corpus/concept/aardvark.yml",
        "class: concept\nlabel: Aardvark\n",
    );
    put(
        r,
        ".yidam/corpus/question/gamma.yml",
        "class: question\nlabel: ?what is gamma\n",
    );
    put(
        r,
        ".yidam/catalog/alpha.md",
        "---\nname: alpha\ndescription: The alpha source.\ntype: document\nobtained: true\n\
         artifacts:\n  - sha256: 1111111111111111111111111111111111111111111111111111111111111111\n    \
         bytes: 10\n    media_type: application/pdf\n---\n\n# alpha\n",
    );
    put(
        r,
        ".github/workflows/ci.yml",
        "name: CI\non: push\njobs:\n  check:\n    name: Check\n    runs-on: ubuntu-latest\n    \
         steps:\n      - name: Format\n        run: cargo fmt --check\n",
    );
    put(
        r,
        ".yidam/.vendor/prelude/routes.yml",
        "always:\n  - read: a.md\n    label: Start\noccasions:\n  - heading: Writing\n    \
         verbs: [add]\n    read:\n      - read: b.md\n        label: Voice\nreference:\n  - \
         read: c.md\n    label: All\n",
    );
    put(
        r,
        "agents/scout.md",
        "---\nname: scout\ndescription: Finds things.\n---\n\n# scout\n",
    );
    put(
        r,
        ".yidam/skills/pace.md",
        "---\nname: pace\ndescription: Sets the pace.\n---\n\n# pace\n",
    );
    put(
        r,
        "crates/foo/Cargo.toml",
        "[package]\nname = \"foo\"\nversion = \"0.1.0\"\ndescription = \"Does foo.\"\n",
    );
    put(
        r,
        "packages/bar/package.json",
        "{\"name\": \"bar\", \"description\": \"Does bar.\"}\n",
    );
    put(r, ".yidam/bundle.yiz", "twelve bytes");
    tmp
}

/// Run the binary from a directory that holds no repository.
fn run(args: &[&str]) -> (String, String, i32) {
    let elsewhere = tempfile::tempdir().unwrap();
    let o = common::yidam()
        .current_dir(elsewhere.path())
        .args(args)
        .output()
        .unwrap();
    (
        String::from_utf8_lossy(&o.stdout).to_string(),
        String::from_utf8_lossy(&o.stderr).to_string(),
        o.status.code().unwrap_or(-1),
    )
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

/// `command --root <root> [extra]`, which must exit 0; stdout and stderr.
fn run_at(command: &str, root: &Path, extra: &[&str]) -> (String, String) {
    // A grouped command is spelled with its space, `index status` (#2446).
    let mut argv: Vec<&str> = command.split(' ').collect();
    argv.extend_from_slice(&["--root", path(root)]);
    argv.extend_from_slice(extra);
    let (stdout, stderr, code) = run(&argv);
    assert_eq!(code, 0, "{command}: {stdout}{stderr}");
    (stdout, stderr)
}

fn report(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}\n{stdout}"))
}

// ── status, open-questions, corpus-index, index-status ────────────────────────

/// `status --root R --format json` counts `R`'s nodes, and says it read `R`.
#[test]
fn status_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let (stdout, _) = run_at("status", r.path(), &["--format", "json"]);
    let v = report(&stdout);
    assert_eq!(v["root"], json!(path(r.path())));
    assert_eq!(
        (&v["nodes"], &v["open_questions"], &v["catalog_entries"]),
        (&json!(2), &json!(1), &json!(1))
    );
}

/// `status --root R` prints the one line of prose, not a report.
#[test]
fn status_without_a_format_is_the_line_of_prose() {
    let r = staged();
    let (stdout, _) = run_at("status", r.path(), &[]);
    assert_eq!(
        stdout,
        "**2 nodes** · 1 open · 1 sources · claims — · genesis unknown\n"
    );
}

#[test]
fn open_questions_json_lists_the_question_of_the_staged_root() {
    let r = staged();
    let (stdout, _) = run_at("open-questions", r.path(), &["--format", "json"]);
    let v = report(&stdout);
    assert_eq!(v["root"], json!(path(r.path())));
    assert_eq!(
        v["open_questions"],
        json!([{
            "node": ".yidam/corpus/question/gamma.yml",
            "label": "?what is gamma",
            "scope": "node",
        }])
    );
}

#[test]
fn open_questions_without_a_format_is_the_list_of_prose() {
    let r = staged();
    let (stdout, _) = run_at("open-questions", r.path(), &[]);
    assert_eq!(
        stdout,
        "- [?what is gamma](.yidam/corpus/question/gamma.yml)\n"
    );
}

#[test]
fn corpus_index_json_names_the_nodes_of_the_staged_root() {
    let r = staged();
    let (stdout, _) = run_at("corpus-index", r.path(), &["--format", "json"]);
    let v = report(&stdout);
    assert_eq!(v["root"], json!(path(r.path())));
    let nodes: Vec<(&str, &str)> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["node"].as_str().unwrap(), n["label"].as_str().unwrap()))
        .collect();
    assert_eq!(
        nodes,
        [
            ("concept/aardvark.yml", "Aardvark"),
            ("question/gamma.yml", "?what is gamma")
        ]
    );
}

#[test]
fn corpus_index_without_a_format_is_the_table_of_prose() {
    let r = staged();
    let (stdout, _) = run_at("corpus-index", r.path(), &[]);
    assert_eq!(
        stdout,
        "| Instance | Class | Label | Links out | Claims | Lines |\n\
         |---|---|---|---|---|---|\n\
         | [aardvark.yml](concept/aardvark.yml) | concept | Aardvark | 0 | — | 2 |\n\
         | [gamma.yml](question/gamma.yml) | question | ?what is gamma | 0 | — | 2 |\n"
    );
}

#[test]
fn index_status_json_is_the_report_of_the_staged_root() {
    let r = staged();
    let (stdout, _) = run_at("index status", r.path(), &["--format", "json"]);
    let v = report(&stdout);
    assert_eq!(v["root"], json!(path(r.path())));
    assert_eq!(
        (&v["index_present"], &v["node_count"], &v["stale_nodes"]),
        (&json!(false), &Value::Null, &json!(0))
    );
}

#[test]
fn index_status_without_a_format_is_the_sentence_of_prose() {
    let r = staged();
    let (stdout, _) = run_at("index status", r.path(), &[]);
    assert_eq!(
        stdout,
        "_Index not initialized. Run `yidam index build` to build._\n"
    );
}

// ── the eight generators ──────────────────────────────────────────────────────

/// The block `command` holds in `file`: what lies between its marker line and the closing
/// marker, without the newline before the latter.
fn block(file: &Path, command: &str) -> String {
    let text = std::fs::read_to_string(file).unwrap();
    let open = format!("<!-- REGEN: yidam {command}\n-->\n");
    let (_, rest) = text
        .split_once(&open)
        .unwrap_or_else(|| panic!("{} holds no block for {command}:\n{text}", file.display()));
    let (block, _) = rest.split_once("\n<!-- /REGEN -->").unwrap();
    block.to_string()
}

/// Run generator `command` at `root`, with a placeholder block seeded in `rel`, then refresh it
/// with `yidam regen <command>`.
///
/// Returns what the command printed and the block `regen` left in the file. Run directly, the
/// command must leave the placeholder where it was and name the block on stderr (#2445); the
/// refresh must end with the line that names the file it wrote, which is the one place the
/// resolved root appears in a generator's output.
fn generate(command: &str, root: &Path, rel: &str) -> (String, String, PathBuf) {
    let file = root.join(rel);
    let seeded = std::fs::read_to_string(&file).unwrap_or_default();
    put(
        root,
        rel,
        &format!("{seeded}<!-- REGEN: yidam {command}\n-->\n{PLACEHOLDER}\n<!-- /REGEN -->\n"),
    );
    let (stdout, stderr) = run_at(command, root, &[]);
    assert_eq!(
        block(&file, command),
        PLACEHOLDER,
        "`yidam {command}` wrote {rel}; only `yidam regen` may"
    );
    assert!(
        stderr.contains(&format!("`yidam regen {command}` refreshes it.")),
        "`yidam {command}` did not name its stale block:\n{stderr}"
    );
    let (refreshed, _, code) = run(&["regen", command, "--root", path(root)]);
    assert_eq!(code, 0, "regen {command}: {refreshed}");
    let tail = format!("\n  updated {}\n", file.display());
    assert!(
        refreshed.ends_with(&tail),
        "no `updated {}` at the end of:\n{refreshed}",
        file.display()
    );
    let printed = stdout.strip_suffix('\n').unwrap_or(&stdout).to_string();
    (printed, block(&file, command), file)
}

/// A generator printed `content` and wrote the same into its file under `--root`.
fn assert_generated(command: &str, rel: &str, content: &str) {
    let r = staged();
    let (printed, written, _) = generate(command, r.path(), rel);
    assert_eq!(printed, content, "what {command} printed");
    assert_eq!(written, content, "what {command} wrote into {rel}");
}

#[test]
fn gates_reads_and_writes_the_staged_root() {
    assert_generated(
        "gates",
        "README.md",
        "Generated from [`.github/workflows/ci.yml`](.github/workflows/ci.yml): 1 step across 1 \
         job, in the order they run. Every row can fail a push unless its notes say otherwise.\n\
         \n\
         | job | step | runs | notes |\n\
         |---|---|---|---|\n\
         | Check | Format | `cargo fmt --check` |  |",
    );
}

#[test]
fn routes_reads_and_writes_the_staged_root() {
    assert_generated(
        "routes",
        "AGENTS.md",
        "Read by occasion. Find the occasion your next commit belongs to, then read *On every \
         occasion* and that occasion's list, in order. A link with a `#` names one section: \
         read from its heading and stop at the next heading of the same level or higher. \
         *Reference* is every file whole, for an occasion not named here.\n\
         \n\
         ### On every occasion\n\
         \n\
         - [Start](.yidam/.vendor/prelude/a.md)\n\
         \n\
         ### Writing\n\
         \n\
         Verbs: `add`.\n\
         \n\
         - [Voice](.yidam/.vendor/prelude/b.md)\n\
         \n\
         ### Reference\n\
         \n\
         - [All](.yidam/.vendor/prelude/c.md)",
    );
}

#[test]
fn agents_index_reads_and_writes_the_staged_root() {
    assert_generated(
        "agents-index",
        "agents/README.md",
        "| Agent | Description |\n|---|---|\n| [scout](scout.md) | Finds things. |",
    );
}

#[test]
fn skills_index_reads_and_writes_the_staged_root() {
    assert_generated(
        "skills-index",
        ".yidam/skills/README.md",
        "1 skill: 0 built, 0 stub, 1 unstated.\n\
         \n\
         | Skill | Status | Description |\n\
         |---|---|---|\n\
         | [pace](pace.md) | unstated | Sets the pace. |",
    );
}

#[test]
fn native_skills_reads_and_writes_the_staged_root() {
    assert_generated(
        "native-skills",
        ".agents/skills/README.md",
        "0 of 1 skill offered.\n\n| Skill | Offered |\n|---|---|\n\
         | pace | no: states no `status:` |",
    );
}

#[test]
fn crates_index_reads_and_writes_the_staged_root() {
    assert_generated(
        "crates-index",
        "crates/README.md",
        "| Crate | Capability | Description |\n|---|---|---|\n| [foo](foo/) | — | Does foo. |",
    );
}

#[test]
fn packages_index_reads_and_writes_the_staged_root() {
    assert_generated(
        "packages-index",
        "packages/README.md",
        "| Package | Capability | Description |\n|---|---|---|\n| [bar](bar/) | — | Does bar. |",
    );
}

/// `bundle-status` prints the measurement of the bundle under `--root` and commits a block
/// that says nothing about the machine, so the two differ.
#[test]
fn bundle_status_measures_the_bundle_of_the_staged_root() {
    let r = staged();
    let (printed, written, _) = generate("bundle-status", r.path(), "web/README.md");
    assert_eq!(
        printed,
        "bundle.yiz: 12 bytes · no vector index (run `yidam index build`)"
    );
    assert_eq!(
        written,
        "_The bundle is a build artifact and is in no commit — whether one exists, and what it \
         holds, is a fact about a working tree rather than about this revision. Run \
         `yidam bundle-status` for this machine's answer._"
    );
}

#[test]
fn vault_status_counts_the_artifacts_of_the_staged_root() {
    assert_generated(
        "vault-status",
        "README.md",
        "_No vault configured, and 1 artifact recorded — the bytes live only in whichever \
         caches happen to hold them. `yidam vault list` shows the shape._",
    );
}

/// Typed by hand, `vault-status` prints the block and leaves the README alone; the stderr
/// line names the `yidam regen` that writes it (#2445).
#[test]
fn vault_status_reads_and_names_the_regen_that_writes() {
    let r = staged();
    put(
        r.path(),
        "README.md",
        &format!("<!-- REGEN: yidam vault-status\n-->\n{PLACEHOLDER}\n<!-- /REGEN -->\n"),
    );
    let (stdout, stderr) = run_at("vault-status", r.path(), &[]);
    assert!(
        stderr.ends_with(
            "README.md's `vault-status` block is stale; `yidam regen vault-status` refreshes it.\n"
        ),
        "{stderr}"
    );
    assert!(
        stdout.starts_with("_No vault configured, and 1 artifact recorded"),
        "{stdout}"
    );
    assert_eq!(
        block(&r.path().join("README.md"), "vault-status"),
        PLACEHOLDER
    );
}
