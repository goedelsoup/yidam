//! A corpus an older release wrote still loads, and nothing it was told goes unsaid (#2600).
//!
//! Every other fixture is rewritten when the format moves, so it shows the current format. Each
//! directory `tests/fixtures/corpus-from-v<release>/` is the other kind: a small corpus with
//! nodes, edges, a lint baseline, finding records and receipts, written by a released binary and
//! never rewritten. `recipe.sh` in it is how it was written, and `provenance.toml` says by which
//! release. This test runs no old binary. It reads what one left behind.
//!
//! ## What is asserted is a floor
//!
//! `findings.json` holds what that release's `lint` and `graph-check` said: a check id, a node
//! and a severity. This build must still report every such pair, at that severity or a higher
//! one. Equality would be wrong. A minor release may add a check or raise a severity
//! (RFC-0099, D3 and D11), so a finding this build adds passes.
//!
//! What the release wrote beside the nodes is held the same way. An entry its baseline forgave
//! is still forgiven, a finding record is still read as one, and a receipt still answers for
//! the step it names.
//!
//! ## When this fails
//!
//! A finding that stopped, or fell, is one an upgrade would silently drop from somebody's gate.
//! If the check was removed on purpose, it is excused in [`removed_checks`] and nowhere else.
//! Do not regenerate the fixture to make this pass: the release's own binary writes the same
//! bytes again.
//!
//! ## Adding one
//!
//! `VERSIONING.md`'s release process says when, and `recipe.sh` says how. The directory is
//! found by its name, so nothing here changes.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::common::{journey::Journey, journey::Scratch, repo_root};

const FIXTURES: &str = "yidam/cli/tests/fixtures";
const PREFIX: &str = "corpus-from-";

/// `(command, check id, node)`: what makes a finding the same finding in two releases.
type Key = (String, String, String);

/// Findings by [`Key`], each at the highest severity it was reported at.
type Findings = BTreeMap<Key, String>;

/// **The one place a recorded check id is excused**, because the check was removed.
///
/// Empty, so nothing is excused. The ledger of removed surface names (RFC-0099, D2, #2589) is
/// to supply this set, and a check it does not list still has to report. Do not write ids here
/// by hand: a list kept beside the test could excuse a check that was only broken.
fn removed_checks() -> BTreeSet<String> {
    BTreeSet::new()
}

/// One kept corpus: its directory's name, and what its two records say.
struct Kept {
    name: String,
    provenance: toml::Value,
    recorded: Vec<Value>,
}

impl Kept {
    fn path(&self) -> PathBuf {
        repo_root().join(FIXTURES).join(&self.name)
    }

    fn provenance(&self, key: &str) -> &str {
        self.provenance[key]
            .as_str()
            .unwrap_or_else(|| panic!("{}/provenance.toml records `{key}`", self.name))
    }

    /// A journey over a clone of the corpus, checked to be the one `provenance.toml` names.
    ///
    /// The bundle carries `main` and no `HEAD`, so the branch is spelled.
    fn open(&self) -> Journey {
        let mut j = Journey::over(Scratch::empty(), &format!("{FIXTURES}/{}", self.name));
        let bundle = self.path().join("corpus.bundle").display().to_string();
        j.git(&["clone", "-q", "-b", "main", &bundle, "."]);
        let head = j.git(&["rev-parse", "HEAD"]).stdout.trim().to_string();
        let recorded = self.provenance("head");
        j.expect(
            head == recorded,
            &format!("corpus.bundle's main is {head}, and provenance.toml records {recorded}"),
        );
        j
    }
}

/// Every kept corpus, by directory name.
fn kept() -> Vec<Kept> {
    let mut names: Vec<String> = std::fs::read_dir(repo_root().join(FIXTURES))
        .expect("tests/fixtures")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(PREFIX))
        .collect();
    names.sort();
    assert!(!names.is_empty(), "no {FIXTURES}/{PREFIX}* is in the tree");
    names
        .into_iter()
        .map(|name| {
            let read = |file: &str| {
                std::fs::read_to_string(repo_root().join(FIXTURES).join(&name).join(file))
                    .unwrap_or_else(|e| panic!("reading {name}/{file}: {e}"))
            };
            let provenance: toml::Value = toml::from_str(&read("provenance.toml")).unwrap();
            let said: Value = serde_json::from_str(&read("findings.json")).unwrap();
            let release = provenance["tag"].as_str().unwrap();
            assert_eq!(said["release"], release, "{name}: two releases recorded");
            assert_eq!(
                release.strip_prefix("cli/"),
                name.strip_prefix(PREFIX),
                "{name} is not named for the release that wrote it"
            );
            Kept {
                recorded: said["findings"].as_array().unwrap().clone(),
                provenance,
                name,
            }
        })
        .collect()
}

fn rank(severity: &str) -> usize {
    ["info", "warn", "error"]
        .iter()
        .position(|s| *s == severity)
        .unwrap_or_else(|| panic!("`{severity}` is not a severity this test can place"))
}

/// Add a finding, keeping the higher severity where its key is already there.
fn add(into: &mut Findings, key: Key, severity: &str) {
    let held = into.entry(key).or_insert_with(|| severity.to_string());
    if rank(severity) > rank(held) {
        *held = severity.to_string();
    }
}

fn text(row: &Value, field: &str) -> String {
    row[field]
        .as_str()
        .unwrap_or_else(|| panic!("no `{field}` in {row}"))
        .to_string()
}

/// What a `lint` report and a `graph-check` report say, in `findings.json`'s terms.
///
/// `graph-check` names nodes and gives neither a check id nor a severity. Every node it names
/// fails the gate, so each is one `error` from a check of the command's own name.
fn reported(lint: &Value, graph: &Value) -> Findings {
    let mut all = Findings::new();
    for check in lint["checks"].as_array().expect("lint's `checks`") {
        for v in check["violations"].as_array().expect("`violations`") {
            let key = ("lint".to_string(), text(check, "id"), text(v, "node"));
            add(&mut all, key, &text(v, "severity"));
        }
    }
    let nodes = graph["nodes_with_issues"].as_array();
    for n in nodes.expect("graph-check's `nodes_with_issues`") {
        let command = "graph-check".to_string();
        add(
            &mut all,
            (command.clone(), command, text(n, "node")),
            "error",
        );
    }
    all
}

fn recorded(rows: &[Value]) -> Findings {
    let mut all = Findings::new();
    for r in rows {
        let key = (text(r, "command"), text(r, "check"), text(r, "node"));
        add(&mut all, key, &text(r, "severity"));
    }
    all
}

/// Each recorded finding this build no longer makes, or makes at a lower severity.
fn below_floor(floor: &Findings, now: &Findings, removed: &BTreeSet<String>) -> Vec<String> {
    floor
        .iter()
        .filter(|((_, check, _), _)| !removed.contains(check))
        .filter_map(|(key, was)| {
            let (command, check, node) = key;
            match now.get(key) {
                None => Some(format!(
                    "{command} [{check}] {node}: was {was}, not reported"
                )),
                Some(is) if rank(is) < rank(was) => {
                    Some(format!("{command} [{check}] {node}: was {was}, now {is}"))
                }
                Some(_) => None,
            }
        })
        .collect()
}

#[test]
fn journey_smoke_a_corpus_an_older_release_wrote_keeps_every_finding() {
    for corpus in kept() {
        let mut j = corpus.open();
        let release = corpus.provenance("tag").to_string();

        // Whatever these exit with: the corpus holds a finding no baseline forgives.
        let lint = j.yidam(&["lint", "--format", "json"]).json();
        let graph = j.yidam(&["graph-check", "--format", "json"]).json();
        let now = reported(&lint, &graph);
        let lost = below_floor(&recorded(&corpus.recorded), &now, &removed_checks());
        j.expect(
            lost.is_empty(),
            &format!(
                "{} finding(s) {release} made of this corpus are lost or lowered:\n  {}",
                lost.len(),
                lost.join("\n  ")
            ),
        );

        // The baseline that release wrote still forgives what it forgave.
        let introduced: Vec<&Value> = corpus
            .recorded
            .iter()
            .filter(|r| r["in_baseline"] == true)
            .filter(|r| !removed_checks().contains(&text(r, "check")))
            .filter(|r| {
                !lint["checks"].as_array().unwrap().iter().any(|c| {
                    c["id"] == r["check"]
                        && c["violations"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .any(|v| v["node"] == r["node"] && v["in_baseline"] == true)
                })
            })
            .collect();
        j.expect(
            introduced.is_empty(),
            &format!("{release}'s baseline no longer holds {introduced:?}"),
        );

        // Its finding records are still read. It recorded each error its baseline did not
        // forgive, and those still gate, so a build that could not read a record would draft an
        // `open:` for the same question again. A finding that gates only now is not one of them.
        let recorded_on_node: Vec<&Value> = corpus
            .recorded
            .iter()
            .filter(|r| r["command"] == "lint" && r["severity"] == "error")
            .filter(|r| r["in_baseline"] == false)
            .filter(|r| !removed_checks().contains(&text(r, "check")))
            .collect();
        let drafts = j.ok(&["propose", "--dry-run", "--format", "json"]).json();
        let again: Vec<&Value> = drafts["proposals"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| {
                recorded_on_node
                    .iter()
                    .any(|r| r["check"] == p["check"] && r["node"] == p["node"])
            })
            .collect();
        j.expect(
            again.is_empty(),
            &format!("{release}'s finding record is not read as one: {again:?}"),
        );

        // Its receipts still answer for their steps. A later receipt format may call them stale
        // and say so (#991). None may take a step that ran for one that never did, or read an
        // input state that has not moved as one that has. A step waiting on a stale one is
        // `unknown`, and the one it waits on is judged here.
        let args = [
            "run",
            "disclosure-envelope",
            "--dry-run",
            "--format",
            "json",
        ];
        let plan = j.ok(&args).json();
        let steps = plan["steps"].as_array().unwrap();
        let unread: Vec<&Value> = steps
            .iter()
            .filter(|s| s["freshness"] == "stale")
            .filter(|s| !text(s, "because").contains("receipt format"))
            .collect();
        j.expect(
            steps.len() == 2 && unread.is_empty(),
            &format!("{release}'s receipts are not read: {unread:?}"),
        );
    }
}

/// A corpus that held nothing would pass the test above, so what each one holds is checked too.
#[test]
fn journey_smoke_a_kept_corpus_holds_something_to_keep() {
    for corpus in kept() {
        let mut j = corpus.open();
        let files = j.git(&["ls-files"]).stdout;
        let under = |dir: &str| files.lines().filter(|f| f.starts_with(dir)).count();
        j.expect(under(".yidam/corpus/") > 5, "it holds nodes");
        j.expect(under(".yidam/runs/") > 0, "it holds a receipt");
        j.expect(
            under(".yidam/lint-baseline.yml") == 1,
            "it holds a baseline",
        );
        j.git(&["grep", "-q", "-e", "opened_at:", "--", ".yidam/corpus"]);

        // The pin is the one that release writes. cli/v0.36.0 was the last to share its commit
        // with a template tag and to write the field (#2593), so a later corpus that has one
        // was kept by a recipe that wrote the wrong form.
        let pin: toml::Value =
            toml::from_str(&j.git(&["show", "HEAD:.yidam.toml"]).stdout).expect("the pin is TOML");
        let release = corpus.provenance("tag");
        let template = pin["yidam"].get("template").and_then(|t| t.as_str());
        j.expect(
            template == (release == "cli/v0.36.0").then_some("v0.26.0"),
            &format!("{release}'s pin has the `template` it wrote, or none: {template:?}"),
        );
        j.expect(
            pin["yidam"]["release"].as_str() == Some(release),
            "the pin names the release that wrote it",
        );

        let has = |f: &dyn Fn(&Value) -> bool| corpus.recorded.iter().any(f);
        for severity in ["error", "warn"] {
            j.expect(
                has(&|r| r["command"] == "lint" && r["severity"] == severity),
                &format!("findings.json records a `lint` finding at {severity}"),
            );
        }
        j.expect(
            has(&|r| r["in_baseline"] == true)
                && has(&|r| r["severity"] == "error" && r["in_baseline"] == false),
            "findings.json records an error the baseline forgives, and one it does not",
        );
        j.expect(
            has(&|r| r["command"] == "graph-check"),
            "findings.json records a `graph-check` finding",
        );
    }
}

/// The corpus's `.yidam.toml` with its `release` replaced, or no file at all.
fn repin(root: &Path, written: &str, release: Option<&str>) {
    let path = root.join(".yidam.toml");
    let Some(release) = release else {
        std::fs::remove_file(path).unwrap();
        return;
    };
    let line = written
        .lines()
        .find(|l| l.starts_with("release "))
        .expect("the kept pin records a release");
    let text = written.replace(line, &format!("release   = \"{release}\""));
    std::fs::write(path, text).unwrap();
}

/// The other way round (#2592, RFC-0099 D5): this build stands in for the older binary, and the
/// corpus is moved one release ahead of it with a key this build does not know.
#[test]
fn journey_smoke_a_corpus_a_later_release_wrote_names_the_release_to_install() {
    const KEY: &str = "a_later_key = 1\n";
    let version = env!("CARGO_PKG_VERSION");
    let mut parts = version.split(['.', '-']).map(|n| n.parse::<u64>().unwrap());
    let (major, minor) = (parts.next().unwrap(), parts.next().unwrap());
    let ahead = format!("cli/v{major}.{}.0", minor + 1);
    let line = format!(
        "Error: this corpus is pinned to {ahead}, newer than this binary (yidam {version}), \
         which may be why it is refused: install {ahead}"
    );
    // As strings, `cli/v0.9.0` is later than any `cli/v0.3x`. As releases it is older.
    let same = format!("cli/v{version}");
    let plain = [None, Some("unreleased"), Some(&*same), Some("cli/v0.9.0")];

    let role = format!("{KEY}[norms]\nclass = \"norm\"\nselects = \"selects\"\n");
    let files: [(&str, &str, &[&str]); 3] = [
        (".yidam/config.toml", KEY, &["lint"]),
        (".yidam/tonpa.toml", KEY, &["lint"]),
        (
            ".yidam/roles/later/role.toml",
            &role,
            &["intersect", "check"],
        ),
    ];
    for corpus in kept() {
        for (file, body, command) in files {
            let mut j = corpus.open();
            let root = j.root();
            let written = std::fs::read_to_string(root.join(".yidam.toml")).unwrap();
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();

            repin(&root, &written, Some(&ahead));
            let refused = j.yidam(command);
            let said = refused.stderr.clone();
            j.expect(refused.code == 2, &format!("{file}: exit 2: {said}"));
            j.expect(
                said.lines().next() == Some(&line),
                &format!("{file}: the first line is `{line}`: {said}"),
            );
            j.expect(
                said.contains("unknown field `a_later_key`")
                    && said.replace('\\', "/").contains(file),
                &format!("{file}: the key and the file follow it: {said}"),
            );
            let doctor = ["doctor", "--only", "release", "--format", "json"];
            let row = j.ok(&doctor).json()["checks"][0].clone();
            j.expect(
                row["verdict"] == "warn" && text(&row, "detail").contains(&ahead),
                &format!("doctor's `release` row says so too: {row}"),
            );

            // Every other pin gets the error as it was: the same bytes, with no such line.
            let mut without: Option<String> = None;
            for release in plain {
                repin(&root, &written, release);
                let refused = j.yidam(command);
                let said = refused.stderr.clone();
                j.expect(refused.code == 2, &format!("{release:?}: exit 2: {said}"));
                j.expect(
                    said.contains("a_later_key") && !said.contains("is pinned to"),
                    &format!("{file} under {release:?} keeps the plain error: {said}"),
                );
                let first = without.get_or_insert_with(|| said.clone()).clone();
                j.expect(
                    first == said,
                    &format!("{release:?} reads as no pin does: {said}"),
                );
            }
        }
    }
}

#[test]
fn the_floor_holds_what_was_said_and_passes_what_is_new() {
    let of = |rows: &[(&str, &str)]| -> Findings {
        rows.iter()
            .map(|(check, severity)| {
                let key = ("lint".into(), (*check).into(), "a.yml".into());
                (key, (*severity).to_string())
            })
            .collect()
    };
    let floor = of(&[("dangling-edge", "error"), ("orphan-in", "info")]);
    let none = BTreeSet::new();

    assert!(below_floor(&floor, &floor, &none).is_empty(), "the same");
    let more = of(&[
        ("dangling-edge", "error"),
        ("orphan-in", "warn"),
        ("a-new-check", "error"),
    ]);
    assert!(
        below_floor(&floor, &more, &none).is_empty(),
        "raised, and new"
    );

    let lowered = of(&[("dangling-edge", "warn"), ("orphan-in", "info")]);
    assert_eq!(
        below_floor(&floor, &lowered, &none),
        ["lint [dangling-edge] a.yml: was error, now warn"]
    );
    let gone = of(&[("orphan-in", "info")]);
    assert_eq!(
        below_floor(&floor, &gone, &none),
        ["lint [dangling-edge] a.yml: was error, not reported"]
    );
    let excused = BTreeSet::from(["dangling-edge".to_string()]);
    assert!(below_floor(&floor, &gone, &excused).is_empty(), "excused");
}
