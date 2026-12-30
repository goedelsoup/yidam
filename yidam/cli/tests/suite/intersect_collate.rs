//! `yidam intersect collate`, end to end (RFC-0086 Phase 4, #2353).
//!
//! One role, `submission`, is kept by the host. Three venue corpora fill it in three
//! vocabularies, each a live path dependency beside the host: `harbor-2026` writes the
//! relationship the role's way round, `ridgeline-2026` writes it reversed and splits a paper
//! into two classes, and `tidewater-2026` keeps no reviewers at all. A collation reads the role
//! against all three and prints one table.
//!
//! The tests hold the binary to RFC-0086 §7: a column is what its seat gives alone, whatever
//! the other seats are, whether they could be read, and in whatever order they are listed.
//! Each planted case has a control, so a test that cannot fail is noticed.

use crate::common::{run, Run};
use crate::intersect::write;
use serde_json::Value;
use std::fmt::Write as _;
use std::path::Path;

const ROLE: &str = r#"description = "A submission to a reviewed venue, and who reviewed it."

[norms]
class = "standard"
selects = "selects"
judges = "judges"
reads = "reads"

[classes.paper]
description = "Something submitted for review."
[classes.paper.properties]
decision = { type = "string", description = "What the venue decided." }

[classes.reviewer]
description = "Whoever wrote a review of a paper."

[relationships.reviewed_by]
from = "paper"
to = "reviewer"
description = "The reviewer reviewed the paper."
"#;

/// Says `satisfied` of a paper with a decision and `violated` of one without.
const RECORDED: &str = r#"package norm

import rego.v1

decided(t) if {
	some n in input.nodes
	n.id == t
	n.properties.decision
}

satisfied contains t if {
	some t in input.selected
	decided(t)
}

violated contains t if {
	some t in input.selected
	not decided(t)
}
"#;

/// A norm node of the host's.
fn standard(host: &Path, name: &str, selects: &str, judges: Option<&str>) {
    let judged = judges
        .map(|j| format!("  judges: {j}\n"))
        .unwrap_or_default();
    write(
        host,
        &format!(".yidam/corpus/standard/{name}.yml"),
        &format!(
            "class: standard\nlabel: {name}\ndescription: {name}\nproperties:\n  selects: '{selects}'\n{judged}"
        ),
    );
}

/// The norm `name` lists `list` as what its rule reads of a node it selects.
fn reads(host: &Path, name: &str, list: &str) {
    let path = host.join(format!(".yidam/corpus/standard/{name}.yml"));
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}  reads: {list}\n")).unwrap();
}

/// The host: the `submission` role, its three norms, and the venues it depends on.
fn host(host: &Path) {
    write(
        host,
        ".yidam/corpus/standard.ont.yml",
        "class: standard\nlabel: Standard\ndescription: A standard.\nproperties:\n  - name: selects\n    type: string\n    required: true\n  - name: judges\n    type: string\nedge_policy: exhaustive\n",
    );
    standard(host, "under-reviewed", "paper[#reviewed_by<3]", None);
    standard(host, "decision-recorded", "paper", Some("recorded.rego"));
    standard(host, "accepted", r#"paper[decision = "accept"]"#, None);
    write(host, ".yidam/roles/submission/role.toml", ROLE);
    write(host, ".yidam/roles/submission/recorded.rego", RECORDED);
    write(
        host,
        ".yidam/tonpa.toml",
        "[dependencies.harbor-2026]\npath = \"../harbor-2026\"\n\n\
         [dependencies.ridgeline-2026]\npath = \"../ridgeline-2026\"\n\n\
         [dependencies.tidewater-2026]\npath = \"../tidewater-2026\"\n\n\
         [dependencies.alpha]\npath = \"../alpha\"\n\n\
         [dependencies.beta]\npath = \"../beta\"\n",
    );
}

/// A venue that writes `reviewed-by` from the paper, as the role does. `links` gives each
/// submission's reviewers.
pub(crate) fn harbor_like(dir: &Path, links: &[(&str, &[&str])]) {
    write(
        dir,
        ".yidam/corpus/submission.ont.yml",
        "class: submission\nlabel: Submission\ndescription: A submission.\nproperties:\n  - name: outcome\n    type: string\nedges:\n  - relationship: reviewed-by\n    target: pc-member\n    direction: out\nedge_policy: exhaustive\n",
    );
    write(
        dir,
        ".yidam/corpus/pc-member.ont.yml",
        "class: pc-member\nlabel: PC member\ndescription: A reviewer.\nedges:\n  - relationship: reviewed-by\n    target: submission\n    direction: in\nedge_policy: exhaustive\n",
    );
    for r in ["r1", "r2", "r3"] {
        write(
            dir,
            &format!(".yidam/corpus/pc-member/{r}.yml"),
            &format!("class: pc-member\nlabel: {r}\ndescription: {r}.\n"),
        );
    }
    for (i, (id, reviewers)) in links.iter().enumerate() {
        let outcome = match i {
            0 => "properties:\n  outcome: accept\n",
            1 => "properties:\n  outcome: reject\n",
            _ => "",
        };
        let mut body = format!("class: submission\nlabel: {id}\ndescription: {id}.\n{outcome}");
        if !reviewers.is_empty() {
            body.push_str("links:\n");
            for r in *reviewers {
                let _ = write!(
                    body,
                    "  - target: ../pc-member/{r}.yml\n    relationship: reviewed-by\n"
                );
            }
        }
        write(dir, &format!(".yidam/corpus/submission/{id}.yml"), &body);
    }
}

/// Three submissions: one with three reviewers, one with one, one with none and no outcome.
pub(crate) const HARBOR: &[(&str, &[&str])] =
    &[("s1", &["r1", "r2", "r3"]), ("s2", &["r1"]), ("s3", &[])];

/// Ridgeline's three classes: two kinds of paper, and referees who write `reviews` from their
/// side.
fn ridgeline_schema(dir: &Path) {
    write(
        dir,
        ".yidam/corpus/main-track-paper.ont.yml",
        "class: main-track-paper\nlabel: Main-track paper\ndescription: A paper.\nproperties:\n  - name: verdict\n    type: string\nedges:\n  - relationship: reviews\n    target: referee\n    direction: in\nedge_policy: exhaustive\n",
    );
    write(
        dir,
        ".yidam/corpus/position-paper.ont.yml",
        "class: position-paper\nlabel: Position paper\ndescription: A position.\nproperties:\n  - name: verdict\n    type: string\nedges:\n  - relationship: reviews\n    target: referee\n    direction: in\nedge_policy: exhaustive\n",
    );
    write(
        dir,
        ".yidam/corpus/referee.ont.yml",
        "class: referee\nlabel: Referee\ndescription: A referee.\nedges:\n  - relationship: reviews\n    target: main-track-paper\n    direction: out\n  - relationship: reviews\n    target: position-paper\n    direction: out\nedge_policy: exhaustive\n",
    );
}

/// A venue with two kinds of paper, whose referees write `reviews` from their side.
fn ridgeline(dir: &Path) {
    ridgeline_schema(dir);
    write(
        dir,
        ".yidam/corpus/main-track-paper/m1.yml",
        "class: main-track-paper\nlabel: m1\ndescription: m1.\nproperties:\n  verdict: accept\n",
    );
    write(
        dir,
        ".yidam/corpus/position-paper/p1.yml",
        "class: position-paper\nlabel: p1\ndescription: p1.\n",
    );
    for (r, papers) in [
        ("f1", &["main-track-paper/m1", "position-paper/p1"][..]),
        ("f2", &["main-track-paper/m1"][..]),
        ("f3", &["main-track-paper/m1"][..]),
    ] {
        let mut body = format!("class: referee\nlabel: {r}\ndescription: {r}.\nlinks:\n");
        for p in papers {
            let _ = write!(body, "  - target: ../{p}.yml\n    relationship: reviews\n");
        }
        write(dir, &format!(".yidam/corpus/referee/{r}.yml"), &body);
    }
}

/// Tidewater's one class, which records a `status` and links to nothing.
fn tidewater_schema(dir: &Path) {
    write(
        dir,
        ".yidam/corpus/submission.ont.yml",
        "class: submission\nlabel: Submission\ndescription: A submission.\nproperties:\n  - name: status\n    type: string\nedge_policy: exhaustive\n",
    );
}

/// A venue that keeps no reviewers.
fn tidewater(dir: &Path) {
    tidewater_schema(dir);
    write(
        dir,
        ".yidam/corpus/submission/t1.yml",
        "class: submission\nlabel: t1\ndescription: t1.\nproperties:\n  status: accept\n",
    );
}

pub(crate) const HARBOR_SEAT: &str = r#"[[seats]]
name = "harbor"
corpus = "harbor-2026"

[seats.classes]
paper = ["submission"]
reviewer = ["pc-member"]

[seats.properties.paper.submission]
decision = "outcome"

[seats.relationships.reviewed_by]
relationship = "reviewed-by"
direction = "same"
"#;

pub(crate) const RIDGELINE_SEAT: &str = r#"[[seats]]
name = "ridgeline"
corpus = "ridgeline-2026"

[seats.classes]
paper = ["main-track-paper", "position-paper"]
reviewer = ["referee"]

[seats.properties.paper.main-track-paper]
decision = "verdict"

# The role writes `reviewed_by` from the paper. This venue writes `reviews` from the referee.
[seats.relationships.reviewed_by]
relationship = "reviews"
direction = "reversed"
"#;

pub(crate) const TIDEWATER_SEAT: &str = r#"[[seats]]
name = "tidewater"
corpus = "tidewater-2026"

[seats.classes]
paper = ["submission"]

[seats.properties.paper.submission]
decision = "status"
"#;

/// A seat over a corpus shaped like harbor's, under `name`.
pub(crate) fn harbor_seat(name: &str, corpus: &str) -> String {
    HARBOR_SEAT
        .replace("name = \"harbor\"", &format!("name = \"{name}\""))
        .replace(
            "corpus = \"harbor-2026\"",
            &format!("corpus = \"{corpus}\""),
        )
}

const TEMPLATE: &str = "[template]\ncorpus = \".\"\nrole = \"submission\"\n\n";

/// The collation file `name` with `seats` under the template.
pub(crate) fn collation(root: &Path, name: &str, seats: &[&str]) {
    write(
        root,
        &format!(".yidam/intersections/{name}.toml"),
        &format!("{TEMPLATE}{}", seats.join("\n")),
    );
}

/// The host and its five venues, side by side, with `reviewing` collating the three of
/// RFC-0086's example. Returns the directory holding them all.
pub(crate) fn world() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let at = |d: &str| tmp.path().join(d);
    host(&at("host"));
    harbor_like(&at("harbor-2026"), HARBOR);
    ridgeline(&at("ridgeline-2026"));
    tidewater(&at("tidewater-2026"));
    collation(
        &at("host"),
        "reviewing",
        &[HARBOR_SEAT, RIDGELINE_SEAT, TIDEWATER_SEAT],
    );
    tmp
}

fn intersect(root: &Path, args: &[&str]) -> Run {
    let mut argv = vec!["intersect", "--root", root.to_str().unwrap()];
    argv.extend_from_slice(args);
    run(root, &argv)
}

fn collate(root: &Path, name: &str) -> Run {
    intersect(root, &["collate", name, "--format", "json"])
}

/// Every row of `report` whose seat is `seat`, with the key taken off: `column(n)` in §7's
/// notation, and the seat's own row.
fn column(report: &Value, seat: &str) -> Value {
    let unkeyed = |v: &Value| {
        let mut v = v.clone();
        v.as_object_mut().unwrap().remove("seat");
        v
    };
    let of = |list: &Value| -> Vec<Value> {
        list.as_array()
            .unwrap()
            .iter()
            .filter(|r| r["seat"] == seat)
            .map(unkeyed)
            .collect()
    };
    let cells: Vec<Value> = report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let cell = n["cells"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["seat"] == seat)
                .unwrap_or_else(|| panic!("no cell for `{seat}` under {}", n["norm"]));
            serde_json::json!({ "norm": n["norm"], "cell": unkeyed(cell) })
        })
        .collect();
    serde_json::json!({
        "seat": of(&report["seats"]),
        "cells": cells,
        "gaps": of(&report["gaps"]),
        "failures": of(&report["failures"]),
    })
}

fn seat_names(report: &Value) -> Vec<String> {
    report["seats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["seat"].as_str().unwrap().to_string())
        .collect()
}

fn cell<'a>(report: &'a Value, norm: &str, seat: &str) -> &'a Value {
    report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["norm"] == norm)
        .unwrap_or_else(|| panic!("no norm {norm}"))["cells"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["seat"] == seat)
        .unwrap_or_else(|| panic!("no cell for {seat} under {norm}"))
}

// ── the table ────────────────────────────────────────────────────────────────

#[test]
fn collate_reads_one_role_against_three_vocabularies() {
    let tmp = world();
    let root = tmp.path().join("host");
    let report = collate(&root, "reviewing").ok().json();

    assert_eq!(report["collation"], "reviewing");
    assert_eq!(report["template"]["corpus"], ".");
    assert_eq!(report["template"]["role"], "submission");
    assert_eq!(report["template"]["pin"], "local");
    assert!(report["template"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["path"] == ".yidam/roles/submission/role.toml"));
    assert_eq!(seat_names(&report), ["harbor", "ridgeline", "tidewater"]);
    for seat in report["seats"].as_array().unwrap() {
        assert_eq!(seat["status"], "read");
        assert_eq!(seat["pin"], "unpinned");
    }

    // Each venue's own ids, counted through its own maps. Ridgeline's link is written the
    // other way round, and still counts.
    let under = cell(&report, "standard/under-reviewed", "harbor");
    assert_eq!(under["alignment"], "aligned");
    assert_eq!(under["counts"]["applies"], 2);
    assert_eq!(
        under["applies_to"],
        serde_json::json!(["submission/s2", "submission/s3"])
    );
    let under = cell(&report, "standard/under-reviewed", "ridgeline");
    assert_eq!(
        under["applies_to"],
        serde_json::json!(["position-paper/p1"])
    );

    // A seat that keeps no reviewers is not asked, and is never a zero.
    let under = cell(&report, "standard/under-reviewed", "tidewater");
    assert_eq!(
        under,
        &serde_json::json!({ "seat": "tidewater", "alignment": "unaligned" })
    );

    // The judged norm counts its verdicts.
    let recorded = cell(&report, "standard/decision-recorded", "harbor");
    assert_eq!(
        recorded["counts"],
        serde_json::json!({ "applies": 3, "satisfied": 2, "violated": 1, "undetermined": 0 })
    );
    assert_eq!(recorded["verdicts"].as_array().unwrap().len(), 3);

    // A property one of ridgeline's two paper classes does not bind leaves the cell partial,
    // naming the class it could not be put to.
    let accepted = cell(&report, "standard/accepted", "ridgeline");
    assert_eq!(accepted["alignment"], "partial");
    assert_eq!(accepted["unasked"], serde_json::json!(["position-paper"]));
    assert_eq!(
        accepted["applies_to"],
        serde_json::json!(["main-track-paper/m1"])
    );

    // Every gap carries its seat, and tidewater's are the role terms it leaves unbound.
    let tidewater: Vec<(&str, &str)> = report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["seat"] == "tidewater")
        .map(|g| {
            (
                g["kind"].as_str().unwrap(),
                g["term"].as_str().unwrap_or(""),
            )
        })
        .collect();
    assert!(
        tidewater.contains(&("unbound-term", "reviewer")),
        "{tidewater:?}"
    );
    assert!(
        tidewater.contains(&("unbound-term", "reviewed_by")),
        "{tidewater:?}"
    );
    assert!(
        tidewater.contains(&("unaligned-norm", "reviewed_by")),
        "{tidewater:?}"
    );
    assert!(report["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .all(|g| g["seat"].is_string()));
    assert_eq!(report["failures"], serde_json::json!([]));
}

#[test]
fn the_text_table_has_a_row_per_norm_and_a_column_per_seat() {
    let tmp = world();
    let root = tmp.path().join("host");
    let out = intersect(&root, &["collate", "reviewing"])
        .ok()
        .stdout
        .clone();
    let header = out
        .lines()
        .find(|l| l.trim_start().starts_with("norm "))
        .unwrap_or_else(|| panic!("no header:\n{out}"));
    let at = |w: &str| header.find(w).unwrap_or_else(|| panic!("no `{w}`:\n{out}"));
    assert!(at("harbor") < at("ridgeline") && at("ridgeline") < at("tidewater"));
    let row = |norm: &str| {
        out.lines()
            .find(|l| l.trim_start().starts_with(norm))
            .unwrap_or_else(|| panic!("no row for {norm}:\n{out}"))
            .to_string()
    };
    assert!(
        row("standard/under-reviewed").contains("not asked"),
        "{out}"
    );
    assert!(
        row("standard/under-reviewed").contains("applies to 2"),
        "{out}"
    );
    assert!(
        row("standard/decision-recorded").contains("2 of 3 satisfied, 1 violated"),
        "{out}"
    );
    // A partial cell's count is never printed without the word beside it.
    assert!(
        row("standard/accepted").contains("applies to 1, partial (unasked: position-paper)"),
        "{out}"
    );
    assert!(out.contains("  tidewater:"), "{out}");
    assert!(out.contains("unaligned-norm  reviewed_by"), "{out}");
}

// ── the four planted cases (RFC-0086 §7) ─────────────────────────────────────

/// `alpha` and `beta` both number their submissions `s1` to `s3` and their reviewers `r1` to
/// `r3`. Beta's links are `beta_links`.
pub(crate) fn twins(tmp: &Path, beta_links: &[(&str, &[&str])]) -> std::path::PathBuf {
    harbor_like(&tmp.join("alpha"), HARBOR);
    harbor_like(&tmp.join("beta"), beta_links);
    let root = tmp.join("host");
    collation(
        &root,
        "twins",
        &[&harbor_seat("alpha", "alpha"), &harbor_seat("beta", "beta")],
    );
    collation(&root, "alpha-alone", &[&harbor_seat("alpha", "alpha")]);
    collation(&root, "beta-alone", &[&harbor_seat("beta", "beta")]);
    root
}

#[test]
fn two_seats_sharing_ids_each_give_the_column_they_give_alone() {
    let tmp = world();
    // Beta's links are the other way about: s1 has one reviewer, s2 three.
    let root = twins(
        tmp.path(),
        &[("s1", &["r1"]), ("s2", &["r1", "r2", "r3"]), ("s3", &[])],
    );
    let both = collate(&root, "twins").ok().json();
    let alpha = collate(&root, "alpha-alone").ok().json();
    let beta = collate(&root, "beta-alone").ok().json();
    assert_eq!(column(&both, "alpha"), column(&alpha, "alpha"));
    assert_eq!(column(&both, "beta"), column(&beta, "beta"));
    // The columns differ, so the test could have caught one seat's answer in the other's.
    assert_ne!(column(&both, "alpha"), column(&both, "beta"));
    assert_eq!(
        cell(&both, "standard/under-reviewed", "beta")["applies_to"],
        serde_json::json!(["submission/s1", "submission/s3"])
    );
}

#[test]
fn two_seats_sharing_ids_and_links_give_equal_columns() {
    let tmp = world();
    let root = twins(tmp.path(), HARBOR);
    let both = collate(&root, "twins").ok().json();
    // Equal but for the corpus each seat names.
    let without_corpus = |seat: &str| {
        let mut c = column(&both, seat);
        c["seat"][0].as_object_mut().unwrap().remove("corpus");
        c
    };
    assert_eq!(without_corpus("alpha"), without_corpus("beta"));
}

#[test]
fn one_corpus_under_two_names_gives_two_columns_equal_but_for_the_key() {
    let tmp = world();
    let root = tmp.path().join("host");
    collation(
        &root,
        "twice",
        &[
            &harbor_seat("first", "harbor-2026"),
            &harbor_seat("second", "harbor-2026"),
        ],
    );
    let report = collate(&root, "twice").ok().json();
    assert_eq!(seat_names(&report), ["first", "second"]);
    let first = column(&report, "first");
    assert_eq!(first, column(&report, "second"));
    assert_eq!(first["seat"][0]["corpus"], "harbor-2026");
}

/// A seat whose corpus is a fetched dependency with no lock entry.
pub(crate) const SUMMIT_SEAT: &str = r#"[[seats]]
name = "summit"
corpus = "summit-2026"

[seats.classes]
paper = ["submission"]
"#;

#[test]
fn a_seat_that_cannot_be_read_is_withheld_and_leaves_the_others_as_they_were() {
    let tmp = world();
    let root = tmp.path().join("host");
    let config = std::fs::read_to_string(root.join(".yidam/tonpa.toml")).unwrap();
    write(
        &root,
        ".yidam/tonpa.toml",
        &format!("{config}\n[dependencies.summit-2026]\ngithub = \"example/summit-2026\"\ntag = \"v1\"\n"),
    );
    let without = collate(&root, "reviewing").ok().json();
    collation(
        &root,
        "with-summit",
        &[HARBOR_SEAT, RIDGELINE_SEAT, TIDEWATER_SEAT, SUMMIT_SEAT],
    );
    let with = collate(&root, "with-summit").failed().json();

    for seat in ["harbor", "ridgeline", "tidewater"] {
        assert_eq!(column(&with, seat), column(&without, seat), "{seat}");
    }
    let summit = &with["seats"][3];
    assert_eq!(summit["seat"], "summit");
    assert_eq!(summit["status"], "failed");
    assert!(summit.get("pin").is_none(), "{summit}");
    for norm in with["norms"].as_array().unwrap() {
        let last = norm["cells"].as_array().unwrap().last().unwrap();
        assert_eq!(
            last,
            &serde_json::json!({ "seat": "summit", "withheld": "seat" })
        );
    }
    let failures = with["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(failures[0]["seat"], "summit");
    assert_eq!(failures[0]["code"], "seat-not-read");
    assert!(
        failures[0]["message"]
            .as_str()
            .unwrap()
            .contains("summit-2026"),
        "{failures:?}"
    );
    // The text format names it too.
    let text = intersect(&root, &["collate", "with-summit"])
        .failed()
        .stdout
        .clone();
    assert!(
        text.contains("seat `summit` (`summit-2026`)  failed"),
        "{text}"
    );
    assert!(text.contains("withheld (seat)"), "{text}");
}

/// A seat that binds neither the class nor the relationship its role gives one name is withheld
/// as any seat that does not check is, and a seat that binds both is read (#2829).
#[test]
fn a_seat_that_leaves_a_shared_name_wholly_unbound_is_withheld_alone() {
    let tmp = world();
    let root = tmp.path().join("host");
    let one_name = |text: &str| text.replace("reviewed_by", "reviewer");
    let role = ".yidam/roles/submission/role.toml";
    write(&root, role, &one_name(ROLE));
    for norm in std::fs::read_dir(root.join(".yidam/corpus/standard")).unwrap() {
        let path = norm.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, one_name(&text)).unwrap();
    }
    let seats = [HARBOR_SEAT, TIDEWATER_SEAT].map(one_name);
    collation(&root, "shared", &[&seats[0], &seats[1]]);
    let report = collate(&root, "shared").failed().json();
    assert_eq!(report["seats"][0]["status"], "read", "{report:#}");
    assert_eq!(report["seats"][1]["status"], "failed", "{report:#}");
    let failures = report["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(failures[0]["code"], "seat-not-read");
    let message = failures[0]["message"].as_str().unwrap();
    assert!(
        message.contains("`reviewer` is both a class and a relationship"),
        "{message}"
    );

    // A seat that binds one of the two is read, and the text says which it does not bind.
    let class_only = &seats[0][..seats[0].find("[seats.relationships.reviewer]").unwrap()];
    collation(&root, "class-only", &[class_only]);
    let text = intersect(&root, &["collate", "class-only"])
        .ok()
        .stdout
        .clone();
    assert!(
        text.contains("    unbound-term  relationship reviewer  ("),
        "{text}"
    );
}

#[test]
fn a_seat_listed_later_gives_the_same_column() {
    let tmp = world();
    let root = tmp.path().join("host");
    collation(
        &root,
        "reversed",
        &[TIDEWATER_SEAT, RIDGELINE_SEAT, HARBOR_SEAT],
    );
    let forward = collate(&root, "reviewing").ok().json();
    let backward = collate(&root, "reversed").ok().json();
    assert_eq!(seat_names(&backward), ["tidewater", "ridgeline", "harbor"]);
    for seat in ["harbor", "ridgeline", "tidewater"] {
        assert_eq!(column(&forward, seat), column(&backward, seat), "{seat}");
    }
}

// ── a column is a run ────────────────────────────────────────────────────────

#[test]
fn a_column_is_what_intersect_run_says_of_the_seat_alone() {
    for listed in [false, true] {
        let tmp = world();
        if listed {
            reads(&tmp.path().join("host"), "decision-recorded", "[decision]");
        }
        ridgelines_column_is_its_run(tmp.path());
    }
}

fn ridgelines_column_is_its_run(tmp: &Path) {
    let collated = collate(&tmp.join("host"), "reviewing").ok().json();
    // The binding that reads ridgeline as its subject, with the template as its one layer,
    // run from ridgeline's own repository with the host as its dependency.
    let ridgeline = tmp.join("ridgeline-2026");
    write(
        &ridgeline,
        ".yidam/tonpa.toml",
        "[dependencies.host]\npath = \"../host\"\n",
    );
    let layer = RIDGELINE_SEAT
        .replace(
            "[[seats]]\nname = \"ridgeline\"\ncorpus = \"ridgeline-2026\"",
            "",
        )
        .replace("[seats.", "[layers.");
    write(
        &ridgeline,
        ".yidam/intersections/submission.toml",
        &format!(
            "[subject]\ncorpus = \".\"\n\n[[layers]]\nname = \"ridgeline\"\ncorpus = \"host\"\nrole = \"submission\"\n{layer}"
        ),
    );
    let ran = intersect(&ridgeline, &["run", "submission", "--format", "json"])
        .ok()
        .json();
    for norm in ran["norms"].as_array().unwrap() {
        let c = cell(&collated, norm["norm"].as_str().unwrap(), "ridgeline");
        for field in ["alignment", "applies_to", "verdicts", "unasked"] {
            assert_eq!(c.get(field), norm.get(field), "{field} of {}", norm["norm"]);
        }
    }
    let gaps = |list: &Value, key: &str| -> Vec<Value> {
        list.as_array()
            .unwrap()
            .iter()
            .filter(|g| g[key] == "ridgeline")
            .map(|g| {
                let mut g = g.clone();
                g.as_object_mut().unwrap().remove(key);
                g
            })
            .collect()
    };
    assert_eq!(gaps(&collated["gaps"], "seat"), gaps(&ran["gaps"], "layer"));
}

// ── what is refused ──────────────────────────────────────────────────────────

fn refused(root: &Path, args: &[&str], needle: &str) {
    let out = intersect(root, args).failed().stderr.clone();
    assert!(out.contains(needle), "expected `{needle}` in:\n{out}");
}

/// A collation is read as strictly as a binding, and names the release to install the same way
/// (#2763).
#[test]
fn a_collation_a_later_release_wrote_names_the_release_to_install() {
    let tmp = world();
    let root = tmp.path().join("host");
    let later = HARBOR_SEAT.replace("\"same\"", "\"a_later_word\"");
    let keyed = HARBOR_SEAT.replace("name = ", "a_later_key = 1\nname = ");
    for (seat, fault) in [
        (later, "unknown variant `a_later_word`"),
        (keyed, "unknown field `a_later_key`"),
    ] {
        collation(&root, "reviewing", &[&seat]);
        for args in [
            &["collate", "reviewing"][..],
            &["collate", "reviewing", "--format", "json"],
            &["collate", "reviewing", "--land"],
            &["check", "reviewing"],
        ] {
            crate::intersect::names_the_later_release(&root, args, fault);
        }
    }
}

#[test]
fn run_refuses_a_collation_and_names_collate() {
    let tmp = world();
    let root = tmp.path().join("host");
    refused(
        &root,
        &["run", "reviewing"],
        "read it with `yidam intersect collate reviewing`",
    );
    refused(
        &root,
        &["run", "reviewing", "--land"],
        "read it with `yidam intersect collate reviewing`",
    );
}

#[test]
fn collate_refuses_a_binding_and_names_run() {
    let tmp = world();
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/intersections/one.toml",
        "[subject]\ncorpus = \"harbor-2026\"\n\n[[layers]]\ncorpus = \".\"\nrole = \"submission\"\n",
    );
    refused(
        &root,
        &["collate", "one"],
        "read it with `yidam intersect run one`",
    );
}

/// `fail_on_violated` is a binding's key (#2624). A collation that sets it is refused, and not
/// read as one that would fail on a violated cell.
#[test]
fn a_collation_that_sets_a_bindings_key_is_refused() {
    let tmp = world();
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/intersections/strict.toml",
        &format!("fail_on_violated = true\n\n{TEMPLATE}{HARBOR_SEAT}"),
    );
    let out = intersect(&root, &["collate", "strict"]);
    assert_eq!(out.code, 2, "{}", out.said());
    assert!(
        out.stderr.contains("unknown field `fail_on_violated`"),
        "{}",
        out.said()
    );
}

/// A collation has one template and so no precedence to give (RFC-0086 §4): an entry is refused
/// with the code a binding's circle has, whether or not it is part of one (#2761).
#[test]
fn a_collation_that_sets_precedence_is_refused() {
    let tmp = world();
    let root = tmp.path().join("host");
    let entry = "\n[[precedence]]\nover = \"a\"\nby = \"b\"\nbecause = \"memo/note\"\n";
    write(
        &root,
        ".yidam/intersections/strict.toml",
        &format!("{TEMPLATE}{HARBOR_SEAT}{entry}"),
    );
    for command in ["collate", "check"] {
        let out = intersect(&root, &[command, "strict"]);
        assert_eq!(out.code, 2, "{}", out.said());
        assert!(
            out.stderr.contains("unknown field `precedence`"),
            "{}",
            out.said()
        );
    }
}

#[test]
fn a_file_with_a_subject_and_a_template_is_refused_by_both() {
    let tmp = world();
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/intersections/both.toml",
        &format!("[subject]\ncorpus = \"harbor-2026\"\n\n{TEMPLATE}{HARBOR_SEAT}"),
    );
    for command in ["run", "collate"] {
        refused(
            &root,
            &[command, "both"],
            "has both `[subject]` and `[template]`",
        );
    }
}

#[test]
fn a_seat_reading_the_templates_corpus_is_refused_by_name() {
    let tmp = world();
    let root = tmp.path().join("host");
    collation(&root, "self", &[&harbor_seat("home", ".")]);
    refused(
        &root,
        &["collate", "self"],
        "the seat `home` and the template are both `.`",
    );
}

#[test]
fn two_seats_with_one_name_are_refused() {
    let tmp = world();
    let root = tmp.path().join("host");
    collation(
        &root,
        "twice",
        &[HARBOR_SEAT, &harbor_seat("harbor", "ridgeline-2026")],
    );
    refused(&root, &["collate", "twice"], "two seats are named `harbor`");
    // A seat is named by its corpus where it gives no name.
    collation(
        &root,
        "unnamed",
        &[
            &HARBOR_SEAT.replace("name = \"harbor\"\n", ""),
            &HARBOR_SEAT.replace("name = \"harbor\"\n", ""),
        ],
    );
    refused(
        &root,
        &["collate", "unnamed"],
        "two seats are named `harbor-2026`",
    );
}

#[test]
fn a_seat_with_no_classes_is_refused_by_name() {
    let tmp = world();
    let root = tmp.path().join("host");
    collation(
        &root,
        "classless",
        &["[[seats]]\nname = \"bare\"\ncorpus = \"harbor-2026\"\n"],
    );
    refused(
        &root,
        &["collate", "classless"],
        "the seat `bare` binds no class",
    );
}

#[test]
fn a_collation_that_does_not_exist_is_refused_by_name() {
    let tmp = world();
    let root = tmp.path().join("host");
    refused(
        &root,
        &["collate", "nowhere"],
        "no collation `nowhere`: .yidam/intersections/nowhere.toml does not exist \
         (this repository authors reviewing)",
    );
}

#[test]
fn a_template_that_does_not_load_stops_the_run() {
    let tmp = world();
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/intersections/reviewing.toml",
        &format!(
            "{}{HARBOR_SEAT}",
            TEMPLATE.replace("\"submission\"", "\"nothing\"")
        ),
    );
    let out = collate(&root, "reviewing");
    out.refuted();
    assert!(out.stdout.is_empty(), "{}", out.stdout);
    assert!(
        out.stderr.contains("carries no role `nothing`"),
        "{}",
        out.stderr
    );
    // One that does not parse is not read at all, by `collate`, its `--land` or `check`.
    write(&root, ".yidam/intersections/reviewing.toml", "[template\n");
    for args in [
        &["collate", "reviewing"][..],
        &["collate", "reviewing", "--land"],
        &["check", "reviewing"],
    ] {
        let out = intersect(&root, args);
        assert_eq!(out.code, 2, "{args:?}: {}", out.said());
    }
}

// ── a rule failure, and `check` ──────────────────────────────────────────────

#[test]
fn a_rule_that_fails_withholds_its_cells_and_fails_the_run() {
    let tmp = world();
    let root = tmp.path().join("host");
    write(
        &root,
        ".yidam/roles/submission/recorded.rego",
        "package norm\nviolated := [1]\nsatisfied := set()\n",
    );
    let report = collate(&root, "reviewing").failed().json();
    for seat in ["harbor", "ridgeline", "tidewater"] {
        assert_eq!(
            cell(&report, "standard/decision-recorded", seat),
            &serde_json::json!({ "seat": seat, "withheld": "rule" })
        );
        // The norms with no rule are evaluated as before.
        assert!(cell(&report, "standard/accepted", seat)
            .get("withheld")
            .is_none());
    }
    let failures = report["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 3, "{failures:?}");
    assert!(failures
        .iter()
        .all(|f| f["norm"] == "standard/decision-recorded" && f["seat"].is_string()));
}

#[test]
fn check_with_no_argument_reads_a_collation_and_names_a_seat_whose_maps_are_wrong() {
    let tmp = world();
    let root = tmp.path().join("host");
    // The control: the collation alone leaves tidewater's gaps, and nothing else fails.
    let checked = intersect(&root, &["check", "--format", "json"])
        .failed()
        .json();
    let collations = checked["collations"].as_array().unwrap();
    assert_eq!(collations.len(), 1);
    assert_eq!(collations[0]["collation"], "reviewing");
    assert_eq!(collations[0]["failures"], serde_json::json!([]));
    assert!(!collations[0]["gaps"].as_array().unwrap().is_empty());
    assert_eq!(checked["intersections"], serde_json::json!([]));

    // A class ridgeline's corpus does not declare.
    collation(
        &root,
        "reviewing",
        &[
            HARBOR_SEAT,
            &RIDGELINE_SEAT.replace("\"position-paper\"]", "\"short-paper\"]"),
            TIDEWATER_SEAT,
        ],
    );
    let checked = intersect(&root, &["check", "--format", "json"])
        .failed()
        .json();
    let failures = checked["collations"][0]["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(failures[0]["seat"], "ridgeline");
    assert_eq!(failures[0]["code"], "seat-not-read");
    assert!(
        failures[0]["message"]
            .as_str()
            .unwrap()
            .contains("`short-paper` is not a class"),
        "{failures:?}"
    );
    // By name too.
    let one = intersect(&root, &["check", "reviewing", "--format", "json"])
        .failed()
        .json();
    assert_eq!(
        one["collations"][0]["failures"],
        checked["collations"][0]["failures"]
    );
    let text = intersect(&root, &["check", "reviewing"])
        .failed()
        .stdout
        .clone();
    assert!(text.contains("  ridgeline:"), "{text}");
    assert!(text.contains("seat-not-read"), "{text}");
}

#[test]
fn check_passes_a_collation_whose_seats_leave_no_gap() {
    let tmp = world();
    let root = tmp.path().join("host");
    // Harbor binds every term and every class it declares. With a decision on every
    // submission it leaves no gap, and the collation passes.
    write(
        &tmp.path().join("harbor-2026"),
        ".yidam/corpus/submission/s3.yml",
        "class: submission\nlabel: s3\ndescription: s3.\nproperties:\n  outcome: withdrawn\n",
    );
    collation(&root, "reviewing", &[HARBOR_SEAT]);
    let report = intersect(&root, &["check", "reviewing", "--format", "json"]).json();
    let gaps = &report["collations"][0]["gaps"];
    let kinds: Vec<&str> = gaps
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, Vec::<&str>::new(), "{gaps:#}");
    assert_eq!(report["passed"], true);
}

// ── the report contract ──────────────────────────────────────────────────────

/// The host gains a norm that measures each paper and holds a parameter.
fn counted(host: &Path) {
    let rewrite = |rel: &str, from: &str, to: &str| {
        let text = std::fs::read_to_string(host.join(rel)).unwrap();
        assert!(text.contains(from), "{rel}: {text}");
        write(host, rel, &text.replace(from, to));
    };
    rewrite(
        ".yidam/corpus/standard.ont.yml",
        "edge_policy:",
        "  - name: measures\n    type: string\n  - name: ceiling\n    type: number\nedge_policy:",
    );
    rewrite(
        ".yidam/roles/submission/role.toml",
        "judges = \"judges\"\n",
        "judges = \"judges\"\nmeasures = \"measures\"\n",
    );
    rewrite(
        ".yidam/roles/submission/role.toml",
        "[classes.paper]\n",
        "[norms.parameters.ceiling]\ntype = \"number\"\ndescription = \"The most reviews. A count.\"\n\n\
         [classes.paper]\n",
    );
    write(
        host,
        ".yidam/corpus/standard/counted.yml",
        "class: standard\nlabel: counted\ndescription: counted\nproperties:\n  selects: 'paper'\n  \
         measures: support.glu\n  ceiling: 3\n",
    );
    write(
        host,
        ".yidam/roles/submission/support.glu",
        crate::intersect::SUPPORT,
    );
}

/// `report_goldens` reaches none of this, for `intersect run`'s reason. So every path the
/// report emits is held to report.schema.json here, both ways.
fn hold_intersect_collate_reports() {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            crate::common::repo_root()
                .join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();

    let tmp = world();
    let root = tmp.path().join("host");
    let config = std::fs::read_to_string(root.join(".yidam/tonpa.toml")).unwrap();
    write(
        &root,
        ".yidam/tonpa.toml",
        &format!("{config}\n[dependencies.summit-2026]\ngithub = \"example/summit-2026\"\ntag = \"v1\"\n"),
    );
    collation(
        &root,
        "with-summit",
        &[HARBOR_SEAT, RIDGELINE_SEAT, TIDEWATER_SEAT, SUMMIT_SEAT],
    );
    let full = collate(&root, "with-summit").failed().json();
    let checked = intersect(&root, &["check", "--format", "json"])
        .failed()
        .json();
    write(
        &root,
        ".yidam/roles/submission/recorded.rego",
        "package norm\nviolated := [1]\nsatisfied := set()\n",
    );
    let ruled = collate(&root, "reviewing").failed().json();
    let ruled_checked = intersect(&root, &["check", "--format", "json"])
        .failed()
        .json();
    counted(&root);
    // A rule that reads the order it is handed nodes in, which the law refuses.
    write(
        &root,
        ".yidam/roles/submission/recorded.rego",
        crate::intersect::READS_FIRST,
    );
    let measured = collate(&root, "reviewing").failed().json();
    let measured_checked = intersect(&root, &["check", "--format", "json"])
        .failed()
        .json();
    // A rule that decides nothing, a norm no paper is under, and a class no binding names.
    let bare_tmp = world();
    let bare_root = bare_tmp.path().join("host");
    standard(
        &bare_root,
        "withdrawn",
        r#"paper[decision = "withdrawn"]"#,
        None,
    );
    write(
        &bare_root,
        ".yidam/roles/submission/recorded.rego",
        "package norm\nviolated := set()\nsatisfied := set()\n",
    );
    write(
        &bare_tmp.path().join("harbor-2026"),
        ".yidam/corpus/sponsor.ont.yml",
        "class: sponsor\nlabel: Sponsor\ndescription: A sponsor.\n",
    );
    let bare = collate(&bare_root, "reviewing").json();
    let bare_checked = intersect(&bare_root, &["check", "--format", "json"]).json();
    // `landed` needs `--land`, and the landing test holds it.
    let docs = [&full, &ruled, &measured, &bare];
    crate::common::assert_emits("intersect collate", docs, &["landed"]);
    let of_a_cell = |at: &str| -> Vec<String> {
        let mut names = crate::common::unmeasured(&format!("{at}norms[].cells[]"), false);
        // `intersect/judge.rs` breaks the binary to show it: no rule can see an unbound node.
        names.push(format!("{at}failures[].variation = unbound-nodes"));
        names
    };
    crate::common::assert_printed(
        "intersect collate",
        docs,
        &crate::common::borrowed(&of_a_cell("")),
    );
    let docs = [&checked, &ruled_checked, &measured_checked, &bare_checked];
    crate::common::assert_emits("intersect check", docs, &[]);
    // `intersect.rs` holds what is not a collation.
    let of_a_check = of_a_cell("collations[].");
    crate::common::assert_declared("intersect check", docs);
    crate::common::assert_field_printed(
        "intersect check",
        "collations",
        docs,
        &crate::common::borrowed(&of_a_check),
    );

    let mut emitted = std::collections::BTreeSet::new();
    for (command, report) in [
        ("intersect collate", &full),
        ("intersect check", &checked),
        ("intersect collate", &ruled),
        ("intersect collate", &measured),
        ("intersect check", &measured_checked),
    ] {
        let mut mine = std::collections::BTreeSet::new();
        crate::common::paths_of(report, "", &mut mine);
        for path in &mine {
            assert!(
                crate::common::declares(&schema, path),
                "`{command}` emits `{path}`, which report.schema.json does not declare"
            );
        }
        emitted.extend(mine);
    }
    let mut expected = vec![
        "collation",
        "template",
        "template.corpus",
        "template.role",
        "template.pin",
        "template.files",
        "template.files[].path",
        "template.files[].sha256",
        "seats",
        "seats[].seat",
        "seats[].corpus",
        "seats[].pin",
        "seats[].status",
        "norms",
        "norms[].norm",
        "norms[].cells",
        "norms[].cells[].seat",
        "norms[].cells[].withheld",
        "norms[].cells[].alignment",
        "norms[].cells[].unasked",
        "norms[].cells[].counts",
        "norms[].cells[].counts.applies",
        "norms[].cells[].counts.satisfied",
        "norms[].cells[].counts.violated",
        "norms[].cells[].counts.undetermined",
        "norms[].cells[].applies_to",
        "norms[].cells[].verdicts",
        "norms[].cells[].verdicts[].node",
        "norms[].cells[].verdicts[].verdict",
        "gaps",
        "gaps[].seat",
        "gaps[].kind",
        "gaps[].term",
        "gaps[].subject_class",
        "gaps[].norms",
        "failures",
        "failures[].seat",
        "failures[].norm",
        "failures[].query",
        "failures[].code",
        "failures[].message",
        "failures[].rule",
        "collations",
        "collations[].collation",
        "collations[].seats[].status",
        "collations[].norms[].cells[].counts.applies",
        "collations[].gaps[].seat",
        "collations[].failures[].seat",
    ];
    expected.sort();
    let missing: Vec<&&str> = expected.iter().filter(|p| !emitted.contains(**p)).collect();
    assert!(missing.is_empty(), "not emitted: {missing:?}\n{full:#}");
}

#[test]
#[cfg(not(feature = "calculators-gluon"))]
fn every_emitted_collate_field_is_declared_in_the_schema() {
    hold_intersect_collate_reports();
}

/// The same in a build with Gluon. The name is this build's own, so a pull request runs it
/// (`feature_tests.rs`).
#[test]
#[cfg(feature = "calculators-gluon")]
fn every_collate_field_a_build_with_gluon_emits_is_declared() {
    hold_intersect_collate_reports();
}

// ── landing (RFC-0086, the Phase 6 amendment; #2355) ─────────────────────────

const LANDED: &str = ".yidam/runs/intersect/reviewing/record.json";

/// The three venues of `reviewing`, each a committed repository the host pins at its commit
/// and installs, and the host a committed repository that declares RFC-0079's mapping. Every
/// seat is pinned, so a landing is not refused. Returns the world, the host and each venue's
/// pin.
fn landable_world() -> (tempfile::TempDir, std::path::PathBuf, Vec<(String, String)>) {
    let tmp = world();
    let root = tmp.path().join("host");
    let mut pins = Vec::new();
    let mut config = String::new();
    for venue in ["harbor-2026", "ridgeline-2026", "tidewater-2026"] {
        let sha = crate::intersect::commit_rules(&tmp.path().join(venue));
        let _ = write!(
            config,
            "[dependencies.{venue}]\npath = \"../{venue}\"\nrev = \"{sha}\"\n\n"
        );
        pins.push((venue.to_string(), sha));
    }
    write(&root, ".yidam/tonpa.toml", &config);
    let r = run(&root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "stdout: {}\nstderr: {}", r.stdout, r.stderr);
    write(&root, ".gitignore", ".yidam/tonpa/*/\n");
    write(&root, ".yidam/config.toml", crate::intersect::HELD);
    crate::common::git::init(&root, "fixture@yidam.test", "Fixture");
    commit(&root, "genesis: host");
    (tmp, root, pins)
}

fn commit(root: &Path, subject: &str) {
    crate::common::git::git(root, &["add", "-A"]);
    crate::common::git::git_at(
        root,
        &["commit", "-q", "--no-gpg-sign", "-m", subject],
        crate::common::git::FIXTURE_DATE,
    );
}

fn head(root: &Path) -> String {
    crate::common::git::out(root, &["rev-parse", "HEAD"])
}

fn land(root: &Path, name: &str) -> Run {
    intersect(root, &["collate", name, "--land", "--format", "json"])
}

fn record_at(root: &Path, path: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(root.join(path)).unwrap()).unwrap()
}

/// Every `derive-record-stale` message `derive check` reports. Panics on any other finding.
fn stale(root: &Path) -> Vec<String> {
    let out = run(root, &["derive", "check", "--format", "json"]);
    let doc = out.json();
    let mut messages = Vec::new();
    for d in doc["derivations"].as_array().unwrap() {
        for f in d["findings"].as_array().unwrap() {
            assert_eq!(f["check"], "derive-record-stale", "{doc:#}");
            messages.push(f["message"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(out.code == 0, messages.is_empty(), "{doc:#}");
    messages
}

/// `(norm, seat) → the row with its packages taken off`, for comparing a record's cells with
/// a report's.
fn record_cells(record: &Value) -> Vec<(String, Value)> {
    record["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let mut cell = r.clone();
            let o = cell.as_object_mut().unwrap();
            o.remove("rests_on");
            let norm = o.remove("norm").unwrap().as_str().unwrap().to_string();
            (norm, cell)
        })
        .collect()
}

fn report_cells(report: &Value) -> Vec<(String, Value)> {
    report["norms"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|n| {
            let norm = n["norm"].as_str().unwrap().to_string();
            n["cells"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |c| (norm.clone(), c.clone()))
        })
        .collect()
}

/// The landing is one operational commit of one file. It names the template and every seat at
/// its pin, and holds a row per cell, each resting on the collation file, its own seat's pin
/// and the template's files for its norm. `derive check` holds every row, and landing again
/// commits nothing.
#[test]
fn a_collation_lands_a_row_per_cell_and_derive_check_holds_each() {
    let (_tmp, root, pins) = landable_world();
    let before = head(&root);
    let report = land(&root, "reviewing").ok().json();

    assert_eq!(report["landed"]["path"], LANDED, "{report:#}");
    crate::common::assert_emits("intersect collate", [&report], &[]);
    crate::common::assert_declared("intersect collate", [&report]);
    crate::common::assert_field_printed("intersect collate", "landed", [&report], &[]);
    let landed = report["landed"]["commit"].as_str().expect("a commit");
    assert!(head(&root).starts_with(landed), "{report:#}");
    assert_eq!(
        crate::common::git::out(&root, &["rev-parse", "HEAD~1"]),
        before
    );
    assert_eq!(
        crate::common::git::out(&root, &["log", "-1", "--format=%an|%s"]),
        "yidam intersect|compute: intersect collate reviewing — 9 cell(s) landed"
    );
    assert_eq!(
        crate::common::git::out(&root, &["show", "--name-only", "--format=", "HEAD"]),
        LANDED
    );
    let body = crate::common::git::out(&root, &["log", "-1", "--format=%b"]);
    for (venue, sha) in &pins {
        assert!(body.contains(&format!("`{venue}` at {sha}")), "{body}");
    }

    let record = record_at(&root, LANDED);
    assert_eq!(record["format_version"], 1);
    assert_eq!(record["collation"], "reviewing");
    assert_eq!(
        record["template"],
        serde_json::json!({ "corpus": ".", "role": "submission", "pin": "local" })
    );
    let seats: Vec<(&str, &str, &str)> = record["seats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["seat"].as_str().unwrap(),
                s["corpus"].as_str().unwrap(),
                s["pin"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        seats,
        [
            ("harbor", "harbor-2026", pins[0].1.as_str()),
            ("ridgeline", "ridgeline-2026", pins[1].1.as_str()),
            ("tidewater", "tidewater-2026", pins[2].1.as_str()),
        ]
    );
    assert_eq!(record["gaps"], report["gaps"]);
    // A row is the report's cell, with its norm beside it.
    assert_eq!(record_cells(&record), report_cells(&report));

    for row in record["rows"].as_array().unwrap() {
        let rests_on = row["rests_on"].as_array().unwrap();
        assert_eq!(rests_on.len(), 3, "{row:#}");
        let (host, seat, template) = (&rests_on[0], &rests_on[1], &rests_on[2]);
        assert_eq!(host["corpus"], ".");
        assert!(host.get("digest").is_none(), "no seat is local: {host:#}");
        assert_eq!(
            host["files"][0]["path"],
            ".yidam/intersections/reviewing.toml"
        );
        let (_, corpus, pin) = seats.iter().find(|s| s.0 == row["seat"]).unwrap();
        assert_eq!(seat["corpus"], *corpus, "{row:#}");
        assert_eq!(seat["pin"], *pin, "{row:#}");
        assert_eq!(seat["files"], serde_json::json!([]));
        assert_eq!(template["corpus"], ".");
        let files: Vec<&str> = template["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["path"].as_str().unwrap())
            .collect();
        let node = format!(".yidam/corpus/{}.yml", row["norm"].as_str().unwrap());
        assert_eq!(
            files[..2],
            [".yidam/roles/submission/role.toml", node.as_str()]
        );
    }

    assert_eq!(stale(&root), Vec::<String>::new());
    let again = land(&root, "reviewing").ok().json();
    assert_eq!(again["landed"]["commit"], Value::Null, "{again:#}");
    assert_eq!(head(&root).get(..landed.len()), Some(landed));

    // `landed` is the report schema's, as `intersect run --land` emits it.
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(
            crate::common::repo_root()
                .join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    for path in ["landed", "landed.path", "landed.commit"] {
        assert!(crate::common::declares(&schema, path), "{path}");
    }
}

/// A row rests on its own seat's pin and no other, so a venue that moves makes its own
/// column stale and leaves the others current.
#[test]
fn a_moved_seat_makes_its_own_column_stale() {
    let (tmp, root, pins) = landable_world();
    land(&root, "reviewing").ok();
    let harbor = tmp.path().join("harbor-2026");
    write(&harbor, "README.md", "# Harbor\n");
    let moved = crate::intersect::commit_rules_again(&harbor, "revise: a readme");
    let config = std::fs::read_to_string(root.join(".yidam/tonpa.toml"))
        .unwrap()
        .replace(&pins[0].1, &moved);
    write(&root, ".yidam/tonpa.toml", &config);
    let r = run(&root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);

    let messages = stale(&root);
    assert_eq!(
        messages.len(),
        3,
        "one per norm of harbor's column: {messages:#?}"
    );
    for m in &messages {
        assert!(m.contains("`harbor-2026`"), "{messages:#?}");
    }
}

#[test]
fn a_table_in_a_later_format_stops_the_landing_and_is_left_as_it_is() {
    let (_tmp, root, _) = landable_world();
    land(&root, "reviewing").ok();
    crate::intersect::a_later_record_stops(&root, LANDED, |root| land(root, "reviewing"));
}

/// Decision 2. A live path seat refuses the whole landing, by name, and writes nothing. The
/// other side: the file without that seat, committed, lands the other columns, and they are
/// the columns the three-seat table gave.
#[test]
fn an_unpinned_seat_refuses_the_landing_and_the_file_without_it_lands_the_rest() {
    let (_tmp, root, pins) = landable_world();
    // Every pin but tidewater's, which is read where it sits.
    let mut fixed = String::new();
    for (venue, sha) in &pins[..2] {
        let _ = write!(
            fixed,
            "[dependencies.{venue}]\npath = \"../{venue}\"\nrev = \"{sha}\"\n\n"
        );
    }
    fixed.push_str("[dependencies.tidewater-2026]\npath = \"../tidewater-2026\"\n");
    write(&root, ".yidam/tonpa.toml", &fixed);
    let r = run(&root, &["tonpa", "install"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    commit(&root, "revise: read tidewater in place");
    let three = collate(&root, "reviewing").ok().json();
    let before = head(&root);

    let refused = land(&root, "reviewing").failed().stderr.clone();
    assert!(refused.contains("`tidewater`"), "{}", refused);
    assert!(refused.contains("live path dependency"), "{}", refused);
    assert_eq!(head(&root), before);
    assert!(!root.join(LANDED).exists());

    collation(&root, "reviewing", &[HARBOR_SEAT, RIDGELINE_SEAT]);
    commit(
        &root,
        "revise: tidewater is read in place, so it is not collated",
    );
    let report = land(&root, "reviewing").ok().json();
    assert!(report["landed"]["commit"].is_string(), "{report:#}");
    let record = record_at(&root, LANDED);
    let seats: Vec<&str> = record["seats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["seat"].as_str().unwrap())
        .collect();
    assert_eq!(seats, ["harbor", "ridgeline"]);
    let kept: Vec<(String, Value)> = report_cells(&three)
        .into_iter()
        .filter(|(_, c)| c["seat"] != "tidewater")
        .collect();
    assert_eq!(record_cells(&record), kept);
    assert_eq!(stale(&root), Vec::<String>::new());
}

/// A pinned seat whose maps name a class its corpus does not declare.
const GHOST_SEAT: &str = r#"[[seats]]
name = "ghost"
corpus = "harbor-2026"

[seats.classes]
paper = ["manuscript"]
"#;

/// Decision 3. A table with a withheld column is printed, and not landed. The other side: the
/// file without that seat lands.
#[test]
fn a_seat_that_was_not_read_refuses_the_landing() {
    let (_tmp, root, _) = landable_world();
    collation(
        &root,
        "reviewing",
        &[HARBOR_SEAT, RIDGELINE_SEAT, TIDEWATER_SEAT, GHOST_SEAT],
    );
    commit(&root, "revise: a fourth seat");
    let printed = collate(&root, "reviewing").refuted().json();
    assert_eq!(printed["failures"][0]["code"], "seat-not-read");
    let before = head(&root);

    let refused = land(&root, "reviewing").refuted().stderr.clone();
    assert!(refused.contains("could not be read (ghost)"), "{}", refused);
    assert!(refused.contains("nothing was landed"), "{}", refused);
    assert_eq!(head(&root), before);
    assert!(!root.join(LANDED).exists());

    collation(
        &root,
        "reviewing",
        &[HARBOR_SEAT, RIDGELINE_SEAT, TIDEWATER_SEAT],
    );
    commit(&root, "revise: the ghost seat is not collated");
    land(&root, "reviewing").ok();
    assert_eq!(
        record_at(&root, LANDED)["rows"].as_array().unwrap().len(),
        9
    );
}

/// A cell withheld for its rule refuses the landing too.
#[test]
fn a_cell_whose_rule_failed_refuses_the_landing() {
    let (_tmp, root, _) = landable_world();
    write(
        &root,
        ".yidam/roles/submission/recorded.rego",
        "package norm\nviolated := [1]\nsatisfied := set()\n",
    );
    commit(&root, "revise: a broken rule");
    let refused = land(&root, "reviewing").refuted().stderr.clone();
    assert!(
        refused.contains("cell(s) could not be evaluated"),
        "{}",
        refused
    );
    assert!(
        refused.contains("standard/decision-recorded for `harbor`"),
        "{}",
        refused
    );
    assert!(!root.join(LANDED).exists());
}

/// A collation file that differs from `HEAD` is refused, as a binding is.
#[test]
fn an_uncommitted_collation_is_not_landed() {
    let (_tmp, root, _) = landable_world();
    collation(&root, "reviewing", &[RIDGELINE_SEAT, HARBOR_SEAT]);
    let refused = land(&root, "reviewing").failed().stderr.clone();
    assert!(refused.contains("differ from HEAD"), "{}", refused);
    assert!(
        refused.contains(".yidam/intersections/reviewing.toml"),
        "{}",
        refused
    );
}

// ── the reference case (RFC-0086 Phase 5) ────────────────────────────────────
//
// The set `docs/walkthroughs/one-role-over-many-corpora.md` reads. It is built here as scratch
// repositories, not kept under `examples/` (RFC-0086 open question 4): four more example
// corpora would be four more corpora every example gate walks, for one page. The page is held
// to the set instead. Every ```text block on it that starts `$ yidam` is re-run here, and
// every ```toml, ```yaml or ```rego block whose first line is `# <path>` is the file at that path.

/// The walkthrough this set is the reference case for. `walkthrough_transcripts` counts its
/// ```text transcripts as held, because the test below re-runs them.
pub(crate) const PAGE: &str = "docs/walkthroughs/one-role-over-many-corpora.md";

/// A node of `class` named `id`, with `properties` and links out of it.
fn node(dir: &Path, class: &str, id: &str, properties: &[(&str, &str)], links: &[(&str, &str)]) {
    let mut body = format!("class: {class}\nlabel: {id}\ndescription: {id}.\n");
    if !properties.is_empty() {
        body.push_str("properties:\n");
        for (k, v) in properties {
            let _ = writeln!(body, "  {k}: {v}");
        }
    }
    if !links.is_empty() {
        body.push_str("links:\n");
        for (relationship, target) in links {
            let _ = write!(
                body,
                "  - target: ../{target}.yml\n    relationship: {relationship}\n"
            );
        }
    }
    write(dir, &format!(".yidam/corpus/{class}/{id}.yml"), &body);
}

/// The office's corpus, `review-standards`: the role, its two norms, and the three venues.
fn review_standards(dir: &Path) {
    write(
        dir,
        ".yidam/corpus/standard.ont.yml",
        "class: standard\nlabel: Standard\ndescription: A standard.\nproperties:\n  - name: selects\n    type: string\n    required: true\n  - name: judges\n    type: string\n  - name: reads\n    type: string\nedge_policy: exhaustive\n",
    );
    standard(dir, "under-reviewed", "paper[#reviewed_by<3]", None);
    standard(dir, "decision-recorded", "paper", Some("recorded.rego"));
    reads(dir, "decision-recorded", "[decision]");
    write(dir, ".yidam/roles/submission/role.toml", ROLE);
    write(dir, ".yidam/roles/submission/recorded.rego", RECORDED);
    write(
        dir,
        ".yidam/tonpa.toml",
        "[dependencies.harbor-2026]\npath = \"../harbor-2026\"\n\n\
         [dependencies.ridgeline-2026]\npath = \"../ridgeline-2026\"\n\n\
         [dependencies.tidewater-2026]\npath = \"../tidewater-2026\"\n",
    );
    collation(
        dir,
        "reviewing",
        &[HARBOR_SEAT, RIDGELINE_SEAT, TIDEWATER_SEAT],
    );
}

/// Harbor's vocabulary is the role's, one class to one: a `submission` is `reviewed-by` a
/// `pc-member`, and records an `outcome`.
fn harbor_2026(dir: &Path) {
    harbor_like(dir, &[]);
    for (id, outcome, reviewers) in [
        ("h-101", Some("accept"), &["r1", "r2", "r3"][..]),
        ("h-102", Some("reject"), &["r1"][..]),
        ("h-103", None, &[][..]),
        ("h-104", Some("accept"), &["r1", "r2", "r3"][..]),
    ] {
        let links: Vec<(&str, String)> = reviewers
            .iter()
            .map(|r| ("reviewed-by", format!("pc-member/{r}")))
            .collect();
        let links: Vec<(&str, &str)> = links.iter().map(|(k, t)| (*k, t.as_str())).collect();
        let properties: Vec<(&str, &str)> = outcome.map(|o| ("outcome", o)).into_iter().collect();
        node(dir, "submission", id, &properties, &links);
    }
}

/// Ridgeline's vocabulary splits a paper in two, and its `referee` writes `reviews` from the
/// reviewer's end.
fn ridgeline_2026(dir: &Path) {
    ridgeline_schema(dir);
    node(
        dir,
        "main-track-paper",
        "m-7",
        &[("verdict", "accepted")],
        &[],
    );
    node(
        dir,
        "main-track-paper",
        "m-8",
        &[("verdict", "rejected")],
        &[],
    );
    node(
        dir,
        "position-paper",
        "p-2",
        &[("verdict", "accepted")],
        &[],
    );
    let reviews = |p: &'static str| ("reviews", p);
    node(
        dir,
        "referee",
        "f-1",
        &[],
        &[
            reviews("main-track-paper/m-7"),
            reviews("main-track-paper/m-8"),
            reviews("position-paper/p-2"),
        ],
    );
    node(
        dir,
        "referee",
        "f-2",
        &[],
        &[
            reviews("main-track-paper/m-7"),
            reviews("main-track-paper/m-8"),
        ],
    );
    node(
        dir,
        "referee",
        "f-3",
        &[],
        &[reviews("main-track-paper/m-7")],
    );
}

/// Tidewater's vocabulary keeps a `status` on each `submission`, and no reviewers.
fn tidewater_2026(dir: &Path) {
    tidewater_schema(dir);
    node(dir, "submission", "t-31", &[("status", "accept")], &[]);
    node(dir, "submission", "t-32", &[("status", "desk-reject")], &[]);
    node(dir, "submission", "t-33", &[], &[]);
}

/// The reference set, four repositories side by side. Returns the directory holding them.
fn reference() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let at = |d: &str| tmp.path().join(d);
    review_standards(&at("review-standards"));
    harbor_2026(&at("harbor-2026"));
    ridgeline_2026(&at("ridgeline-2026"));
    tidewater_2026(&at("tidewater-2026"));
    tmp
}

#[test]
fn the_reference_case_collates_three_vocabularies_into_one_table() {
    let tmp = reference();
    let root = tmp.path().join("review-standards");
    let report = collate(&root, "reviewing").ok().json();
    assert_eq!(seat_names(&report), ["harbor", "ridgeline", "tidewater"]);
    assert_eq!(report["failures"], serde_json::json!([]));

    // The office's question, answered once per venue in the venue's own ids.
    let under = |seat: &str| cell(&report, "standard/under-reviewed", seat)["applies_to"].clone();
    assert_eq!(
        under("harbor"),
        serde_json::json!(["submission/h-102", "submission/h-103"])
    );
    assert_eq!(
        under("ridgeline"),
        serde_json::json!(["main-track-paper/m-8", "position-paper/p-2"])
    );

    // The venue that keeps no reviewers is not asked. Its cell holds the alignment and
    // nothing else: no count, no names, so nothing a reader could take for a zero.
    let tidewater = cell(&report, "standard/under-reviewed", "tidewater");
    assert_eq!(
        tidewater,
        &serde_json::json!({ "seat": "tidewater", "alignment": "unaligned" })
    );
    for absent in ["counts", "applies_to", "verdicts", "unasked"] {
        assert!(tidewater.get(absent).is_none(), "{absent}: {tidewater:#}");
    }
}

/// A venue that leaves `decision` unbound for one class of paper is not judged on that class
/// (#2511), and the gap that says why names the standard.
#[test]
fn the_reference_case_does_not_judge_a_class_whose_decision_is_unbound() {
    let tmp = reference();
    let root = tmp.path().join("review-standards");
    let report = collate(&root, "reviewing").ok().json();
    let recorded = "standard/decision-recorded";
    assert_eq!(
        cell(&report, recorded, "ridgeline"),
        &serde_json::json!({
            "seat": "ridgeline",
            "alignment": "partial",
            "unasked": ["position-paper"],
            "counts": { "applies": 2, "satisfied": 2, "violated": 0, "undetermined": 0 },
            "applies_to": ["main-track-paper/m-7", "main-track-paper/m-8"],
            "verdicts": [
                { "node": "main-track-paper/m-7", "verdict": "satisfied" },
                { "node": "main-track-paper/m-8", "verdict": "satisfied" },
            ],
        })
    );
    let gap = |report: &Value| {
        report["gaps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["seat"] == "ridgeline" && g["term"] == "paper.decision")
            .unwrap()
            .clone()
    };
    assert_eq!(gap(&report)["subject_class"], "position-paper");
    assert_eq!(gap(&report)["norms"], serde_json::json!([recorded]));
    // A seat that binds the property is read as it was, its unrecorded decision included.
    for (seat, applies) in [("harbor", 4), ("tidewater", 3)] {
        let c = cell(&report, recorded, seat);
        assert_eq!(c["alignment"], "aligned", "{c:#}");
        assert_eq!(c["counts"]["applies"], applies, "{c:#}");
        assert_eq!(c["counts"]["violated"], 1, "{c:#}");
    }

    // With no list the rule is handed the position paper without its decision and judges it,
    // whether or not the role names the property a list would be under.
    standard(&root, "decision-recorded", "paper", Some("recorded.rego"));
    let unlisted = collate(&root, "reviewing").ok().json();
    write(
        &root,
        ".yidam/roles/submission/role.toml",
        &ROLE.replace("reads = \"reads\"\n", ""),
    );
    let undeclared = collate(&root, "reviewing").ok().json();
    for key in ["seats", "norms", "gaps", "failures"] {
        assert_eq!(unlisted[key], undeclared[key], "{key}");
    }
    let c = cell(&unlisted, recorded, "ridgeline");
    assert_eq!(c["alignment"], "aligned", "{c:#}");
    assert!(c.get("unasked").is_none(), "{c:#}");
    assert_eq!(
        c["verdicts"][2],
        serde_json::json!({ "node": "position-paper/p-2", "verdict": "violated" })
    );
    assert_eq!(gap(&unlisted)["norms"], serde_json::json!([]));
    // Nothing else moved: every other cell, and every other gap, is the same either way.
    for seat in ["harbor", "tidewater"] {
        assert_eq!(column(&report, seat), column(&unlisted, seat), "{seat}");
    }
}

/// RFC-0079's law, for a seat that is asked in part: renaming the class that is left out, the
/// classes that are not and the maps to match changes only the names. And a rule that reads
/// the encoding is refused whether or not its norm lists what it reads.
#[test]
fn a_partial_cell_obeys_the_law() {
    let tmp = reference();
    let root = tmp.path().join("review-standards");
    let before = column(&collate(&root, "reviewing").ok().json(), "ridgeline");

    let rename = |text: &str| {
        text.replace("main-track-paper", "zz-paper")
            .replace("position-paper", "aa-paper")
            .replace("verdict", "ruling")
    };
    let venue = tmp.path().join("ridgeline-2026");
    let corpus = venue.join(".yidam/corpus");
    let mut files = Vec::new();
    for dir in ["", "main-track-paper", "position-paper", "referee"] {
        for entry in std::fs::read_dir(corpus.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                files.push(path);
            }
        }
    }
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let rel = path.strip_prefix(&venue).unwrap().to_str().unwrap();
        std::fs::remove_file(&path).unwrap();
        write(&venue, &rename(rel), &rename(&text));
    }
    collation(
        &root,
        "reviewing",
        &[HARBOR_SEAT, &rename(RIDGELINE_SEAT), TIDEWATER_SEAT],
    );
    let after = column(&collate(&root, "reviewing").ok().json(), "ridgeline");
    // Compared as sets of rows: `zz-` sorts after `aa-`, and the report lists by name.
    let cells = |c: &Value, rename_ids: bool| -> std::collections::BTreeSet<String> {
        let mut rows = std::collections::BTreeSet::new();
        for n in c["cells"].as_array().unwrap() {
            for field in ["alignment", "unasked", "counts", "applies_to", "verdicts"] {
                let value = &n["cell"][field];
                let items = value.as_array().cloned().unwrap_or(vec![value.clone()]);
                for item in items {
                    // The word `verdict` is the report's key as well as the venue's property.
                    let mut item = item.to_string();
                    if rename_ids {
                        item = item
                            .replace("main-track-paper", "zz-paper")
                            .replace("position-paper", "aa-paper");
                    }
                    rows.insert(format!("{} {field} {item}", n["norm"]));
                }
            }
        }
        rows
    };
    assert_eq!(cells(&after, false), cells(&before, true));
    assert!(cells(&before, true)
        .iter()
        .any(|r| r.contains("unasked \"aa-paper\"")));

    // The planted rule: it answers by which selected node it was handed first, which the
    // `order` variation reverses whatever the tokens are.
    write(
        &root,
        ".yidam/roles/submission/recorded.rego",
        "package norm\n\nimport rego.v1\n\nviolated contains input.selected[0]\n\n\
         satisfied contains t if {\n\tsome t in input.selected\n\tnot t in violated\n}\n",
    );
    let broken = collate(&root, "reviewing").failed().json();
    let refused = broken["failures"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["seat"] == "ridgeline")
        .unwrap_or_else(|| panic!("{broken:#}"));
    assert_eq!(refused["code"], "intersection-not-equivariant");
    assert_eq!(
        cell(&broken, "standard/decision-recorded", "ridgeline")["withheld"],
        "rule"
    );
}

/// The page's blocks, in order: `(language, body, byte range of the body)`.
fn blocks(page: &str) -> Vec<(String, String, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut open: Option<(String, usize)> = None;
    let mut at = 0;
    for line in page.split_inclusive('\n') {
        let bare = line.trim_end_matches('\n');
        match &open {
            None => {
                if let Some(lang) = bare.strip_prefix("```") {
                    open = Some((lang.to_string(), at + line.len()));
                }
            }
            Some((lang, start)) if bare == "```" => {
                out.push((lang.clone(), page[*start..at].to_string(), *start..at));
                open = None;
            }
            Some(_) => {}
        }
        at += line.len();
    }
    assert!(open.is_none(), "{PAGE} has a fence that is never closed");
    out
}

/// What `$ yidam <args>` prints in the office's corpus, stdout then stderr, with the
/// scratch directory written as `/tmp`.
fn recorded(set: &Path, command: &str) -> String {
    let args: Vec<&str> = command
        .strip_prefix("$ yidam ")
        .unwrap_or_else(|| panic!("not a `$ yidam` line: {command}"))
        .split_whitespace()
        .collect();
    let out = run(&set.join("review-standards"), &args);
    let text = format!("{}{}", out.stdout, out.stderr);
    let mut text = text.replace(&set.display().to_string(), "/tmp");
    if let Ok(real) = set.canonicalize() {
        text = text.replace(&real.display().to_string(), "/tmp");
    }
    format!("{command}\n{text}")
}

#[test]
fn the_walkthrough_records_what_the_reference_case_prints() {
    let path = crate::common::repo_root().join(PAGE);
    let page = std::fs::read_to_string(&path).unwrap();
    let tmp = reference();
    let mut rewritten = page.clone();
    let (mut commands, mut files) = (0, 0);
    // Back to front, so a rewritten block leaves the earlier ranges where they were.
    for (lang, body, range) in blocks(&page).into_iter().rev() {
        let first = body.lines().next().unwrap_or_default();
        if lang == "text" && first.starts_with("$ yidam ") {
            commands += 1;
            assert_eq!(
                body.lines().filter(|l| l.starts_with("$ ")).count(),
                1,
                "one command per block on {PAGE}:\n{body}"
            );
            let fresh = recorded(tmp.path(), first);
            if crate::common::golden::updating() {
                rewritten.replace_range(range, &fresh);
            } else {
                assert!(
                    body == fresh,
                    "{PAGE} no longer records what `{first}` prints \
                     (UPDATE_GOLDENS=1 rewrites it):\n{}",
                    crate::common::golden::diff(&body, &fresh)
                );
            }
        } else if matches!(lang.as_str(), "toml" | "yaml" | "rego") {
            if let Some(file) = first.strip_prefix("# ") {
                files += 1;
                let on_disk = std::fs::read_to_string(tmp.path().join(file))
                    .unwrap_or_else(|e| panic!("{PAGE} shows `{file}`, which the set lacks: {e}"));
                let shown = &body[first.len() + 1..];
                assert!(
                    shown == on_disk,
                    "{PAGE} shows `{file}` as something the set does not hold:\n{}",
                    crate::common::golden::diff(shown, &on_disk)
                );
            }
        }
    }
    assert!(
        commands >= 2 && files >= 2,
        "{PAGE} holds {commands} commands and {files} files"
    );
    if rewritten != page {
        std::fs::write(&path, rewritten).unwrap();
    }
}
