//! Build the repository bootstrap produces, and run its own gate against it.
//!
//! Almost everything under `sadhana/`, plus `mise.yidam.toml`, has **no consumer inside this
//! repository**. It is copied into a derived repo by an agent following
//! `prelude/skills/bootstrap.md`, and nothing here ever loads the result. That is the
//! property that lets it ship broken: `mise.yidam.toml` sat unparseable on `main` while
//! every job stayed green, and a derived repo taking the update got zero inherited tasks.
//!
//! The other tests over this material check it a piece at a time — the task file parses, the
//! links resolve in the installed layout. This one assembles the whole thing and asks the
//! question those cannot: **does a repository that just came out of bootstrap work?**
//!
//! Three properties, in the order a new repository meets them:
//!
//! 1. mise loads the inherited task layer, and `.yidam/bin` is what answers.
//! 2. `mise run ci` — the gate the derived README tells a new repo to run first — passes.
//! 3. `yidam lint` reports **nothing at any severity**.
//!
//! The third is the strict one and it is deliberate. `gate.passed` is not the assertion:
//! it ignores warn and info, and the defect that motivated this was info-severity. A derived
//! repository reported that `yidam lint` in a single-elector repo could never return a clean
//! report, because the vendored `GRAPH.md` linked a `.yidam/sangha/` that single-elector
//! repos never create. Nothing gated, and that was the complaint — a permanently non-empty
//! report is where a real finding gets lost. Zero-at-every-severity is the only assertion
//! that would have caught it.
//!
//! Materialized from `git ls-files`, matching the production vendor step, which copies out
//! of a `git clone` and so never carries build output. See [`common::tracked_under`].

use crate::common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{materialize, repo_root, tracked_under};

/// A derived repository, freshly bootstrapped in single-elector mode.
struct Derived {
    dir: tempfile::TempDir,
}

impl Derived {
    /// A repository that has completed the whole protocol, step 8.5 included.
    fn bootstrap() -> Self {
        Self::build(true)
    }

    /// A repository stopped at the `vendor:` commit — everything written, nothing checked.
    ///
    /// This is what bootstrap produced for as long as it had no step 8.5, and it is the
    /// fixture [`the_scaffold_is_stale_on_arrival`] needs in order to show that the step is
    /// load-bearing rather than ceremonial.
    fn before_the_gate() -> Self {
        Self::build(false)
    }

    fn build(run_the_gate: bool) -> Self {
        let root = repo_root();
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path();

        let files = materialize(&root, target, &BTreeSet::new());
        // 50 when the SDKs left the prelude (#1311); before, they were most of the count.
        assert!(
            files >= 45,
            "only {files} files materialized — the mapping or the ls-files walk is broken"
        );

        // The provenance pin. `yidam clone`/`overlay` write it; bootstrap requires it to
        // exist and carry a real commit before the vendor step is considered done.
        let commit = common::git::out(&root, &["rev-parse", "HEAD"]);
        std::fs::write(
            target.join(".yidam.toml"),
            format!(
                "[yidam]\norigin = \"git@github.com:goedelsoup/yidam.git\"\n\
                 commit = \"{}\"\ntemplate = \"untagged\"\ncommitted = \"2026-01-01\"\n",
                commit.trim()
            ),
        )
        .unwrap();

        // The binary this repository pins. Installing it here is not scaffolding — it is
        // what makes property 1 meaningful: `mise run graph-check` has to resolve THIS
        // binary and not whichever `yidam` the machine has lying around.
        let bin = target.join(".yidam/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_yidam"), bin.join("yidam")).expect("install the pin");

        git(target, &["init", "-q", "-b", "main"]);
        git(target, &["config", "user.email", "bootstrap@yidam.test"]);
        git(target, &["config", "user.name", "Bootstrap"]);
        git(target, &["add", "-A"]);
        git(target, &["commit", "-qm", "genesis: smoke"]);

        // Step 8.5. Every REGEN marker the scaffold ships is stale on arrival — generated
        // from a corpus that did not exist when the template was written — so a repository
        // that skips this is one whose first push fails on content nobody wrote.
        if run_the_gate {
            let out = common::cleared(target.join(".yidam/bin/yidam"))
                .current_dir(target)
                .arg("regen")
                .output()
                .expect("yidam regen");
            assert!(
                out.status.success(),
                "step 8.5's `yidam regen` failed:\n{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            git(target, &["add", "-A"]);
            git(
                target,
                &[
                    "commit",
                    "-qm",
                    "regen: blocks populated on the first run of the gate",
                ],
            );
        }

        Self { dir }
    }

    fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Run a mise command in the derived repository.
    ///
    /// `MISE_TRUSTED_CONFIG_PATHS` rather than `mise trust`: the latter writes to the user's
    /// own trust store, and a test that mutates the machine it runs on is one nobody wants
    /// to run twice.
    ///
    /// In the environment [`common::yidam`] gives the binary, because every task here ends in
    /// the pinned copy, which inherits what `mise` was started with (#1638). `mise` is not the
    /// program under test, and that environment is still enough for it: it is found on the
    /// handed-on `PATH`, the scaffold's `mise.toml` declares no tool to install, its trust
    /// comes from the variable below, and its state and cache land under the suite's `HOME`.
    /// Its global config and installs under the developer's own `HOME` are not read, which
    /// is what a derived repository on a fresh machine meets too.
    fn mise(&self, args: &[&str]) -> std::process::Output {
        common::cleared("mise")
            .current_dir(self.path())
            .env("MISE_TRUSTED_CONFIG_PATHS", self.path())
            .env("MISE_YES", "1")
            .args(args)
            .output()
            .expect(
                "running mise — this test loads the inherited task layer the way a derived \
                 repository does, so mise must be on PATH. `mise run ci-cli` provides it.",
            )
    }

    /// Run the repository's own pinned binary, in the environment [`common::yidam`] gives.
    fn yidam(&self, args: &[&str]) -> std::process::Output {
        common::cleared(self.path().join(".yidam/bin/yidam"))
            .current_dir(self.path())
            .args(args)
            .output()
            .expect("running the pinned binary")
    }
}

use common::git::git;

fn text(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// mise loads the inherited layer, and the pinned binary is the one that answers.
///
/// Both halves failed at once when `mise.yidam.toml` did not parse: no tasks, and the
/// `[env] _.path` that was supposed to put `.yidam/bin` first was in the file that could
/// not hold it.
#[test]
fn the_inherited_tasks_load_and_the_pinned_binary_answers() {
    let repo = Derived::bootstrap();

    let out = repo.mise(&["tasks", "--no-header"]);
    let listed = text(&out);
    assert!(
        out.status.success(),
        "mise could not load the task layer:\n{listed}"
    );
    for task in [
        "graph-check",
        "regen",
        "yidam-build",
        "yidam-vendor-update",
        "rename",
        "neighbors",
    ] {
        assert!(
            listed
                .lines()
                .any(|l| l.split_whitespace().next() == Some(task)),
            "`{task}` is not among the tasks a derived repository loads:\n{listed}"
        );
    }

    // The PATH guarantee, resolved rather than asserted from the config file.
    let which = repo.mise(&["exec", "--", "sh", "-c", "command -v yidam"]);
    let resolved = text(&which);
    assert!(
        resolved.contains(".yidam/bin/yidam"),
        "mise must resolve the repository's pinned binary first, got:\n{resolved}"
    );
}

/// A derived repository can replace an inherited task, and the slot to do it ships at genesis.
///
/// A task in `mise.toml` loses to one from an include, and among includes the later one
/// wins. So the only definition that can beat `mise.yidam.toml`'s is in an include listed
/// after it. Without one in the scaffold, a repository that needed to refuse an inherited
/// task had to invent the file and learn the ordering rule (#1064).
///
/// The empty file is asserted to load quietly first. A name mise reserves for itself —
/// `mise.local.toml` — also works as an override, but mise reads it a second time as a
/// config file and warns about every task in it.
#[test]
fn an_inherited_task_is_replaced_from_the_overrides_file() {
    let repo = Derived::bootstrap();

    let out = repo.mise(&["tasks", "--no-header"]);
    let listed = text(&out);
    assert!(out.status.success(), "mise could not load:\n{listed}");
    assert!(
        !listed.contains("mise.overrides.toml"),
        "mise says something about the empty overrides file at genesis:\n{listed}"
    );

    let overrides = repo.path().join("mise.overrides.toml");
    let shipped = std::fs::read_to_string(&overrides)
        .expect("the scaffold installs mise.overrides.toml at genesis");
    std::fs::write(
        &overrides,
        format!("{shipped}\n[graph-check]\nrun = \"echo replaced-by-this-repository\"\n"),
    )
    .unwrap();

    let out = repo.mise(&["run", "graph-check"]);
    let ran = text(&out);
    assert!(
        out.status.success() && ran.contains("replaced-by-this-repository"),
        "a `graph-check` in mise.overrides.toml did not replace the inherited one. \
         It must be listed AFTER mise.yidam.toml in `[task_config] includes`:\n{ran}"
    );
}

/// The gate a new repository is told to run must work on the day it is created.
///
/// `mise run ci` failed at genesis: its crate steps ran `cargo --manifest-path
/// crates/Cargo.toml` against a file that does not exist yet, which is a usage error. The
/// comment above those tasks had claimed they no-op until `crates/` appears for as long as
/// they did not.
#[test]
fn the_derived_repos_own_gate_passes_at_genesis() {
    let repo = Derived::bootstrap();
    let out = repo.mise(&["run", "ci"]);
    assert!(
        out.status.success(),
        "`mise run ci` fails in a freshly bootstrapped repository:\n{}",
        text(&out)
    );
}

/// A fresh derived repository lints clean — at *every* severity, not just the gating one.
///
/// This is the assertion the reported defect needed. It was info-severity, so every gate in
/// the repository passed while `yidam lint` could not return an empty report.
#[test]
fn a_fresh_derived_repository_lints_completely_clean() {
    let repo = Derived::bootstrap();
    let out = repo.yidam(&["lint", "--format", "json"]);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let report: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("lint --format json: {e}\n{}", text(&out)));

    let mut findings = Vec::new();
    for check in report["checks"].as_array().expect("checks") {
        for v in check["violations"].as_array().expect("violations") {
            findings.push(format!(
                "  {:5} {}: {} — {}",
                check["severity"].as_str().unwrap_or("?"),
                check["id"].as_str().unwrap_or("?"),
                v["node"].as_str().unwrap_or("?"),
                v["detail"].as_str().unwrap_or("?")
            ));
        }
    }
    assert!(
        findings.is_empty(),
        "a repository that has just been bootstrapped reports {} finding(s):\n{}\n\n\
         Every one of these is addressed to somebody who has written nothing yet, and \
         several cannot be acted on at all — material under `.yidam/.vendor/` is fixed \
         upstream. A report that is never empty is one whose next real finding gets lost.",
        findings.len(),
        findings.join("\n")
    );
}

/// The corpus gate answers from the genesis commit onward.
///
/// `graph-check` is the one job the derived CI runs unconditionally, on the argument that it
/// works before a single crate exists. That has to be true of an empty corpus too.
#[test]
fn the_corpus_gate_answers_on_an_empty_corpus() {
    let repo = Derived::bootstrap();
    let out = repo.mise(&["run", "graph-check"]);
    assert!(
        out.status.success(),
        "`mise run graph-check` must succeed on a corpus with no nodes yet:\n{}",
        text(&out)
    );
}

/// What bootstrap installs is what a derived repo has — no build output, no template leftovers.
///
/// A directory walk of the working tree carries `target/`, `__pycache__` and `.pytest_cache`
/// from the prelude's parity SDKs: ~38,000 files against the ~500 a derived repository
/// actually receives. The production vendor step copies out of a `git clone` and never sees
/// them, so a test that walks the tree measures the maintainer's build cache.
#[test]
fn the_materialized_repository_carries_no_build_output() {
    let repo = Derived::bootstrap();
    let mut junk = Vec::new();
    for entry in walkdir::WalkDir::new(repo.path())
        .into_iter()
        .filter_map(Result::ok)
    {
        let p = entry.path().to_string_lossy().to_string();
        if p.contains("/.git/") {
            continue;
        }
        if [
            "/target/",
            "/__pycache__/",
            "/.pytest_cache/",
            "/node_modules/",
            "/.venv/",
        ]
        .iter()
        .any(|bad| p.contains(bad))
            || p.ends_with("/.DS_Store")
        {
            junk.push(p);
        }
    }
    assert!(
        junk.is_empty(),
        "{} build artifact(s) reached the derived repository, e.g. {}",
        junk.len(),
        junk[0]
    );
}

/// A derived repository's `.github/workflows/` is exactly the scaffold's set — no fewer,
/// no more (#589).
///
/// Both sides are discovered from `git ls-files`, never named here: the scaffold's set
/// because a fourth workflow added to `sadhana/github/workflows/` must not need this test
/// edited to be covered, and the installed set because the defect this guards was silent
/// installation of a *subset* — `ci.yml` and `release.yml` named and overwritten, `index.yml`
/// shipped with a header claiming genesis installs it and never reached, and none of yidam's
/// own five other workflows (`docs.yml`, `editor.yml`, `install-channels.yml`,
/// `publish-crates.yml`, `tap.yml`) ever removed.
#[test]
fn the_installed_workflows_are_exactly_the_scaffold_set() {
    let root = repo_root();
    let scaffold: BTreeSet<String> = tracked_under(&root, "sadhana/github/workflows/")
        .into_iter()
        .map(|p| {
            p.strip_prefix("sadhana/github/workflows/")
                .unwrap_or(&p)
                .to_string()
        })
        .collect();
    assert!(
        scaffold.len() >= 2,
        "sadhana/github/workflows/ discovered {} file(s) — the walk is broken, not the \
         scaffold",
        scaffold.len()
    );

    let repo = Derived::bootstrap();
    let installed_dir = repo.path().join(".github/workflows");
    let installed: BTreeSet<String> = std::fs::read_dir(&installed_dir)
        .unwrap_or_else(|e| {
            panic!(
                "{} must exist in a bootstrapped repository: {e}",
                installed_dir.display()
            )
        })
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

    assert_eq!(
        installed, scaffold,
        "a derived repository's .github/workflows/ must be exactly what \
         sadhana/github/workflows/ ships — installed {installed:?}, scaffold has {scaffold:?}"
    );
}

/// Single-elector is the default, and it installs no sangha.
///
/// The conditional row exists so that the layout under test is the one most derived repos
/// get. If materialization ignored the condition, every assertion above would be made
/// against a collective repository nobody asked for.
#[test]
fn the_default_bootstrap_installs_no_sangha() {
    let repo = Derived::bootstrap();
    assert!(
        !repo.path().join(".yidam/sangha").exists(),
        "single-elector is the documented default and creates no .yidam/sangha/"
    );
    // …and the prelude must not link into it. This is the defect, from the other side.
    let graph = std::fs::read_to_string(repo.path().join(".yidam/.vendor/prelude/GRAPH.md"))
        .expect("the vendored GRAPH.md");
    assert!(
        !graph.contains("](../../sangha/README.md)"),
        "GRAPH.md links a directory this repository does not have"
    );
}

/// No bootstrap answer vendors the SDKs (#1311).
///
/// `yidam/sdks/` moved out of the prelude because no derived repository builds it. This
/// tree is built by *adding* what the mapping names, so a leftover is invisible to it unless
/// something asks: the vendor step that strips it is a `mv` and an `rm` in prose, not a row.
/// So the question is put directly, with every condition answered yes, since a conditional
/// row is the likeliest way for the SDKs to come back.
#[test]
fn no_bootstrap_vendors_the_sdks() {
    let root = repo_root();
    let sdks = tracked_under(&root, "yidam/sdks/");
    assert!(
        sdks.len() > 50,
        "yidam/sdks/ tracks {} file(s) — the walk is broken, or the layer moved again and \
         this test now guards nothing",
        sdks.len()
    );

    let dir = tempfile::tempdir().unwrap();
    let every = BTreeSet::from([
        common::COLLECTIVE,
        common::DOMAIN_SELECTED,
        common::SOURCE_SELECTED,
    ]);
    materialize(&root, dir.path(), &every);
    let carried: Vec<String> = walkdir::WalkDir::new(dir.path().join(".yidam/.vendor"))
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_name() == "sdks")
        .map(|e| e.path().display().to_string())
        .collect();
    assert!(
        carried.is_empty(),
        "a derived repository builds none of the SDKs, and this one was vendored {carried:?}"
    );
}

/// Every rooted rule in the derived `.gitignore` names a directory this repository has.
///
/// `.gitignore` shipped as yidam's own for as long as bootstrap called it generic, and it is
/// not. Yidam's ignores `yidam/tests/results/**/transcript.jsonl` — fifteen lines about the
/// bootstrap test harness — and the vendor step three paragraphs above the sentence calling
/// the file generic deletes `yidam/` entirely. The rule outlived the directory it named by
/// the length of the repository's life, and nothing could see it: a pattern matching nothing
/// ignores nothing and fails no gate, forever.
///
/// The check is the first path segment, and only for **rooted** patterns — ones naming a
/// directory component, like `.yidam/bin/`. A bare `target/` or `node_modules/` matches at
/// any depth and asserts nothing about layout, so it is not evidence of anything and is
/// skipped. What remains is exactly the class of rule that can name a directory that does
/// not exist.
///
/// Discovered from the file rather than listed here. A rule added tomorrow is checked
/// tomorrow; a list would have to be remembered, which is how the last one rotted.
#[test]
fn the_derived_gitignore_names_no_directory_this_repository_lacks() {
    let repo = Derived::bootstrap();
    let text = std::fs::read_to_string(repo.path().join(".gitignore")).expect("the .gitignore");

    let mut checked = 0;
    let mut absent = Vec::new();
    for line in text.lines() {
        let rule = line.trim();
        if rule.is_empty() || rule.starts_with('#') {
            continue;
        }
        let rule = rule.strip_prefix('!').unwrap_or(rule);
        // Rooted: names a directory component. `a/b` and `a/b/` qualify; `a/` does not.
        let Some((head, _)) = rule.trim_end_matches('/').split_once('/') else {
            continue;
        };
        // A glob in the first segment names no particular directory.
        if head.contains('*') || head.contains('?') || head.is_empty() {
            continue;
        }
        checked += 1;
        if !repo.path().join(head).exists() {
            absent.push(format!("  {rule}  (no `{head}/` in a derived repository)"));
        }
    }

    assert!(
        checked >= 2,
        "only {checked} rooted rule(s) found — the parse is broken, not the file"
    );
    assert!(
        absent.is_empty(),
        "the .gitignore a derived repository receives has {} rule(s) for paths it does not \
         have:\n{}\n\nA rule that matches nothing is not harmless: it is confident prose \
         about a layout this repository never had, in the file bootstrap hands over as its \
         own. Fix it in `sadhana/root/gitignore`, not in yidam's.",
        absent.len(),
        absent.join("\n")
    );
}

/// `git add -A` after `mise run yidam-build` stages no cargo bookkeeping.
///
/// `yidam-build` runs `cargo install --force --root "$PWD/.yidam"`, and
/// `cargo install --root DIR` writes three things: `DIR/bin/<binary>`, `DIR/.crates.toml`,
/// and `DIR/.crates2.json`. The inherited `.gitignore` covered one of the three. Both
/// bootstrap and `PROTOCOL.md` prescribe `git add -A`, so the window between the first build
/// and the next prescribed commit was one command wide — and nothing in it would look wrong:
/// two dotfiles under a directory already full of infrastructure.
///
/// `.yidam/` is not an ordinary build directory. It is the corpus root. Machine state
/// committed there is in every clone forever.
///
/// Asserted through git rather than by matching strings in the ignore file, because the
/// question is what git does with the rule and not what the rule says. The second half is
/// the over-reach check: a rule broad enough to swallow `.yidam/` wholesale would pass the
/// first assertion and take the corpus with it.
#[test]
fn a_prescribed_git_add_stages_no_cargo_install_bookkeeping() {
    let repo = Derived::bootstrap();
    let root = repo.path();

    // What `cargo install --root .yidam` leaves behind, plus a corpus node to prove the
    // rule is not simply ignoring the directory.
    std::fs::create_dir_all(root.join(".yidam/bin")).unwrap();
    std::fs::write(root.join(".yidam/.crates.toml"), "[v1]\n").unwrap();
    std::fs::write(root.join(".yidam/.crates2.json"), "{}\n").unwrap();
    std::fs::write(root.join(".yidam/bin/yidam"), "").unwrap();
    std::fs::create_dir_all(root.join(".yidam/corpus/thing")).unwrap();
    std::fs::write(root.join(".yidam/corpus/thing/one.yml"), "class: thing\n").unwrap();

    git(root, &["add", "-A"]);
    let staged = common::git::out(root, &["diff", "--cached", "--name-only"]);
    let staged: Vec<&str> = staged.lines().collect();

    let machine: Vec<&&str> = staged
        .iter()
        .filter(|p| p.starts_with(".yidam/.crates") || p.starts_with(".yidam/bin/"))
        .collect();
    assert!(
        machine.is_empty(),
        "the command bootstrap and PROTOCOL.md both prescribe staged cargo's install \
         bookkeeping into the corpus root: {machine:?}"
    );
    assert!(
        staged.contains(&".yidam/corpus/thing/one.yml"),
        "the ignore rule is too broad — it took a corpus node with it. Staged: {staged:?}"
    );
}

/// `git add -A` after `yidam tonpa add` stages the record and not the unpacked dependency.
///
/// A pinned or fetched dependency unpacks into `.yidam/tonpa/<name>/`. That is a build product,
/// and `tonpa install` rebuilds it from `.yidam/tonpa.toml` and `.yidam/tonpa/tonpa.lock`. One
/// pinned corpus left 813 untracked files there for the next prescribed `git add -A` (#1483).
/// The lock lives in the same directory, so the second assertion is the over-reach check: a
/// rule that ignored `.yidam/tonpa/` wholesale would drop the record with the copies.
#[test]
fn a_prescribed_git_add_stages_no_unpacked_dependency() {
    let repo = Derived::bootstrap();
    let root = repo.path();

    std::fs::create_dir_all(root.join(".yidam/tonpa/sibling/corpus/thing")).unwrap();
    std::fs::write(
        root.join(".yidam/tonpa/sibling/corpus/thing/one.yml"),
        "class: thing\n",
    )
    .unwrap();
    std::fs::write(root.join(".yidam/tonpa/tonpa.lock"), "[sibling]\n").unwrap();
    std::fs::write(root.join(".yidam/tonpa.toml"), "[dependencies]\n").unwrap();

    git(root, &["-c", "core.excludesFile=/dev/null", "add", "-A"]);
    let staged = common::git::out(root, &["diff", "--cached", "--name-only"]);
    let staged: Vec<&str> = staged.lines().collect();

    assert!(
        !staged
            .iter()
            .any(|p| p.starts_with(".yidam/tonpa/sibling/")),
        "the command bootstrap and PROTOCOL.md both prescribe staged an unpacked dependency. \
         Fix it in `sadhana/root/gitignore`. Staged: {staged:?}"
    );
    for record in [".yidam/tonpa/tonpa.lock", ".yidam/tonpa.toml"] {
        assert!(
            staged.contains(&record),
            "the ignore rule is too broad — it took {record}, which is the record. \
             Staged: {staged:?}"
        );
    }
}

/// `git add -A` after the editor extension activates stages no `.vscode/settings.json`.
///
/// The extension's vendor guard writes `files.readonlyInclude` at workspace scope, and that
/// scope is a file in the working tree. Three derived repositories committed it inside a
/// `vendor:` or `regen:` commit, and #1065 read the copies as hand-made. On the machine where
/// those corpora are edited, the same file also carries interpreter paths under a home
/// directory. So a tracked copy leaks machine paths.
///
/// `core.excludesFile` is pointed at nothing. A developer's global ignore often lists
/// `.vscode/`, and under one this test passes with no rule in the scaffold at all. The commits
/// were made on a machine without such a file, and that condition is what is reproduced here.
/// `.vscode/launch.json` is the over-reach check: the rule names one file, not the directory.
#[test]
fn a_prescribed_git_add_stages_no_editor_workspace_settings() {
    let repo = Derived::bootstrap();
    let root = repo.path();

    // What activation writes, as the three committed copies read.
    std::fs::create_dir_all(root.join(".vscode")).unwrap();
    std::fs::write(
        root.join(".vscode/settings.json"),
        "{\n    \"files.readonlyInclude\": {\n        \"**/.yidam/.vendor/**\": true\n    }\n}\n",
    )
    .unwrap();
    std::fs::write(root.join(".vscode/launch.json"), "{}\n").unwrap();
    // A subfolder opened as its own workspace gets its own copy.
    std::fs::create_dir_all(root.join("web/.vscode")).unwrap();
    std::fs::write(root.join("web/.vscode/settings.json"), "{}\n").unwrap();

    git(root, &["-c", "core.excludesFile=/dev/null", "add", "-A"]);
    let staged = common::git::out(root, &["diff", "--cached", "--name-only"]);
    let staged: Vec<&str> = staged.lines().collect();

    assert!(
        !staged.iter().any(|p| p.ends_with(".vscode/settings.json")),
        "the command bootstrap and PROTOCOL.md both prescribe staged the editor's workspace \
         settings, which the extension writes on every activation. Fix it in \
         `sadhana/root/gitignore`. Staged: {staged:?}"
    );
    assert!(
        staged.contains(&".vscode/launch.json"),
        "the ignore rule is too broad — it took all of `.vscode/`. Staged: {staged:?}"
    );
}

/// Step 8.5 is load-bearing, and the skill still prescribes it.
///
/// The bootstrap protocol used to end at the `vendor:` commit. It installed a CI workflow
/// that runs `yidam regen --check`, a scaffold carrying REGEN markers in eight files, and a
/// CLI that could refresh them — and ran none of it. The templates' markers are generated
/// from a corpus that did not exist when the template was written, so they are stale from
/// the moment they are copied: a repository with no nodes at all reports ten stale blocks.
/// Every derived repository's first push therefore failed on generated content nobody wrote.
///
/// Two halves, and both are needed. That a repository stopped before the gate *fails* it is
/// what makes the step necessary rather than ceremonial — if this ever passes, the staleness
/// was fixed somewhere better and step 8.5 can be reconsidered. That `bootstrap.md` still
/// names the command is what makes it happen. A step that is necessary and absent is the
/// state this test exists to prevent returning to.
#[test]
fn the_scaffold_is_stale_on_arrival_and_bootstrap_says_to_fix_it() {
    let stopped = Derived::before_the_gate();
    let out = stopped.yidam(&["regen", "--check"]);
    assert!(
        !out.status.success(),
        "a repository stopped at the `vendor:` commit passes `regen --check`.\n\
         If the scaffold no longer ships stale blocks, that is a better fix than step 8.5 \
         and this test should be retired deliberately rather than deleted:\n{}",
        text(&out)
    );

    let skill = std::fs::read_to_string(repo_root().join("yidam/prelude/skills/bootstrap.md"))
        .expect("the bootstrap skill");
    assert!(
        skill.contains("yidam regen"),
        "a repository that stops before the gate fails it, and bootstrap.md no longer tells \
         the agent to run `yidam regen`. Every derived repository's first push will fail on \
         generated content nobody wrote."
    );
    assert!(
        skill.contains("mise run yidam-build"),
        "bootstrap.md prescribes running the gate but never installs the binary that runs it"
    );
}

/// The local gate runs every yidam gate CI gates on, with every flag CI passes it.
///
/// `mise run ci` is what the derived README tells a new repository to run first, and
/// `.github/workflows/ci.yml`'s corpus job is what decides whether the push is green. They
/// were not the same set: the local gate ran `graph-check` and CI ran `graph-check`, `lint`
/// and `regen --check`. A repository could therefore pass its own gate and fail its first
/// build, on a check it had no local way to run.
///
/// **Compared by command, not by subcommand** (#938). This read subcommands alone, on the
/// reasoning that `lint --commits --range origin/main..HEAD` names a remote-tracking ref a
/// working copy may not have, so requiring the flags to match would force the local gate to
/// carry an argument that cannot work there. The reasoning was sound about the *value* and
/// wrong about the flag: the local gate resolves its own range and passes the same flags, and
/// meanwhile `graph-lint` (`yidam lint`, no `--commits`) and CI's `yidam lint --commits`
/// both reduced to `lint`, so the one check a contributor cannot act on after the fact —
/// history cannot be rewritten to fix a commit verb — was the one this test could not see
/// was missing.
///
/// So: flag NAMES must match, values are each side's own business. CI's flags must be a
/// subset of some local invocation's, which is the direction that matters — the local gate
/// may check more than CI, never less. A flag CI passes and the local gate does not is a
/// divergence in either direction (`--warn` in CI alone would be one too), and that is a
/// human's call rather than something to classify here.
///
/// Both sides are read out of the files. A list here would be a third thing to keep in step,
/// which is the failure this is guarding against in the first place.
#[test]
fn the_local_gate_runs_what_ci_gates_on() {
    let root = repo_root();
    let workflow = std::fs::read_to_string(root.join("sadhana/github/workflows/ci.yml")).unwrap();
    let mise_root = std::fs::read_to_string(root.join("sadhana/root/mise.toml")).unwrap();
    let mise_layer = std::fs::read_to_string(root.join("mise.yidam.toml")).unwrap();

    /// One `yidam <cmd> [--flag …]` invocation, reduced to what a gate is.
    #[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct Invocation {
        cmd: String,
        /// Long flag NAMES only. `--range origin/main..HEAD` contributes `--range`: the
        /// value is where the two sides legitimately differ, and is not part of the check.
        flags: BTreeSet<String>,
    }

    impl Invocation {
        fn render(&self) -> String {
            let mut s = format!("yidam {}", self.cmd);
            for f in &self.flags {
                s.push(' ');
                s.push_str(f);
            }
            s
        }
    }

    /// A word read as a long flag name, or `None` if it is not one.
    ///
    /// The trailing quote is trimmed because `mise.yidam.toml` holds a one-line
    /// `run = "yidam regen --check"`, whose last word arrives here as `--check"`. Reading
    /// that as its own flag is not a harmless untidiness: it is a name CI's unquoted
    /// `--check` can never be a subset of, so the comparison reports a divergence that is
    /// entirely this parse's own.
    fn flag(word: &str) -> Option<String> {
        let word = word.trim_matches(|c: char| c == '"' || c == '\'');
        if !word.starts_with("--") {
            return None;
        }
        // `--range=x` and `--range x` are the same flag.
        let name = word.split('=').next().unwrap_or(word);
        // Not a gate: it picks who reads the findings, and moves no verdict (#2540). CI asks
        // for annotations, which a terminal has no use for.
        (name != "--format").then(|| name.to_string())
    }

    /// The `yidam …` invocation on a line, ignoring comments.
    fn invocation(line: &str) -> Option<Invocation> {
        let line = line.split('#').next()?.trim();
        let at = line.find("yidam ")?;
        // `.yidam/bin/yidam` and `.yidam.toml` are paths, not invocations.
        if line[..at].ends_with(['/', '.']) {
            return None;
        }
        let mut words = line[at + "yidam ".len()..].split_whitespace();
        let cmd = words.next()?.trim_matches(|c: char| c == '"' || c == '\'');
        // Flags and paths are not subcommands; `--version` asks what answered, not a gate.
        if cmd.is_empty() || cmd.starts_with('-') || cmd.contains('/') || cmd.contains('.') {
            return None;
        }
        Some(Invocation {
            cmd: cmd.to_string(),
            flags: words.filter_map(flag).collect(),
        })
    }

    // The extractor, self-tested against a literal before it is trusted over two files.
    // Without this, the mutation that matters passes silently: a flag scan that always
    // returns nothing reduces both sides to subcommands, and every assertion below still
    // holds — which is exactly the state this test was in while #938 was open.
    assert_eq!(
        invocation("        run: yidam lint --commits --range origin/main..HEAD"),
        Some(Invocation {
            cmd: "lint".into(),
            flags: ["--commits".to_string(), "--range".to_string()].into(),
        }),
        "the invocation parse does not read flags"
    );
    assert_eq!(
        invocation("        run: yidam lint --commits --format github"),
        invocation("        run: yidam lint --commits"),
        "a rendering flag is not part of what a gate is"
    );
    assert_eq!(invocation("        run: yidam --version"), None);

    let is_run = |l: &&str| {
        let t = l.trim_start();
        t.starts_with("run: ") || t.starts_with("- run: ")
    };
    let ci_gates: BTreeSet<Invocation> = workflow
        .lines()
        .filter(is_run)
        .filter_map(invocation)
        .collect();

    // What `mise run ci` reaches: its own body, plus the `run` of every task it delegates to.
    //
    // Anchored to whole lines. `mise.yidam.toml` explains its own naming in a comment that
    // contains the literal `[graph-check]`, so a substring search finds the prose 19k
    // characters before the task and reads a paragraph as a task body — which is how this
    // first reported the local gate as missing a check it runs.
    fn task_body<'a>(toml: &'a str, name: &str) -> Option<Vec<&'a str>> {
        let head = format!("[{name}]");
        let alt = format!("[tasks.{name}]");
        let mut lines = toml.lines().skip_while(|l| {
            let t = l.trim();
            t != head && t != alt
        });
        lines.next()?;
        Some(
            lines
                .take_while(|l| !l.trim_start().starts_with('['))
                .collect(),
        )
    }

    let ci_task = task_body(&mise_root, "ci").expect("sadhana/root/mise.toml [tasks.ci]");
    let mut local: BTreeSet<Invocation> = ci_task.iter().copied().filter_map(invocation).collect();
    for line in &ci_task {
        let Some(rest) = line.trim().strip_prefix("mise run ") else {
            continue;
        };
        let name = rest.split_whitespace().next().unwrap_or("");
        for src in [&mise_layer, &mise_root] {
            if let Some(body) = task_body(src, name) {
                local.extend(body.into_iter().filter_map(invocation));
            }
        }
    }

    assert!(
        ci_gates.len() >= 3,
        "found only {} yidam gate(s) in the derived ci.yml — the parse is broken, not the \
         workflow: {ci_gates:?}",
        ci_gates.len()
    );

    // Every `--flag` on a line the parse accepted must be in what it extracted. Discovered
    // rather than listed, so it does not rot as ci.yml changes, and independent of the
    // flag-reading half of `invocation` — which is the half a mutation would gut.
    let on_accepted_lines: BTreeSet<String> = workflow
        .lines()
        .filter(is_run)
        .filter(|l| invocation(l).is_some())
        .flat_map(|l| l.split_whitespace().filter_map(flag))
        .collect();
    assert!(
        !on_accepted_lines.is_empty(),
        "no yidam gate in the derived ci.yml carries a flag, so this test is comparing \
         nothing but subcommands and cannot see the divergence it exists for"
    );
    let extracted: BTreeSet<String> = ci_gates.iter().flat_map(|g| g.flags.clone()).collect();
    assert_eq!(
        extracted, on_accepted_lines,
        "the parse dropped flags the workflow passes"
    );

    let mut missing: Vec<String> = Vec::new();
    for gate in &ci_gates {
        let forms: Vec<&Invocation> = local.iter().filter(|i| i.cmd == gate.cmd).collect();
        if forms.is_empty() {
            missing.push(format!("`{}` — `mise run ci` never runs it", gate.render()));
        } else if !forms.iter().any(|i| gate.flags.is_subset(&i.flags)) {
            missing.push(format!(
                "`{}` — `mise run ci` runs `{}`",
                gate.render(),
                forms
                    .iter()
                    .map(|i| i.render())
                    .collect::<Vec<_>>()
                    .join("`, `"),
            ));
        }
    }
    assert!(
        missing.is_empty(),
        "CI's corpus job gates on what `mise run ci` does not:\n  {}\nA repository that \
         passes the gate its README names and fails its first push learns the difference \
         from a red build — and for the commit vocabulary it learns it too late to fix.",
        missing.join("\n  ")
    );
}

/// The local gate reports a bad commit verb, over the commits this branch adds and no more.
///
/// The test above holds the two gates' *command lines* together. This one runs the thing:
/// `the_local_gate_runs_what_ci_gates_on` would be satisfied by a task that passed
/// `--commits --range` to a range resolving to nothing, and so would every other test here —
/// `read_subjects` hands a range git cannot parse back as an empty list, so the check would
/// run over no commits and report a clean log. A resolution bug is therefore invisible
/// except by asking for a finding and getting it.
///
/// Two commits, one on each side of the base, because "it reported the bad verb" is also
/// what a task ignoring `--range` entirely would do. The one outside has to be absent.
///
/// A remote-tracking ref without a remote: `git update-ref` writes one directly, and
/// `git rev-parse` does not care how it got there. Nothing here touches the network.
#[test]
fn the_local_gate_reports_a_bad_commit_verb_within_the_branchs_range() {
    let repo = Derived::bootstrap();
    let root = repo.path();

    // Empty commits: the subject is the whole subject of this test, and a commit touching
    // no path stays governed by the vocabulary the same way a merge does.
    git(
        root,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "flumox: already pushed, outside the range",
        ],
    );
    let base = git_out(root, &["rev-parse", "HEAD"]);
    git(
        root,
        &["update-ref", "refs/remotes/origin/main", base.trim()],
    );
    git(
        root,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "zorbulate: not yet pushed, inside the range",
        ],
    );

    let out = repo.mise(&["run", "graph-lint-gate"]);
    let report = text(&out);
    // Warn severity, here as in CI. A check that gated on this would be unfixable by
    // definition — history cannot be rewritten to satisfy it.
    assert!(
        out.status.success(),
        "`mise run graph-lint-gate` must not gate on the commit vocabulary:\n{report}"
    );
    assert!(
        report.contains("zorbulate"),
        "the local gate ran the commit-vocabulary check over nothing:\n{report}"
    );
    assert!(
        !report.contains("flumox"),
        "the local gate ignored its range and re-reported already-pushed history, which is \
         the noise `--range` exists to remove:\n{report}"
    );
}

/// ...and with no remote to compare against, it reads the whole log rather than nothing.
///
/// This is the state a repository is in for as long as it takes to create the remote, and it
/// is the state `the_derived_repos_own_gate_passes_at_genesis` runs `mise run ci` in. The
/// silent-empty-range failure is the one to avoid: a gate that quietly checks no commits
/// looks exactly like a clean log.
#[test]
fn with_no_upstream_the_local_gate_reads_the_whole_log() {
    let repo = Derived::bootstrap();
    git(
        repo.path(),
        &[
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "zorbulate: a verb no vocabulary has",
        ],
    );

    let out = repo.mise(&["run", "graph-lint-gate"]);
    let report = text(&out);
    assert!(out.status.success(), "{report}");
    assert!(
        report.contains("no upstream"),
        "a repository with no remote must say which range it fell back to:\n{report}"
    );
    assert!(
        report.contains("zorbulate"),
        "the fallback reported nothing, so a repository that has never been pushed gets no \
         vocabulary check at all:\n{report}"
    );
}

// ── #647: one commit, one answer ──────────────────────────────────────────────
//
// The gate a derived repository fails on its first push is `yidam regen --check`, and what it
// checks has to be answerable. `status` used to render a count of phase branches into the block,
// which made the verdict a function of the *checkout* rather than of the commit — and there was
// then no committed value that was green both in a clone that had fetched and in a default CI
// checkout. Not wrong: unwinnable.
//
// The contract, as one sentence:
//
//   A REGEN block held by `--check` must be a function of what every checkout of that commit has
//   in common.
//
// Its three halves are the refs a checkout happens to hold, how much history it fetched, and what
// it has built, and one test below holds each. None could be a unit test over a generator: the
// failure is a property of a whole repository under two different fetches or two different build
// states, which is exactly what this file already builds.

/// Read a git command's output, for the fixtures below that need a hash back.
use common::git::out as git_out;

/// Half one: a phase ref appearing must not move a gated block.
///
/// **This is a live failure mode, not a hypothetical.** Pushing a phase branch reddened this gate
/// on every open pull request in a derived repository, on a file none of them had touched, because
/// the ref is visible to the generator and to nothing the pull request changed. The same field
/// also moved three times in an hour on an unchanged tree, as the branch was opened, merged, and
/// its ref deleted — two of those cost a `regen:` commit and one was stale before it could merge.
///
/// Both a settled ref and an active one, because they land in different counts and a fix that
/// dropped only the one the report happened to render would pass a test that checked one.
#[test]
fn the_gate_survives_a_phase_ref_appearing() {
    let repo = Derived::bootstrap();
    let root = repo.path();

    let before = repo.yidam(&["regen", "--check"]);
    assert!(
        before.status.success(),
        "the fixture does not pass its own gate before anything is varied, so nothing below \
         measures the variation:\n{}",
        text(&before)
    );

    // Settled: an ancestor of the baseline. Active: a commit that is not, built with
    // `commit-tree` so the working tree and the checked-out branch are untouched — the tree this
    // commit is compared against must be the one the gate just passed on.
    let head = git_out(root, &["rev-parse", "HEAD"]);
    let unmerged = git_out(
        root,
        &[
            "commit-tree",
            "HEAD^{tree}",
            "-p",
            &head,
            "-m",
            "phase: work in flight",
        ],
    );
    git(
        root,
        &["update-ref", "refs/remotes/origin/phase/settled", &head],
    );
    git(
        root,
        &[
            "update-ref",
            "refs/remotes/origin/phase/in-flight",
            &unmerged,
        ],
    );

    // The refs are real, and the report can see them. Without this the test passes just as well
    // against a build that cannot read refs at all, or a fixture where the update-ref did nothing.
    let json = text(&repo.yidam(&["status", "--format", "json"]));
    let report: serde_json::Value = serde_json::from_str(&json).expect(&json);
    assert_eq!(
        (
            report["active_phases"].as_u64(),
            report["settled_phases"].as_u64()
        ),
        (Some(1), Some(1)),
        "the fixture's two phase refs are not both visible to `status --format json`, so the \
         variation this test applies is not the one it describes:\n{json}"
    );

    let after = repo.yidam(&["regen", "--check"]);
    assert!(
        after.status.success(),
        "two refs appeared, no commit was made, and the gate on the committed block went red. \
         A REGEN block must not read anything outside the tree:\n{}",
        text(&after)
    );
}

/// Half three: a build artifact appearing must not move a gated block either.
///
/// **The same shape as half one, found two releases later and from the other direction (#895).**
/// Three generators decided what to write by stat-ing a path nothing commits — `status` rendered
/// `index present` / `index not initialized`, `index-status` rendered a build date and a
/// stale-node count, `bundle-status` rendered a byte size. Measured on the reporting corpus, same
/// tree and same commit: `mv .yidam/index /tmp` took `regen --check` from exit 1 to exit 0. CI has
/// no index and never saw it, so the gate was red for exactly the contributors who had adopted
/// `--features index` — which that corpus's own decision record had invited them to do.
///
/// **Discovered rather than listed.** The artifacts are placed and the whole gate is re-run, so a
/// block the scaffold grows tomorrow is covered tomorrow. A test naming the three known blocks
/// would stop covering the fourth without ever going red — and half one's sibling defect is what
/// a list like that already missed once. The precondition below is what keeps the discovery
/// honest: it asserts the scaffold really does ship blocks about these artifacts, so a fixture
/// that had quietly lost them could not pass this vacuously.
///
/// The second assertion is the other repair. `*.lance/` alone left `meta.json` and
/// `embed.config.json` tracked, so a `git add -A` after an index build staged half an index — and
/// `index-build` writes `indexed_commit` as the *current* HEAD, so committing it advanced HEAD
/// past that by one, and the commit that recorded "up-to-date" was itself what made it stale.
#[test]
fn the_gate_survives_an_index_and_a_bundle_being_built() {
    let repo = Derived::bootstrap();
    let root = repo.path();

    // The scaffold has to ship blocks about these artifacts, or nothing below is varied.
    let scaffolded: Vec<&str> = ["index-status", "bundle-status"]
        .into_iter()
        .filter(|generator| {
            let marker = format!("<!-- REGEN: yidam {generator}");
            walkdir::WalkDir::new(root)
                .into_iter()
                .filter_map(Result::ok)
                .filter(|e| {
                    e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "md")
                })
                .any(|e| std::fs::read_to_string(e.path()).is_ok_and(|text| text.contains(&marker)))
        })
        .collect();
    assert_eq!(
        scaffolded,
        vec!["index-status", "bundle-status"],
        "a bootstrapped repository no longer carries a block about the index or the bundle, \
         so this test is watching nothing. Found: {scaffolded:?}"
    );

    let before = repo.yidam(&["regen", "--check"]);
    assert!(
        before.status.success(),
        "the fixture does not pass its own gate before anything is varied, so nothing below \
         measures the variation:\n{}",
        text(&before)
    );

    // Neither artifact exists yet — and that has to be asserted, not assumed. `CREATED_EMPTY`
    // in the fixture helper used to create `.yidam/index/` at genesis, on the strength of a
    // comment rather than of bootstrap's step 3. Against that fixture the old `status` cell
    // read `present` on both sides of the variation below, so the whole test passed with the
    // defect #895 reports still in the binary. A precondition that names the state being
    // varied is the only thing that would have said so.
    for artifact in [".yidam/index", ".yidam/bundle.yiz"] {
        assert!(
            !root.join(artifact).exists(),
            "a bootstrapped repository already has `{artifact}`, so building one below varies \
             nothing and every assertion after it holds vacuously"
        );
    }

    // What `--features index` and `yidam export --format bundle` leave behind. Written rather
    // than built: compiling the index feature here would make this test cost twenty minutes to
    // assert something about a directory's existence.
    std::fs::create_dir_all(root.join(".yidam/index")).expect("index dir");
    std::fs::write(
        root.join(".yidam/index/meta.json"),
        r#"{"generated_at":1780000000,"model_name":"bge-small-en-v1.5",
            "embedding_dim":384,"node_count":1,"indexed_commit":"deadbeef"}"#,
    )
    .expect("meta.json");
    std::fs::write(root.join(".yidam/index/embed.config.json"), "{}").expect("embed config");
    std::fs::write(root.join(".yidam/bundle.yiz"), b"not really a bundle").expect("bundle");

    let after = repo.yidam(&["regen", "--check"]);
    assert!(
        after.status.success(),
        "an index and a bundle were built, no commit was made, and the gate on the committed \
         blocks went red. A REGEN block must not read anything outside the tree:\n{}",
        text(&after)
    );

    // And neither artifact is something `git add -A` would stage.
    let staged = git_out(root, &["status", "--porcelain"]);
    assert_eq!(
        staged, "",
        "building an index and a bundle left the working tree dirty, so `git add -A` would \
         commit a build artifact — and a committed index can never agree with the HEAD it \
         records. Fix it in `sadhana/root/gitignore`."
    );
}

/// Half two: depth. The gate refuses rather than returning a verdict it cannot compute.
///
/// `genesis` reads the repository's first commit and a shallow clone does not have one — but git
/// answers anyway, naming the boundary commit, so the generator writes a date the clone invented
/// and `--check` asks you to commit it. Measured on a real corpus: `genesis 2026-08-28` from a full
/// clone of a commit, `2026-09-07` from a `--depth 1` clone of the same commit.
///
/// The assertion is deliberately not "it passes". Making every generator depth-invariant would
/// cost `genesis` and the catalog's TTL ages, which are history by definition. So the command
/// states its precondition instead — and a gate that cannot compute its verdict must refuse, not
/// pass. The message has to name the remedy, because the person reading it is a CI log.
#[test]
fn the_gate_refuses_a_shallow_clone_rather_than_gating_an_invented_value() {
    let repo = Derived::bootstrap();

    // `file://`, not a path: git hardlinks a local clone's objects and ignores `--depth`.
    let dest = tempfile::tempdir().expect("tempdir");
    let clone = dest.path().join("shallow");
    let url = format!("file://{}", repo.path().display());
    common::git::git(
        dest.path(),
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            &url,
            &clone.to_string_lossy(),
        ],
    );
    assert_eq!(
        git_out(&clone, &["rev-parse", "--is-shallow-repository"]),
        "true",
        "the clone is not shallow, so this test proves nothing"
    );
    assert_eq!(
        git_out(&clone, &["rev-parse", "HEAD"]),
        git_out(repo.path(), &["rev-parse", "HEAD"]),
        "the clone is at a different commit than the fixture, so any difference in the block \
         has a second explanation"
    );

    let out = crate::common::yidam()
        .current_dir(&clone)
        .args(["regen", "--check"])
        .output()
        .expect("yidam regen --check");
    let said = text(&out);
    assert!(
        !out.status.success(),
        "the gate returned a verdict on a block it cannot compute:\n{said}"
    );
    assert!(
        said.contains("shallow"),
        "the refusal does not name the cause:\n{said}"
    );
    for remedy in ["--unshallow", "fetch-depth: 0"] {
        assert!(
            said.contains(remedy),
            "the refusal does not name `{remedy}`, and the reader is a CI log:\n{said}"
        );
    }

    // The writing mode refuses too, and for the sharper reason: it would commit the invented
    // date. A repository whose gate refuses and whose writer obliges is one that produces the
    // very commit the gate exists to prevent.
    let wrote = crate::common::yidam()
        .current_dir(&clone)
        .arg("regen")
        .output()
        .expect("yidam regen");
    assert!(
        !wrote.status.success(),
        "`yidam regen` rewrote the blocks from a truncated history:\n{}",
        text(&wrote)
    );
    assert_eq!(
        git_out(&clone, &["status", "--porcelain"]),
        "",
        "`yidam regen` refused and still wrote to the tree"
    );
}

/// Steps 4 and 7 check the corpus before the genesis commit, on the tree as it then stands.
///
/// Until #2281 the first check in the skill came after the genesis commit, so a class file that
/// did not parse or an edge its class does not declare was found only by amending the commit
/// meant as testimony. The skill now runs `graph-check` after step 4 and `graph-check` with
/// `lint --warn` after step 7 when a binary is on `PATH`, and that only helps if both answer on
/// what is there at that moment: an unborn `HEAD`, and the whole template still beside the
/// corpus. This holds that they do, that each catches what the skill says it is for, and that the
/// skill's reading rule — act on findings under `.yidam/` — is decisive: on a clean seed the
/// template's own findings leave nothing there to act on.
#[test]
fn the_corpus_is_checked_before_genesis_beside_the_template() {
    let root = repo_root();
    let dir = tempfile::tempdir().expect("tempdir");
    let target = dir.path();
    for tracked in tracked_under(&root, ".") {
        if !root.join(&tracked).is_file() {
            continue; // `yidam/cli/design` is a symlink to a directory, not a file to copy
        }
        let to = target.join(&tracked);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(root.join(&tracked), &to).unwrap_or_else(|e| panic!("copy {tracked}: {e}"));
    }
    std::fs::write(
        target.join(".yidam.toml"),
        "[yidam]\norigin = \"git@github.com:goedelsoup/yidam.git\"\ncommit = \"unknown\"\n",
    )
    .unwrap();
    git(target, &["init", "-q", "-b", "main"]);

    let corpus = target.join(".yidam/corpus");
    std::fs::create_dir_all(corpus.join("source")).unwrap();
    let run = |args: &[&str]| {
        common::yidam()
            .current_dir(target)
            .args(args)
            .output()
            .expect("running the built binary")
    };

    // ── after step 4: the schema alone ──
    std::fs::write(
        corpus.join("source.ont.yml"),
        "class: source\nlabel: Source\ndescription: |\n  A document.\nproperties:\n  \
         - name: date\n    type: date\n    description: when it was written\nedges:\n  \
         - relationship: cites\n    target: source\n    direction: out\n    \
         description: one source cites another\n",
    )
    .unwrap();
    let out = run(&["graph-check"]);
    assert!(
        out.status.success(),
        "step 4's check failed on a well-formed class with no instances yet:\n{}",
        text(&out)
    );
    std::fs::write(
        corpus.join("broken.ont.yml"),
        "class: broken\nlabel: [oops\n",
    )
    .unwrap();
    let out = run(&["graph-check"]);
    assert!(
        !out.status.success() && text(&out).contains("broken.ont.yml"),
        "step 4's check passed a class file that does not parse:\n{}",
        text(&out)
    );
    std::fs::remove_file(corpus.join("broken.ont.yml")).unwrap();

    // ── after step 7: instances, one with a broken link and an undeclared edge ──
    let instance = |name: &str, target: &str, rel: &str, date: bool| {
        let date = if date {
            "properties:\n  date: 2020-01-01\n"
        } else {
            ""
        };
        std::fs::write(
            corpus.join(format!("source/{name}.yml")),
            format!(
                "class: source\nlabel: {name}\ndescription: |\n  Source {name} [open].\n{date}\
                 links:\n  - target: ../source/{target}.yml\n    relationship: {rel}\n  \
                 - target: ../source.ont.yml\n    relationship: instance-of\n"
            ),
        )
        .unwrap();
    };
    instance("a", "b", "cites", true);
    instance("b", "missing", "refutes", true);
    let out = run(&["graph-check"]);
    assert!(
        !out.status.success() && text(&out).contains("missing.yml"),
        "step 7's graph-check passed a broken link:\n{}",
        text(&out)
    );

    instance("b", "a", "refutes", true);
    let out = run(&["graph-check"]);
    assert!(out.status.success(), "{}", text(&out));
    let corpus_findings = || {
        let out = run(&["lint", "--warn", "--format", "json"]);
        assert!(
            out.status.success(),
            "`lint --warn` failed before genesis:\n{}",
            text(&out)
        );
        let report: serde_json::Value =
            serde_json::from_slice(&out.stdout).expect("lint --format json");
        let mut found = Vec::new();
        for check in report["checks"].as_array().expect("checks") {
            for v in check["violations"].as_array().into_iter().flatten() {
                let node = v["node"].as_str().unwrap_or_default();
                if node.starts_with(".yidam/") {
                    found.push(format!("{} {node}", check["id"].as_str().unwrap_or("?")));
                }
            }
        }
        found
    };
    let found = corpus_findings();
    assert!(
        found
            .iter()
            .any(|f| f == "unlicensed-edge .yidam/corpus/source/b.yml"),
        "step 7's lint did not report an edge its class does not declare: {found:?}"
    );

    instance("b", "a", "cites", true);
    let found = corpus_findings();
    assert!(
        found.is_empty(),
        "a clean seed still leaves findings under `.yidam/`, so the skill's rule — act on \
         those, the template's own leave in step 8 — no longer separates the two: {found:?}"
    );

    assert!(
        !common::git::succeeded(target, &["rev-parse", "--verify", "-q", "HEAD"]),
        "a commit was written; this test is about the tree before genesis"
    );
}
