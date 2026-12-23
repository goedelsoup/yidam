//! Link qualifiers end to end (RFC-0097): a class declares one, `lint` holds links to it, and
//! `query` filters a hop by it.
//!
//! The corpus is the RFC's own example. An agency permits sites, and a permit has a status.
//!
//! | link | `status` |
//! |---|---|
//! | `epa` → `mill` | `pending` |
//! | `epa` → `quarry` | `issued` |
//! | `state` → `mill` | none |
//! | `state` → `quarry` | `pending` and, on a second link, `issued` |

use std::fmt::Write;
use std::path::Path;

use crate::common;
use crate::common::git::git;

const AGENCY: &str = "\
class: agency
label: Agency
description: A body that permits work.
properties:
  - name: code
    type: string
    description: The short name it is filed under.
edges:
  - relationship: permits
    target: site
    direction: out
    qualifiers:
      - name: status
        values: [pending, issued, revoked]
";

const SITE: &str = "class: site\nlabel: Site\ndescription: A place work is done.\n";

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(".yidam/corpus").join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// An agency, and one `permits` link to each `(site, extra key)`.
fn agency(root: &Path, id: &str, links: &[(&str, &str)]) {
    let mut text = format!(
        "class: agency\nlabel: {id}\ndescription: An agency.\nproperties:\n  code: {id}\n\
         links:\n"
    );
    for (site, extra) in links {
        let _ = write!(
            text,
            "  - target: ../site/{site}.yml\n    relationship: permits\n"
        );
        if !extra.is_empty() {
            let _ = writeln!(text, "    {extra}");
        }
    }
    write(root, &format!("agency/{id}.yml"), &text);
}

pub(crate) fn permits() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(root, "agency.ont.yml", AGENCY);
    write(root, "site.ont.yml", SITE);
    for site in ["mill", "quarry"] {
        write(
            root,
            &format!("site/{site}.yml"),
            &format!("class: site\nlabel: {site}\ndescription: A site.\n"),
        );
    }
    agency(
        root,
        "epa",
        &[("mill", "status: pending"), ("quarry", "status: issued")],
    );
    agency(
        root,
        "state",
        &[
            ("mill", ""),
            ("quarry", "status: pending"),
            ("quarry", "status: issued"),
        ],
    );
    common::stage(root, "genesis: link qualifiers")
}

fn json(root: &Path, args: &[&str]) -> serde_json::Value {
    common::run(root, &[args, &["--format", "json"]].concat()).json()
}

fn answer(root: &Path, args: &[&str]) -> Vec<String> {
    let report = json(root, &[&["query"], args].concat());
    assert!(report["rejected"].is_null(), "{args:?}: {report}");
    let mut ids: Vec<String> = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let id = r["node"].as_str().unwrap();
            id.rsplit('/').next().unwrap().replace(".yml", "")
        })
        .collect();
    ids.sort();
    ids
}

/// The findings of one check, as `(node, detail)`.
fn findings(root: &Path, check: &str) -> Vec<(String, String)> {
    let report = json(root, &["lint"]);
    let row = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == check)
        .unwrap_or_else(|| panic!("no `{check}` in {report}"));
    row["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            (text("node"), text("detail"))
        })
        .collect()
}

#[test]
fn a_hop_follows_only_the_links_its_filter_matches() {
    let repo = permits();
    for (query, expected) in [
        ("agency -permits-> site", vec!["mill", "quarry"]),
        (
            "agency -permits[status=pending]-> site",
            vec!["mill", "quarry"],
        ),
        ("agency -permits[status=issued]-> site", vec!["quarry"]),
        ("agency -permits[status=revoked]-> site", vec![]),
        (
            "site <-permits[status=pending]- agency",
            vec!["epa", "state"],
        ),
        (
            "site <-permits[status=issued]- agency",
            vec!["epa", "state"],
        ),
        // Absence matches `?` alone, as a property's does: `!=` does not take it.
        ("site <-permits[status?]- agency", vec!["state"]),
        ("agency -permits[status?]-> site", vec!["mill"]),
        ("agency -permits[status!=pending]-> site", vec!["quarry"]),
        (
            "agency -permits[status=?issued]-> site",
            vec!["mill", "quarry"],
        ),
        // The node's own predicates still apply, at either end.
        (
            "agency[code=epa] -permits[status=pending]-> site",
            vec!["mill"],
        ),
        ("* -permits[status=issued]-> *", vec!["quarry"]),
    ] {
        assert_eq!(answer(repo.path(), &[query]), expected, "{query}");
    }
}

/// `state` joins `quarry` twice. One link that passes is enough, and one that fails beside it
/// takes nothing away. The two predicates of one filter are about one link.
#[test]
fn one_of_two_parallel_links_is_enough() {
    let repo = permits();
    let from_state = |filter: &str| {
        answer(
            repo.path(),
            &[&format!("agency[code=state] -permits[{filter}]-> site")],
        )
    };
    assert_eq!(from_state("status=pending"), ["quarry"]);
    assert_eq!(from_state("status=issued"), ["quarry"]);
    assert!(from_state("status=pending,status=issued").is_empty());
}

/// A value is exact. A property's `=` also matches a prefix that ends at a `-`, and over a
/// closed set that would answer with a different member.
#[test]
fn a_value_does_not_match_a_longer_member_of_its_set() {
    let repo = permits();
    let root = repo.path();
    let class = AGENCY.replace("revoked]", "revoked, issued-with-conditions]");
    write(root, "agency.ont.yml", &class);
    agency(root, "epa", &[("mill", "status: issued-with-conditions")]);
    assert_eq!(
        answer(root, &["agency -permits[status=issued]-> site"]),
        ["quarry"]
    );
    assert_eq!(
        answer(
            root,
            &["agency -permits[status=issued-with-conditions]-> site"]
        ),
        ["mill"]
    );
}

/// The qualifier is read at the revision asked about, from both the link and the declaration.
#[test]
fn a_query_at_a_revision_reads_that_revisions_qualifiers() {
    let repo = permits();
    let root = repo.path();
    let pending = "agency[code=epa] -permits[status=pending]-> site";
    let closed = "agency[code=epa] -permits[status=closed]-> site";
    write(root, "agency.ont.yml", &AGENCY.replace("revoked", "closed"));
    agency(root, "epa", &[("mill", "status: closed")]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "fix: the mill permit is closed"]);

    assert!(answer(root, &[pending]).is_empty());
    assert_eq!(answer(root, &[pending, "--at", "HEAD~1"]), ["mill"]);
    assert_eq!(answer(root, &[closed]), ["mill"]);
    let then = json(root, &["query", closed, "--at", "HEAD~1"]);
    assert_eq!(
        then["rejected"]["code"], "unsatisfiable-predicate",
        "{then}"
    );
}

#[test]
fn an_undeclared_name_or_value_is_refused_with_what_is_declared() {
    let repo = permits();
    for (query, code, says) in [
        (
            "agency -permits[stats=pending]-> site",
            "undeclared-property",
            "did you mean `status`",
        ),
        (
            "agency -permits[zone=pending]-> site",
            "undeclared-property",
            "declared: status",
        ),
        (
            "agency -permits[status=pendng]-> site",
            "unsatisfiable-predicate",
            "did you mean `pending`",
        ),
        (
            "agency -permits[status=void]-> site",
            "unsatisfiable-predicate",
            "issued, pending, revoked",
        ),
    ] {
        let run = common::run(repo.path(), &["query", query, "--format", "json"]);
        assert!(!run.success(), "{query}");
        let rejected = &run.json()["rejected"];
        assert_eq!(rejected["code"], code, "{query}: {rejected}");
        assert_eq!(rejected["step"], 0, "{query}: the hop's index");
        let message = rejected["message"].as_str().unwrap();
        assert!(message.contains(says), "{query}: {message}");
    }
    let ne = json(
        repo.path(),
        &["query", "agency -permits[status!=void]-> site"],
    );
    assert!(ne["rejected"].is_null(), "{ne}");
    assert_eq!(ne["diagnostics"][0]["code"], "trivial-predicate", "{ne}");
}

/// An empty answer says whether the links are missing or the filter turned them away.
#[test]
fn an_empty_answer_says_the_filter_turned_the_links_away() {
    let repo = permits();
    let report = json(
        repo.path(),
        &["query", "agency -permits[status=revoked]-> site"],
    );
    let text = report["absence"].to_string();
    assert!(text.contains("no-edge-from-here"), "{report}");
    assert!(text.contains("none satisfies `status=revoked`"), "{text}");
    assert!(text.contains("5 `permits` edge(s)"), "{text}");
}

#[test]
fn lint_reports_a_value_outside_the_set_and_one_that_is_no_string() {
    let repo = permits();
    let root = repo.path();
    assert!(findings(root, "edge-qualifier-value").is_empty());
    assert!(findings(root, "edge-key-undeclared").is_empty());
    assert!(findings(root, "edge-qualifier-invalid").is_empty());

    agency(root, "epa", &[("mill", "status: void")]);
    agency(
        root,
        "state",
        &[("mill", "status: true"), ("quarry", "zone: a")],
    );
    let bad = findings(root, "edge-qualifier-value");
    assert_eq!(bad.len(), 2, "{bad:?}");
    assert!(bad[0].1.contains("void"), "{bad:?}");
    assert!(bad[1].1.contains("a boolean"), "{bad:?}");
    let undeclared = findings(root, "edge-key-undeclared");
    assert_eq!(undeclared.len(), 1, "{undeclared:?}");
    assert!(undeclared[0].1.contains("zone"), "{undeclared:?}");
    assert!(!common::run(root, &["lint"]).success(), "the value gates");
}

/// `site` declares the relationship from its own end, with `direction: in`. The link is still
/// written by the agency, and the declaration still covers it.
#[test]
fn the_end_that_does_not_write_the_link_may_declare_the_qualifier() {
    let repo = permits();
    let root = repo.path();
    let silent = AGENCY.split("    qualifiers:").next().unwrap();
    write(root, "agency.ont.yml", silent);
    assert!(!findings(root, "edge-key-undeclared").is_empty());
    write(
        root,
        "site.ont.yml",
        &from_the_other_end("[pending, issued]"),
    );
    assert!(findings(root, "edge-key-undeclared").is_empty());
    assert!(findings(root, "edge-qualifier-value").is_empty());
    assert_eq!(
        answer(root, &["agency -permits[status=issued]-> site"]),
        ["quarry"]
    );
    assert_eq!(
        answer(root, &["site <-permits[status=issued]- agency"]),
        ["epa", "state"]
    );
}

fn from_the_other_end(values: &str) -> String {
    format!(
        "{SITE}edges:\n  - relationship: permits\n    target: agency\n    direction: in\n    \
         qualifiers:\n      - name: status\n        values: {values}\n"
    )
}

/// Both ends declare `status` and list different values. That is one finding, on the classes.
/// No link is reported for holding a value only one end lists, and a query takes either.
#[test]
fn two_ends_that_disagree_are_one_finding_on_the_class() {
    let repo = permits();
    let root = repo.path();
    write(
        root,
        "site.ont.yml",
        &from_the_other_end("[revoked, issued, pending]"),
    );
    assert!(findings(root, "edge-qualifier-invalid").is_empty(), "order");

    write(
        root,
        "site.ont.yml",
        &from_the_other_end("[pending, waived]"),
    );
    agency(
        root,
        "epa",
        &[("mill", "status: waived"), ("quarry", "status: issued")],
    );
    let found = findings(root, "edge-qualifier-invalid");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("agency.ont.yml") || found[0].0.contains("agency"));
    assert!(found[0].1.contains("site.ont.yml"), "{found:?}");
    assert!(findings(root, "edge-qualifier-value").is_empty());
    for value in ["waived", "issued"] {
        let query = format!("agency[code=epa] -permits[status={value}]-> site");
        assert_eq!(answer(root, &[&query]).len(), 1, "{query}");
    }
}

/// What `lint` accepts, the editor's schemas accept, and what it calls an error they refuse.
#[test]
fn the_schemas_accept_what_lint_accepts() {
    let repo = permits();
    let root = repo.path();
    common::run(root, &["schema"]).ok();
    let schema = |file: &str| {
        let text = std::fs::read_to_string(root.join(".yidam/schemas").join(file)).unwrap();
        jsonschema::validator_for(&serde_json::from_str(&text).unwrap()).unwrap()
    };
    let yaml = |text: &str| -> serde_json::Value { yidam_core::yaml::from_str(text).unwrap() };

    let class = schema("corpus-ontology.json");
    assert!(class.is_valid(&yaml(AGENCY)));
    for (from, to) in [
        ("name: status", "name: target"),
        ("[pending, issued, revoked]", "[]"),
        ("[pending, issued, revoked]", "[pending, pending]"),
        ("[pending, issued, revoked]", "[pending, 1]"),
    ] {
        assert!(!class.is_valid(&yaml(&AGENCY.replace(from, to))), "{to}");
    }

    let node = schema("corpus-node.json");
    let link = |extra: &str| {
        yaml(&format!(
            "class: agency\nlabel: E\nlinks:\n  - target: a.yml\n    relationship: permits\n    \
             {extra}\n"
        ))
    };
    assert!(node.is_valid(&link("status: pending")));
    assert!(node.is_valid(&link("note: none")));
    for refused in ["status: void", "status: true", "status:", "zone: a"] {
        assert!(!node.is_valid(&link(refused)), "{refused}");
    }
}
