//! The cluster contract, exercised against a bare remote and a `file://` vault — and the
//! boundary it exists for, tested by trying to break it (#475).
//!
//! Every pod of a generated workflow is one `yidam cluster <sub>` invocation, so the whole
//! run can be driven here without Argo: pin, step, land, in the order the DAG imposes, with
//! the records passed between them as the workflow passes them. What Argo adds — scheduling,
//! retries, which secret is mounted where — is asserted over the generated manifest in
//! `src/cmd/cluster/workflow.rs`'s own tests and pinned as the worked example in
//! `yidam/cluster/overlays/streamflow/`, which is built and compared with the objects it names.
//!
//! # The boundary
//!
//! RFC-0026 §3 requires that the invariant — a run authors operational commits and only
//! *proposes* epistemic ones — is not expressible as a manifest field or a policy override.
//! The cluster answers with a credential, and the tests below hold the credential to account
//! rather than the code path: a step pod handed a valid, well-formed commit and a remote it
//! cannot write to does not land it, and what it hears back is the remote refusing, not a
//! check in this binary agreeing to refuse. [`a_valid_sha_without_the_write_credential_does_not_land`]
//! is that test. If it ever passes because of a check, the invariant has become a code path
//! again and the issue reopens.

use crate::common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::git::{git, git_from, out, succeeded};
use common::Example;
use serde_json::{json, Value};

mod drafts;
mod report;
#[cfg(unix)]
mod scratch;
#[cfg(feature = "serve-http")]
mod served;

/// A corpus, the bare remote it pushes to, a vault directory, and a workspace for records.
struct Cluster {
    e: Example,
    work: tempfile::TempDir,
    /// Set by [`Cluster::with_github_app`]: the lander pushes as a GitHub App (#1233).
    app: Option<MockGithub>,
    /// Each `cluster` report this printed, by command, for `report.rs` to hold.
    printed: std::sync::Mutex<Vec<(String, Value)>>,
}

impl Cluster {
    /// Streamflow's shell pipeline: `travel-tier`, then `disclosure-envelope` after it.
    ///
    /// The typed calculator is dropped in every build. It declares no `after` and nothing
    /// reads it, so it is not part of the chain these tests walk, and a light build refuses
    /// a plan holding it. Whether a pod runs it is its own pair of tests, one per build,
    /// under "the typed arm" below.
    ///
    /// `travel-support`, the kit example (RFC-0056 §2.3), is dropped for the first reason:
    /// it declares no `after` and nothing reads it, so it would stay owed after every walk
    /// these tests make by hand.
    fn new() -> Self {
        let c = Self::as_declared();
        c.drop_steps_off_the_chain();
        c
    }

    /// Streamflow as the example declares it, typed step included. For what does not run a
    /// step, such as generating the workflow, which is the same in either build.
    fn as_declared() -> Self {
        Self::over(Example::materialize("streamflow"))
    }

    /// `e`'s repository as the corpus, pushed to a fresh bare remote's `main`.
    fn over(e: Example) -> Self {
        let work = tempfile::tempdir().unwrap();
        let remote = work.path().join("remote.git");
        git(work.path(), &["init", "-q", "--bare", "remote.git"]);
        std::fs::create_dir_all(work.path().join("vault")).unwrap();
        // The global config the binary sees: one that forbids git's fallback of inventing an
        // identity from the account name and hostname. A CI runner has no name to invent
        // one from, and this is what its failure looks like on a machine that does.
        std::fs::write(
            work.path().join("gitconfig"),
            "[user]\n\tuseConfigOnly = true\n",
        )
        .unwrap();
        git(
            &e.path(),
            &["remote", "add", "origin", remote.to_str().unwrap()],
        );
        git(&e.path(), &["push", "-q", "origin", "HEAD:refs/heads/main"]);
        Self {
            e,
            work,
            app: None,
            printed: std::sync::Mutex::default(),
        }
    }

    /// Remove every capability whose `run` is a table (the typed arm), and the kit example,
    /// then commit and push.
    ///
    /// Cut out of the text by section rather than re-serialized, so every other line of the
    /// manifest stays byte-for-byte what the tests below edit by string replacement.
    fn drop_steps_off_the_chain(&self) {
        let path = self.e.path().join(".yidam/capabilities.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        let manifest: toml::Table = toml::from_str(&text).unwrap();
        let typed: Vec<String> = manifest["capability"]
            .as_table()
            .unwrap()
            .iter()
            .filter(|(name, c)| {
                matches!(c.get("run"), Some(toml::Value::Table(_))) || *name == "travel-support"
            })
            .map(|(name, _)| format!("[capability.{name}]"))
            .collect();
        assert!(
            !typed.is_empty(),
            "streamflow declares no typed step, so this narrowing is dead code"
        );
        let mut skipping = false;
        let kept: String = text
            .lines()
            .filter(|line| {
                if line.starts_with('[') {
                    skipping = typed.iter().any(|header| line.trim() == header);
                }
                !skipping
            })
            .map(|line| format!("{line}\n"))
            .collect();
        let narrowed: toml::Table = toml::from_str(&kept).unwrap();
        assert_eq!(
            narrowed["capability"].as_table().unwrap().len(),
            manifest["capability"].as_table().unwrap().len() - typed.len(),
            "the cut removed exactly the sections off the chain"
        );
        std::fs::write(&path, kept).unwrap();
        git(
            &self.e.path(),
            &[
                "commit",
                "-qam",
                "chore: drop the steps off the chain these tests walk",
            ],
        );
        git(
            &self.e.path(),
            &["push", "-q", "origin", "HEAD:refs/heads/main"],
        );
    }

    fn remote(&self) -> PathBuf {
        self.work.path().join("remote.git")
    }

    fn vault_url(&self) -> String {
        format!("file://{}", self.work.path().join("vault").display())
    }

    /// Run the binary in the workspace — deliberately **not** in a checkout, because no pod
    /// stands in one either.
    fn yidam(&self, args: &[&str]) -> (String, String, i32) {
        self.yidam_in(self.work.path(), args)
    }

    /// Run the binary in `dir`, as an operator runs what reads a cluster from a checkout.
    fn yidam_in(&self, dir: &Path, args: &[&str]) -> (String, String, i32) {
        let o = crate::common::yidam()
            .current_dir(dir)
            .args(args)
            // A `file://` vault reads no credential, and a developer's ambient AWS session
            // must not be what decides whether this suite passes.
            .env_remove("AWS_ACCESS_KEY_ID")
            .env_remove("AWS_SECRET_ACCESS_KEY")
            .env_remove("AWS_SESSION_TOKEN")
            .env_remove("AWS_PROFILE")
            // A pod has no git identity but the one the binary gives its scratch clone. A
            // developer's global config must not supply the committer CI does not have.
            .env("GIT_CONFIG_GLOBAL", self.work.path().join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_AUTHOR_NAME")
            .env_remove("GIT_AUTHOR_EMAIL")
            .env_remove("GIT_COMMITTER_NAME")
            .env_remove("GIT_COMMITTER_EMAIL")
            // The App-mode lander talks to a mock API on 127.0.0.1, which a developer's
            // proxy must not be asked to reach.
            .env_remove("HTTPS_PROXY")
            .env_remove("https_proxy")
            .env_remove("HTTP_PROXY")
            .env_remove("http_proxy")
            .env_remove("ALL_PROXY")
            .env_remove("all_proxy")
            .output()
            .unwrap();
        if let (["cluster", command, ..], Ok(doc)) = (args, serde_json::from_slice(&o.stdout)) {
            let mut printed = self.printed.lock().unwrap();
            printed.push((format!("cluster {command}"), doc));
        }
        (
            String::from_utf8_lossy(&o.stdout).to_string(),
            String::from_utf8_lossy(&o.stderr).to_string(),
            o.status.code().unwrap_or(-1),
        )
    }

    /// The record a command delivers under `--format json`, unwrapped from the report.
    fn record(&self, args: &[&str]) -> Value {
        let mut full: Vec<&str> = args.to_vec();
        full.extend(["--format", "json"]);
        let (stdout, stderr, code) = self.yidam(&full);
        assert_eq!(code, 0, "yidam {args:?} failed:\n{stdout}{stderr}");
        let v: Value = serde_json::from_str(&stdout)
            .unwrap_or_else(|e| panic!("yidam {args:?} did not print JSON: {e}\n{stdout}"));
        assert_eq!(
            v["format_version"], "1",
            "the report envelope is the report module's, whatever the record's own version"
        );
        let record = v["record"].clone();
        assert_eq!(
            record["format_version"], 1,
            "the record carries the contract version"
        );
        record
    }

    fn remote_args(&self) -> Vec<String> {
        vec!["--remote".into(), self.remote().display().to_string()]
    }

    fn vault_args(&self) -> Vec<String> {
        vec!["--vault-url".into(), self.vault_url()]
    }

    fn pin(&self) -> Value {
        let mut args = vec!["cluster".to_string(), "pin".to_string()];
        args.extend(self.remote_args());
        args.extend(self.vault_args());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.record(&args)
    }

    fn step(&self, name: &str, bundle: &str) -> Value {
        self.step_from(name, bundle, None)
    }

    /// A step started from `image`, which the workflow hands every step as `--image`.
    fn step_from(&self, name: &str, bundle: &str, image: Option<&str>) -> Value {
        let mut args = vec![
            "cluster".to_string(),
            "step".to_string(),
            name.to_string(),
            "--bundle".to_string(),
            bundle.to_string(),
        ];
        if let Some(image) = image {
            args.extend(["--image".to_string(), image.to_string()]);
        }
        args.extend(self.vault_args());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.record(&args)
    }

    /// Hand a step record to the lander the way the workflow does: as a file.
    fn land_raw(&self, record: &Value) -> (String, String, i32) {
        let file = self.work.path().join("step.json");
        std::fs::write(&file, serde_json::to_string(record).unwrap()).unwrap();
        let mut args = vec![
            "cluster".to_string(),
            "land".to_string(),
            "--step-output".to_string(),
            format!("@{}", file.display()),
        ];
        match &self.app {
            None => args.extend(self.remote_args()),
            Some(app) => args.extend(app.land_args()),
        }
        args.extend(self.vault_args());
        // As the workflow passes it: where Argo reads the node's output parameter from.
        args.extend([
            "--out".to_string(),
            self.landed_path().display().to_string(),
            "--format".to_string(),
            "json".to_string(),
        ]);
        let _ = std::fs::remove_file(self.landed_path());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.yidam(&args)
    }

    /// The record the last landing left at `--out`, refusal or not.
    fn landed_path(&self) -> PathBuf {
        self.work.path().join("landed.json")
    }

    fn landed_record(&self) -> Value {
        let text = std::fs::read_to_string(self.landed_path()).expect("the lander wrote no record");
        serde_json::from_str(&text).unwrap()
    }

    fn land(&self, record: &Value) -> Value {
        let (stdout, stderr, code) = self.land_raw(record);
        assert_eq!(code, 0, "cluster land failed:\n{stdout}{stderr}");
        let v: Value = serde_json::from_str(&stdout).unwrap();
        v["record"].clone()
    }

    fn admit(&self) -> Value {
        let mut args = vec!["cluster".to_string(), "admit".to_string()];
        args.extend(self.remote_args());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.record(&args)
    }

    fn remote_ref(&self, name: &str) -> Option<String> {
        let o = common::git::raw(&self.remote(), &["rev-parse", "--verify", "-q", name]);
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
    }

    fn main_tip(&self) -> String {
        self.remote_ref("refs/heads/main")
            .expect("the remote has a main")
    }

    /// Bring the corpus checkout to the remote's `main`, so a commit made here can be pushed.
    fn sync(&self) {
        git(
            &self.e.path(),
            &["fetch", "-q", "origin", "refs/heads/main"],
        );
        git(&self.e.path(), &["reset", "-q", "--hard", "FETCH_HEAD"]);
    }

    /// Commit `message` over whatever `edit` did to the checkout, and push it to `main`.
    fn push_to_main(&self, message: &str, edit: impl FnOnce(&Path)) -> String {
        self.sync();
        edit(&self.e.path());
        git(&self.e.path(), &["add", "-A"]);
        git(&self.e.path(), &["commit", "-q", "-m", message]);
        git(
            &self.e.path(),
            &["push", "-q", "origin", "HEAD:refs/heads/main"],
        );
        out(&self.e.path(), &["rev-parse", "HEAD"])
    }

    /// Give the catalog one entry a pod can fetch with no network, and push it to `main`.
    ///
    /// A `kind: file` location over a file the corpus holds. Streamflow's own entry keeps its
    /// `url_template`, which needs a `--bind` a workflow does not pass and is skipped, and
    /// loses its bare `url`, which a pod built with `catalog-fetch` would really request.
    fn declare_a_file_location(&self) -> String {
        self.push_to_main("catalog: a gauge table a pod can read", |root| {
            let nwis = root.join(".yidam/catalog/usgs-nwis.md");
            let text = std::fs::read_to_string(&nwis).unwrap();
            let url = "  - kind: url\n    value: https://waterservices.usgs.gov/docs/instantaneous-values/\n    \
                       description: Documentation of the instantaneous-values service below.\n";
            assert!(
                text.contains(url),
                "streamflow's entry changed shape:\n{text}"
            );
            std::fs::write(&nwis, text.replace(url, "")).unwrap();
            std::fs::create_dir_all(root.join("sources")).unwrap();
            std::fs::write(root.join(GAUGES), "site,cfs\ncanyon-outlet,412\n").unwrap();
            std::fs::write(
                root.join(".yidam/catalog/gauge-table.md"),
                format!(
                    "---\nname: gauge-table\ndescription: A table of gauges.\ntype: dataset\n\
                     obtained: true\nlocation:\n  - kind: file\n    value: {GAUGES}\n---\n\n\
                     # Gauge table\n"
                ),
            )
            .unwrap();
        })
    }

    /// Subjects on the remote's `main`, newest first.
    fn subjects(&self, n: usize) -> Vec<String> {
        out(
            &self.remote(),
            &["log", &format!("-{n}"), "--format=%s", "refs/heads/main"],
        )
        .lines()
        .map(str::to_string)
        .collect()
    }
}

/// The file `declare_a_file_location` points a catalog entry at.
const GAUGES: &str = "sources/gauges.csv";

/// An image pinned by digest, as a release workflow names it.
const PINNED_HEX: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn pinned_image() -> String {
    format!("ghcr.io/example/yidam@sha256:{PINNED_HEX}")
}

/// The receipt committed on `main` for `step`.
fn committed_receipt(c: &Cluster, step: &str) -> yidam_core::yaml::Value {
    yidam_core::yaml::from_str(&out(
        &c.remote(),
        &["show", &format!("refs/heads/main:.yidam/runs/{step}.yml")],
    ))
    .unwrap()
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("not a string: {v}"))
}

// ── the pipeline ──────────────────────────────────────────────────────────────

/// Pin, step, land, step, land: both steps of the manifest, each landed on `main` with its
/// receipt, and afterwards nothing owed.
#[test]
fn the_pipeline_lands_every_step_with_its_receipt_and_then_owes_nothing() {
    let c = Cluster::new();
    let before = c.main_tip();

    let admission = c.admit();
    assert_eq!(admission["admitted"], true, "{admission}");
    assert_eq!(
        admission["stale"],
        serde_json::json!(["travel-tier", "disclosure-envelope"]),
        "both steps are stale in a corpus nothing has run in"
    );

    let pin = c.pin();
    assert_eq!(pin["branch"], "main");
    assert_eq!(s(&pin["sha"]), before);
    let bundle = s(&pin["bundle"]).to_string();
    assert!(
        c.work.path().join("vault").join(&bundle[..2]).exists()
            || std::fs::read_dir(c.work.path().join("vault"))
                .unwrap()
                .count()
                > 0,
        "the pin was put in the vault"
    );

    // ── step one, from an image named by a tag ──
    let step = c.step_from("travel-tier", &bundle, Some("ghcr.io/example/yidam:latest"));
    assert_eq!(step["outcome"], "ran", "{step}");
    assert_eq!(step["class"], "operational");
    assert_eq!(step["verb"], "compute");
    assert_eq!(step["input"], before.as_str());
    assert_eq!(step["receipt"], ".yidam/runs/travel-tier.yml");
    let built = s(&step["sha"]).to_string();
    assert!(step["bundle"].is_string(), "a ran step bundles its commit");
    assert_eq!(
        c.main_tip(),
        before,
        "the step wrote to the vault and nowhere else: main did not move"
    );

    let landed = c.land(&step);
    assert_eq!(landed["target"], "main");
    assert_eq!(landed["reparented"], false);
    assert_eq!(landed["attempts"], 1);
    assert_eq!(s(&landed["landed"]), built);
    assert_eq!(
        c.main_tip(),
        built,
        "the lander moved main to the step's commit"
    );
    assert_eq!(
        landed["next"]["sha"],
        built.as_str(),
        "the next pin is the branch after landing"
    );
    assert_eq!(
        out(
            &c.remote(),
            &["log", "-1", "--format=%an <%ae> / %cn <%ce>", &built]
        ),
        "yidam run <run@yidam> / yidam cluster <cluster@yidam>",
        "the run is the author and the pod is the committer; no person's identity was read"
    );

    // ── step two, on the pin the lander took ──
    let step2 = c.step("disclosure-envelope", s(&landed["next"]["bundle"]));
    assert_eq!(step2["outcome"], "ran", "{step2}");
    assert_eq!(step2["input"], built.as_str());
    let landed2 = c.land(&step2);
    assert_eq!(s(&landed2["landed"]), s(&step2["sha"]));

    let subjects = c.subjects(3);
    assert!(
        subjects[0].starts_with("compute:") && subjects[1].starts_with("compute:"),
        "two operational commits landed on main: {subjects:?}"
    );
    for step in ["travel-tier", "disclosure-envelope"] {
        assert!(
            succeeded(
                &c.remote(),
                &[
                    "cat-file",
                    "-e",
                    &format!("refs/heads/main:.yidam/runs/{step}.yml")
                ]
            ),
            "`{step}`'s receipt is on the branch — the receipt is the provenance, not the log"
        );
    }
    // A tag is not a digest and a shell step's program is not this binary: the receipt
    // records neither, rather than a claim the next push to `latest` would falsify.
    let receipt = committed_receipt(&c, "travel-tier");
    assert_eq!(receipt["format_version"].as_u64(), Some(3));
    for absent in ["image_digest", "version", "model", "config"] {
        assert!(
            receipt.get(absent).is_none(),
            "a shell step from a tagged image records no `{absent}`: {receipt:?}"
        );
    }

    // ── afterwards ──
    let admission = c.admit();
    assert_eq!(admission["admitted"], false, "{admission}");
    assert_eq!(admission["stale"], serde_json::json!([]));
    assert!(
        s(&admission["because"]).contains("nothing is owed"),
        "{admission}"
    );

    let fresh = c.step("travel-tier", s(&landed2["next"]["bundle"]));
    assert_eq!(fresh["outcome"], "fresh", "{fresh}");
    assert!(fresh["sha"].is_null() && fresh["bundle"].is_null());
    let nothing = c.land(&fresh);
    assert!(nothing["landed"].is_null() && nothing["target"].is_null());
    assert_eq!(nothing["next"]["sha"], s(&step2["sha"]));
}

/// Run every step admission calls stale, in its order, as the workflow would: a pin, then a
/// step and a land each, each step on the pin the last landing left. Returns the landings.
fn run_admitted(c: &Cluster, stale: &[Value]) -> Vec<Value> {
    let mut bundle = s(&c.pin()["bundle"]).to_string();
    let mut landings = vec![];
    for step in stale {
        let record = c.step(s(step), &bundle);
        let landed = c.land(&record);
        bundle = s(&landed["next"]["bundle"]).to_string();
        landings.push(landed);
    }
    landings
}

/// #1235. `--on-push` submits a run on every push to the branch, and the lander's push is a
/// push. What keeps that from looping is admission's answer rather than a filter on the
/// committer, so the answer is asserted here rather than assumed.
///
/// The sequence is a person's push, the run it is admitted for, and then the run each landing
/// push submits. Those queue on the corpus's mutex behind the run that landed them, so each
/// asks `admit` after that run has finished. The mid-chain question is asked too, and is
/// answered *admitted*. That is the race the mutex exists for, and if it ever answered
/// otherwise the mutex would be decoration.
#[test]
fn a_push_is_admitted_once_and_the_landers_own_push_is_not() {
    let c = Cluster::new();
    let quiet = c.admit();
    let landings = run_admitted(&c, quiet["stale"].as_array().unwrap());
    assert!(
        !landings.is_empty(),
        "the corpus started with nothing to run"
    );
    assert_eq!(c.admit()["admitted"], false, "the corpus did not settle");

    // A person downgrades a claim. `travel-tier` reads it, and its output changes, so
    // `disclosure-envelope`, which reads that output, has something to do as well.
    c.push_to_main("revise: canyon-outlet's claim is open again", |root| {
        let node = root.join(".yidam/corpus/gage/canyon-outlet.yml");
        let text = std::fs::read_to_string(&node).unwrap();
        let text = text.replacen("claim_tag: inference", "claim_tag: open", 1);
        assert!(
            text.contains("claim_tag: open"),
            "canyon-outlet moved its claim tag"
        );
        std::fs::write(node, text).unwrap();
    });
    let admission = c.admit();
    assert_eq!(admission["admitted"], true, "{admission}");
    let stale = admission["stale"].as_array().unwrap().clone();
    assert_eq!(
        stale.first().map(s),
        Some("travel-tier"),
        "the edit made its reader stale: {admission}"
    );

    // The run, asking what a push-submitted run would ask after each landing push.
    let mut bundle = s(&c.pin()["bundle"]).to_string();
    let mut mid_chain = vec![];
    for (i, step) in stale.iter().enumerate() {
        let landed = c.land(&c.step(s(step), &bundle));
        assert_eq!(landed["target"], "main", "{landed}");
        bundle = s(&landed["next"]["bundle"]).to_string();
        if i + 1 < stale.len() {
            mid_chain.push(c.admit());
        }
    }
    assert!(
        !mid_chain.is_empty(),
        "one step was stale, so no run asked between two landings and the race below is unread"
    );
    for early in &mid_chain {
        assert_eq!(
            early["admitted"], true,
            "a run that asked between two landings would race the run still landing: \
             {early}. That is why every generated workflow holds the corpus's mutex."
        );
    }

    // What every run the lander's pushes submitted asks, once the run before it is done.
    assert_eq!(
        out(
            &c.remote(),
            &["log", "-1", "--format=%cn", "refs/heads/main"]
        ),
        "yidam cluster",
        "the last push to main was the lander's"
    );
    let after = c.admit();
    assert_eq!(
        after["admitted"], false,
        "the lander's own push was admitted, so a run on push would run again on its own \
         landing: {after}"
    );
    assert_eq!(after["stale"], serde_json::json!([]));
    assert!(s(&after["because"]).contains("nothing is owed"), "{after}");
}

/// RFC-0094. A review of the ontology is a person's reading, so one coming due admits no run.
#[test]
fn an_ontology_due_a_review_is_owed_to_a_person_and_admits_no_run() {
    let c = Cluster::new();
    c.push_to_main("add: an interval the ontology is already past", |root| {
        let config = root.join(".yidam/config.toml");
        let held = std::fs::read_to_string(&config).unwrap_or_default();
        assert!(!held.contains("[due]"), "{held}");
        std::fs::write(&config, format!("{held}\n[due]\nontology_after = 1\n")).unwrap();
        std::fs::write(
            root.join(".yidam/corpus/survey.ont.yml"),
            "class: survey\nlabel: Survey\n",
        )
        .unwrap();
    });
    run_admitted(&c, c.admit()["stale"].as_array().unwrap());

    c.sync();
    let (stdout, stderr, code) = c.yidam_in(&c.e.path(), &["due", "--format", "json"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let due: Value = serde_json::from_str(&stdout).unwrap();
    let ontology = due["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|clock| clock["id"] == "ontology")
        .expect("an ontology clock");
    assert_eq!(ontology["state"], "due", "{ontology}");

    let admission = c.admit();
    assert_eq!(
        admission["owed"],
        json!([]),
        "admission counted a clock no run discharges: {admission}"
    );
    assert_eq!(admission["admitted"], false, "{admission}");
}

/// RFC-0090. A watched date is owed from the first day of its window until a person commits
/// the date it moves to, and no step of a run makes that commit. So a corpus owing nothing
/// but a date is not admitted, or every tick of that window would run it again.
#[test]
fn a_date_inside_its_window_is_owed_to_a_person_and_admits_no_run() {
    let c = Cluster::new();
    c.push_to_main("add: an obligation whose renewal has lapsed", |root| {
        let corpus = root.join(".yidam/corpus");
        std::fs::write(
            corpus.join("obligation.ont.yml"),
            "class: obligation\nlabel: Obligation\nproperties:\n  - name: renews\n    type: date\n",
        )
        .unwrap();
        std::fs::create_dir_all(corpus.join("obligation")).unwrap();
        std::fs::write(
            corpus.join("obligation/lease.yml"),
            "class: obligation\nlabel: Lease\nproperties:\n  renews: 2000-01-01\n",
        )
        .unwrap();
        std::fs::write(
            root.join(".yidam/config.toml"),
            "[[due.dates]]\nclass = \"obligation\"\nproperty = \"renews\"\nwithin = 90\n",
        )
        .unwrap();
    });
    // Whatever the push left for a run to do, done: what is owed after it is the date alone.
    run_admitted(&c, c.admit()["stale"].as_array().unwrap());

    // The clock is due at the tip admission reads.
    c.sync();
    let (stdout, stderr, code) = c.yidam_in(&c.e.path(), &["due", "--format", "json"]);
    assert_eq!(code, 0, "{stdout}{stderr}");
    let due: Value = serde_json::from_str(&stdout).unwrap();
    let dates = due["clocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|clock| clock["id"] == "dates")
        .expect("a dates clock");
    assert_eq!(dates["state"], "due", "{dates}");

    let admission = c.admit();
    assert_eq!(
        admission["owed"],
        json!([]),
        "admission counted a clock no run discharges: {admission}"
    );
    assert_eq!(admission["admitted"], false, "{admission}");
    assert!(
        s(&admission["because"]).contains("nothing is owed"),
        "{admission}"
    );
}

// ── the boundary ──────────────────────────────────────────────────────────────

fn set_mode_recursively(dir: &Path, dir_mode: u32, file_mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    for entry in std::fs::read_dir(dir).unwrap() {
        let p = entry.unwrap().path();
        if p.is_dir() {
            set_mode_recursively(&p, dir_mode, file_mode);
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(dir_mode)).unwrap();
        } else {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(file_mode)).unwrap();
        }
    }
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(dir_mode)).unwrap();
}

/// The definition of done, verbatim: a step pod handed a valid commit sha and no ref
/// credential cannot land it, and the failure is a permission error rather than a check.
///
/// The remote is the credential here. A pod that can read it can pin from it; a pod that
/// cannot write to it cannot move a ref on it, and there is nothing in this binary to argue
/// with about that. So: a well-formed step record, its commit in the vault, and a remote the
/// process cannot write. The lander's exit is non-zero, its stderr is git's refusal in git's
/// words, and `main` is where it was. Then the same record, with the permission restored,
/// lands — which is what shows the first refusal was the permission and nothing else.
#[test]
fn a_valid_sha_without_the_write_credential_does_not_land() {
    let c = Cluster::new();
    let pin = c.pin();
    let step = c.step("travel-tier", s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    refused_without_the_write_credential(&c, &step);
}

/// The same boundary for a built-in step: its commit is built by compiled-in code rather than
/// a declared argv, and the only thing between it and `main` is still the credential.
#[test]
fn a_builtin_steps_sha_without_the_write_credential_does_not_land() {
    let c = Cluster::new();
    c.declare_a_file_location();
    let pin = c.pin();
    let step = c.step_from("catalog-fetch", s(&pin["bundle"]), Some(&pinned_image()));
    assert_eq!(step["outcome"], "ran", "{step}");
    assert_eq!(step["class"], "operational");
    refused_without_the_write_credential(&c, &step);
}

/// Land `step` against a remote this process cannot write, and hold the refusal to being the
/// remote's; then land it with the permission back, which shows nothing else refused it.
///
/// `false` when it skipped, so a caller asserting on the landing after it stops too.
fn refused_without_the_write_credential(c: &Cluster, step: &Value) -> bool {
    let before = c.main_tip();
    set_mode_recursively(&c.remote(), 0o555, 0o444);
    let probe = std::fs::write(c.remote().join("objects").join("probe"), b"");
    if probe.is_ok() {
        // Root, or a filesystem that ignores mode bits: this process can write anything, and
        // the remote cannot stand in for a missing credential. The assertion below would be
        // measuring nothing, so it does not run. CI's runner is not root, so there this is
        // a failure rather than a skip (#1621).
        let _ = std::fs::remove_file(c.remote().join("objects").join("probe"));
        set_mode_recursively(&c.remote(), 0o755, 0o644);
        ci_report::skipped_unless_ci(
            "this process writes a read-only directory (root, or a filesystem that ignores \
             mode bits), so the remote cannot refuse it; run as a user without write access",
        );
        return false;
    }

    let (stdout, stderr, code) = c.land_raw(step);
    set_mode_recursively(&c.remote(), 0o755, 0o644);

    assert_ne!(code, 0, "landing without write access succeeded:\n{stdout}");
    assert!(
        stderr.contains("could not write refs/heads/main"),
        "the lander names what it could not do:\n{stderr}"
    );
    assert!(
        stderr.contains("remote rejected")
            || stderr.contains("Permission denied")
            || stderr.contains("unable to create"),
        "the refusal is the remote's, in the remote's words:\n{stderr}"
    );
    for check in ["not a permission either", "refs moved", "is not up to date"] {
        assert!(
            !stderr.contains(check),
            "the refusal came from a check in this binary, not from the permission:\n{stderr}"
        );
    }
    assert_eq!(c.main_tip(), before, "main did not move");

    // The same record, once the process may write: it lands. Nothing about the record
    // changed between the two attempts, so the credential was the whole difference.
    let landed = c.land(step);
    assert_eq!(s(&landed["landed"]), s(&step["sha"]));
    assert_eq!(c.main_tip(), s(&step["sha"]));
    true
}

// ── the boundary, under a GitHub App ──────────────────────────────────────────

/// The token the mock API hands out. Distinctive enough that finding it anywhere is a leak.
const APP_TOKEN: &str = "ghs_SENTINELx1233tokenNeverWrittenAnywhere0";

/// The remote a GitHub-hosted corpus would declare. The lander turns it into
/// `https://github.com/acme/corpus.git`, and the global config the binary reads rewrites that
/// to the bare remote, so the push it makes over "HTTPS" lands on a directory this test can
/// make read-only — the same credential-shaped refusal as the deploy-key run.
const APP_REMOTE: &str = "git@github.com:acme/corpus.git";

/// One request the mock GitHub API was sent.
///
/// Only the `github-app` test reads what it recorded, so a build without that feature has
/// fields nothing reads; `expect` rather than `allow` keeps the default build honest.
#[derive(Debug, Clone)]
#[cfg_attr(
    not(feature = "github-app"),
    expect(dead_code, reason = "read only by the github-app test")
)]
struct Seen {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Seen {
    #[cfg_attr(
        not(feature = "github-app"),
        expect(dead_code, reason = "read only by the github-app test")
    )]
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// GitHub's two App endpoints, served from a thread on 127.0.0.1 — the one non-HTTPS API the
/// lander agrees to send a JWT to.
struct MockGithub {
    api: String,
    key: PathBuf,
    seen: std::sync::Arc<std::sync::Mutex<Vec<Seen>>>,
}

#[cfg_attr(not(feature = "github-app"), allow(dead_code))]
impl MockGithub {
    fn start() -> Self {
        use std::io::{BufRead, BufReader, Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        // Detached: it serves until the test process exits.
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or_default().to_string();
                let path = parts.next().unwrap_or_default().to_string();
                let mut headers = Vec::new();
                loop {
                    let mut h = String::new();
                    if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                        break;
                    }
                    if let Some((k, v)) = h.trim_end().split_once(':') {
                        headers.push((k.trim().to_string(), v.trim().to_string()));
                    }
                }
                let len: usize = headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                    .and_then(|(_, v)| v.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0; len];
                let _ = reader.read_exact(&mut body);
                let (status, reply) = match (method.as_str(), path.as_str()) {
                    ("GET", "/repos/acme/corpus/installation") => {
                        ("200 OK", r#"{"id":42}"#.to_string())
                    }
                    ("POST", "/app/installations/42/access_tokens") => (
                        "201 Created",
                        format!(r#"{{"token":"{APP_TOKEN}","expires_at":"2099-01-01T00:00:00Z"}}"#),
                    ),
                    _ => ("404 Not Found", r#"{"message":"Not Found"}"#.to_string()),
                };
                log.lock().unwrap().push(Seen {
                    method,
                    path,
                    headers,
                    body: String::from_utf8_lossy(&body).to_string(),
                });
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        Self {
            api,
            key: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/github-app/private-key.pem"),
            seen,
        }
    }

    fn land_args(&self) -> Vec<String> {
        [
            "--remote",
            APP_REMOTE,
            "--git-auth",
            "github-app",
            "--github-app-id",
            "1233",
            "--github-app-key",
            self.key.to_str().unwrap(),
            "--github-api",
            &self.api,
        ]
        .map(String::from)
        .to_vec()
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

#[cfg_attr(not(feature = "github-app"), allow(dead_code))]
impl Cluster {
    /// The lander pushes as a GitHub App, to the bare remote under GitHub's HTTPS URL.
    fn with_github_app(mut self) -> Self {
        let config = self.work.path().join("gitconfig");
        use std::fmt::Write as _;
        let mut text = std::fs::read_to_string(&config).unwrap();
        let _ = write!(
            text,
            "[url \"{}\"]\n\tinsteadOf = https://github.com/acme/corpus.git\n",
            self.remote().display()
        );
        std::fs::write(&config, text).unwrap();
        self.app = Some(MockGithub::start());
        self
    }
}

/// Standard or URL-safe-unpadded base64, for what the lander sends and what must not leak.
#[cfg_attr(not(feature = "github-app"), allow(dead_code))]
fn base64(bytes: &[u8], url_safe: bool) -> String {
    let table: &[u8; 64] = if url_safe {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(table[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
        if !url_safe {
            for _ in chunk.len()..3 {
                out.push('=');
            }
        }
    }
    out
}

/// [`a_valid_sha_without_the_write_credential_does_not_land`] with the lander pushing as a
/// GitHub App: a token in hand is not the remote's permission, and the refusal is still the
/// remote's.
#[cfg(feature = "github-app")]
#[test]
fn a_valid_sha_without_the_write_credential_does_not_land_under_a_github_app() {
    let c = Cluster::new().with_github_app();
    let pin = c.pin();
    let step = c.step("travel-tier", s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    if !refused_without_the_write_credential(&c, &step) {
        return;
    }
    assert!(
        !c.app.as_ref().unwrap().seen().is_empty(),
        "the lander landed without asking the App for a token"
    );
}

/// The definition of done for #1233: the lander mints a token for one repository with
/// `contents: write`, pushes with it, and writes it nowhere — not to stdout, stderr or its
/// record, not to the receipt or any object on the remote, and not to any file it leaves.
#[cfg(feature = "github-app")]
#[test]
fn a_minted_token_is_never_written_to_a_record_a_receipt_or_stdout() {
    let c = Cluster::new().with_github_app();
    let pin = c.pin();
    let step = c.step("travel-tier", s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    let (stdout, stderr, code) = c.land_raw(&step);
    assert_eq!(code, 0, "cluster land failed:\n{stdout}{stderr}");
    let record: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(s(&record["record"]["landed"]), s(&step["sha"]));
    assert_eq!(c.main_tip(), s(&step["sha"]));

    // What GitHub was asked: the installation of this repository, then a token for it alone.
    let seen = c.app.as_ref().unwrap().seen();
    let paths: Vec<(&str, &str)> = seen
        .iter()
        .map(|r| (r.method.as_str(), r.path.as_str()))
        .collect();
    assert_eq!(
        paths,
        [
            ("GET", "/repos/acme/corpus/installation"),
            ("POST", "/app/installations/42/access_tokens")
        ]
    );
    for r in &seen {
        let jwt = r
            .header("authorization")
            .and_then(|a| a.strip_prefix("Bearer "))
            .unwrap_or_else(|| panic!("{} {} carried no JWT: {r:?}", r.method, r.path));
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3, "{jwt}");
        assert_eq!(parts[0], base64(br#"{"alg":"RS256","typ":"JWT"}"#, true));
        assert_eq!(r.header("x-github-api-version"), Some("2022-11-28"));
    }
    let asked: Value = serde_json::from_str(&seen[1].body).unwrap();
    assert_eq!(
        asked,
        serde_json::json!({"repositories": ["corpus"], "permissions": {"contents": "write"}})
    );

    // Where it must not be: the token, and the header git was handed it in.
    let basic = base64(format!("x-access-token:{APP_TOKEN}").as_bytes(), false);
    let leaked = |what: &str, bytes: &[u8]| {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains(APP_TOKEN), "the token is in {what}");
        assert!(!text.contains(&basic), "the token's header is in {what}");
    };
    leaked("stdout", stdout.as_bytes());
    leaked("stderr", stderr.as_bytes());
    let receipt = committed_receipt(&c, "travel-tier");
    leaked(
        "the receipt",
        yidam_core::yaml::to_string(&receipt).unwrap().as_bytes(),
    );
    let objects = common::git::raw(&c.remote(), &["cat-file", "--batch-all-objects", "--batch"]);
    assert!(objects.status.success());
    assert!(!objects.stdout.is_empty(), "the scan read no objects");
    leaked("an object on the remote", &objects.stdout);
    let mut files = 0;
    for entry in walkdir::WalkDir::new(c.work.path()) {
        let entry = entry.unwrap();
        if entry.file_type().is_file() {
            files += 1;
            let bytes = std::fs::read(entry.path()).unwrap();
            leaked(&entry.path().display().to_string(), &bytes);
        }
    }
    assert!(files > 0, "the scan read no files");
}

/// The step has no flag that names a remote or a ref: it could not land even if it wanted to,
/// and a manifest field cannot give it one because there is no field to set.
#[test]
fn the_step_command_cannot_be_told_where_to_land() {
    let c = Cluster::new();
    let (help, _, code) = c.yidam(&["cluster", "step", "--help"]);
    assert_eq!(code, 0);
    // The flags the help declares, not the prose — which says, in words, that there is no
    // `--remote`, and would match itself.
    let declared: Vec<&str> = help
        .lines()
        .filter_map(|l| l.trim_start().strip_prefix("--"))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    for flag in ["remote", "branch", "push", "ref", "target"] {
        assert!(
            !declared.contains(&flag),
            "`cluster step` accepts `--{flag}`, so a step pod can name a ref:\n{help}"
        );
    }
    let (help, _, _) = c.yidam(&["cluster", "land", "--help"]);
    assert!(help.contains("--remote") && help.contains("--branch"));
}

/// The class in a step's record is a claim, and the lander reads the class off the commit.
/// A record whose class does not match its commit's lands nothing, in either direction: the
/// mismatch is what matters and not which way it runs. The commit here is operational and the
/// record claims otherwise.
#[test]
fn a_forged_class_in_the_record_is_refused_and_nothing_lands() {
    let c = Cluster::new();
    let before = c.main_tip();
    let pin = c.pin();
    let mut step = c.step("travel-tier", s(&pin["bundle"]));
    assert_eq!(step["class"], "operational");
    step["class"] = Value::String("epistemic".into());

    let (stdout, stderr, code) = c.land_raw(&step);
    assert_ne!(code, 0, "a forged class landed:\n{stdout}");
    assert!(
        stderr.contains("not a permission either"),
        "the refusal says what a claim in a record is:\n{stderr}"
    );
    assert_eq!(c.main_tip(), before);
    assert!(
        c.remote_ref("refs/heads/propose/*").is_none()
            && out(&c.remote(), &["for-each-ref", "refs/heads/propose/"]).is_empty(),
        "and it did not become a proposal either"
    );
}

/// Nothing lands on a branch that came to declare a private path after its pin was made
/// (#2541). The landing would end by pinning it, and by then the ref has moved.
#[test]
fn nothing_lands_on_a_branch_that_came_to_declare_a_private_path() {
    let c = Cluster::new();
    let pin = c.pin();
    let step = c.step("travel-tier", s(&pin["bundle"]));
    let before = c.push_to_main("open: a dossier nobody else may read", |root| {
        std::fs::create_dir(root.join("dossier")).unwrap();
        std::fs::write(root.join("dossier/n.txt"), "embargoed\n").unwrap();
        std::fs::write(root.join(".yidam/private-paths"), "dossier/\n").unwrap();
    });
    let (stdout, stderr, code) = c.land_raw(&step);
    assert_ne!(code, 0, "it landed:\n{stdout}");
    assert!(
        stderr.contains("refusing to put a git bundle") && stderr.contains("`dossier`"),
        "{stderr}"
    );
    assert_eq!(c.main_tip(), before, "a ref moved before the refusal");
}

// ── the compare-and-swap ──────────────────────────────────────────────────────

/// `main` moved under the step between the pin and the landing. If the move touched nothing
/// the step reads, its result holds at the new tip and is re-parented there; if it touched an
/// input, the result is refused, because a receipt over stale inputs is not a receipt.
#[test]
fn a_landing_re_parents_over_an_unrelated_commit_and_refuses_over_a_moved_input() {
    let c = Cluster::new();
    let pin = c.pin();
    let step = c.step("travel-tier", s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");

    let unrelated = c.push_to_main("annotate: a note that no step reads", |root| {
        let readme = root.join("README.md");
        let mut text = std::fs::read_to_string(&readme).unwrap();
        text.push_str("\nA sentence appended while a step was running.\n");
        std::fs::write(readme, text).unwrap();
    });

    let landed = c.land(&step);
    assert_eq!(landed["reparented"], true, "{landed}");
    assert_eq!(landed["target"], "main");
    let sha = s(&landed["landed"]);
    assert_ne!(
        sha,
        s(&step["sha"]),
        "the landed commit is a rebuild, not the pod's object"
    );
    assert_eq!(
        out(&c.remote(), &["rev-parse", &format!("{sha}^")]),
        unrelated,
        "…whose parent is the commit that moved main"
    );
    assert_eq!(c.main_tip(), sha);
    assert!(
        out(&c.remote(), &["log", "-1", "--format=%s", sha]).starts_with("compute:"),
        "with the step's own subject"
    );
    assert!(
        !succeeded(&c.remote(), &["cat-file", "-e", s(&step["sha"])]),
        "the pod's own object never reached the remote"
    );
    assert!(
        succeeded(
            &c.remote(),
            &[
                "cat-file",
                "-e",
                &format!("{sha}:.yidam/runs/travel-tier.yml")
            ]
        ),
        "and the receipt"
    );

    // Now the second step, whose declared input is what the first one wrote. Move that
    // input on main while the step is in flight.
    let pin = c.pin();
    let step2 = c.step("disclosure-envelope", s(&pin["bundle"]));
    assert_eq!(step2["outcome"], "ran", "{step2}");
    let moved = c.push_to_main(
        "compute: an edit to what disclosure-envelope reads",
        |root| {
            let input = root.join(".yidam/computed/travel-tier.yml");
            let mut text = std::fs::read_to_string(&input).unwrap();
            text.push_str("# edited under the step\n");
            std::fs::write(input, text).unwrap();
        },
    );

    let (stdout, stderr, code) = c.land_raw(&step2);
    assert_ne!(code, 0, "a result over a moved input landed:\n{stdout}");
    assert!(
        stderr.contains("touched what it reads"),
        "the refusal names the reason:\n{stderr}"
    );
    assert_eq!(c.main_tip(), moved, "main is where the edit left it");

    // …and leaves it as a record, where `cluster status` reads it (#1236): the pod's stderr
    // is a log, and a log is not a record.
    let refused = c.landed_record();
    assert_eq!(refused["step"], "disclosure-envelope", "{refused}");
    assert_eq!(refused["format_version"], 1);
    assert_eq!(refused["input"], step2["input"]);
    assert!(
        s(&refused["refused"]).contains("touched what it reads"),
        "{refused}"
    );
}

/// Two landers from one pin (#2143), where the second reads what the first writes and does
/// not say so with `after`. The step command refuses a pin whose `after` is stale, so a
/// declared order never gets this far. An undeclared one does, and the lander is the last
/// place it is caught. The generated workflow steps one landing at a time, so it never hands
/// two steps one pin; this test does that by hand. The first step lands. The second is
/// refused and lands nothing. Its retry is the next admission, which finds it stale at the
/// new tip.
#[test]
fn of_two_landers_from_one_pin_the_reader_is_refused_and_lands_on_its_retry() {
    let c = Cluster::new();
    run_admitted(&c, c.admit()["stale"].as_array().unwrap());
    assert_eq!(c.admit()["admitted"], false, "the corpus did not settle");

    // A person revises the first calculator, so its output changes, and drops the `after`
    // that ordered the second behind it. Both steps read `.yidam/capabilities/**` and the
    // manifest, so both are owed at once.
    let revised = c.push_to_main("revise: travel-tier says what to edit", |root| {
        let script = root.join(".yidam/capabilities/travel-tier.sh");
        let text = std::fs::read_to_string(&script).unwrap();
        let from = "edit the corpus, not this file.";
        assert!(text.contains(from), "travel-tier.sh changed shape");
        let text = text.replacen(from, "edit the corpus or the calculator, not this file.", 1);
        std::fs::write(script, text).unwrap();

        let manifest = root.join(".yidam/capabilities.toml");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let after = "after  = [\"travel-tier\"]\n";
        assert_eq!(
            text.matches(after).count(),
            1,
            "streamflow's manifest changed shape"
        );
        std::fs::write(manifest, text.replacen(after, "", 1)).unwrap();
    });
    // In name order now: with no `after`, nothing orders them.
    let admission = c.admit();
    assert_eq!(
        admission["stale"],
        serde_json::json!(["disclosure-envelope", "travel-tier"]),
        "{admission}"
    );

    let pin = c.pin();
    let first = c.step("travel-tier", s(&pin["bundle"]));
    let second = c.step("disclosure-envelope", s(&pin["bundle"]));
    for step in [&first, &second] {
        assert_eq!(step["outcome"], "ran", "{step}");
        assert_eq!(step["input"], revised.as_str(), "both stepped on one pin");
    }

    let landed = c.land(&first);
    assert_eq!(s(&landed["landed"]), s(&first["sha"]), "{landed}");
    let after_first = c.main_tip();
    assert_ne!(
        out(
            &c.remote(),
            &[
                "rev-parse",
                &format!("{revised}:.yidam/computed/travel-tier.yml")
            ]
        ),
        out(
            &c.remote(),
            &[
                "rev-parse",
                &format!("{after_first}:.yidam/computed/travel-tier.yml")
            ]
        ),
        "the first landing moved what the second reads, or there is no conflict to see"
    );

    // ── the second lander, refused ──
    let (stdout, stderr, code) = c.land_raw(&second);
    assert_ne!(
        code, 0,
        "an envelope over the old tiers landed over the new ones:\n{stdout}"
    );
    assert!(stderr.contains("touched what it reads"), "{stderr}");
    let refused = c.landed_record();
    assert_eq!(refused["step"], "disclosure-envelope", "{refused}");
    assert_eq!(refused["input"], revised.as_str());
    assert!(refused.get("landed").is_none(), "{refused}");
    assert_eq!(
        c.main_tip(),
        after_first,
        "main is where the first landing left it"
    );
    assert!(
        !succeeded(&c.remote(), &["cat-file", "-e", s(&second["sha"])]),
        "the refused commit never reached the remote"
    );
    assert_ne!(
        committed_receipt(&c, "disclosure-envelope")["input"]["commit"].as_str(),
        Some(revised.as_str()),
        "main holds no envelope computed at the pin"
    );

    // ── its retry ──
    let retry = c.admit();
    assert_eq!(retry["admitted"], true, "{retry}");
    assert_eq!(
        retry["stale"],
        serde_json::json!(["disclosure-envelope"]),
        "the first landing holds, and the refused step is what is owed: {retry}"
    );
    let landings = run_admitted(&c, retry["stale"].as_array().unwrap());
    let retried = s(&landings[0]["landed"]);
    assert_eq!(landings[0]["target"], "main", "{}", landings[0]);
    assert_eq!(c.main_tip(), retried);
    assert_eq!(
        out(&c.remote(), &["rev-parse", &format!("{retried}^")]),
        after_first,
        "the retry sits on the first landing"
    );
    assert_eq!(
        committed_receipt(&c, "disclosure-envelope")["input"]["commit"].as_str(),
        Some(after_first.as_str()),
        "and was computed from the tiers the first landing wrote"
    );
    assert_eq!(
        c.admit()["admitted"],
        false,
        "nothing is owed after the retry"
    );
}

// ── what status reads ─────────────────────────────────────────────────────────────

/// `cluster status` over what the real lander left at `--out` (#1236), wrapped as Argo keeps
/// it: each record the output parameter of its node. The proposal is open while its branch
/// is on the remote, which status reads from the remote itself, and closed once it is gone.
#[test]
fn status_reads_the_landers_records_and_asks_the_remote_whether_a_proposal_is_open() {
    let c = Cluster::new();
    c.push_to_main(
        "scaffold: disclosure-envelope establishes rather than computes",
        disclosure_envelope_establishes,
    );

    let pin = c.pin();
    let up = c.step("travel-tier", s(&pin["bundle"]));
    let landed = c.land(&up);
    let landed_record = c.landed_record();
    assert_eq!(landed_record, landed, "--out holds what stdout reported");
    let down = c.step("disclosure-envelope", s(&landed["next"]["bundle"]));
    let proposed = c.land(&down);
    let proposed_record = c.landed_record();
    let proposal = s(&proposed["target"]).to_string();
    assert!(proposal.starts_with("propose/"), "{proposed}");

    let output = |record: &Value| json!({ "parameters": [{ "name": "output", "value": record.to_string() }] });
    let task = |step: &str| {
        json!({
            "name": format!("step-{step}"),
            "template": "step",
            "arguments": { "parameters": [{ "name": "step", "value": step }] },
        })
    };
    let node = |id: &str, record: &Value| {
        json!({
            "id": id, "displayName": id, "type": "Pod", "phase": "Succeeded", "outputs": output(record),
        })
    };
    let workflows = json!({
        "kind": "List",
        "items": [{
            "kind": "Workflow",
            "metadata": {
                "name": "yidam-streamflow-x",
                "labels": { "yidam.dev/corpus": "streamflow" },
                "creationTimestamp": "2026-09-30T06:00:00Z",
            },
            "spec": { "templates": [{ "name": "run", "dag": { "tasks": [
                task("travel-tier"), { "name": "land-travel-tier", "template": "land" },
                task("disclosure-envelope"), { "name": "land-disclosure-envelope", "template": "land" },
            ] } }] },
            "status": {
                "phase": "Succeeded",
                "startedAt": "2026-09-30T06:00:00Z",
                "nodes": {
                    "a": node("step-travel-tier", &up),
                    "b": node("land-travel-tier", &landed_record),
                    "c": node("step-disclosure-envelope", &down),
                    "d": node("land-disclosure-envelope", &proposed_record),
                },
            },
        }],
    });
    let file = c.work.path().join("workflows.json");
    std::fs::write(&file, workflows.to_string()).unwrap();

    let status = || {
        let remote = c.remote().display().to_string();
        let (stdout, stderr, code) = c.yidam_in(
            &c.e.path(),
            &[
                "cluster",
                "status",
                "--workflows",
                file.to_str().unwrap(),
                "--remote",
                &remote,
                "--corpus",
                "streamflow",
                "--format",
                "json",
            ],
        );
        assert_eq!(code, 0, "cluster status failed:\n{stdout}{stderr}");
        serde_json::from_str::<Value>(&stdout).unwrap()
    };
    let report = status();
    let steps = &report["runs"][0]["steps"];
    assert_eq!(steps[0]["step"], "travel-tier", "{report}");
    assert_eq!(steps[0]["outcome"], "landed");
    assert_eq!(steps[0]["target"], "main");
    assert_eq!(steps[0]["commit"], landed["landed"]);
    assert_eq!(steps[1]["outcome"], "proposed", "{report}");
    assert_eq!(steps[1]["target"], proposal.as_str());
    assert_eq!(steps[1]["still_open"], true);
    assert_eq!(report["refs"]["tip"], c.main_tip().as_str(), "{report}");
    assert_eq!(report["refs"]["proposals"], json!([proposal]));

    // Merged, or abandoned: either way the branch is gone, and status says so.
    git(&c.remote(), &["branch", "-qD", &proposal]);
    let report = status();
    assert_eq!(
        report["runs"][0]["steps"][1]["still_open"], false,
        "{report}"
    );
    assert_eq!(report["refs"]["proposals"], json!([]));
}

// ── the typed arm ─────────────────────────────────────────────────────────────

/// The image carries `calculators-gluon` (`yidam/cluster/Dockerfile`), so a pod runs a typed
/// calculator the way it runs a shell one: pinned bundle in, operational sha out, landed on
/// `main` with its receipt.
#[cfg(feature = "calculators-gluon")]
#[test]
fn a_typed_step_runs_in_a_pod_and_lands_with_its_receipt() {
    let c = Cluster::as_declared();
    let admission = c.admit();
    assert_eq!(admission["admitted"], true, "{admission}");
    assert!(
        admission["stale"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "travel-tier-typed"),
        "{admission}"
    );

    let pin = c.pin();
    let step = c.step_from(
        "travel-tier-typed",
        s(&pin["bundle"]),
        Some(&pinned_image()),
    );
    assert_eq!(step["outcome"], "ran", "{step}");
    assert_eq!(step["class"], "operational");
    let landed = c.land(&step);
    assert_eq!(landed["target"], "main");
    assert_eq!(c.main_tip(), s(&step["sha"]));
    assert!(succeeded(
        &c.remote(),
        &[
            "cat-file",
            "-e",
            "refs/heads/main:.yidam/runs/travel-tier-typed.yml"
        ]
    ));
    // This binary interpreted the script, so its version is what produced the output.
    let receipt = committed_receipt(&c, "travel-tier-typed");
    assert_eq!(receipt["version"].as_str(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(
        receipt["image_digest"].as_str(),
        Some(format!("sha256:{PINNED_HEX}").as_str())
    );
}

/// A build without the feature refuses the plan by name at admission, before any pod is
/// scheduled — the sentence `run` gives, not a pod failing halfway through a workflow.
#[cfg(not(feature = "calculators-gluon"))]
#[test]
fn a_light_build_refuses_a_typed_step_at_admission() {
    let c = Cluster::as_declared();
    let mut args = vec!["cluster".to_string(), "admit".to_string()];
    args.extend(c.remote_args());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (stdout, stderr, code) = c.yidam(&args);
    assert_ne!(code, 0, "admitted a plan this build cannot run:\n{stdout}");
    assert!(
        stderr.contains("travel-tier-typed") && stderr.contains("calculators-gluon"),
        "{stderr}"
    );
}

// ── the route ─────────────────────────────────────────────────────────────────

/// Declare streamflow's second step epistemic.
fn disclosure_envelope_establishes(root: &Path) {
    let manifest = root.join(".yidam/capabilities.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    let at = text.find("[capability.disclosure-envelope]").unwrap();
    let (head, tail) = text.split_at(at);
    let tail = tail.replacen("verb   = \"compute\"", "verb   = \"establish\"", 1);
    assert_ne!(tail, text[at..], "nothing was re-declared");
    std::fs::write(manifest, format!("{head}{tail}")).unwrap();
}

/// A receipt that a later yidam landed after the pod ran is not replaced (#3331): on `main` for an
/// operational step, and on the open proposal for an epistemic one.
#[test]
fn a_later_receipt_stops_the_lander_on_either_route() {
    use crate::intersect::{pin_release, write, LATER};
    let c = Cluster::new();
    c.push_to_main(
        "scaffold: disclosure-envelope establishes rather than computes",
        disclosure_envelope_establishes,
    );
    let later = "format_version: 4\ninput_state: x\nledger: 9";
    let stopped = |step: &Value, target: &str, tip: &str| {
        let receipt = s(&step["receipt"]);
        let (stdout, stderr, code) = c.land_raw(step);
        assert_eq!(code, 2, "{stdout}{stderr}");
        let found = format!("{receipt} is in format 4, and this yidam reads format 3");
        let install = format!("install {LATER}");
        for wanted in [found.as_str(), &install, "nothing was landed"] {
            assert!(stderr.contains(wanted), "no {wanted}: {stderr}");
        }
        let branch = format!("refs/heads/{target}");
        assert_eq!(c.remote_ref(&branch).as_deref(), Some(tip));
        assert_eq!(
            out(&c.remote(), &["show", &format!("{branch}:{receipt}")]),
            later
        );
    };

    let up = c.step("travel-tier", s(&c.pin()["bundle"]));
    assert_eq!(up["class"], "operational", "{up}");
    let landed = c.land(&up);
    let step = c.step("disclosure-envelope", s(&landed["next"]["bundle"]));
    assert_eq!(step["class"], "epistemic", "{step}");
    let proposed = c.land(&step);
    let proposal = s(&proposed["target"]);
    assert!(proposal.starts_with("propose/"), "{proposed}");

    let root = c.e.path();
    let branch = format!("refs/heads/{proposal}");
    git(&root, &["fetch", "-q", "origin", &branch]);
    git(&root, &["reset", "-q", "--hard", "FETCH_HEAD"]);
    write(&root, s(&step["receipt"]), &format!("{later}\n"));
    pin_release(&root, LATER);
    git(&root, &["add", "-A"]);
    git(
        &root,
        &["commit", "-qm", "establish: a later yidam proposed"],
    );
    git(&root, &["push", "-q", "origin", &format!("HEAD:{branch}")]);
    stopped(&step, proposal, &out(&root, &["rev-parse", "HEAD"]));

    let tip = c.push_to_main("compute: a later yidam landed", |root| {
        write(root, s(&up["receipt"]), &format!("{later}\n"));
        pin_release(root, LATER);
    });
    stopped(&up, "main", &tip);
}

/// RFC-0026 §2 on a cluster: an epistemic step's result reaches `propose/<input>` and `main`
/// is byte-for-byte where it was. Then the two consequences the cap and the lander carry: the
/// same result landed twice is landed once, and a proposal nobody has merged counts against
/// `[cluster] max_open_proposals`.
#[test]
fn an_epistemic_step_lands_on_a_proposal_branch_and_main_does_not_move() {
    let c = Cluster::new();
    c.push_to_main(
        "scaffold: disclosure-envelope establishes rather than computes",
        disclosure_envelope_establishes,
    );

    // The operational upstream first, as the workflow orders it.
    let pin = c.pin();
    let up = c.step("travel-tier", s(&pin["bundle"]));
    assert_eq!(up["outcome"], "ran", "{up}");
    let landed = c.land(&up);
    let main_before = c.main_tip();
    assert_eq!(main_before, s(&up["sha"]));

    let step = c.step("disclosure-envelope", s(&landed["next"]["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    assert_eq!(step["class"], "epistemic");
    assert_eq!(step["verb"], "establish");
    let short = &main_before[..out(&c.remote(), &["rev-parse", "--short", &main_before]).len()];
    let proposal = format!("propose/{short}");

    let landed = c.land(&step);
    assert_eq!(landed["class"], "epistemic");
    assert_eq!(s(&landed["target"]), proposal, "{landed}");
    assert_eq!(c.main_tip(), main_before, "main did not move");
    assert_eq!(
        c.remote_ref(&format!("refs/heads/{proposal}")).as_deref(),
        Some(s(&landed["landed"])),
        "the proposal branch holds the commit"
    );
    assert!(out(
        &c.remote(),
        &["log", "-1", "--format=%s", s(&landed["landed"])]
    )
    .starts_with("establish:"));
    assert_eq!(
        landed["next"]["sha"],
        main_before.as_str(),
        "the next pin is main, not the proposal"
    );

    // Landed again — the workflow retried, or two pods proposed the same thing — the
    // proposal already holds the result and nothing is stacked on it.
    let again = c.land(&step);
    assert!(again["landed"].is_null(), "{again}");
    assert_eq!(s(&again["target"]), proposal);
    assert_eq!(
        c.remote_ref(&format!("refs/heads/{proposal}")).as_deref(),
        Some(s(&landed["landed"])),
        "the branch did not move"
    );

    // Admission reads the proposal as the step's result: nothing is owed while it is open.
    let admission = c.admit();
    assert_eq!(admission["admitted"], false, "{admission}");
    assert_eq!(admission["open_proposals"], 1);
    assert_eq!(admission["stale"], serde_json::json!([]));
    assert!(
        admission["max_open_proposals"].is_null(),
        "no cap declared: reported as absent"
    );

    // Declare a cap, which is itself a change to the corpus that makes every step owed
    // again — and the one open proposal is what stops the run.
    c.push_to_main("scaffold: one open proposal at a time", |root| {
        std::fs::write(
            root.join(".yidam/config.toml"),
            "[cluster]\nmax_open_proposals = 1\n",
        )
        .unwrap();
    });
    let admission = c.admit();
    assert_eq!(admission["admitted"], false, "{admission}");
    assert_eq!(admission["max_open_proposals"], 1);
    assert!(
        s(&admission["because"]).contains("max_open_proposals is 1"),
        "{admission}"
    );
    assert!(
        !admission["stale"].as_array().unwrap().is_empty(),
        "something was owed; the cap is what refused it: {admission}"
    );

    // A person rejects the proposal, and the run is admitted.
    git(
        &c.remote(),
        &["update-ref", "-d", &format!("refs/heads/{proposal}")],
    );
    let admission = c.admit();
    assert_eq!(admission["admitted"], true, "{admission}");
    assert_eq!(admission["open_proposals"], 0);
}

/// A run with a landing after its proposal owes nothing on the next tick.
///
/// The e2e found this (#1237). Streamflow planned `disclosure-envelope` between two landings,
/// so its proposal was cut at a tip the run then moved past. Admission looks for a proposal
/// at the branch's tip, found none, and every tick re-proposed. Here the steps run in the
/// order the generated workflow gives them, as the pods would, and `zone-count` waits only
/// for `travel-tier`, which a depth-first plan alone puts after the proposal.
#[test]
fn a_run_that_proposes_and_lands_owes_nothing_after() {
    let c = Cluster::new();
    c.push_to_main(
        "scaffold: disclosure-envelope establishes, and a count lands after it",
        |root| {
            let manifest = root.join(".yidam/capabilities.toml");
            let text = std::fs::read_to_string(&manifest).unwrap();
            let at = text.find("[capability.disclosure-envelope]").unwrap();
            let (head, tail) = text.split_at(at);
            let tail = tail.replacen("verb   = \"compute\"", "verb   = \"establish\"", 1);
            assert_ne!(tail, text[at..], "nothing was re-declared");
            let count = "\n[capability.zone-count]\nkind   = \"calculator\"\n\
                         run    = [\"sh\", \"-c\", \"mkdir -p .yidam/computed && \
                         ls .yidam/corpus | wc -l > .yidam/computed/zone-count.txt\"]\n\
                         reads  = [\".yidam/corpus/**\"]\n\
                         writes = [\".yidam/computed/zone-count.txt\"]\n\
                         verb   = \"compute\"\nafter  = [\"travel-tier\"]\n";
            std::fs::write(manifest, format!("{head}{tail}{count}")).unwrap();
        },
    );

    let o = crate::common::yidam()
        .current_dir(c.e.path())
        .args([
            "cluster",
            "workflow",
            "--remote",
            "git@example.com:corpus.git",
            "--image",
            "ghcr.io/goedelsoup/yidam-cluster:test",
            "--vault-url",
            "file:///var/yidam/vault",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let workflow: yidam_core::yaml::Value = yidam_core::yaml::from_slice(&o.stdout).unwrap();
    let ours = ["travel-tier", "zone-count", "disclosure-envelope"];
    let order: Vec<String> = workflow["spec"]["templates"]
        .as_sequence()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "run")
        .expect("the workflow has its DAG")["dag"]["tasks"]
        .as_sequence()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str()?.strip_prefix("step-"))
        .filter(|n| ours.contains(n))
        .map(str::to_string)
        .collect();
    assert_eq!(order, ours, "the proposal is not the run's last step");

    let mut bundle = s(&c.pin()["bundle"]).to_string();
    for name in &order {
        let step = c.step(name, &bundle);
        assert_eq!(step["outcome"], "ran", "{step}");
        let landed = c.land(&step);
        bundle = s(&landed["next"]["bundle"]).to_string();
    }
    let tip = c.main_tip();
    let short = &tip[..out(&c.remote(), &["rev-parse", "--short", &tip]).len()];
    assert!(
        c.remote_ref(&format!("refs/heads/propose/{short}"))
            .is_some(),
        "the proposal is not at the tip the run left"
    );

    let admission = c.admit();
    assert_eq!(admission["admitted"], false, "{admission}");
    assert_eq!(admission["stale"], serde_json::json!([]), "{admission}");
}

// ── the built-in steps ────────────────────────────────────────────────────────

/// #475's definition of done: `catalog-fetch`, run the way a pod runs it — a pinned bundle, no
/// checkout, no credential that names a ref — builds a `refresh:` commit the lander lands, with
/// the receipt in its tree.
#[test]
fn a_catalog_fetch_step_run_as_a_pod_lands_a_refresh_commit_with_its_receipt() {
    let c = Cluster::new();
    let before = c.declare_a_file_location();
    let pin = c.pin();
    assert_eq!(s(&pin["sha"]), before);

    let step = c.step_from("catalog-fetch", s(&pin["bundle"]), Some(&pinned_image()));
    assert_eq!(step["outcome"], "ran", "{step}");
    assert_eq!(step["class"], "operational");
    assert_eq!(step["verb"], "refresh");
    assert_eq!(step["receipt"], ".yidam/runs/catalog-fetch.yml");
    assert_eq!(step["input"], before.as_str());
    let sha = s(&step["sha"]).to_string();
    assert_eq!(c.main_tip(), before, "the step moved nothing");

    let landed = c.land(&step);
    assert_eq!(s(&landed["landed"]), sha);
    assert_eq!(landed["target"], "main");
    assert_eq!(c.main_tip(), sha);

    let subject = &c.subjects(1)[0];
    assert!(subject.starts_with("refresh: "), "{subject}");
    assert_eq!(
        yidam_core::git::classify_commit(&sha, subject).kind,
        yidam_core::git::CommitKind::Operational,
        "the lander's own classifier calls it operational: {subject}"
    );
    assert_eq!(
        out(
            &c.remote(),
            &[
                "log",
                "-1",
                "--format=%an <%ae> / %cn <%ce>",
                "refs/heads/main"
            ]
        ),
        "yidam catalog <catalog@yidam> / yidam cluster <cluster@yidam>",
        "the tool authors, the pod commits"
    );

    let receipt = committed_receipt(&c, "catalog-fetch");
    assert_eq!(receipt["format_version"].as_u64(), Some(3));
    assert_eq!(receipt["step"].as_str(), Some("catalog-fetch"));
    // What produced it: this binary, in the image the pod was started from, by digest.
    assert_eq!(receipt["version"].as_str(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(
        receipt["image_digest"].as_str(),
        Some(format!("sha256:{PINNED_HEX}").as_str())
    );
    assert!(receipt.get("model").is_none() && receipt.get("config").is_none());
    assert_eq!(receipt["kind"].as_str(), Some("connector"));
    assert_eq!(receipt["verb"].as_str(), Some("refresh"));
    assert_eq!(receipt["input"]["commit"].as_str(), Some(before.as_str()));
    let outputs: Vec<&str> = receipt["outputs"]
        .as_sequence()
        .unwrap()
        .iter()
        .filter_map(|o| o["path"].as_str())
        .collect();
    assert!(
        outputs.contains(&".yidam/catalog/gauge-table.md"),
        "the receipt names what the fetch wrote: {outputs:?}"
    );
    let entry = out(
        &c.remote(),
        &["show", "refs/heads/main:.yidam/catalog/gauge-table.md"],
    );
    assert!(
        entry.contains("artifacts:"),
        "the fetch was recorded:\n{entry}"
    );
}

/// #3281: a pod holds a receipt to the rule `run` does, for a built-in and for a declared step,
/// so an older image cannot write over what a newer one recorded.
#[test]
fn a_pod_stops_on_a_receipt_a_later_yidam_wrote() {
    let c = Cluster::new();
    c.declare_a_file_location();
    let steps = ["catalog-fetch", "travel-tier"];
    c.push_to_main("compute: receipts from a later yidam", |root| {
        for step in steps {
            let at = root.join(format!(".yidam/runs/{step}.yml"));
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, "format_version: 4\ninput_state: x\n").unwrap();
        }
    });
    let mut admit = vec!["cluster".to_string(), "admit".to_string()];
    admit.extend(c.remote_args());
    let admit: Vec<&str> = admit.iter().map(String::as_str).collect();
    let (out, err, code) = c.yidam(&admit);
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("travel-tier.yml is in format 4"), "{err}");

    let pin = c.pin();
    for step in steps {
        let mut args: Vec<String> = ["cluster", "step", step, "--bundle", s(&pin["bundle"])]
            .map(str::to_string)
            .to_vec();
        args.extend(c.vault_args());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (out, err, code) = c.yidam(&args);
        assert_eq!(code, 2, "{step}: {out}{err}");
        let said = format!("{step}.yml is in format 4, and this yidam reads format 3");
        assert!(err.contains(&said), "{step}: {err}");
    }
}

/// Every built-in the binary compiles in runs in a pod against streamflow, and whatever it
/// builds lands. Derived from the set, so a built-in added there is run here.
#[test]
fn every_builtin_runs_in_a_pod_and_what_it_builds_lands() {
    let c = Cluster::new();
    c.declare_a_file_location();
    let mut bundle = s(&c.pin()["bundle"]).to_string();
    for b in yidam::CLUSTER_BUILTINS {
        let step = c.step(b.name, &bundle);
        assert_eq!(step["class"], "operational", "{}: {step}", b.name);
        assert_eq!(step["verb"], b.verb, "{}", b.name);
        let landed = c.land(&step);
        if step["outcome"] == "ran" {
            assert_eq!(landed["landed"], step["sha"], "{}", b.name);
            assert!(
                c.subjects(1)[0].starts_with(&format!("{}: ", b.verb)),
                "{}: {:?}",
                b.name,
                c.subjects(1)
            );
        } else {
            assert_eq!(step["outcome"], "unchanged", "{}: {step}", b.name);
        }
        bundle = s(&landed["next"]["bundle"]).to_string();
    }
}

/// The generated workflow runs every built-in, in the set's order, before the manifest's first
/// step — read off the DAG, not off a list of names written here.
#[test]
fn the_workflow_runs_every_builtin_ahead_of_the_manifest() {
    let c = Cluster::as_declared();
    let o = crate::common::yidam()
        .current_dir(c.e.path())
        .args([
            "cluster",
            "workflow",
            "--remote",
            "r",
            "--image",
            "i",
            "--vault-url",
            "file:///v",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let doc: Value = yidam_core::yaml::from_slice(&o.stdout).unwrap();
    let steps: Vec<String> = doc["spec"]["templates"][0]["dag"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        // By task, not template: a built-in that reads the world runs from its own (#1232).
        .filter(|t| s(&t["name"]).starts_with("step-"))
        .map(|t| s(&t["arguments"]["parameters"][0]["value"]).to_string())
        .collect();
    let builtins: Vec<&str> = yidam::CLUSTER_BUILTINS.iter().map(|b| b.name).collect();
    assert!(!builtins.is_empty());
    assert_eq!(&steps[..builtins.len()], builtins.as_slice(), "{steps:?}");
    assert!(
        steps.len() > builtins.len() && steps.contains(&"travel-tier".to_string()),
        "the manifest's steps follow: {steps:?}"
    );
}

/// A manifest declaring a built-in's name is refused where the workflow is written, rather than
/// having one of the two quietly win.
#[test]
fn a_manifest_that_shadows_a_builtin_has_no_workflow() {
    let c = Cluster::as_declared();
    let name = yidam::CLUSTER_BUILTINS[0].name;
    let path = c.e.path().join(".yidam/capabilities.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replace("[capability.travel-tier]", &format!("[capability.{name}]"))
            .replace("\"travel-tier\"", &format!("\"{name}\"")),
    )
    .unwrap();
    let o = crate::common::yidam()
        .current_dir(c.e.path())
        .args([
            "cluster",
            "workflow",
            "--remote",
            "r",
            "--image",
            "i",
            "--vault-url",
            "file:///v",
        ])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert!(
        !o.status.success(),
        "a shadowing manifest generated a workflow"
    );
    assert!(
        stderr.contains(name) && stderr.contains("Rename"),
        "{stderr}"
    );
}

// ── one corpus, one credential ────────────────────────────────────────────────

/// One object a manifest refers to: the field that names it, the name, and whether the pod
/// starts without it (`optional: true` on a `secretRef`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Named {
    field: String,
    name: String,
    optional: bool,
}

impl Named {
    /// The kind of object the field names.
    fn kind(&self) -> &'static str {
        match self.field.as_str() {
            "serviceAccountName" => "ServiceAccount",
            "claimName" => "PersistentVolumeClaim",
            _ => "Secret",
        }
    }
}

/// Every object a manifest refers to by name, by the field that names it.
///
/// Walked from the parsed document rather than searched for in its text, so a name in a
/// comment is not a name in the manifest, and `yidam-a-git-write` is not mistaken for a
/// match of `yidam-a-git`.
fn named_objects(doc: &yidam_core::yaml::Value) -> Vec<Named> {
    let mut found = Vec::new();
    let mut stack = vec![doc];
    while let Some(v) = stack.pop() {
        match v {
            yidam_core::yaml::Value::Mapping(m) => {
                // Argo's, and named by no field: a spec that keeps the token from its pods
                // mounts `<executor account>.service-account-token` into the executor, and the
                // pod waits in `Init` until that secret exists (#1237).
                if v["automountServiceAccountToken"].as_bool() == Some(false) {
                    if let Some(account) = v["executor"]["serviceAccountName"].as_str() {
                        found.push(Named {
                            field: "executor.serviceAccountName".to_string(),
                            name: format!("{account}.service-account-token"),
                            optional: false,
                        });
                    }
                }
                for (k, v) in m {
                    let field = k.as_str().unwrap_or_default();
                    match (field, v) {
                        (
                            "serviceAccountName" | "secretName" | "claimName",
                            yidam_core::yaml::Value::String(name),
                        ) => found.push(Named {
                            field: field.to_string(),
                            name: name.clone(),
                            optional: false,
                        }),
                        // `webhookSecret` and `authSecret` are Argo Events' (#1235).
                        ("secretRef" | "secretKeyRef" | "webhookSecret" | "authSecret", _) => {
                            if let Some(name) = v["name"].as_str() {
                                found.push(Named {
                                    field: field.to_string(),
                                    name: name.to_string(),
                                    optional: v["optional"].as_bool() == Some(true),
                                });
                            }
                        }
                        _ => {}
                    }
                    stack.push(v);
                }
            }
            yidam_core::yaml::Value::Sequence(s) => stack.extend(s),
            _ => {}
        }
    }
    found
}

/// #1228: two corpora in one namespace share no credential, account, or vault.
///
/// These names were constants, so a namespace running two corpora held one `yidam-git-write`.
/// Either one corpus's lander could not push, or one key could push to both, and either lander
/// could land the other's refs. The invariant (#460 decision 7) is that exactly one component
/// holds the credential that moves a ref, and that holds only if the credential is one
/// corpus's alone.
#[test]
fn two_corpora_in_one_namespace_share_no_named_object() {
    let c = Cluster::as_declared();
    // The same corpus under a second name: everything the generator reads is identical but
    // the identity it derives names from.
    let other = c.work.path().join("rivergage");
    let copied = Command::new("cp")
        .args(["-R"])
        .arg(c.e.path())
        .arg(&other)
        .status()
        .unwrap();
    assert!(copied.success());

    // On push and on a cron, so the Sensor's account, the webhook secret, the objects' own
    // names and the mutex are compared too (#1235).
    let generate = |dir: &Path| -> yidam_core::yaml::Value {
        let o = crate::common::yidam()
            .current_dir(dir)
            .args([
                "cluster",
                "workflow",
                "--remote",
                "git@example.com:corpus.git",
                "--image",
                "ghcr.io/goedelsoup/yidam-cluster:test",
                "--vault-url",
                "file:///var/yidam/vault",
                "--cron",
                "0 6 * * *",
                "--on-push",
                "webhook",
            ])
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "cluster workflow failed in {}:\n{}",
            dir.display(),
            String::from_utf8_lossy(&o.stderr)
        );
        let text = String::from_utf8(o.stdout).unwrap();
        yidam_core::yaml::Value::Sequence(
            yidam_core::yaml::documents(&text)
                .map(|d| d.expect("the manifest parses"))
                .collect(),
        )
    };
    // What a manifest names, and what it is itself named and locks: an EventSource or a
    // mutex two corpora shared would be one corpus's push running the other's chain.
    let own = |docs: &yidam_core::yaml::Value| -> Vec<Named> {
        let mut found = named_objects(docs);
        for d in docs.as_sequence().unwrap() {
            let name = d["metadata"]["name"].as_str().map(str::to_string);
            found.extend(name.map(|name| Named {
                field: format!("{}.metadata.name", d["kind"].as_str().unwrap()),
                name,
                optional: false,
            }));
        }
        for d in docs.as_sequence().unwrap() {
            let spec = if d["kind"] == "CronWorkflow" {
                &d["spec"]["workflowSpec"]
            } else {
                &d["spec"]["triggers"][0]["template"]["k8s"]["source"]["resource"]["spec"]
            };
            for m in spec["synchronization"]["mutexes"]
                .as_sequence()
                .into_iter()
                .flatten()
            {
                found.push(Named {
                    field: "mutex".to_string(),
                    name: m["name"].as_str().unwrap().to_string(),
                    optional: false,
                });
            }
        }
        found
    };
    let a = own(&generate(&c.e.path()));
    let b = own(&generate(&other));

    // Every kind of reference is present, so an empty intersection is not a blind walker's.
    for field in [
        "serviceAccountName",
        "secretName",
        "claimName",
        "secretRef",
        "authSecret",
        "EventSource.metadata.name",
        "Sensor.metadata.name",
        "mutex",
    ] {
        for (corpus, found) in [("streamflow", &a), ("rivergage", &b)] {
            assert!(
                found.iter().any(|n| n.field == field),
                "{corpus}'s manifest names no `{field}`; found {found:?}"
            );
        }
    }
    let names = |found: &[Named]| -> std::collections::BTreeSet<String> {
        found.iter().map(|n| n.name.clone()).collect()
    };
    let shared: Vec<String> = names(&a).intersection(&names(&b)).cloned().collect();
    assert!(
        shared.is_empty(),
        "two corpora's manifests name the same objects: {shared:?}. In one namespace they \
         would share a credential, and either lander could move the other's refs."
    );
    assert!(
        a.iter()
            .any(|n| n.field == "secretName" && n.name == "yidam-streamflow-git-write"),
        "the write secret is not named for its corpus: {a:?}"
    );
    assert!(
        a.iter()
            .any(|n| n.field == "serviceAccountName" && n.name == "yidam-streamflow-events"),
        "the Sensor's account is not named for its corpus: {a:?}"
    );
    assert_eq!(
        a.iter().filter(|n| n.field == "mutex").count(),
        2,
        "the cron's run and the push's run should each hold the mutex: {a:?}"
    );
}

/// `[cluster.names]` overrides a derived name, and a name Kubernetes would refuse is refused
/// here first.
#[test]
fn a_declared_name_overrides_the_derived_one() {
    let c = Cluster::as_declared();
    let config = c.e.path().join(".yidam/config.toml");
    let before = std::fs::read_to_string(&config).unwrap_or_default();
    let generate = |names: &str| {
        std::fs::write(&config, format!("{before}\n[cluster.names]\n{names}\n")).unwrap();
        crate::common::yidam()
            .current_dir(c.e.path())
            .args([
                "cluster",
                "workflow",
                "--remote",
                "git@example.com:corpus.git",
                "--image",
                "img",
                "--vault-url",
                "file:///var/yidam/vault",
            ])
            .output()
            .unwrap()
    };

    let o = generate("git_write = \"streamflow-lander\"");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let doc: yidam_core::yaml::Value = yidam_core::yaml::from_slice(&o.stdout).unwrap();
    let found = named_objects(&doc);
    let mounts = |name: &str| {
        found
            .iter()
            .any(|n| n.field == "secretName" && n.name == name)
    };
    assert!(mounts("streamflow-lander"), "{found:?}");
    assert!(
        mounts("yidam-streamflow-git-read"),
        "an override of one name moved another: {found:?}"
    );

    let o = generate("git_write = \"Streamflow_Lander\"");
    assert!(!o.status.success(), "an invalid object name was written");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("git_write") && err.contains("Streamflow_Lander"),
        "{err}"
    );
}

/// `[capability.<name>.cluster]` reaches that step's pod and no other, over `[cluster.pod]`
/// key by key (#1231).
///
/// Two capabilities override two different keys, so a template shared between them, or bounds
/// applied by position, would put one's key on the other. `travel-tier-typed` declares none and
/// shares `travel-tier`'s prefix, so a match by prefix would hand it `travel-tier`'s bounds.
#[test]
fn a_capability_bounds_reach_only_its_own_step_pod() {
    let c = Cluster::as_declared();
    let root = c.e.path();
    let manifest = root.join(".yidam/capabilities.toml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        format!(
            "{text}\n[capability.travel-tier.cluster]\nmemory_limit = \"8Gi\"\n\n\
             [capability.disclosure-envelope.cluster]\ndeadline_seconds = 600\n"
        ),
    )
    .unwrap();
    let config = root.join(".yidam/config.toml");
    let before = std::fs::read_to_string(&config).unwrap_or_default();
    std::fs::write(
        &config,
        format!("{before}\n[cluster.pod]\ncpu_request = \"1\"\n"),
    )
    .unwrap();

    let o = crate::common::yidam()
        .current_dir(root)
        .args([
            "cluster",
            "workflow",
            "--remote",
            "git@example.com:corpus.git",
            "--image",
            "img",
            "--vault-url",
            "file:///var/yidam/vault",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let doc: yidam_core::yaml::Value = yidam_core::yaml::from_slice(&o.stdout).unwrap();
    let templates = doc["spec"]["templates"].as_sequence().unwrap();
    let template = |name: &str| {
        templates
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("no template {name}"))
    };
    let bounds = |name: &str| {
        let t = template(name);
        let r = &t["container"]["resources"];
        (
            r["requests"]["cpu"].as_str().unwrap().to_string(),
            r["limits"]["memory"].as_str().unwrap().to_string(),
            t["activeDeadlineSeconds"].as_u64().unwrap(),
        )
    };
    // Each override, and the corpus's CPU request kept beneath it.
    assert_eq!(bounds("step-travel-tier"), ("1".into(), "8Gi".into(), 3600));
    assert_eq!(
        bounds("step-disclosure-envelope"),
        ("1".into(), "2Gi".into(), 600)
    );
    // Every other pod has the corpus's bounds and neither capability's.
    for other in ["step", "step-catalog-fetch", "pin", "land"] {
        assert_eq!(bounds(other), ("1".into(), "2Gi".into(), 3600), "{other}");
    }

    let tasks = templates[0]["dag"]["tasks"].as_sequence().unwrap();
    let uses = |task: &str| {
        tasks.iter().find(|t| t["name"] == task).unwrap()["template"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(uses("step-travel-tier"), "step-travel-tier");
    assert_eq!(uses("step-disclosure-envelope"), "step-disclosure-envelope");
    assert_eq!(uses("step-travel-tier-typed"), "step");
    // Its own template for its network, not its bounds (#1232).
    assert_eq!(uses("step-catalog-fetch"), "step-catalog-fetch");
}

// ── the worked example ────────────────────────────────────────────────────────

/// The streamflow overlay: the worked example's generated workflows, and the objects they name.
fn overlay() -> PathBuf {
    common::repo_root().join("yidam/cluster/overlays/streamflow")
}

/// The streamflow overlay on push (#1235): the streamflow overlay, plus the EventSource and the
/// Sensor that submit its run.
fn on_push_overlay() -> PathBuf {
    common::repo_root().join("yidam/cluster/overlays/streamflow-on-push")
}

/// The streamflow overlay with the sweep that lands what a server drafted (#429).
fn drafts_overlay() -> PathBuf {
    common::repo_root().join("yidam/cluster/overlays/streamflow-drafts")
}

/// The manifests in the streamflow overlay are generated from the streamflow example and
/// checked in. They are regenerated with `UPDATE_GOLDENS=1`, and this fails when the generator
/// and the files disagree, so the overlay never deploys a workflow the binary would not write.
#[test]
fn the_documented_workflow_is_what_the_generator_writes() {
    let c = Cluster::as_declared();
    let workflow = [
        "cluster",
        "workflow",
        "--remote",
        "git@github.com:goedelsoup/streamflow.git",
        "--image",
        "ghcr.io/goedelsoup/yidam-cluster:latest",
        "--vault-url",
        "file:///var/yidam/vault",
    ];
    // The executor's address is a placeholder from the documentation range: an operator
    // regenerates with their own API server's (#1232).
    let policy = [
        "cluster",
        "network-policy",
        "--vault-url",
        "file:///var/yidam/vault",
        "--executor",
        "192.0.2.1/32",
    ];
    for (dir, file, args) in [
        (overlay(), "streamflow.workflow.yml", workflow.to_vec()),
        (
            overlay(),
            "streamflow.cronworkflow.yml",
            [&workflow[..], &["--cron", "0 6 * * *"]].concat(),
        ),
        (overlay(), "streamflow.netpol.yml", policy.to_vec()),
        // The same table as Cilium writes it (#1255): no executor address, and the remote by
        // the host its url names. It is not in the kustomization, since a cluster without
        // Cilium has no such kind; an operator on Cilium lists it in place of the one above.
        (
            overlay(),
            "streamflow.cilium.yml",
            vec![
                "cluster",
                "network-policy",
                "--flavour",
                "cilium",
                "--remote",
                workflow[3],
                "--vault-url",
                "file:///var/yidam/vault",
            ],
        ),
        (
            on_push_overlay(),
            "streamflow.onpush.yml",
            [&workflow[..], &["--on-push", "github"]].concat(),
        ),
        (
            drafts_overlay(),
            "streamflow.sweep.yml",
            [&workflow[..], &["--sweep", "*/5 * * * *"]].concat(),
        ),
    ] {
        let o = crate::common::yidam()
            .current_dir(c.e.path())
            .args(&args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "cluster workflow failed:\n{}",
            String::from_utf8_lossy(&o.stderr)
        );
        let actual = String::from_utf8_lossy(&o.stdout).to_string();
        common::golden::assert(&dir.join(file), &actual);
        for doc in yidam_core::yaml::documents(&actual) {
            doc.unwrap_or_else(|e| panic!("{file} is not YAML: {e}"));
        }
    }
}

/// The walker reads optionality and every form a pod names a secret by, since the overlay check
/// below treats an optional secret as one the overlay need not create.
#[test]
fn every_form_a_pod_names_an_object_by_is_read() {
    let spec: yidam_core::yaml::Value = yidam_core::yaml::from_str(
        "serviceAccountName: sa\n\
         volumes:\n\
         - {name: a, secret: {secretName: s}}\n\
         - {name: b, persistentVolumeClaim: {claimName: c}}\n\
         templates:\n\
         - container:\n    \
             envFrom: [{secretRef: {name: e, optional: true}}]\n    \
             env: [{name: X, valueFrom: {secretKeyRef: {name: k, key: x}}}]\n\
         github: {push: {webhookSecret: {name: w, key: secret}}}\n\
         webhook: {push: {authSecret: {name: t, key: secret}}}\n",
    )
    .unwrap();
    let mut got: Vec<(&str, String, bool)> = named_objects(&spec)
        .iter()
        .map(|n| (n.kind(), n.name.clone(), n.optional))
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            ("PersistentVolumeClaim", "c".to_string(), false),
            ("Secret", "e".to_string(), true),
            ("Secret", "k".to_string(), false),
            ("Secret", "s".to_string(), false),
            ("Secret", "t".to_string(), false),
            ("Secret", "w".to_string(), false),
            ("ServiceAccount", "sa".to_string(), false),
        ]
    );
}

/// Copy `from` to `to`, leaving out any `secrets/` directory: an operator's real keys in a
/// checkout have no business in a test's tempdir.
fn copy_tree(from: &Path, to: &Path) {
    for entry in walkdir::WalkDir::new(from)
        .into_iter()
        .filter_entry(|e| e.file_name() != "secrets")
    {
        let entry = entry.unwrap();
        let dest = to.join(entry.path().strip_prefix(from).unwrap());
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
        } else {
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
}

/// `kustomize build` of the overlay `name` under `yidam/cluster/overlays/`, from a copy with a
/// placeholder at every path its secret generators read. The paths are read off the generators rather than listed here,
/// so a key added to a secret is written too.
fn build_overlay(name: &str) -> Vec<yidam_core::yaml::Value> {
    let tmp = tempfile::tempdir().unwrap();
    copy_tree(&common::repo_root().join("yidam/cluster"), tmp.path());
    // Every kustomization's generators, since an overlay layered on streamflow's builds
    // streamflow's objects too. Counted for the named overlay's own, so a walk that found
    // none is not a pass. One that adds no object of its own builds streamflow's alone.
    let own = Some(tmp.path().join("overlays").join(name).join("objects"))
        .filter(|d| d.exists())
        .unwrap_or_else(|| tmp.path().join("overlays/streamflow/objects"));
    let mut placeholders = 0;
    for entry in walkdir::WalkDir::new(tmp.path()) {
        let entry = entry.unwrap();
        if entry.file_name() != "kustomization.yaml" {
            continue;
        }
        let dir = entry.path().parent().unwrap();
        let k: yidam_core::yaml::Value =
            yidam_core::yaml::from_str(&std::fs::read_to_string(entry.path()).unwrap()).unwrap();
        for g in k["secretGenerator"].as_sequence().into_iter().flatten() {
            let files = g["files"].as_sequence().into_iter().flatten();
            let envs = g["envs"].as_sequence().into_iter().flatten();
            for f in files
                .chain(envs)
                .filter_map(yidam_core::yaml::Value::as_str)
            {
                let path = dir.join(f.rsplit_once('=').map_or(f, |(_, p)| p));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, "placeholder\n").unwrap();
                placeholders += usize::from(dir == own);
            }
        }
    }
    assert!(
        placeholders > 0,
        "the {name} overlay's objects generate no secret from a file, so this read the \
         wrong kustomization or the generators moved"
    );

    let o = Command::new("kustomize")
        .arg("build")
        .arg(tmp.path().join("overlays").join(name))
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "could not run `kustomize` ({e}). `mise run ci-cli` provisions the version \
                 mise.toml pins; running the suite outside it needs `kustomize` on PATH"
            )
        });
    assert!(
        o.status.success(),
        "kustomize build of the {name} overlay failed:\n{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let text = String::from_utf8(o.stdout).unwrap();
    yidam_core::yaml::documents(&text)
        .map(Result::unwrap)
        .collect()
}

/// A manifest in the streamflow overlay, parsed.
fn overlay_manifest(file: &str) -> yidam_core::yaml::Value {
    yidam_core::yaml::from_str(&std::fs::read_to_string(overlay().join(file)).unwrap()).unwrap()
}

/// #429. The drafts overlay adds the sweep, the server's identity provider and the address it
/// is at, and changes the server alone. Every object the sweep names is one the streamflow
/// overlay already creates, so there is no new account, secret, claim or role.
#[test]
fn the_drafts_overlay_adds_a_sweep_and_a_server_that_drafts_and_no_permission() {
    let built = build_overlay("streamflow-drafts");
    let base = build_overlay("streamflow");
    let sweep: yidam_core::yaml::Value = yidam_core::yaml::from_str(
        &std::fs::read_to_string(drafts_overlay().join("streamflow.sweep.yml")).unwrap(),
    )
    .unwrap();
    let mut added: Vec<&str> = built
        .iter()
        .filter(|v| !base.contains(v))
        .map(|v| v["kind"].as_str().unwrap())
        .collect();
    added.sort_unstable();
    assert_eq!(
        added,
        ["ConfigMap", "CronWorkflow", "Deployment", "NetworkPolicy"],
        "the overlay adds or changes something else"
    );
    assert!(built.contains(&sweep), "the build changed the sweep");
    assert_eq!(built.len(), base.len() + 3);

    let wanted = named_objects(&sweep["spec"]["workflowSpec"]);
    assert!(wanted.iter().any(|n| n.kind() == "Secret" && !n.optional));
    for n in wanted.iter().filter(|n| !n.optional) {
        assert!(
            base.iter()
                .any(|v| v["kind"] == n.kind() && v["metadata"]["name"] == n.name.as_str()),
            "the sweep names a {} {:?} the streamflow overlay does not create",
            n.kind(),
            n.name
        );
    }
}

/// #429. The pod that drafts takes every argument it took before, and three more. It writes to
/// one directory of the vault: not to the bundles, and not to what became of a draft.
#[test]
fn the_drafting_server_can_write_to_one_directory_of_the_vault_and_holds_no_key() {
    let built = build_overlay("streamflow-drafts");
    let base = build_overlay("streamflow");
    let deployment = |objects: &[yidam_core::yaml::Value]| {
        objects
            .iter()
            .find(|v| v["kind"] == "Deployment")
            .expect("a server")
            .clone()
    };
    let (d, before) = (deployment(&built), deployment(&base));
    let pod = &d["spec"]["template"]["spec"];
    let args = |d: &yidam_core::yaml::Value| -> Vec<String> {
        d["spec"]["template"]["spec"]["containers"][0]["args"]
            .as_sequence()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string())
            .collect()
    };
    let mut expected = args(&before);
    expected.extend(["--oauth", "/etc/yidam/oauth.toml", "--drafts"].map(String::from));
    assert_eq!(args(&d), expected);

    let mounts: Vec<(&str, &str, bool)> = pod["containers"][0]["volumeMounts"]
        .as_sequence()
        .unwrap()
        .iter()
        .filter(|m| m["name"] == "vault")
        .map(|m| {
            (
                m["mountPath"].as_str().unwrap(),
                m["subPath"].as_str().unwrap_or(""),
                m["readOnly"].as_bool().unwrap_or(false),
            )
        })
        .collect();
    assert_eq!(
        mounts,
        [
            ("/var/yidam/vault", "", true),
            ("/var/yidam/vault/drafts/incoming", "drafts/incoming", false),
        ]
    );
    let volumes = pod["volumes"].as_sequence().unwrap();
    let vault = volumes.iter().find(|v| v["name"] == "vault").unwrap();
    assert!(
        vault["persistentVolumeClaim"]["readOnly"].is_null(),
        "a read-only claim makes the second mount read-only too: {vault:?}"
    );
    assert!(
        volumes.iter().all(|v| v["secret"].is_null()),
        "the server mounts a secret: {volumes:?}"
    );

    // The provider's file is where `--oauth` looks, and is one the server would read.
    let config = built.iter().find(|v| v["kind"] == "ConfigMap").unwrap();
    let oauth = volumes.iter().find(|v| v["name"] == "oauth").unwrap();
    assert_eq!(oauth["configMap"]["name"], config["metadata"]["name"]);
    assert!(config["data"]["oauth.toml"]
        .as_str()
        .unwrap()
        .contains("jwks_uri"));
}

/// #1229. Deploying a corpus was `argo-rbac.yml` under a `sed`, two `kubectl create secret`
/// lines and a claim, from a docs page, with nothing checking they agreed with the workflow.
/// A secret named wrong showed up as a pod stuck in `ContainerCreating`.
///
/// The overlay's build is compared with the workflow in both directions. Every object the
/// workflow needs exists, as the kind its field names. Every account, secret and claim the
/// build creates is one the workflow names, so a leftover is as red as a gap. Kustomize's
/// secret hash suffix is exactly such a gap: it renames the secret and cannot rewrite the
/// workflow's reference, because it does not know Argo's fields.
#[test]
fn the_overlay_creates_what_the_workflow_mounts_and_nothing_else() {
    use std::collections::BTreeSet;

    let built = build_overlay("streamflow");
    let kind = |v: &yidam_core::yaml::Value| v["kind"].as_str().unwrap_or_default().to_string();
    let name = |v: &yidam_core::yaml::Value| {
        v["metadata"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };

    let crons: Vec<&yidam_core::yaml::Value> =
        built.iter().filter(|v| kind(v) == "CronWorkflow").collect();
    assert_eq!(crons.len(), 1, "the overlay should deploy one CronWorkflow");
    let cron = crons[0];
    assert_eq!(
        cron,
        &overlay_manifest("streamflow.cronworkflow.yml"),
        "the overlay changed the generated CronWorkflow on the way through. A transformer \
         (a prefix, a label, a namespace) reached it, and the names inside it may no longer \
         be the ones the objects were given"
    );

    // #1232: the policies arrive as generated. A prefix reaching them would rename them, and
    // a label transformer would widen what they select.
    let policies: Vec<&yidam_core::yaml::Value> = built
        .iter()
        .filter(|v| kind(v) == "NetworkPolicy")
        .collect();
    let text = std::fs::read_to_string(overlay().join("streamflow.netpol.yml")).unwrap();
    let generated: Vec<yidam_core::yaml::Value> = yidam_core::yaml::documents(&text)
        .map(Result::unwrap)
        .collect();
    assert!(!generated.is_empty());
    for g in &generated {
        assert!(
            policies.contains(&g),
            "the overlay does not deploy {:?} as generated",
            g["metadata"]["name"]
        );
    }
    assert_eq!(
        policies.len(),
        generated.len(),
        "the overlay deploys another policy"
    );

    let wanted = named_objects(&cron["spec"]["workflowSpec"]);
    for k in ["ServiceAccount", "Secret", "PersistentVolumeClaim"] {
        assert!(
            wanted.iter().any(|n| n.kind() == k && !n.optional),
            "the CronWorkflow names no {k}, so the walk is not reading it:\n{wanted:#?}"
        );
    }

    let objects = ["ServiceAccount", "Secret", "PersistentVolumeClaim"];
    let created: BTreeSet<(String, String)> = built
        .iter()
        .filter(|v| objects.contains(&kind(v).as_str()))
        .map(|v| (kind(v), name(v)))
        .collect();

    let missing: BTreeSet<String> = wanted
        .iter()
        .filter(|n| !n.optional && !created.contains(&(n.kind().to_string(), n.name.clone())))
        .map(|n| format!("  {} {:?}, named by `{}`", n.kind(), n.name, n.field))
        .collect();
    assert!(
        missing.is_empty(),
        "the workflow names objects the overlay does not create, and its pods will not start:\n\
         {}\ncreated: {created:?}",
        missing.into_iter().collect::<Vec<_>>().join("\n")
    );

    let unnamed: Vec<String> = created
        .iter()
        .filter(|(k, n)| !wanted.iter().any(|w| w.kind() == k && &w.name == n))
        .map(|(k, n)| format!("  {k} {n:?}"))
        .collect();
    assert!(
        unnamed.is_empty(),
        "the overlay creates objects the workflow never names:\n{}",
        unnamed.join("\n")
    );

    // One role, bound to the account the workflow runs as.
    let account = cron["spec"]["workflowSpec"]["serviceAccountName"]
        .as_str()
        .expect("the CronWorkflow names its account");
    let roles: Vec<String> = built
        .iter()
        .filter(|v| kind(v) == "Role")
        .map(name)
        .collect();
    let bindings: Vec<&yidam_core::yaml::Value> =
        built.iter().filter(|v| kind(v) == "RoleBinding").collect();
    assert_eq!(bindings.len(), 1, "the overlay should bind one role");
    let b = bindings[0];
    assert_eq!(
        roles,
        [b["roleRef"]["name"].as_str().unwrap_or_default()],
        "the RoleBinding should refer to the one Role the overlay creates: {b:?}"
    );
    assert!(
        b["subjects"]
            .as_sequence()
            .into_iter()
            .flatten()
            .any(|s| s["kind"].as_str() == Some("ServiceAccount")
                && s["name"].as_str() == Some(account)),
        "the RoleBinding does not bind {account:?}: {b:?}"
    );

    // The executor's token secret is filled in for the account its annotation names. The
    // prefix renames the account, so the annotation must follow it, or no token ever arrives
    // and the pods wait on the mount (#1237).
    let executor = cron["spec"]["workflowSpec"]["executor"]["serviceAccountName"]
        .as_str()
        .expect("the CronWorkflow names its executor's account");
    let token = built
        .iter()
        .find(|v| kind(v) == "Secret" && name(v) == format!("{executor}.service-account-token"))
        .expect("the overlay creates the executor's token secret");
    assert_eq!(token["type"], "kubernetes.io/service-account-token");
    assert_eq!(
        token["metadata"]["annotations"]["kubernetes.io/service-account.name"].as_str(),
        Some(executor),
        "the token secret is for another account: {token:?}"
    );

    // A git secret holds the files its pod reads out of the mount. The file names come from
    // the workflow's own ssh command, not from a list here.
    let text = yidam_core::yaml::to_string(cron).unwrap();
    let files: BTreeSet<&str> = text
        .split("/etc/yidam/git/")
        .skip(1)
        .map(|rest| {
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .collect();
    assert!(
        files.contains("key"),
        "the workflow reads no `key` under /etc/yidam/git/, so the git mount moved: {files:?}"
    );
    let mounted: Vec<&Named> = wanted.iter().filter(|n| n.field == "secretName").collect();
    assert!(!mounted.is_empty());
    for n in mounted {
        let secret = built
            .iter()
            .find(|v| kind(v) == "Secret" && name(v) == n.name)
            .unwrap();
        let keys: BTreeSet<&str> = secret["data"]
            .as_mapping()
            .into_iter()
            .flatten()
            .filter_map(|(k, _)| k.as_str())
            .collect();
        assert_eq!(
            keys, files,
            "{} holds {keys:?}, and the pod that mounts it reads {files:?}",
            n.name
        );
    }

    // #1238: the server is a pod of this corpus like any step, with nothing a step lacks.
    let deployments: Vec<&yidam_core::yaml::Value> =
        built.iter().filter(|v| kind(v) == "Deployment").collect();
    assert_eq!(deployments.len(), 1, "the overlay should deploy one server");
    let serve = deployments[0];
    let pod = &serve["spec"]["template"];
    let step = cron["spec"]["workflowSpec"]["templates"]
        .as_sequence()
        .into_iter()
        .flatten()
        .find(|t| t["name"].as_str() == Some("step"))
        .expect("the CronWorkflow has a step template");
    assert_eq!(
        pod["spec"]["securityContext"], step["securityContext"],
        "the server's pod security is not a step pod's"
    );
    let containers = pod["spec"]["containers"].as_sequence().unwrap();
    assert_eq!(containers.len(), 1);
    let c = &containers[0];
    assert_eq!(
        c["securityContext"], step["container"]["securityContext"],
        "the server's container security is not a step container's"
    );
    assert_eq!(
        pod["spec"]["automountServiceAccountToken"].as_bool(),
        Some(false)
    );
    // Probes are the two paths that read nothing, on the port the server binds.
    let port = c["ports"][0]["name"].as_str().unwrap();
    for (probe, path) in [
        ("startupProbe", "/healthz"),
        ("livenessProbe", "/healthz"),
        ("readinessProbe", "/readyz"),
    ] {
        assert_eq!(c[probe]["httpGet"]["path"].as_str(), Some(path), "{probe}");
        assert_eq!(c[probe]["httpGet"]["port"].as_str(), Some(port), "{probe}");
    }
    let args: Vec<&str> = c["args"]
        .as_sequence()
        .into_iter()
        .flatten()
        .filter_map(yidam_core::yaml::Value::as_str)
        .collect();
    let bound = args
        .windows(2)
        .find(|w| w[0] == "--port")
        .map(|w| w[1].parse::<u64>().unwrap());
    assert_eq!(bound, c["ports"][0]["containerPort"].as_u64());
    // What it names exists, and is no git secret: a read-only server never holds a key.
    let named = named_objects(&pod["spec"]);
    for n in &named {
        assert!(
            created.contains(&(n.kind().to_string(), n.name.clone())),
            "the server names {} {:?}, which the overlay does not create",
            n.kind(),
            n.name
        );
        assert_ne!(n.kind(), "Secret", "the server mounts {:?}", n.name);
    }
    assert!(named.iter().any(|n| n.kind() == "PersistentVolumeClaim"));
    for m in c["volumeMounts"].as_sequence().into_iter().flatten() {
        if m["mountPath"].as_str() == Some("/var/yidam/vault") {
            assert_eq!(m["readOnly"].as_bool(), Some(true), "the vault is writable");
        }
    }
    // The egress policy every pod of this corpus is held to selects the server too.
    let labels = &pod["metadata"]["labels"];
    let corpus = &generated[0]["spec"]["podSelector"]["matchLabels"];
    for (k, v) in corpus.as_mapping().unwrap() {
        assert_eq!(
            &labels[k], v,
            "the egress policy does not select the server"
        );
    }
    let services: Vec<&yidam_core::yaml::Value> =
        built.iter().filter(|v| kind(v) == "Service").collect();
    assert_eq!(services.len(), 1, "the overlay should deploy one Service");
    let svc = &services[0]["spec"];
    for (k, v) in svc["selector"].as_mapping().unwrap() {
        assert_eq!(
            &labels[k], v,
            "the Service does not select the server's pods"
        );
    }
    assert_eq!(svc["ports"][0]["targetPort"].as_str(), Some(port));

    // Anything else the build carries is something this check does not compare yet.
    let read = [
        "Role",
        "RoleBinding",
        "CronWorkflow",
        "NetworkPolicy",
        "Deployment",
        "Service",
    ];
    let unread: BTreeSet<String> = built
        .iter()
        .map(kind)
        .filter(|k| !objects.contains(&k.as_str()) && !read.contains(&k.as_str()))
        .collect();
    assert!(
        unread.is_empty(),
        "the overlay deploys kinds this check does not compare with the workflow: {unread:?}"
    );
}

/// #1235. The on-push overlay is the streamflow overlay and three things more: the Sensor's
/// account with the one role it needs, the webhook secret, and the two generated objects.
///
/// The Sensor creates the run streamflow's CronWorkflow schedules, so the run it carries is
/// compared with the CronWorkflow's: the same spec, under the same mutex, admitting first.
/// A difference would be a second kind of run, and the mutex would be all that kept two
/// landers apart.
#[test]
fn the_on_push_overlay_adds_what_the_sensor_names_and_nothing_else() {
    use std::collections::BTreeSet;

    let base = build_overlay("streamflow");
    let built = build_overlay("streamflow-on-push");
    let kind = |v: &yidam_core::yaml::Value| v["kind"].as_str().unwrap_or_default().to_string();
    let name = |v: &yidam_core::yaml::Value| {
        v["metadata"]["name"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    for b in &base {
        assert!(
            built.contains(b),
            "the on-push overlay changed or dropped streamflow's {} {:?}",
            kind(b),
            name(b)
        );
    }
    let added: Vec<&yidam_core::yaml::Value> = built.iter().filter(|v| !base.contains(v)).collect();
    let mut kinds: Vec<String> = added.iter().map(|v| kind(v)).collect();
    kinds.sort();
    assert_eq!(
        kinds,
        [
            "EventSource",
            "Role",
            "RoleBinding",
            "Secret",
            "Sensor",
            "ServiceAccount"
        ],
        "the on-push overlay should add these and only these"
    );
    let one = |k: &str| *added.iter().find(|v| kind(v) == k).unwrap();

    // The generated objects arrive as generated: a prefix would rename them, and the Sensor's
    // `eventSourceName` would name nothing.
    let text = std::fs::read_to_string(on_push_overlay().join("streamflow.onpush.yml")).unwrap();
    let generated: Vec<yidam_core::yaml::Value> = yidam_core::yaml::documents(&text)
        .map(Result::unwrap)
        .collect();
    assert_eq!(generated.len(), 2);
    for g in &generated {
        assert!(
            added.contains(&g),
            "the overlay does not deploy {} as generated",
            kind(g)
        );
    }
    let (source, sensor) = (one("EventSource"), one("Sensor"));
    let dependency = &sensor["spec"]["dependencies"][0];
    assert_eq!(dependency["eventSourceName"], source["metadata"]["name"]);

    // The account the Sensor creates the run as exists, and may create a Workflow and nothing
    // else. The run itself is the CronWorkflow's account's, which streamflow's overlay made.
    let account = sensor["spec"]["template"]["serviceAccountName"]
        .as_str()
        .expect("the Sensor names its account");
    assert_eq!(name(one("ServiceAccount")), account);
    let binding = one("RoleBinding");
    assert_eq!(binding["subjects"][0]["name"].as_str(), Some(account));
    assert_eq!(binding["subjects"].as_sequence().map(Vec::len), Some(1));
    let role = one("Role");
    assert_eq!(
        binding["roleRef"]["name"].as_str(),
        Some(name(role).as_str())
    );
    let rules: yidam_core::yaml::Value = yidam_core::yaml::from_str(
        "[{apiGroups: [argoproj.io], resources: [workflows], verbs: [create]}]",
    )
    .unwrap();
    assert_eq!(
        role["rules"], rules,
        "the Sensor's account may do more than create a run"
    );

    // The secret the EventSource checks a push against, with the key it reads.
    let wanted = named_objects(source);
    assert_eq!(wanted.len(), 1, "{wanted:?}");
    let secret = one("Secret");
    assert_eq!(name(secret), wanted[0].name);
    let key = source["spec"]["github"]["push"]["webhookSecret"]["key"]
        .as_str()
        .unwrap();
    let keys: BTreeSet<&str> = secret["data"]
        .as_mapping()
        .into_iter()
        .flatten()
        .filter_map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(keys, BTreeSet::from([key]));

    // The run on push is the run on the cron.
    let run = &sensor["spec"]["triggers"][0]["template"]["k8s"]["source"]["resource"];
    assert_eq!(run["kind"].as_str(), Some("Workflow"));
    assert!(run["metadata"]["generateName"].is_string());
    let cron = base.iter().find(|v| kind(v) == "CronWorkflow").unwrap();
    assert_eq!(run["spec"], cron["spec"]["workflowSpec"]);
    assert_eq!(
        run["spec"]["synchronization"]["mutexes"][0]["name"].as_str(),
        Some("yidam-streamflow"),
        "a run on push and a run on the cron would not queue on one lock"
    );
}

/// The one-shot workflow is not in the overlay, since kustomize refuses its `generateName`.
/// It is submitted against the objects the overlay created, so it must name the same ones.
#[test]
fn the_one_shot_workflow_names_what_the_cron_workflow_names() {
    let once = overlay_manifest("streamflow.workflow.yml");
    let cron = overlay_manifest("streamflow.cronworkflow.yml");
    assert!(once["metadata"]["generateName"].is_string());
    let sorted = |v: &yidam_core::yaml::Value| {
        let mut n = named_objects(v);
        n.sort();
        n.dedup();
        n
    };
    let once = sorted(&once["spec"]);
    assert!(!once.is_empty(), "the one-shot workflow names nothing");
    assert_eq!(once, sorted(&cron["spec"]["workflowSpec"]));
}

/// A bare `depends: pin` holds when `pin` is Skipped, which it is on a run not admitted. The
/// first step then read pin's output, which nothing wrote, and the e2e's second submission
/// ended in Error rather than with nothing owed (#1237). Every edge names the phase it waits for.
#[test]
fn every_dependency_names_the_phase_it_waits_for() {
    fn edges<'a>(v: &'a yidam_core::yaml::Value, out: &mut Vec<(&'a str, &'a str)>) {
        match v {
            yidam_core::yaml::Value::Mapping(m) => {
                if let (Some(name), Some(on)) = (
                    m.get("name").and_then(|n| n.as_str()),
                    m.get("depends").and_then(|d| d.as_str()),
                ) {
                    out.push((name, on));
                }
                m.values().for_each(|v| edges(v, out));
            }
            yidam_core::yaml::Value::Sequence(s) => s.iter().for_each(|v| edges(v, out)),
            _ => {}
        }
    }
    for file in [
        "streamflow.workflow.yml",
        "streamflow.cronworkflow.yml",
        "../streamflow-on-push/streamflow.onpush.yml",
    ] {
        let text = std::fs::read_to_string(overlay().join(file)).unwrap();
        let docs: Vec<yidam_core::yaml::Value> = yidam_core::yaml::documents(&text)
            .map(Result::unwrap)
            .collect();
        let mut found = Vec::new();
        docs.iter().for_each(|d| edges(d, &mut found));
        // Every step and every landing waits on something, so a scan that found only a few
        // edges is not reading the DAG.
        assert!(
            found.len() >= 10,
            "{file}: only {} edges found",
            found.len()
        );
        for (name, on) in found {
            for term in on
                .split(&['|', '&'][..])
                .map(|t| t.trim_matches([' ', '(', ')']))
            {
                assert!(
                    term.is_empty() || term.ends_with(".Succeeded") || term.ends_with(".Failed"),
                    "{file}: `{name}` waits on `{term}`, which a skipped task also satisfies"
                );
            }
        }
    }
}

/// Inside `{{=…}}`, Argo's expr reads `tasks.land-x` as `tasks.land - x`. The parameter never
/// resolves, and the DAG waits on it with nothing failed: the e2e found streamflow stopped
/// after its first landing (#1237). Every task an expression names is bracketed.
#[test]
fn an_expression_names_a_task_in_brackets() {
    for file in [
        "streamflow.workflow.yml",
        "streamflow.cronworkflow.yml",
        "../streamflow-on-push/streamflow.onpush.yml",
    ] {
        let text = std::fs::read_to_string(overlay().join(file)).unwrap();
        let expressions: Vec<&str> = text
            .split("{{=")
            .skip(1)
            .map(|rest| rest.split("}}").next().unwrap())
            .collect();
        // Read off a hyphenated task's landing, so a scan that found only `admit` and `pin`
        // has not looked at the form that broke.
        assert!(
            expressions.iter().any(|e| e.contains("tasks['land-")),
            "{file}: no expression reads a landing, so this scan reads nothing that can break"
        );
        for e in expressions {
            let dotted = e
                .split("tasks.")
                .skip(1)
                .find(|after| !after.starts_with(['[', '\'']));
            assert!(
                dotted.is_none(),
                "{file}: `{{{{={e}}}}}` names a task with a dot, and expr will not resolve it"
            );
        }
    }
}

/// Argo 4.x refuses a CronWorkflow carrying the singular `spec.schedule` as an unknown field,
/// and 3.6, the oldest the mutex allows, reads the list. The e2e found it (#1237): the overlay
/// would not apply.
#[test]
fn the_cron_workflow_schedules_as_a_list() {
    let cron = overlay_manifest("streamflow.cronworkflow.yml");
    assert!(
        cron["spec"].get("schedule").is_none(),
        "`spec.schedule` is gone from Argo 4: {:?}",
        cron["spec"]["schedule"]
    );
    let schedules = cron["spec"]["schedules"]
        .as_sequence()
        .expect("`spec.schedules` is a list");
    assert_eq!(schedules, &[yidam_core::yaml::Value::from("0 6 * * *")]);
}

// ── a gather as a cluster step (#1217) ────────────────────────────────────────

/// A peer's `.yiz`: a manifest pinned to `commit`, and one station in the peer's own words.
fn peer_yiz(commit: &str) -> Vec<u8> {
    use std::io::Write as _;
    let files = [
        ("manifest.yml", format!("commit: \"{commit}\"\n")),
        (
            "corpus/station.ont.yml",
            "class: station\nproperties:\n  - name: code\n    type: string\n  - name: unit\n    \
             type: string\n"
                .to_string(),
        ),
        (
            "corpus/station/one.yml",
            "class: station\nlabel: one\nproperties:\n  code: \"00060\"\n  unit: cfs\n".to_string(),
        ),
    ];
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let mut tar = tar::Builder::new(gz);
    for (path, body) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(body.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, path, body.as_bytes()).unwrap();
    }
    let mut gz = tar.into_inner().unwrap();
    gz.flush().unwrap();
    gz.finish().unwrap()
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(bytes))
}

impl Cluster {
    /// Put bytes in the `file://` vault under their digest, as a pod's `put` would.
    fn vault_put(&self, bytes: &[u8]) -> String {
        let hash = sha256_hex(bytes);
        let dir = self.work.path().join("vault/sha256").join(&hash[..2]);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(&hash), bytes).unwrap();
        hash
    }

    /// A gather over one locked peer whose url nothing serves, and whose bundle the vault
    /// already holds — committed and pushed.
    fn with_a_gather(&self) {
        let bytes = peer_yiz("aaa1111");
        let sha = self.vault_put(&bytes);
        let root = self.e.path();
        std::fs::create_dir_all(root.join(".yidam/gathers")).unwrap();
        std::fs::write(
            root.join(".yidam/gathers/units.toml"),
            "question = \"What units does each gage publish?\"\nquery = \"gage\"\nanswer = \
             \"units\"\nkey = \"parameter\"\nlands_as = \"concept\"\n\n[peers.alpha]\nclasses \
             = { gage = \"station\" }\nproperties = { parameter = \"code\", units = \"unit\" }\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join(".yidam/tonpa")).unwrap();
        std::fs::write(
            root.join(".yidam/tonpa/tonpa.lock"),
            format!(
                "[[package]]\nname = \"alpha\"\nurl = \"http://127.0.0.1:9/alpha.yiz\"\nsha256 = \
                 \"{sha}\"\ncommit = \"aaa1111\"\n"
            ),
        )
        .unwrap();
        git(
            &root,
            &["add", "-f", ".yidam/gathers", ".yidam/tonpa/tonpa.lock"],
        );
        git(
            &root,
            &["commit", "-qm", "configure: gather units from alpha"],
        );
        git(&root, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    }

    /// survey → one ask per planned peer → gather, the way the workflow chains them.
    fn gather_pods(&self, bundle: &str) -> Value {
        let mut args = vec!["cluster", "survey", "units", "--bundle", bundle];
        let vault = self.vault_args();
        args.extend(vault.iter().map(String::as_str));
        let survey = self.record(&args);
        let mut asked = Vec::new();
        for ask in survey["asks"].as_array().unwrap() {
            let json = ask.to_string();
            let mut args = vec!["cluster", "ask", "--ask", json.as_str()];
            args.extend(vault.iter().map(String::as_str));
            let out = self.record(&args);
            assert_eq!(out["source"], "vault", "{out}");
            asked.push(out.to_string());
        }
        let asked = serde_json::to_string(&asked).unwrap();
        let mut args = vec![
            "cluster", "gather", "units", "--bundle", bundle, "--asked", &asked,
        ];
        args.extend(vault.iter().map(String::as_str));
        self.record(&args)
    }
}

#[test]
fn a_gather_runs_as_pods_and_lands_on_its_own_proposal_branch() {
    let c = Cluster::new();
    c.with_a_gather();
    let main = c.main_tip();
    let pin = c.pin();
    let step = c.gather_pods(s(&pin["bundle"]));
    assert_eq!(step["step"], "gather/units");
    assert_eq!(step["outcome"], "ran");
    assert_eq!(step["class"], "epistemic");

    let landed = c.land(&step);
    let target = s(&landed["target"]).to_string();
    assert!(target.starts_with("propose/gather/units/"), "{landed}");
    let tip = c
        .remote_ref(&format!("refs/heads/{target}"))
        .expect("the gather branch is on the remote");
    assert_eq!(c.main_tip(), main, "a gather never moves the branch");
    let receipt = out(
        &c.remote(),
        &["show", &format!("{tip}:.yidam/runs/gather/units/alpha.yml")],
    );
    assert!(receipt.contains("format_version: 3"), "{receipt}");
    assert!(receipt.contains("commit: aaa1111"), "{receipt}");

    // The same pins again: the same tree, and the lander writes nothing.
    let pin = c.pin();
    let again = c.land(&c.gather_pods(s(&pin["bundle"])));
    assert!(again["landed"].is_null(), "{again}");
    assert_eq!(c.remote_ref(&format!("refs/heads/{target}")), Some(tip));
}

#[test]
fn the_lander_refuses_a_gather_record_that_names_another_gather() {
    let c = Cluster::new();
    c.with_a_gather();
    let pin = c.pin();
    let mut step = c.gather_pods(s(&pin["bundle"]));
    // The commits are `units`'s; the record says they are some other gather's.
    step["step"] = "gather/other".into();
    step["receipt"] = ".yidam/runs/gather/other".into();
    let (stdout, stderr, code) = c.land_raw(&step);
    assert_ne!(code, 0, "{stdout}");
    assert!(stderr.contains("only adds its own"), "{stderr}");
    let branches = out(&c.remote(), &["for-each-ref", "refs/heads/propose"]);
    assert_eq!(branches, "", "nothing landed");
}

#[test]
fn the_lander_refuses_a_gather_whose_commit_is_not_an_open() {
    // `regen:` is operational and would go to the branch; `chore:` is outside the vocabulary,
    // which classifies as epistemic — so a class check alone would land it.
    for subject in ["regen: gather units", "chore: gather units"] {
        refused_as_a_gather(subject);
    }
}

fn refused_as_a_gather(subject: &str) {
    let c = Cluster::new();
    c.with_a_gather();
    let input = c.main_tip();
    // A commit holding exactly what a gather writes, under a subject that would put it on the
    // branch — built by hand, the way a pod that lied would build it.
    let forge = c.work.path().join("forge");
    // The branch is named: the bare remote's HEAD follows `init.defaultBranch`, which is
    // `master` on a runner with no config, and a clone of that would check out nothing.
    git(
        c.work.path(),
        &[
            "clone",
            "-q",
            "--branch",
            "main",
            c.remote().to_str().unwrap(),
            "forge",
        ],
    );
    for (path, body) in [
        (
            ".yidam/corpus/concept/gather-units.yml",
            "class: concept\nlabel: \"? units\"\n",
        ),
        (".yidam/runs/gather/units/alpha.yml", "format_version: 2\n"),
    ] {
        let file = forge.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, body).unwrap();
    }
    git(&forge, &["add", "-A"]);
    git(
        &forge,
        &[
            "-c",
            "user.name=pod",
            "-c",
            "user.email=pod@x",
            "commit",
            "-qm",
            subject,
        ],
    );
    let sha = out(&forge, &["rev-parse", "HEAD"]);
    git(&forge, &["update-ref", "refs/yidam/out", &sha]);
    let file = c.work.path().join("forged.bundle");
    git(
        &forge,
        &[
            "bundle",
            "create",
            "-q",
            file.to_str().unwrap(),
            &format!("{input}..refs/yidam/out"),
        ],
    );
    let bundle = c.vault_put(&std::fs::read(&file).unwrap());
    let step = serde_json::json!({
        "format_version": 1,
        "step": "gather/units",
        "outcome": "ran",
        "sha": sha,
        "class": "epistemic",
        "verb": "open",
        "receipt": ".yidam/runs/gather/units",
        "input": input,
        "bundle": bundle,
    });
    let (stdout, stderr, code) = c.land_raw(&step);
    assert_ne!(code, 0, "{stdout}");
    assert!(
        stderr.contains("only opens questions"),
        "{subject}: {stderr}"
    );
    assert_eq!(c.main_tip(), input, "the branch did not move");
    assert_eq!(
        out(&c.remote(), &["for-each-ref", "refs/heads/propose"]),
        ""
    );
}

// ── an intersection's record (#2286) ──────────────────────────────────────────

/// The world `intersect.rs` lands from, with the layer a fetched bundle rather than a pinned
/// path: a pod has no checkout of a path, and has a vault. The copy under `.yidam/tonpa/` is
/// ignored, so the pin carries the lock and not the copy, and the bundle the lock hashes is
/// in the vault under that hash — which is where the pod finds it, its url serving nothing.
fn intersect_cluster() -> Cluster {
    intersect_cluster_of(|_, _| ())
}

/// [`intersect_cluster`], after `change` to the host and to the rules.
fn intersect_cluster_of(change: impl Fn(&Path, &Path)) -> Cluster {
    use crate::intersect::{commit_rules, world, HELD};
    let tmp = world();
    let rules = tmp.path().join("rules");
    change(&tmp.path().join("host"), &rules);
    commit_rules(&rules);
    let o = crate::common::yidam()
        .current_dir(&rules)
        .args(["bundle"])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let built = std::fs::read(rules.join(".yidam/bundle.yiz")).unwrap();

    let host = tmp.path().join("host");
    std::fs::write(
        host.join(".yidam/tonpa.toml"),
        "[dependencies.rules]\nurl = \"http://127.0.0.1:1/rules.yiz\"\n",
    )
    .unwrap();
    yidam::deps::extract_bundle(&built, &host.join(".yidam/tonpa/rules")).unwrap();
    crate::common::lock_bundle(&host, "rules", "def5678");
    std::fs::write(host.join(".gitignore"), ".yidam/tonpa/*/\n").unwrap();
    std::fs::write(host.join(".yidam/config.toml"), HELD).unwrap();
    // No capability: `cluster workflow` reads a manifest, and the intersection is the run.
    std::fs::write(host.join(".yidam/capabilities.toml"), "").unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["config", "user.email", "fixture@yidam.test"],
        vec!["config", "user.name", "Fixture"],
        vec!["add", "-A"],
        vec!["commit", "-qm", "genesis: host"],
    ] {
        git(&host, &args);
    }
    let bytes = std::fs::read(host.join(".yidam/tonpa/rules/bundle.yiz")).unwrap();
    let c = Cluster::over(Example::adopt(tmp, "host"));
    c.vault_put(&bytes);
    c
}

const INTERSECT: &str = "intersect/evidence";

impl Cluster {
    /// The record as the remote's `main` holds it.
    fn landed_record_bytes(&self) -> String {
        out(
            &self.remote(),
            &[
                "show",
                &format!("refs/heads/main:{}", crate::intersect::RECORD),
            ],
        )
    }
}

/// The pod builds the record `--land` builds, the lander puts it on the branch as one
/// `compute:` commit by `yidam intersect`, and a checkout of that branch reads it as one it
/// landed itself: `derive check` holds every row, and `--land` there finds nothing to commit.
#[test]
fn an_intersection_runs_as_a_pod_and_lands_its_record_on_the_branch() {
    let c = intersect_cluster();
    let before = c.main_tip();
    let pin = c.pin();
    let step = c.step(INTERSECT, s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    assert_eq!(step["class"], "operational");
    assert_eq!(step["verb"], "compute");
    assert_eq!(step["receipt"], crate::intersect::RECORD);

    let landed = c.land(&step);
    assert_eq!(landed["target"], "main", "{landed}");
    assert_eq!(landed["class"], "operational");
    let tip = c.main_tip();
    assert_eq!(out(&c.remote(), &["rev-parse", "main^"]), before);
    assert_eq!(
        out(&c.remote(), &["log", "-1", "--format=%an|%s", "main"]),
        "yidam intersect|compute: intersect evidence — 5 row(s) landed"
    );
    assert_eq!(
        out(&c.remote(), &["show", "--name-only", "--format=", "main"]),
        crate::intersect::RECORD
    );

    // A checkout of the branch, with the layer installed as `tonpa install` leaves it.
    c.sync();
    let root = c.e.path();
    let check = c.yidam_in(&root, &["derive", "check", "--format", "json"]);
    assert_eq!(check.2, 0, "{}{}", check.0, check.1);
    let doc: Value = serde_json::from_str(&check.0).unwrap();
    assert_eq!(doc["records"], 5, "{doc:#}");
    let local = c.yidam_in(
        &root,
        &["intersect", "run", "evidence", "--land", "--format", "json"],
    );
    assert_eq!(local.2, 0, "{}{}", local.0, local.1);
    let local: Value = serde_json::from_str(&local.0).unwrap();
    assert_eq!(local["landed"]["commit"], Value::Null, "{local:#}");
    assert_eq!(c.main_tip(), tip);

    // The pin it landed: the record is current there, and nothing is built or landed.
    let again = c.step(INTERSECT, s(&landed["next"]["bundle"]));
    assert_eq!(again["outcome"], "unchanged", "{again}");
    assert!(c.land(&again)["landed"].is_null());
    assert_eq!(c.main_tip(), tip);
}

/// A corpus whose `.yidam/tonpa` is a link: the step is refused, naming it, and what the link
/// leads to is as it was. The control is the test above, over the same world with a directory.
#[test]
#[cfg(unix)]
fn a_step_over_a_linked_dependency_directory_is_refused() {
    let c = intersect_cluster();
    let away = c.work.path().join("away");
    std::fs::create_dir_all(away.join("rules")).unwrap();
    std::fs::write(away.join("rules/kept.txt"), "kept").unwrap();
    let root = c.e.path();
    let tonpa = root.join(".yidam/tonpa");
    std::fs::rename(tonpa.join("tonpa.lock"), away.join("tonpa.lock")).unwrap();
    std::fs::remove_dir_all(&tonpa).unwrap();
    std::os::unix::fs::symlink(&away, &tonpa).unwrap();
    let held = || -> std::collections::BTreeMap<PathBuf, Option<Vec<u8>>> {
        walkdir::WalkDir::new(&away)
            .into_iter()
            .map(|e| e.unwrap().into_path())
            .map(|p| (p.clone(), std::fs::read(p).ok()))
            .collect()
    };
    let before = held();
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "chore: link the dependencies"]);
    git(&root, &["push", "-q", "origin", "HEAD:refs/heads/main"]);

    let pin = c.pin();
    let vault = c.vault_url();
    let (stdout, stderr, code) = c.yidam(&[
        "cluster",
        "step",
        INTERSECT,
        "--bundle",
        s(&pin["bundle"]),
        "--vault-url",
        &vault,
    ]);
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(
        stderr.contains("`.yidam/tonpa` is a symlink, so nothing is installed"),
        "{stderr}"
    );
    assert_eq!(held(), before);
}

/// The key fails `intersect run`, and a step is not one: the pod builds the record of a
/// violated verdict and the lander lands it, where the command exits 1 on the same tree (#2624).
#[test]
fn a_binding_that_fails_on_a_violation_does_not_fail_its_step() {
    use crate::intersect::{enforced, judged, write, CERTAINTY};
    let c = intersect_cluster_of(|host, rules| {
        judged(rules, "claims", "claim", "certainty.rego", CERTAINTY);
        write(
            host,
            ".yidam/corpus/filing/appeal.yml",
            "class: filing\nlabel: Appeal\ndescription: An appeal.\nproperties:\n  status: disputed\n",
        );
        let binding = ".yidam/intersections/evidence.toml";
        let text = std::fs::read_to_string(host.join(binding)).unwrap();
        write(host, binding, &enforced(&text));
    });
    let pin = c.pin();
    let step = c.step(INTERSECT, s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    let landed = c.land(&step);
    assert_eq!(landed["target"], "main", "{landed}");
    assert!(c.landed_record_bytes().contains("\"violated\""));

    c.sync();
    let root = c.e.path();
    let run = c.yidam_in(&root, &["intersect", "run", "evidence"]);
    assert_eq!(run.2, 1, "{}{}", run.0, run.1);
}

/// A tip that moved under nothing the record rests on takes the record, rebuilt on it by
/// the same author; one that moved the binding does not, and nothing lands.
#[test]
fn an_intersection_re_parents_over_an_unrelated_commit_and_not_over_its_binding() {
    let c = intersect_cluster();
    let pin = c.pin();
    let step = c.step(INTERSECT, s(&pin["bundle"]));
    let unrelated = c.push_to_main("revise: a note", |root| {
        std::fs::write(root.join("NOTES.md"), "unrelated\n").unwrap();
    });
    let landed = c.land(&step);
    assert_eq!(landed["reparented"], true, "{landed}");
    assert_eq!(out(&c.remote(), &["rev-parse", "main^"]), unrelated);
    assert_eq!(
        out(&c.remote(), &["log", "-1", "--format=%an", "main"]),
        "yidam intersect"
    );
    let bytes = c.landed_record_bytes();
    assert!(bytes.contains("\"intersection\": \"evidence\""), "{bytes}");

    // A fresh world, so the step builds a record; then the binding moves before it lands.
    let c = intersect_cluster();
    let pin = c.pin();
    let edited = c.push_to_main("revise: the binding", |root| {
        let path = root.join(".yidam/intersections/evidence.toml");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, format!("# edited\n{text}")).unwrap();
    });
    let step = c.step(INTERSECT, s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    let (stdout, stderr, code) = c.land_raw(&step);
    assert_ne!(code, 0, "{stdout}");
    assert!(stderr.contains("touched what it reads"), "{stderr}");
    assert_eq!(c.main_tip(), edited, "nothing landed");
}

/// A later yidam's record stops the pod that finds it on its pin (#3301), and the lander that finds
/// it on a tip which moved after the pod ran.
#[test]
fn a_later_record_stops_the_pod_and_the_lander() {
    let c = intersect_cluster();
    let pin = c.pin();
    let step = c.step(INTERSECT, s(&pin["bundle"]));
    assert_eq!(step["outcome"], "ran", "{step}");
    let later = "{\"format_version\": 2, \"ledger\": 9}\n";
    let tip = c.push_to_main("compute: a later yidam landed", |root| {
        crate::intersect::write(root, crate::intersect::RECORD, later);
        crate::intersect::pin_release(root, crate::intersect::LATER);
    });
    let stopped = |(stdout, stderr, code): (String, String, i32)| {
        assert_eq!(code, 2, "{stdout}{stderr}");
        let install = format!("install {}", crate::intersect::LATER);
        for wanted in ["record.json is in format 2", &install, "nothing was landed"] {
            assert!(stderr.contains(wanted), "no {wanted}: {stderr}");
        }
        assert_eq!(c.main_tip(), tip);
        assert_eq!(c.landed_record_bytes(), later.trim_end());
    };
    stopped(c.land_raw(&step));

    let pin = c.pin();
    let vault = c.vault_url();
    let bundle = s(&pin["bundle"]);
    let args = [
        "cluster",
        "step",
        INTERSECT,
        "--bundle",
        bundle,
        "--vault-url",
        &vault,
    ];
    stopped(c.yidam(&args));
}

/// A forged intersection commit: its subject, its author, the files it writes, and the words
/// the lander's refusal must carry.
type Forged<'a> = (&'a str, &'a str, &'a [(&'a str, &'a str)], &'a str);

impl Cluster {
    /// The step record of a commit built by hand on `main`, its bundle in the vault.
    fn forge(&self, tag: &str, subject: &str, author: &str, files: &[(&str, &str)]) -> Value {
        let input = self.main_tip();
        let forge = self.work.path().join(format!("forge-{tag}"));
        git(
            self.work.path(),
            &[
                "clone",
                "-q",
                "--branch",
                "main",
                self.remote().to_str().unwrap(),
                forge.file_name().unwrap().to_str().unwrap(),
            ],
        );
        for (path, body) in files {
            let file = forge.join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, body).unwrap();
        }
        git(&forge, &["add", "-A"]);
        git(
            &forge,
            &[
                "-c",
                &format!("user.name={author}"),
                "-c",
                "user.email=intersect@yidam",
                "commit",
                "-qm",
                subject,
            ],
        );
        let sha = out(&forge, &["rev-parse", "HEAD"]);
        git(&forge, &["update-ref", "refs/yidam/out", &sha]);
        let file = self.work.path().join(format!("forged-{tag}.bundle"));
        git(
            &forge,
            &[
                "bundle",
                "create",
                "-q",
                file.to_str().unwrap(),
                &format!("{input}..refs/yidam/out"),
            ],
        );
        let bundle = self.vault_put(&std::fs::read(&file).unwrap());
        json!({
            "format_version": 1,
            "step": INTERSECT,
            "outcome": "ran",
            "sha": sha,
            "class": "operational",
            "verb": "compute",
            "receipt": crate::intersect::RECORD,
            "input": input,
            "bundle": bundle,
        })
    }
}

/// A commit built by hand, as a pod that lied would build it, is held to what `--land`
/// writes and refused on each way it is not.
#[test]
fn the_lander_refuses_an_intersection_commit_that_is_not_its_record() {
    let c = intersect_cluster();
    let input = c.main_tip();
    let record = crate::intersect::RECORD;
    let cases: [Forged; 4] = [
        (
            "compute: intersect evidence — 5 row(s) landed",
            "yidam intersect",
            &[(record, "{}\n"), (".yidam/corpus/memo/planted.yml", "x\n")],
            "writes",
        ),
        (
            "compute: intersect evidence — 5 row(s) landed",
            "yidam intersect",
            &[(".yidam/runs/intersect/other/record.json", "{}\n")],
            "writes",
        ),
        (
            "revise: intersect evidence",
            "yidam intersect",
            &[(record, "{}\n")],
            "`compute:` commit",
        ),
        (
            "compute: intersect evidence — 5 row(s) landed",
            "pod",
            &[(record, "{}\n")],
            "authored by",
        ),
    ];
    for (i, (subject, author, files, needle)) in cases.iter().enumerate() {
        let step = c.forge(&format!("{i}"), subject, author, files);
        let (stdout, stderr, code) = c.land_raw(&step);
        assert_ne!(code, 0, "{subject}: {stdout}");
        assert!(stderr.contains(needle), "{subject}: {stderr}");
        assert!(stderr.contains("nothing was landed"), "{stderr}");
        assert_eq!(c.main_tip(), input, "the branch did not move");
    }
}

/// A layer the vault does not hold and its url does not serve is refused in the pod, by
/// name, before anything is evaluated: the record could not say what it read.
#[test]
fn an_intersection_whose_layer_no_pod_can_install_is_refused_in_the_pod() {
    let c = intersect_cluster();
    let vault = c.work.path().join("vault");
    std::fs::remove_dir_all(&vault).unwrap();
    std::fs::create_dir_all(&vault).unwrap();
    let pin = c.pin();
    let mut args = vec![
        "cluster".to_string(),
        "step".to_string(),
        INTERSECT.to_string(),
        "--bundle".to_string(),
        s(&pin["bundle"]).to_string(),
    ];
    args.extend(c.vault_args());
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (stdout, stderr, code) = c.yidam(&args);
    assert_ne!(code, 0, "{stdout}");
    assert!(stderr.contains("installing `rules`"), "{stderr}");
}

/// A pod whose binary is older than the corpus names the release to install, from the pin in the
/// checkout it was handed and not the one on a disk elsewhere (#2763). A plain step reads the
/// binding to install its seats, and `--seat` reads it first to ask whether it is a collation.
#[test]
fn a_step_over_a_later_releases_binding_names_the_release_to_install() {
    use crate::intersect::{pin_release, LATER};
    let own = format!("cli/v{}", env!("CARGO_PKG_VERSION"));
    for (release, elsewhere, named) in [(LATER, &*own, true), (&*own, LATER, false)] {
        let c = intersect_cluster_of(|host, _| {
            let path = host.join(".yidam/intersections/evidence.toml");
            let text = std::fs::read_to_string(&path).unwrap();
            std::fs::write(&path, format!("a_later_key = 1\n{text}")).unwrap();
            pin_release(host, release);
        });
        let pin = c.pin();
        pin_release(&c.e.path(), elsewhere);
        for flags in [&[][..], &["--seat", "any"]] {
            let vault = c.vault_args();
            let mut args = vec!["cluster", "step", INTERSECT, "--bundle", s(&pin["bundle"])];
            args.extend(flags);
            args.extend(vault.iter().map(String::as_str));
            let (stdout, stderr, code) = c.yidam(&args);
            assert_eq!(code, 2, "{stdout}{stderr}");
            assert!(stderr.contains("unknown field `a_later_key`"), "{stderr}");
            let line = format!("which may be why it is refused: install {LATER}");
            assert_eq!(stderr.contains(&line), named, "{flags:?}: {stderr}");
        }
    }
}

/// `cluster workflow` over `dir`: the steps of the DAG, by name, the header, and what it said
/// on stderr.
fn workflow_run(dir: &Path) -> (Vec<(String, String)>, String, String) {
    let o = crate::common::yidam()
        .current_dir(dir)
        .args([
            "cluster",
            "workflow",
            "--remote",
            "r",
            "--image",
            "i",
            "--vault-url",
            "file:///v",
        ])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    let doc: Value = yidam_core::yaml::from_slice(&o.stdout).unwrap();
    let steps = doc["spec"]["templates"][0]["dag"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| s(&t["name"]).starts_with("step-"))
        .map(|t| {
            (
                s(&t["arguments"]["parameters"][0]["value"]).to_string(),
                s(&t["template"]).to_string(),
            )
        })
        .collect();
    (steps, text, String::from_utf8_lossy(&o.stderr).to_string())
}

/// A binding whose layer is a locked bundle is a step, from a template that may fetch it. One
/// over a path dependency, live or pinned, never is (RFC-0079, third amendment): its pod would
/// refuse on every run and stop the chain. The header names it and stderr warns, each with
/// what to do instead. `examples/cloud-inventory`'s live path is the worked example (#2326).
#[test]
fn the_workflow_runs_a_binding_a_pod_can_install_and_names_one_it_cannot() {
    let c = intersect_cluster();
    let (steps, _, stderr) = workflow_run(&c.e.path());
    assert_eq!(
        steps.last(),
        Some(&(INTERSECT.to_string(), "step-intersect-evidence".to_string())),
        "{steps:?}"
    );
    assert!(!stderr.contains("is not a step"), "{stderr}");

    let e = Example::materialize("cloud-inventory");
    let (steps, header, stderr) = workflow_run(&e.path());
    assert!(
        steps
            .iter()
            .all(|(step, _)| !step.starts_with("intersect/")),
        "{steps:?}"
    );
    let live = "intersect/controls: `fleet-controls` is a live path dependency, which has no pin. \
                `intersect run --land` refuses it too. Pin it with `yidam tonpa add \
                <path>@<commit>` to land the record from a checkout, or depend on a fetched \
                bundle to land it from a cluster run.";
    assert!(
        header.contains(&format!("# not a step: {live}")),
        "{header}"
    );
    let warned = live.replacen(": ", " is not a step: ", 1);
    assert!(stderr.contains(&format!("warning: {warned}")), "{stderr}");
}

const WORKFLOW: [&str; 8] = [
    "cluster",
    "workflow",
    "--remote",
    "r",
    "--image",
    "i",
    "--vault-url",
    "file:///v",
];

/// `cluster workflow` over the host refuses `name` as `args` refuses it: exit 2, the same
/// stderr, holding `needle`, and not a byte of a manifest.
#[track_caller]
fn workflow_refuses_as(c: &Cluster, args: &[&str], needle: &str) {
    let host = c.e.path();
    let (_, checked, code) = c.yidam_in(&host, args);
    assert_eq!(code, 2, "{needle}: {checked}");
    assert!(checked.contains(needle), "{needle}: {checked}");
    let (stdout, stderr, code) = c.yidam_in(&host, &WORKFLOW);
    assert_eq!(code, 2, "{needle}: {stdout}{stderr}");
    assert_eq!(stdout, "", "{needle}");
    assert_eq!(stderr, checked, "{needle}");
}

/// The binding `evidence`, over the locked bundle a pod can install, with its layer read twice
/// under two names and `extra` after both.
fn two_layers(extra: &str) -> String {
    use crate::intersect::BINDING;
    let layer = &BINDING[BINDING.find("[[layers]]").unwrap()..];
    let named = |n: &str| layer.replace("[[layers]]", &format!("[[layers]]\nname = \"{n}\""));
    format!(
        "[subject]\ncorpus = \".\"\n\n{}\n{}\n{extra}",
        named("first"),
        named("second")
    )
}

fn precedence(over: &str, by: &str) -> String {
    format!("[[precedence]]\nover = \"{over}\"\nby = \"{by}\"\nbecause = \"memo/note\"\n")
}

/// Two entries that lead back to where they began.
fn circle() -> String {
    two_layers(&(precedence("first", "second") + &precedence("second", "first")))
}

/// A binding that is wrong on its own is refused before a step is written for it, in the words
/// `intersect check` uses, and the sound binding beside it is not written either (#2770). Its
/// pod would refuse it on every run and stop the chain.
#[test]
fn the_workflow_refuses_a_binding_that_check_refuses_on_its_own() {
    use crate::intersect::BINDING;
    let c = intersect_cluster();
    let host = c.e.path();
    let broken = host.join(".yidam/intersections/broken.toml");
    for (body, needle) in [
        ("[subject\n".to_string(), "does not load"),
        ("[subject]\ncorpus = \".\"\n".to_string(), "names no layer"),
        (
            two_layers("").replace("second", "first"),
            "two layers are named `first`",
        ),
        (
            two_layers("").replace("second", "a:b"),
            "`a:b` is not a layer's name",
        ),
        (
            BINDING.replace("corpus = \".\"", "corpus = \"rules\""),
            "the subject and the layer `rules` are both `rules`",
        ),
        (
            BINDING.replace("[\"exhibit\"]", "[\"filing\"]"),
            "subject class `filing` sits under both",
        ),
        (
            BINDING.replace("properties.claim.filing", "properties.claim.exhibit"),
            "properties are mapped for `claim` on `exhibit`",
        ),
        (circle(), "form a circle"),
        (
            two_layers(&precedence("first", "elsewhere")),
            "by = \"elsewhere\" names no layer of this binding (its layers are `first`, `second`)",
        ),
        (
            two_layers(&precedence("first", "first:norm/claims")),
            "are both in layer `first`",
        ),
        (
            format!("{BINDING}\n[template]\ncorpus = \".\"\nrole = \"evidence\"\n"),
            "has both `[subject]` and `[template]`",
        ),
    ] {
        std::fs::write(&broken, body).unwrap();
        workflow_refuses_as(&c, &["intersect", "check", "broken"], needle);
    }

    // What the file does not show is the pod's to say: a norm its layer may gain is still a step.
    std::fs::write(
        &broken,
        two_layers(&precedence("first", "second:norm/absent")),
    )
    .unwrap();
    let (_, stderr, code) = c.yidam_in(&host, &["intersect", "check", "broken"]);
    assert_eq!(code, 1, "{stderr}");
    let (steps, _, _) = workflow_run(&host);
    let step = "intersect/broken".to_string();
    assert!(steps.iter().any(|(s, _)| *s == step), "{steps:?}");
}

/// A binding over a path dependency is no step, and one that is wrong on its own is refused all
/// the same: the header would tell its author to land a record that no command can build.
#[test]
fn the_workflow_refuses_a_broken_binding_whose_layer_is_a_path() {
    let e = Example::materialize("cloud-inventory");
    let file = e.path().join(".yidam/intersections/controls.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let subject = &text[..text.find("[[layers]]").unwrap()];
    std::fs::write(&file, subject).unwrap();
    let o = crate::common::yidam()
        .current_dir(e.path())
        .args(WORKFLOW)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(2), "{stderr}");
    assert!(o.stdout.is_empty());
    assert!(stderr.contains("controls.toml names no layer"), "{stderr}");
}

/// The pod keeps its own refusal: the workflow may be older than this binary, or than the
/// binding. It is the one `intersect check` gives, before a seat is installed.
#[test]
fn a_step_over_a_binding_that_is_wrong_on_its_own_is_refused_in_the_pod() {
    let c = intersect_cluster_of(|host, _| {
        std::fs::write(host.join(".yidam/intersections/evidence.toml"), circle()).unwrap();
    });
    let (_, checked, code) = c.yidam_in(&c.e.path(), &["intersect", "check", "evidence"]);
    assert_eq!(code, 2, "{checked}");
    let pin = c.pin();
    let vault = c.vault_args();
    let mut args = vec!["cluster", "step", INTERSECT, "--bundle", s(&pin["bundle"])];
    args.extend(vault.iter().map(String::as_str));
    let (stdout, stderr, code) = c.yidam(&args);
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert_eq!(stderr, checked);

    // Nor is a record landed that a pod with an older binary built from it.
    let subject = "compute: intersect evidence — 5 row(s) landed";
    let files = [(crate::intersect::RECORD, "{}\n")];
    let (tip, step) = (
        c.main_tip(),
        c.forge("circle", subject, "yidam intersect", &files),
    );
    let (stdout, stderr, code) = c.land_raw(&step);
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert!(stderr.contains("form a circle"), "{stderr}");
    assert!(stderr.contains("nothing was landed"), "{stderr}");
    assert_eq!(c.main_tip(), tip, "the branch did not move");
}

/// The manifest `cluster workflow` prints over `c`'s host is the golden `name`, byte for byte.
/// Recorded before #2770, so holding a binding to what `check` reads of it changed no manifest.
fn workflow_golden(c: &Cluster, name: &str) {
    let (stdout, stderr, code) = c.yidam_in(&c.e.path(), &WORKFLOW);
    assert_eq!(code, 0, "{stderr}");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/goldens/cluster");
    common::golden::assert(&dir.join(name), &stdout);
}

#[test]
fn the_workflow_over_a_sound_binding_or_collation_is_its_golden() {
    workflow_golden(&intersect_cluster(), "workflow-binding.yml");
    workflow_golden(&collate_cluster(), "workflow-collations.yml");
}

/// The two other reasons a binding is not a step: its dependency is a pinned path, which a pod
/// has no checkout of, or the lock does not name it. The fixture's binding is its only work, so
/// `cluster workflow` refuses, and the refusal says why the binding did not count and what
/// lands its record instead.
#[test]
fn the_workflow_names_a_pinned_path_and_an_unlocked_binding_with_what_to_do_instead() {
    let c = intersect_cluster();
    let host = c.e.path();
    let refusal = |host: &Path| {
        let o = crate::common::yidam()
            .current_dir(host)
            .args([
                "cluster",
                "workflow",
                "--remote",
                "r",
                "--image",
                "i",
                "--vault-url",
                "file:///v",
            ])
            .output()
            .unwrap();
        assert!(
            !o.status.success(),
            "{}",
            String::from_utf8_lossy(&o.stdout)
        );
        String::from_utf8_lossy(&o.stderr).to_string()
    };
    let rev = "0123456789abcdef0123456789abcdef01234567";
    let lock = host.join(".yidam/tonpa/tonpa.lock");
    let mut locked = yidam::deps::load_lock(&lock).unwrap();
    for p in &mut locked.packages {
        p.rev = Some(rev.to_string());
    }
    std::fs::write(&lock, toml::to_string(&locked).unwrap()).unwrap();
    std::fs::write(
        host.join(".yidam/tonpa.toml"),
        format!("[dependencies.rules]\npath = \"../rules\"\nrev = \"{rev}\"\n"),
    )
    .unwrap();
    let stderr = refusal(&host);
    assert!(
        stderr.contains(
            "intersect/evidence is not a step: `rules` is a pinned path dependency, which a \
             pod has no checkout of. Land the record from a checkout with `yidam intersect run \
             evidence --land`, or depend on a fetched bundle."
        ),
        "{stderr}"
    );

    locked.packages.clear();
    std::fs::write(&lock, toml::to_string(&locked).unwrap()).unwrap();
    std::fs::write(
        host.join(".yidam/tonpa.toml"),
        "[dependencies.rules]\nurl = \"http://127.0.0.1:1/rules.yiz\"\n",
    )
    .unwrap();
    let stderr = refusal(&host);
    assert!(
        stderr.contains(
            "intersect/evidence is not a step: `rules` is not locked, so no pod can install \
             it. Run `yidam tonpa install` to lock it."
        ),
        "{stderr}"
    );
}

// ── a collation's record, one pod per seat (#2355) ────────────────────────────

/// The venues `intersect_collate.rs` builds, each a fetched bundle the vault holds.
const VENUES: [&str; 5] = [
    "harbor-2026",
    "ridgeline-2026",
    "tidewater-2026",
    "alpha",
    "beta",
];

/// RFC-0086's world, with every venue a fetched bundle rather than a live path, so a pod can
/// install each, and every collation §7's planted cases name: `reviewing` and `reversed`
/// (order), `twins`, `alpha-alone` and `beta-alone` (shared ids), `twice` (one corpus under
/// two names), and `with-summit` (a seat that cannot be read). The host declares RFC-0079's
/// mapping, so a checkout of what lands is held by `derive check`.
fn collate_cluster() -> Cluster {
    use crate::intersect_collate as ic;
    let tmp = ic::world();
    let host = tmp.path().join("host");
    ic::twins(
        tmp.path(),
        &[("s1", &["r1"]), ("s2", &["r1", "r2", "r3"]), ("s3", &[])],
    );
    ic::collation(
        &host,
        "reversed",
        &[ic::TIDEWATER_SEAT, ic::RIDGELINE_SEAT, ic::HARBOR_SEAT],
    );
    ic::collation(
        &host,
        "twice",
        &[
            &ic::harbor_seat("first", "harbor-2026"),
            &ic::harbor_seat("second", "harbor-2026"),
        ],
    );
    ic::collation(
        &host,
        "with-summit",
        &[
            ic::HARBOR_SEAT,
            ic::RIDGELINE_SEAT,
            ic::TIDEWATER_SEAT,
            ic::SUMMIT_SEAT,
        ],
    );
    let mut config = String::new();
    for (i, venue) in VENUES.iter().enumerate() {
        copy_tree(
            &tmp.path().join(venue).join(".yidam/corpus"),
            &host.join(".yidam/tonpa").join(venue).join("corpus"),
        );
        crate::common::lock_bundle(&host, venue, &format!("c011a7{i}"));
        // Unpacked beside its trees, as `tonpa install` leaves a fetched bundle.
        let dir = host.join(".yidam/tonpa").join(venue);
        yidam::deps::extract_bundle(&std::fs::read(dir.join("bundle.yiz")).unwrap(), &dir).unwrap();
        let _ = write!(
            config,
            "[dependencies.{venue}]\nurl = \"http://127.0.0.1:1/{venue}.yiz\"\n\n"
        );
    }
    config.push_str("[dependencies.summit-2026]\ngithub = \"example/summit-2026\"\ntag = \"v1\"\n");
    std::fs::write(host.join(".yidam/tonpa.toml"), config).unwrap();
    std::fs::write(host.join(".gitignore"), ".yidam/tonpa/*/\n").unwrap();
    std::fs::write(host.join(".yidam/config.toml"), crate::intersect::HELD).unwrap();
    std::fs::write(host.join(".yidam/capabilities.toml"), "").unwrap();
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["config", "user.email", "fixture@yidam.test"],
        vec!["config", "user.name", "Fixture"],
        vec!["add", "-A"],
        vec!["commit", "-qm", "genesis: host"],
    ] {
        git(&host, &args);
    }
    let bundles: Vec<Vec<u8>> = VENUES
        .iter()
        .map(|v| std::fs::read(host.join(".yidam/tonpa").join(v).join("bundle.yiz")).unwrap())
        .collect();
    let c = Cluster::over(Example::adopt(tmp, "host"));
    for bytes in &bundles {
        c.vault_put(bytes);
    }
    c
}

/// A collation that is wrong on its own is refused as a binding is (#2770).
#[test]
fn the_workflow_refuses_a_collation_that_is_wrong_on_its_own() {
    use crate::intersect_collate::{collation, harbor_seat, HARBOR_SEAT};
    let c = collate_cluster();
    let host = c.e.path();
    let check = ["intersect", "check", "broken"];
    for (seats, needle) in [
        (vec![], "names no seat"),
        (
            vec![HARBOR_SEAT.to_string(), harbor_seat("harbor", "alpha")],
            "two seats are named `harbor`",
        ),
        (
            vec![harbor_seat("", "harbor-2026")],
            "a seat's name is not empty",
        ),
        (
            vec![harbor_seat("home", ".")],
            "the seat `home` and the template are both `.`",
        ),
        (
            vec!["[[seats]]\nname = \"bare\"\ncorpus = \"harbor-2026\"\n".to_string()],
            "the seat `bare` binds no class",
        ),
        (
            vec![format!(
                "{HARBOR_SEAT}\n{}",
                precedence("harbor", "elsewhere")
            )],
            "unknown field `precedence`",
        ),
    ] {
        let seats: Vec<&str> = seats.iter().map(String::as_str).collect();
        collation(&host, "broken", &seats);
        workflow_refuses_as(&c, &check, needle);
    }

    // `check` reports a seat whose maps contradict each other and reads the rest (RFC-0086 §5).
    // The pod that collates would refuse that table on every run, so no step is written.
    let torn = HARBOR_SEAT.replace("[\"pc-member\"]", "[\"submission\"]");
    collation(&host, "broken", &[&torn]);
    let why = ".yidam/intersections/broken.toml: subject class `submission` sits under both \
               `paper` and `reviewer`; a subject class has one role class per layer";
    let (stdout, stderr, code) = c.yidam_in(&host, &check);
    assert_eq!(code, 1, "{stderr}");
    assert!(stdout.contains(why), "{stdout}");
    let (stdout, stderr, code) = c.yidam_in(&host, &WORKFLOW);
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert_eq!(stdout, "");
    assert!(
        stderr.contains("the seat `harbor` cannot be read"),
        "{stderr}"
    );
    assert!(stderr.contains(why), "{stderr}");
}

impl Cluster {
    /// `cluster step <step> --seat <seat>` against `bundle`: the seat pod's output.
    fn seat(&self, step: &str, seat: &str, bundle: &str) -> Value {
        let mut args = vec![
            "cluster".to_string(),
            "step".to_string(),
            step.to_string(),
            "--bundle".to_string(),
            bundle.to_string(),
            "--seat".to_string(),
            seat.to_string(),
        ];
        args.extend(self.vault_args());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.record(&args)
    }

    /// `cluster step <step> --columns` over `outputs`, handed as Argo aggregates a fan-out: a
    /// JSON array of each pod's output text, in a file.
    fn collate_raw(&self, step: &str, bundle: &str, outputs: &[Value]) -> (String, String, i32) {
        let file = self.work.path().join("columns.json");
        let texts: Vec<String> = outputs.iter().map(Value::to_string).collect();
        std::fs::write(&file, serde_json::to_string(&texts).unwrap()).unwrap();
        let mut args = vec![
            "cluster".to_string(),
            "step".to_string(),
            step.to_string(),
            "--bundle".to_string(),
            bundle.to_string(),
            "--columns".to_string(),
            format!("@{}", file.display()),
            "--format".to_string(),
            "json".to_string(),
        ];
        args.extend(self.vault_args());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.yidam(&args)
    }

    fn collate(&self, step: &str, bundle: &str, outputs: &[Value]) -> Value {
        let (stdout, stderr, code) = self.collate_raw(step, bundle, outputs);
        assert_eq!(code, 0, "collating {step} failed:\n{stdout}{stderr}");
        serde_json::from_str::<Value>(&stdout).unwrap()["record"].clone()
    }

    /// A column, as the vault holds it.
    fn column(&self, digest: &str) -> Value {
        let path = self
            .work
            .path()
            .join("vault/sha256")
            .join(&digest[..2])
            .join(digest);
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// Each seat's pod output for the collation `name`, in `seats`' order.
    fn seat_pods(&self, name: &str, seats: &[&str], bundle: &str) -> Vec<Value> {
        let step = format!("intersect/{name}");
        seats.iter().map(|s| self.seat(&step, s, bundle)).collect()
    }

    /// Run `name` as the workflow does — a pod per seat, the pod that collates, the lander —
    /// from `bundle`. Returns the landing record.
    fn land_collation(&self, name: &str, seats: &[&str], bundle: &str) -> Value {
        let outputs = self.seat_pods(name, seats, bundle);
        let step = self.collate(&format!("intersect/{name}"), bundle, &outputs);
        assert_eq!(step["outcome"], "ran", "{step}");
        assert_eq!(
            step["receipt"],
            format!(".yidam/runs/intersect/{name}/record.json")
        );
        self.land(&step)
    }
}

const REVIEWING: [&str; 3] = ["harbor", "ridgeline", "tidewater"];

/// The seat pods and the pod that collates build the record `intersect collate --land` builds:
/// the lander puts it on the branch as one `compute:` commit by `yidam intersect`, a checkout
/// of the branch holds every row with `derive check`, and `--land` there commits nothing. The
/// step run without `--columns`, every seat read in its one pod, finds it current.
#[test]
fn a_collation_runs_a_pod_per_seat_and_lands_the_table_a_checkout_lands() {
    let c = collate_cluster();
    let before = c.main_tip();
    let pin = c.pin();
    let outputs = c.seat_pods("reviewing", &REVIEWING, s(&pin["bundle"]));
    for (o, seat) in outputs.iter().zip(REVIEWING) {
        assert_eq!(o["step"], "intersect/reviewing");
        assert_eq!(o["seat"], seat);
        assert_eq!(o["input"], pin["sha"], "{o}");
        assert_eq!(c.column(s(&o["column"]))["seat"]["seat"], seat);
    }
    let step = c.collate("intersect/reviewing", s(&pin["bundle"]), &outputs);
    assert_eq!(step["outcome"], "ran", "{step}");
    assert_eq!(step["verb"], "compute");
    let landed = c.land(&step);
    assert_eq!(landed["target"], "main", "{landed}");
    assert_eq!(out(&c.remote(), &["rev-parse", "main^"]), before);
    assert_eq!(
        out(&c.remote(), &["log", "-1", "--format=%an|%s", "main"]),
        "yidam intersect|compute: intersect collate reviewing — 9 cell(s) landed"
    );
    let tip = c.main_tip();

    c.sync();
    let root = c.e.path();
    let check = c.yidam_in(&root, &["derive", "check", "--format", "json"]);
    assert_eq!(check.2, 0, "{}{}", check.0, check.1);
    let doc: Value = serde_json::from_str(&check.0).unwrap();
    assert_eq!(doc["records"], 9, "{doc:#}");
    let local = c.yidam_in(
        &root,
        &[
            "intersect",
            "collate",
            "reviewing",
            "--land",
            "--format",
            "json",
        ],
    );
    assert_eq!(local.2, 0, "{}{}", local.0, local.1);
    let local: Value = serde_json::from_str(&local.0).unwrap();
    assert_eq!(local["landed"]["commit"], Value::Null, "{local:#}");
    assert_eq!(c.main_tip(), tip);

    let again = c.step("intersect/reviewing", s(&landed["next"]["bundle"]));
    assert_eq!(again["outcome"], "unchanged", "{again}");
}

/// RFC-0086 §7's four planted cases, run through the seat pods. A column names its own seat
/// and nothing of the others, so a seat over one pin and one set of maps is one vault object,
/// whatever collation it sits in and wherever. And each table the pods land is the one
/// `--land` lands from a checkout.
#[test]
fn the_planted_cases_hold_one_pod_per_seat() {
    let c = collate_cluster();
    let pin = c.pin();
    let bundle = s(&pin["bundle"]).to_string();
    let digests = |name: &str, seats: &[&str]| -> Vec<String> {
        c.seat_pods(name, seats, &bundle)
            .iter()
            .map(|o| s(&o["column"]).to_string())
            .collect()
    };

    // 1. Shared ids: each twin's column is the one it gives alone, and the two differ.
    let twins = digests("twins", &["alpha", "beta"]);
    assert_eq!(twins[0], digests("alpha-alone", &["alpha"])[0]);
    assert_eq!(twins[1], digests("beta-alone", &["beta"])[0]);
    assert_ne!(twins[0], twins[1]);

    // 2. One corpus, two names: equal but for the key.
    let twice = digests("twice", &["first", "second"]);
    assert_ne!(twice[0], twice[1]);
    let unkeyed = |digest: &str| {
        let mut v = c.column(digest);
        v["seat"].as_object_mut().unwrap().remove("seat");
        for cell in v["cells"].as_object_mut().unwrap().values_mut() {
            cell.as_object_mut().unwrap().remove("seat");
        }
        for gap in v["gaps"].as_array_mut().unwrap() {
            gap.as_object_mut().unwrap().remove("seat");
        }
        v
    };
    assert_eq!(unkeyed(&twice[0]), unkeyed(&twice[1]));

    // 4. Order: the same columns, whichever seat is listed first.
    let forward = digests("reviewing", &REVIEWING);
    let mut backward = digests("reversed", &["tidewater", "ridgeline", "harbor"]);
    backward.reverse();
    assert_eq!(forward, backward);

    // 3. A seat that cannot be read: the others' columns are as they were, and the table is
    // not landed with it or without its column.
    let summit = c.seat_pods(
        "with-summit",
        &["harbor", "ridgeline", "tidewater", "summit"],
        &bundle,
    );
    let with: Vec<String> = summit.iter().map(|o| s(&o["column"]).to_string()).collect();
    assert_eq!(with[..3], forward[..]);
    assert_eq!(c.column(&with[3])["seat"]["status"], "failed");
    let (_, stderr, code) = c.collate_raw("intersect/with-summit", &bundle, &summit);
    assert_ne!(code, 0);
    assert!(stderr.contains("`summit`"), "{stderr}");
    let (_, stderr, code) = c.collate_raw("intersect/with-summit", &bundle, &summit[..3]);
    assert_ne!(code, 0);
    assert!(
        stderr.contains("the seat `summit` has no column"),
        "{stderr}"
    );
    // A column read at another collation's step is not this one's.
    let (_, stderr, code) = c.collate_raw("intersect/reversed", &bundle, &summit[..3]);
    assert_ne!(code, 0);
    assert!(
        stderr.contains("this step is `intersect/reversed`"),
        "{stderr}"
    );

    // Each table the pods land is the one a checkout lands.
    let mut bundle = bundle;
    for (name, seats) in [
        ("twins", &["alpha", "beta"][..]),
        ("twice", &["first", "second"][..]),
        ("reversed", &["tidewater", "ridgeline", "harbor"][..]),
    ] {
        let landed = c.land_collation(name, seats, &bundle);
        assert!(landed["landed"].is_string(), "{landed}");
        bundle = s(&landed["next"]["bundle"]).to_string();
    }
    c.sync();
    let root = c.e.path();
    for name in ["twins", "twice", "reversed"] {
        let local = c.yidam_in(
            &root,
            &["intersect", "collate", name, "--land", "--format", "json"],
        );
        assert_eq!(local.2, 0, "{name}: {}{}", local.0, local.1);
        let local: Value = serde_json::from_str(&local.0).unwrap();
        assert_eq!(local["landed"]["commit"], Value::Null, "{name}: {local:#}");
    }
}

/// A collation over fetched bundles is a workflow step, with a pod per seat.
#[test]
fn the_workflow_reads_each_seat_of_a_collation_in_its_own_pod() {
    let c = collate_cluster();
    let (stdout, stderr, code) = c.yidam_in(
        &c.e.path(),
        &[
            "cluster",
            "workflow",
            "--image",
            "img",
            "--remote",
            "r",
            "--vault-url",
            "file:///vault",
        ],
    );
    assert_eq!(code, 0, "{stdout}{stderr}");
    assert!(
        stdout.contains("- name: seat-intersect-reviewing"),
        "{stdout}"
    );
    assert!(
        stdout.contains("template: collate-intersect-reviewing"),
        "{stdout}"
    );
    // `with-summit` has a seat no pod can install, so it is named and is not a step.
    assert!(
        stdout.contains("# not a step: intersect/with-summit: `summit-2026` is not locked"),
        "{stdout}"
    );
    assert!(!stdout.contains("seat-intersect-with-summit"), "{stdout}");
    assert!(
        stderr.contains("intersect/with-summit is not a step"),
        "{stderr}"
    );
}
