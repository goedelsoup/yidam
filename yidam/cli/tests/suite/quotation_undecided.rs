//! A baselined `quotation-span-drift` on a machine that cannot read the document (#3354).
//!
//! The check reads the artifact from this machine's vault cache. One committed baseline is
//! therefore read by machines that can decide a drift finding and by machines that cannot, and
//! every test here holds both to the same file. Each states which documents a machine holds.
//!
//! What a machine cannot decide it leaves alone. What it can, it still reports: a drift that
//! was fixed is stale, and a new one fails, whatever else on the node it could not read.

use crate::common::{self, yidam, Run};
use std::path::{Path, PathBuf};

use yidam::vault::{Cache, ContentHash};

const NODE: &str = ".yidam/corpus/provision/item-12.yml";
const BASELINE: &str = ".yidam/lint-baseline.yml";
const STALE: &str = "lint: 0 introduced, 0 expired, 1 stale";

/// The two documents, by catalog entry.
const DOCUMENTS: &[(&str, &str)] = &[
    ("memo", "The veto is in the public interest.\n"),
    ("letter", "The grant is paid in two parts.\n"),
];

/// Two documents, and one quotation that each holds and one that neither does.
const HELD: (&str, &str) = ("memo", "in the public interest");
const DRIFTED: (&str, &str) = ("memo", "in the public good");
const LETTER_HELD: (&str, &str) = ("letter", "paid in two parts");
const LETTER_DRIFTED: (&str, &str) = ("letter", "paid in three parts");

const BOTH: &[&str] = &["memo", "letter"];
const NONE: &[&str] = &[];

struct Corpus {
    dir: tempfile::TempDir,
    root: PathBuf,
}

fn git(root: &Path, args: &[&str]) -> String {
    common::git::out_at(root, args, "@1700000000 +0000")
}

fn commit(root: &Path, message: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn instance(quotations: &[(&str, &str)]) -> String {
    let anchors: String = quotations
        .iter()
        .map(|(of, span)| format!("    - of: {of}\n      span: {span}\n"))
        .collect();
    let properties = match anchors.is_empty() {
        true => String::new(),
        false => format!("properties:\n  anchors:\n{anchors}"),
    };
    format!(
        "class: provision\nlabel: Item 12\ndescription: The item vetoed.\n{properties}links:\n  \
         - target: ../provision.ont.yml\n    relationship: instance-of\n"
    )
}

impl Corpus {
    fn quoting(quotations: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        write(
            &root.join(".yidam/corpus/provision.ont.yml"),
            "class: provision\nlabel: Provision\ndescription: An item of the bill.\nproperties:\n  \
             - name: anchors\n    type: quotation\n    description: Words of the documents.\n",
        );
        for (name, text) in DOCUMENTS {
            let hash = ContentHash::of_bytes(text.as_bytes());
            write(
                &root.join(format!(".yidam/catalog/{name}.md")),
                &format!(
                    "---\nname: {name}\ndescription: The {name}.\ntype: document\nobtained: true\n\
                     artifacts:\n  - sha256: {}\n    media_type: text/plain\n---\n\n# The {name}\n",
                    hash.as_str()
                ),
            );
        }
        write(&root.join(NODE), &instance(quotations));
        common::git::init(&root, "fixture@yidam.test", "Fixture");
        commit(&root, "genesis: a corpus");
        Self { dir, root }
    }

    /// Replace the node's quotations, and commit.
    fn requote(&self, quotations: &[(&str, &str)]) {
        write(&self.root.join(NODE), &instance(quotations));
        commit(&self.root, "revise: the quotations");
    }

    /// The binary on a machine whose vault cache holds `documents`.
    fn on(&self, documents: &[&str], args: &[&str]) -> Run {
        let at = self
            .dir
            .path()
            .join(format!("cache-{}", documents.join("-")));
        let cache = Cache::at(&at);
        for (_, text) in DOCUMENTS.iter().filter(|(n, _)| documents.contains(n)) {
            write(
                &cache.path_of(&ContentHash::of_bytes(text.as_bytes())),
                text,
            );
        }
        Run::of(
            yidam()
                .current_dir(&self.root)
                .args(args)
                .env("YIDAM_CACHE_DIR", at)
                .env("GIT_AUTHOR_DATE", "@1700000000 +0000")
                .env("GIT_COMMITTER_DATE", "@1700000000 +0000"),
        )
    }

    /// Bless with both documents at hand, and commit.
    fn bless(&self) {
        self.on(BOTH, &["lint", "--bless"]).ok();
        commit(&self.root, "fix: accept what is there");
    }

    fn baseline(&self) -> String {
        std::fs::read_to_string(self.root.join(BASELINE)).unwrap()
    }

    /// The words each drift entry of the baseline quotes.
    fn entries(&self) -> Vec<String> {
        let file: yidam_core::yaml::Value = yidam_core::yaml::from_str(&self.baseline()).unwrap();
        let Some(entries) = file["violations"].get("quotation-span-drift") else {
            return Vec::new();
        };
        let entries = entries.as_sequence().unwrap().iter();
        entries
            .map(|e| e["detail"].as_str().unwrap().split('"').nth(1).unwrap())
            .map(str::to_string)
            .collect()
    }
}

/// **The issue's table**, with a full cache and with an empty one.
#[test]
fn an_empty_cache_neither_fails_a_baselined_drift_nor_blesses_it_away() {
    let c = Corpus::quoting(&[DRIFTED]);
    c.bless();
    let noted = c
        .baseline()
        .replace("  - node:", "  - note: waiting on the archive\n    node:");
    write(&c.root.join(BASELINE), &noted);
    c.on(BOTH, &["lint", "--bless"]).ok();
    let blessed = c.baseline();
    assert!(
        blessed.contains("note: waiting on the archive"),
        "{blessed}"
    );
    assert!(blessed.contains("since:"), "{blessed}");

    c.on(BOTH, &["lint"]).ok();
    let empty = c.on(NONE, &["lint"]);
    empty.ok();
    assert!(
        empty.stdout.contains("[quotation-unchecked]"),
        "{}",
        empty.said()
    );
    assert!(
        empty
            .stdout
            .contains("1 baseline entry(ies) kept, not compared"),
        "a gate that is green over an entry it did not compare says so: {}",
        empty.said()
    );

    let said = c.on(NONE, &["lint", "--bless"]).ok().stdout.clone();
    assert!(said.contains("1 of them kept"), "{said}");
    assert_eq!(c.baseline(), blessed, "since, note and words as they were");
    c.on(BOTH, &["lint"]).ok();
}

/// Every rendering reads one gate.
#[test]
fn every_format_agrees_that_an_undecided_entry_is_not_stale() {
    let c = Corpus::quoting(&[DRIFTED]);
    c.bless();
    let json = c.on(NONE, &["lint", "--format", "json"]).ok().json();
    assert_eq!(json["gate"]["passed"], true, "{json:#}");
    assert_eq!(
        json["gate"]["stale_baseline_entries"],
        serde_json::json!([])
    );
    let github = c.on(NONE, &["lint", "--format", "github"]);
    assert!(!github.ok().stdout.contains("::error"), "{}", github.said());
}

/// Holds on every machine that has the bytes, and must go on holding.
#[test]
fn with_the_bytes_a_fixed_drift_is_stale_and_a_new_one_fails() {
    let c = Corpus::quoting(&[DRIFTED]);
    c.bless();
    c.requote(&[HELD]);
    let fixed = c.on(BOTH, &["lint"]);
    assert!(fixed.refuted().said().contains(STALE), "{}", fixed.said());
    c.on(BOTH, &["lint", "--bless"]).ok();
    assert!(c.entries().is_empty(), "{}", c.baseline());

    c.requote(&[DRIFTED]);
    let new = c.on(BOTH, &["lint"]);
    assert!(
        new.refuted().said().contains("1 introduced"),
        "{}",
        new.said()
    );
}

/// The entry is about words the node no longer quotes, which takes no bytes to see. So it is
/// stale on every machine, also where the node still quotes the same document elsewhere.
#[test]
fn a_removed_quotation_does_not_keep_its_entry() {
    for left in [&[][..], &[HELD], &[LETTER_HELD]] {
        for held in [BOTH, NONE] {
            let c = Corpus::quoting(&[&[DRIFTED], left].concat());
            c.bless();
            c.requote(left);
            let r = c.on(held, &["lint"]);
            assert!(
                r.refuted().said().contains(STALE),
                "{left:?} {held:?}: {}",
                r.said()
            );
            c.on(held, &["lint", "--bless"]).ok();
            assert!(
                c.entries().is_empty(),
                "{left:?} {held:?}: {}",
                c.baseline()
            );
        }
    }
}

/// One node, one document here and one not. The entry of the quotation that could not be
/// checked is no other finding's to take.
#[test]
fn a_new_drift_beside_an_undecided_one_still_fails() {
    let c = Corpus::quoting(&[HELD, LETTER_DRIFTED]);
    c.bless();
    c.requote(&[DRIFTED, LETTER_DRIFTED]);
    for held in [BOTH, &["memo"]] {
        let r = c.on(held, &["lint"]);
        let said = r.refuted().said();
        assert!(
            said.contains("1 introduced, 0 expired, 0 stale"),
            "{held:?}: {said}"
        );
    }
    // Accepting it where the letter is missing keeps the letter's entry.
    c.on(&["memo"], &["lint", "--bless"]).ok();
    let mut entries = c.entries();
    entries.sort();
    assert_eq!(entries, [DRIFTED.1, LETTER_DRIFTED.1]);
    c.on(BOTH, &["lint"]).ok();
}

/// The other half: the undecided quotation does not hold an entry that is about its neighbour.
#[test]
fn a_fixed_drift_beside_an_undecided_quotation_is_stale() {
    for beside in [LETTER_HELD, LETTER_DRIFTED] {
        let c = Corpus::quoting(&[DRIFTED, beside]);
        c.bless();
        let before = c.entries().len();
        c.requote(&[HELD, beside]);
        for held in [BOTH, &["memo"]] {
            let r = c.on(held, &["lint"]);
            assert!(r.refuted().said().contains(STALE), "{held:?}: {}", r.said());
        }
        c.on(&["memo"], &["lint", "--bless"]).ok();
        assert_eq!(c.entries().len(), before - 1, "{}", c.baseline());
        c.on(BOTH, &["lint"]).ok();
    }
}

/// Two branches that each bless, merged on a machine with no cache.
#[test]
fn a_merge_resolved_without_the_bytes_keeps_both_sides_entries() {
    let c = Corpus::quoting(&[]);
    let root = &c.root;
    for (branch, name, quoted) in [("a", "aaa", DRIFTED), ("b", "bbb", LETTER_DRIFTED)] {
        git(root, &["switch", "-q", "-c", branch, "main"]);
        write(
            &root.join(format!(".yidam/corpus/provision/{name}.yml")),
            &instance(&[quoted]),
        );
        commit(root, "establish: a node");
        c.bless();
    }
    let merge = common::git::raw_at(root, &["merge", "a"], "@1700000000 +0000");
    assert!(!merge.status.success(), "the merge has to conflict");
    c.on(NONE, &["lint", "--resolve"]).ok();
    assert_eq!(
        c.entries(),
        [DRIFTED.1, LETTER_DRIFTED.1],
        "{}",
        c.baseline()
    );
    c.on(BOTH, &["lint"]).ok();
}

/// A question about a finding that this machine could not decide stands. It is retired where
/// the bytes say that the finding is gone, and where the quotation is.
#[test]
fn propose_retires_no_question_it_could_not_decide() {
    let c = Corpus::quoting(&[DRIFTED]);
    let head = git(&c.root, &["rev-parse", "--short", "HEAD"]);
    c.on(BOTH, &["propose"]).ok();
    git(
        &c.root,
        &["merge", "-q", "--ff-only", &format!("propose/{head}")],
    );
    let asked = std::fs::read_to_string(c.root.join(NODE)).unwrap();
    assert!(asked.contains("quotation-span-drift"), "{asked}");

    let drafts = |held: &[&str]| -> Vec<String> {
        let report = c
            .on(held, &["propose", "--dry-run", "--format", "json"])
            .ok()
            .json();
        let rows = report["proposals"].as_array().unwrap().iter();
        rows.map(|p| p["verb"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(drafts(BOTH).is_empty(), "the finding still fails");
    assert!(drafts(NONE).is_empty(), "nothing here says that it is gone");

    let node = |from: &str, to: &str| {
        let text = std::fs::read_to_string(c.root.join(NODE)).unwrap();
        // The record quotes the span as well, and it stays as it was.
        let changed = text.replacen(from, to, 1);
        assert_ne!(changed, text);
        write(&c.root.join(NODE), &changed);
        commit(&c.root, "revise: the quotation");
    };
    node(
        &format!("span: {}", DRIFTED.1),
        &format!("span: {}", HELD.1),
    );
    assert_eq!(drafts(BOTH), ["close"]);
    assert_eq!(
        drafts(NONE),
        ["close"],
        "its words are no longer quoted here"
    );
}

/// Once a node carries a question about one quotation, the next finding of the check waits, on
/// a machine that can decide the first and on one that cannot.
#[test]
fn propose_asks_no_second_question_beside_an_undecided_one() {
    let c = Corpus::quoting(&[LETTER_DRIFTED]);
    let head = git(&c.root, &["rev-parse", "--short", "HEAD"]);
    c.on(BOTH, &["propose"]).ok();
    git(
        &c.root,
        &["merge", "-q", "--ff-only", &format!("propose/{head}")],
    );
    let text = std::fs::read_to_string(c.root.join(NODE)).unwrap();
    let both = text.replacen(
        "  anchors:\n",
        &format!(
            "  anchors:\n    - of: {}\n      span: {}\n",
            DRIFTED.0, DRIFTED.1
        ),
        1,
    );
    assert_ne!(both, text);
    write(&c.root.join(NODE), &both);
    commit(&c.root, "revise: one quotation more");
    for held in [BOTH, &["memo"]] {
        let report = c
            .on(held, &["propose", "--dry-run", "--format", "json"])
            .ok()
            .json();
        assert_eq!(report["proposals"], serde_json::json!([]), "{held:?}");
    }
}

/// `yidam rename` respells the quotation and leaves the baseline's words, which name the
/// document as it was.
#[test]
fn an_entry_outlives_the_rename_of_its_document() {
    let c = Corpus::quoting(&[DRIFTED]);
    c.bless();
    c.on(NONE, &["rename", "catalog/memo", "minutes"]).ok();
    let node = std::fs::read_to_string(c.root.join(NODE)).unwrap();
    assert!(node.contains("of: minutes"), "{node}");
    for held in [BOTH, NONE] {
        c.on(held, &["lint"]).ok();
    }
}
