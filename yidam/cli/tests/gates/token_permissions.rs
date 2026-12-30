//! Every workflow says what its token may do (#3115).
//!
//! A workflow with no `permissions:` runs each job with the repository's default token. Where
//! an owner left that default at read and write, a pull request's code and every action the
//! workflow pulls can push. The scaffold's `ci.yml` shipped without one, beside three
//! workflows that each declared theirs, and yidam's own `ci.yml` and `install-channels.yml`
//! had none either. No test read the line, so nothing said so.
//!
//! The rule is a top-level `permissions:` in every workflow, under `sadhana/github/workflows/`
//! and under `.github/workflows/`. A job may widen it for itself. The files are found by
//! walking, so a new workflow is covered with no edit here.
//!
//! The scaffold's `ci.yml` is held to more. It writes nothing, so its top-level block is
//! `contents: read` and nothing else. And each job inside its `YIDAM:CI` region carries the
//! same block, because a re-vendor rewrites that region and not the lines above `jobs:`: the
//! job-level copy is the one a repository made before cli/v0.38.0 receives.
//!
//! The one token that `ci.yml` mints, for private dependencies (#3327), is held to the same
//! rule: it asks for `contents: read` alone, and only where a repository names an App.

use crate::common;
use yidam_core::yaml::Value;

const SCAFFOLD_CI: &str = "sadhana/github/workflows/ci.yml";

/// Every workflow file under `dir`, repository-relative, with its text and its parsed form.
fn workflows(dir: &str) -> Vec<(String, String, Value)> {
    let root = common::repo_root();
    let mut out = Vec::new();
    for entry in common::repo_walk(&root.join(dir)) {
        let path = entry.path();
        let is_yaml = path.extension().is_some_and(|e| e == "yml" || e == "yaml");
        if !entry.file_type().is_file() || !is_yaml {
            continue;
        }
        // The walk is one directory deep, and a name joined here reads the same on Windows.
        let rel = format!("{dir}/{}", entry.file_name().to_string_lossy());
        let text =
            std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{rel} is unreadable ({e})"));
        let doc: Value = yidam_core::yaml::from_str(&text)
            .unwrap_or_else(|e| panic!("{rel} does not parse: {e}"));
        out.push((rel, text, doc));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        out.iter().any(|(rel, ..)| rel == &format!("{dir}/ci.yml")),
        "the walk of {dir}/ did not find ci.yml, so it is reading the wrong tree. Found: {:?}",
        out.iter().map(|(rel, ..)| rel).collect::<Vec<_>>()
    );
    out
}

/// Whether `block` is `contents: read` and no other permission.
fn reads_contents_alone(block: Option<&Value>) -> bool {
    block
        .and_then(Value::as_mapping)
        .is_some_and(|m| m.len() == 1 && m.get("contents").and_then(Value::as_str) == Some("read"))
}

/// The names of the jobs written inside the `YIDAM:CI` region of the scaffold's `ci.yml`.
fn region_jobs(text: &str) -> Vec<String> {
    let mut inside = false;
    let mut jobs = Vec::new();
    for line in text.lines() {
        if line.contains("<!-- YIDAM:CI -->") {
            inside = true;
        } else if line.contains("<!-- /YIDAM:CI -->") {
            inside = false;
        } else if inside {
            // A job is a key at two spaces. Its own keys and a script's lines sit deeper.
            let key = line
                .strip_prefix("  ")
                .filter(|k| !k.starts_with([' ', '#']));
            if let Some(name) = key.and_then(|k| k.strip_suffix(':')) {
                jobs.push(name.to_string());
            }
        }
    }
    jobs
}

#[test]
fn every_workflow_declares_its_token_permissions() {
    let mut undeclared = Vec::new();
    for dir in ["sadhana/github/workflows", ".github/workflows"] {
        for (rel, _, doc) in workflows(dir) {
            match doc.get("permissions") {
                Some(Value::Mapping(_) | Value::String(_)) => {}
                _ => undeclared.push(rel),
            }
        }
    }
    assert!(
        undeclared.is_empty(),
        "These workflows have no top-level `permissions:`, so every job in them runs with the \
         repository's default token, which may write:\n  {}\nAdd `permissions:` holding \
         `contents: read` above `jobs:`, and give a job its own block where it needs more.",
        undeclared.join("\n  ")
    );
}

#[test]
fn the_scaffolds_ci_reads_and_never_writes() {
    let (_, text, doc) = workflows("sadhana/github/workflows")
        .into_iter()
        .find(|(rel, ..)| rel == SCAFFOLD_CI)
        .unwrap();
    assert!(
        reads_contents_alone(doc.get("permissions")),
        "{SCAFFOLD_CI} declares more than `contents: read` at the top. Nothing in it writes; \
         a job that must gets its own block."
    );

    let jobs = region_jobs(&text);
    assert!(
        jobs.iter().any(|j| j == "corpus"),
        "the `YIDAM:CI` region of {SCAFFOLD_CI} was not read: found {jobs:?}"
    );
    let bare: Vec<&String> = jobs
        .iter()
        .filter(|name| {
            let job = doc.get("jobs").and_then(|j| j.get(name.as_str()));
            !reads_contents_alone(job.and_then(|j| j.get("permissions")))
        })
        .collect();
    assert!(
        bare.is_empty(),
        "These jobs in the `YIDAM:CI` region of {SCAFFOLD_CI} do not carry `permissions:` with \
         `contents: read` alone: {bare:?}. A re-vendor rewrites that region and not the top of \
         the file, so the job-level block is the one an existing repository receives."
    );
}

/// The App token for private dependencies reads contents and nothing else, and a repository
/// that names no App runs none of its steps and installs with the secret, as before (#3327).
#[test]
fn the_minted_token_reads_contents_and_is_opt_in() {
    let (_, _, doc) = workflows("sadhana/github/workflows")
        .into_iter()
        .find(|(rel, ..)| rel == SCAFFOLD_CI)
        .unwrap();
    let steps = doc
        .get("jobs")
        .and_then(|j| j.get("corpus"))
        .and_then(|j| j.get("steps"))
        .and_then(Value::as_sequence)
        .expect("the corpus job has steps");
    let at = |what: &str, found: &dyn Fn(&Value) -> bool| {
        let hits: Vec<usize> = (0..steps.len()).filter(|i| found(&steps[*i])).collect();
        assert_eq!(hits.len(), 1, "{SCAFFOLD_CI} has {} {what}", hits.len());
        hits[0]
    };
    let text = |step: usize, keys: &[&str]| {
        keys.iter()
            .try_fold(&steps[step], |v, k| v.get(k))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let has_id = |s: &Value, id: &str| s.get("id").and_then(Value::as_str) == Some(id);

    let key = at("steps with id tonpa-key", &|s| has_id(s, "tonpa-key"));
    let mint = at("steps that mint an App token", &|s| {
        s.get("uses")
            .and_then(Value::as_str)
            .is_some_and(|u| u.starts_with("actions/create-github-app-token@"))
    });
    let install = at("steps that run `yidam tonpa install`", &|s| {
        s.get("run").and_then(Value::as_str).map(str::trim) == Some("yidam tonpa install")
    });
    assert!(key < mint && mint < install, "{key}, {mint}, {install}");

    // Without a `permission-*` input, the token holds every permission the App has.
    let with = steps[mint].get("with").and_then(Value::as_mapping).unwrap();
    let asked: Vec<(&str, Option<&str>)> = with
        .iter()
        .filter_map(|(k, v)| Some((k.as_str()?, v.as_str())))
        .filter(|(k, _)| k.starts_with("permission-"))
        .collect();
    assert_eq!(asked, [("permission-contents", Some("read"))]);

    assert!(
        text(key, &["if"]).contains("vars.YIDAM_TONPA_APP_CLIENT_ID != ''"),
        "a repository that names no App must run neither step"
    );
    assert!(has_id(&steps[mint], "tonpa-app"));
    assert_eq!(
        text(mint, &["if"]),
        "steps.tonpa-key.outputs.present == 'true'"
    );
    assert_eq!(
        text(install, &["if"]),
        "hashFiles('.yidam/tonpa.toml') != ''"
    );
    assert_eq!(
        text(install, &["env", "YIDAM_TONPA_TOKEN"]),
        "${{ steps.tonpa-app.outputs.token || secrets.YIDAM_TONPA_TOKEN }}"
    );
}

#[test]
fn the_region_reader_finds_jobs_and_nothing_deeper() {
    let text = "jobs:\n  # <!-- YIDAM:CI --> note\n  # a comment:\n  one:\n    steps:\n      - \
                run: |\n          two:\n  three:\n  # <!-- /YIDAM:CI -->\n  four:\n";
    assert_eq!(region_jobs(text), ["one", "three"]);
}
