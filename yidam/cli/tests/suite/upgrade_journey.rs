//! A repository bootstrapped at `cli/v0.15.0` takes today's tree (#2173).
//!
//! Every other test here builds its derived repository from the tree under test, so none of
//! them meets what an upgrade meets: a vendored prelude, a task layer and catalog prose all
//! written by an older release. This one starts from a repository a release left behind and
//! walks it through the upgrade the migrations were written for, in the order a user meets
//! it:
//!
//! 1. `migrate routes` before a re-vendor refuses and leaves the tree untouched.
//! 2. The repository's own `mise run yidam-vendor-update` — the v0.15.0 task, not today's —
//!    re-vendors from this checkout.
//! 3. `migrate scaffold`, `migrate routes` and `migrate pins` each run, and each is checked
//!    on the files it wrote and the record it left.
//! 4. `lint` passes, and so does `regen --check` once `regen --commit` has refreshed the
//!    blocks today's generators write differently. `docs/upgrading.md` tells a user to run
//!    `yidam regen` once for exactly that.
//! 5. Each migration run a second time changes nothing.
//! 6. The re-vendor task from this checkout, now installed, runs once more and drops the pin's
//!    `template` field (#2593). The v0.15.0 task wrote that field again in step 2, as every task
//!    before `cli/v0.37.0` does, and nothing in between minded it.
//!
//! ## What is stood in for, and how
//!
//! - **Bootstrap.** The fixture, `tests/fixtures/upgrade-from-v0.15.0/derived.bundle`, was
//!   written by `recipe.sh` beside it, which stands in for the bootstrap dialogue the way the
//!   tag's own `Derived::build` does: the tag's MAPPING with no domain library and
//!   single-elector governance, the provenance pin, a genesis commit, step 8.5's `regen`, and
//!   one catalog entry whose prose dates a read by the genesis commit. `provenance.toml`
//!   records the tag, its commit and the bundle's `main`; this test refuses a bundle whose
//!   `main` is anything else.
//! - **The SSH clone.** The fixture's `.yidam.toml` names `git@github.com:goedelsoup/yidam.git`.
//!   The test rewrites `origin` to this checkout and commits that, so the old task clones a
//!   local path instead. A clone sees committed `HEAD` only: run locally with uncommitted
//!   edits, the re-vendor takes the last commit and not the edits. The old task clones with
//!   `--filter=blob:none`, which never finishes against a shallow repository (#2175), so the test
//!   refuses a shallow checkout up front. Every CI job that runs this suite checks out with
//!   `fetch-depth: 0`. A real origin on GitHub is never shallow.
//! - **The old binary.** Not needed. It wrote the fixture (the recipe's two `regen` runs) and
//!   is not run here: the old task layer runs through `mise` with this build installed as the
//!   pin at `.yidam/bin/yidam`, which is what a user upgrading does too.
//!
//! ## Why this tag, and why a bundle
//!
//! v0.15.0 is the newest release that needs all three migrations: its prelude has no
//! `routes.yml`, its `ci.yml` and `CLAUDE.md` carry no scaffold region, and its catalog has no
//! `commit:` pin. The newest such release leaves the least unrelated drift for this test to
//! wade through. The repository is stored as a git bundle: one binary file, which no
//! tracked-text gate reads (a tree of 500 vendored prose files would be read by every one of
//! them, against rules written for today's prelude), and which keeps the history that
//! `migrate pins` resolves a dated read against.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::common::{self, git, journey::Journey, journey::Scratch, repo_root, Run};

const FIXTURE: &str = "yidam/cli/tests/fixtures/upgrade-from-v0.15.0";

/// The bundle's `main`, as `provenance.toml` records it.
fn recorded_head() -> String {
    let text = std::fs::read_to_string(repo_root().join(FIXTURE).join("provenance.toml"))
        .expect("reading provenance.toml");
    text.lines()
        .find_map(|l| l.strip_prefix("head = "))
        .map(|v| v.trim().trim_matches('"').to_string())
        .expect("provenance.toml records `head`")
}

/// Every path `git status` reports, untracked files spelled one by one.
fn changed(j: &mut Journey) -> BTreeSet<String> {
    j.git(&["status", "--porcelain", "--untracked-files=all"])
        .stdout
        .lines()
        .map(|l| l[3..].to_string())
        .collect()
}

fn head(j: &mut Journey) -> String {
    j.git(&["rev-parse", "HEAD"]).stdout.trim().to_string()
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

/// The value after `prefix` on the line of `out` that starts with it.
fn line_after<'a>(out: &'a str, prefix: &str) -> Option<&'a str> {
    out.lines().find_map(|l| l.strip_prefix(prefix))
}

/// Run a migration, assert it wrote exactly `files` plus its record, and commit it under the
/// subject it suggests.
fn migrate(j: &mut Journey, op: &str, files: &[&str]) -> Run {
    let r = j.ok(&["migrate", op]);
    let record = line_after(&r.stdout, "record: ").map(str::to_string);
    j.expect(
        record.is_some(),
        &format!("`migrate {op}` names its record"),
    );
    let record = record.unwrap();
    let wrote = changed(j);
    let expected: BTreeSet<String> = files
        .iter()
        .map(|f| (*f).to_string())
        .chain([record.clone()])
        .collect();
    j.expect(
        wrote == expected,
        &format!("`migrate {op}` wrote {expected:?} and nothing else; it wrote {wrote:?}"),
    );
    let text = read(&j.root(), &record);
    j.expect(
        text.contains(&format!("operation: {op}\n")),
        &format!("{record} records the `{op}` operation"),
    );
    let subject = line_after(&r.stdout, "commit: ").map(str::to_string);
    j.expect(
        subject
            .as_deref()
            .is_some_and(|s| s.starts_with("migrate: ")),
        &format!("`migrate {op}` suggests a `migrate:` commit"),
    );
    j.git(&["add", "-A"]);
    j.git(&["commit", "-q", "-m", &subject.unwrap()]);
    r
}

/// `doctor` finds nothing wrong with where this repository says it came from. One check, because
/// the harness's own `yidam` is not the pinned one and a full `doctor` fails on that.
fn provenance_is_ok(j: &mut Journey, pin: &str) {
    let r = j.ok(&["doctor", "--only", "provenance", "--format", "json"]);
    let doctor: serde_json::Value = serde_json::from_str(&r.stdout).expect("doctor's report");
    let provenance = doctor["checks"]
        .as_array()
        .and_then(|checks| checks.iter().find(|c| c["id"] == "provenance"))
        .expect("doctor asks about provenance");
    j.expect(
        provenance["verdict"] == "ok",
        &format!("doctor reads {pin}: {provenance}"),
    );
}

/// The repository's own `mise run yidam-vendor-update`, whichever release wrote it.
fn re_vendor(j: &mut Journey, whose: &str, yidam_ref: Option<&str>) {
    let root = j.root();
    let t = Instant::now();
    let mut cmd = common::cleared("mise");
    cmd.current_dir(&root)
        .env("MISE_TRUSTED_CONFIG_PATHS", &root)
        .env("MISE_YES", "1")
        .args(["run", "yidam-vendor-update"]);
    if let Some(r) = yidam_ref {
        cmd.env("YIDAM_REF", r);
    }
    let out = cmd
        .output()
        .expect("running mise — the fixture's task layer is a mise file, so mise must be on PATH");
    let code = out.status.code().unwrap_or(-1);
    j.note(
        &format!("mise run yidam-vendor-update ({whose}) — exit {code}"),
        &format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        t.elapsed(),
    );
    j.expect(code == 0, &format!("{whose} exits 0"));
}

#[test]
fn journey_smoke_a_v0_15_0_repository_upgrades_through_every_migration() {
    let template = repo_root();
    let shallow = git::out(&template, &["rev-parse", "--is-shallow-repository"]);
    assert_eq!(
        shallow,
        "false",
        "{} is a shallow clone. The fixture's own re-vendor task clones it with \
         `--filter=blob:none`, which never finishes against a shallow repository. Fetch the \
         full history (`git fetch --unshallow`, or `fetch-depth: 0` in CI).",
        template.display()
    );
    let template_head = git::out(&template, &["rev-parse", "HEAD"]);
    let committed = |rel: &str| git::out(&template, &["show", &format!("HEAD:{rel}")]);

    let mut j = Journey::over(Scratch::empty(), FIXTURE);
    let root: PathBuf = j.root();
    let bundle = template.join(FIXTURE).join("derived.bundle");

    // The fixture, as provenance.toml says it is. The bundle carries `main` and no `HEAD`, so
    // a clone without `-b` checks out whatever `init.defaultBranch` names, and on a machine
    // with no setting that is `master`, which the bundle does not have.
    j.git(&[
        "clone",
        "-q",
        "-b",
        "main",
        &bundle.display().to_string(),
        ".",
    ]);
    let fixture_head = head(&mut j);
    j.expect(
        fixture_head == recorded_head(),
        &format!(
            "derived.bundle's main is {fixture_head}, and provenance.toml records {}. \
             Regenerate it with recipe.sh, or record the head it now has.",
            recorded_head()
        ),
    );
    let genesis = j.git(&["rev-list", "--max-parents=0", "HEAD"]).stdout;
    let genesis = genesis.trim().to_string();
    j.git(&["remote", "remove", "origin"]);
    j.git(&["config", "user.name", "Upgrader"]);
    j.git(&["config", "user.email", "upgrader@yidam.test"]);

    // The SSH clone's stand-in: the origin is this checkout.
    j.act(
        "install this build as the pin, and point origin at this checkout",
        |root| {
            common::install_pin(root);
            let toml = read(root, ".yidam.toml");
            let origin = format!("origin    = \"{}\"", template.display());
            let rewritten: Vec<String> = toml
                .lines()
                .map(|l| {
                    if l.starts_with("origin ") {
                        origin.clone()
                    } else {
                        l.to_string()
                    }
                })
                .collect();
            std::fs::write(root.join(".yidam.toml"), rewritten.join("\n") + "\n").unwrap();
        },
    );
    j.git(&[
        "commit",
        "-q",
        "-am",
        "vendor: the origin is a local checkout",
    ]);
    let before = head(&mut j);

    // 1. Before a re-vendor, `migrate routes` has nothing to replace the list with.
    let r = j.fails(&["migrate", "routes"]);
    j.expect(
        r.said()
            .contains("Re-vendor first: `mise run yidam-vendor-update`"),
        "the refusal names the re-vendor",
    );
    let untouched = changed(&mut j).is_empty() && head(&mut j) == before;
    j.expect(untouched, "the refused migration leaves the tree untouched");

    // 2. The repository's own re-vendor task, as v0.15.0 wrote it.
    j.expect(
        read(&root, ".yidam.toml").contains("template  = \"v0.8.0\""),
        "the fixture's pin has the `template` field",
    );
    re_vendor(&mut j, "the v0.15.0 task", None);
    let pin = read(&root, ".yidam.toml");
    j.expect(
        pin.contains("\ntemplate "),
        "the v0.15.0 task still writes `template`, so what follows runs on a pin that has it",
    );
    j.expect(
        pin.contains(&format!("commit    = \"{template_head}\"")),
        "the re-vendor pins this checkout's HEAD",
    );
    j.expect(
        read(&root, "mise.yidam.toml").trim() == committed("mise.yidam.toml"),
        "the re-vendor installs this checkout's task layer",
    );
    j.expect(
        read(&root, ".yidam/.vendor/prelude/routes.yml").trim()
            == committed("yidam/prelude/routes.yml"),
        "the re-vendor installs this checkout's prelude, routes.yml with it",
    );
    j.expect(
        !root.join(".yidam/.vendor/prelude/domains").exists(),
        "the re-vendor keeps the choice of no domain library",
    );
    j.git(&["add", "-A"]);
    j.git(&["commit", "-q", "-m", "vendor: re-vendor from this checkout"]);

    // 3. Each migration, on what it wrote.
    j.expect(
        !read(&root, ".github/workflows/ci.yml").contains("<!-- YIDAM:CI -->")
            && !read(&root, ".claude/CLAUDE.md").contains("<!-- YIDAM:CLAUDE -->")
            && !root.join(".claude/settings.json").exists(),
        "the fixture has no scaffold region and no hooks",
    );
    migrate(
        &mut j,
        "scaffold",
        &[
            ".github/workflows/ci.yml",
            ".claude/CLAUDE.md",
            ".claude/settings.json",
        ],
    );
    let ci = read(&root, ".github/workflows/ci.yml");
    j.expect(
        ci.contains("<!-- YIDAM:CI -->") && ci.contains("<!-- /YIDAM:CI -->"),
        "ci.yml carries the region",
    );
    let claude = read(&root, ".claude/CLAUDE.md");
    j.expect(
        claude.contains("<!-- YIDAM:CLAUDE -->") && claude.contains("<!-- /YIDAM:CLAUDE -->"),
        "CLAUDE.md carries the region",
    );
    let settings = read(&root, ".claude/settings.json");
    j.expect(
        settings.contains("yidam hook session-start") && settings.contains("yidam hook stop"),
        "settings.json runs the loop's hooks",
    );

    j.expect(
        !read(&root, "AGENTS.md").contains("<!-- REGEN: yidam routes"),
        "the fixture's AGENTS.md has a hand-written reading list",
    );
    migrate(&mut j, "routes", &["AGENTS.md"]);
    let agents = read(&root, "AGENTS.md");
    j.expect(
        agents.contains("<!-- REGEN: yidam routes"),
        "AGENTS.md carries the routes block",
    );

    let entry = ".yidam/catalog/practice-notes.md";
    j.expect(
        !read(&root, entry).contains("commit:"),
        "the fixture's catalog entry has no commit pin",
    );
    migrate(&mut j, "pins", &[entry]);
    let pinned = format!("    value: PRACTICE.md\n    commit: {genesis}\n");
    j.expect(
        read(&root, entry).contains(&pinned),
        "the location is pinned at the genesis commit its prose dated the read by",
    );

    // 4. The gates.
    j.ok(&["lint"]);
    j.ok(&["regen", "--commit"]);
    let r = j.ok(&["regen", "--check"]);
    j.expect(
        r.stdout.contains("Every REGEN block is current."),
        "regen --check reads every block current",
    );

    // 5. Each migration again: nothing to do.
    let settled = head(&mut j);
    for op in ["scaffold", "routes", "pins"] {
        let r = j.ok(&["migrate", op]);
        j.expect(
            r.stdout.starts_with("Nothing to migrate"),
            &format!("a second `migrate {op}` has nothing to migrate"),
        );
        let still = changed(&mut j).is_empty() && head(&mut j) == settled;
        j.expect(still, &format!("a second `migrate {op}` changes nothing"));
    }

    // 6. Today's task over a pin an older one wrote. `HEAD`, because the default is the newest
    // release, which the pin is already past.
    provenance_is_ok(&mut j, "a pin that has `template`");
    re_vendor(&mut j, "the task from this checkout", Some("HEAD"));
    let pin: toml::Value = toml::from_str(&read(&root, ".yidam.toml")).expect("the pin is TOML");
    let keys: Vec<&String> = pin["yidam"].as_table().expect("a table").keys().collect();
    j.expect(
        keys.iter().all(|k| *k != "template") && keys.iter().any(|k| *k == "release"),
        &format!("the pin has `release` and no `template`: {keys:?}"),
    );
    j.expect(
        pin["yidam"]["commit"].as_str() == Some(&template_head),
        "and it still pins this checkout's HEAD",
    );
    provenance_is_ok(&mut j, "the pin without it");
}
