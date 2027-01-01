//! A domain article gates `yidam lint` through the real binary (#593, RFC-0047).
//!
//! The unit tests in `lint::articles` hold each finding to its cause. What they cannot show is
//! the part the issue asks for: that a derived repository violating its own genesis-time article
//! **fails**. That is an exit code, and only the binary has one.

use std::path::Path;
use std::process::Output;

use crate::common;

fn git(dir: &Path, args: &[&str]) -> String {
    common::git::out_at(dir, args, "@1700000000 +0000")
}

/// The genealogy seed's article, as bootstrap copies it into `.yidam/constitution/`.
fn seed(suffix: &str) -> String {
    let p = common::repo_root()
        .join("samudaya/examples/genealogy")
        .join(format!("augmentation-identity-needs-two-lines{suffix}"));
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A repository whose genesis commit carries the article, then one resolution reading `tips`.
fn repository(tips: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".yidam/corpus")).unwrap();
    for suffix in [".md", ".rego", "_test.rego"] {
        write(
            root,
            &format!(".yidam/constitution/identity-needs-two-lines{suffix}"),
            &seed(suffix),
        );
    }
    // Both seats registered, so `resolution-elector-unregistered` has nothing to say.
    write(
        root,
        ".yidam/sangha/electors.md",
        "| Name | Branch |\n|---|---|\n| A | ma/a |\n| B | ma/b |\n",
    );
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "tester@example.org"]);
    git(root, &["config", "user.name", "Tester"]);
    git(root, &["add", "-A"]);
    git(
        root,
        &["commit", "-q", "-m", "genesis: born with a domain article"],
    );

    let list: String = tips.iter().map(|t| format!("  - {t}\n")).collect();
    write(
        root,
        ".yidam/sangha/resolutions/2026-09-29-identity.md",
        &format!(
            "---\nevolution: identity\ndate: 2026-09-29\nsynthesized-by: ma/a\n\
             tips:\n{list}---\n\n## What was resolved\n"
        ),
    );
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "resolve: identity"]);
    dir
}

fn lint(root: &Path) -> (Output, serde_json::Value) {
    let out = crate::common::yidam()
        .current_dir(root)
        .args(["lint", "--format", "json"])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let report = serde_json::from_str(&stdout).unwrap_or_else(|e| {
        panic!(
            "lint --format json: {e}\nstdout: {stdout}\nstderr: {}",
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (out, report)
}

fn violations(report: &serde_json::Value, id: &str) -> Vec<String> {
    report["checks"]
        .as_array()
        .expect("checks")
        .iter()
        .find(|c| c["id"].as_str() == Some(id))
        .unwrap_or_else(|| panic!("no check `{id}` in the report"))["violations"]
        .as_array()
        .expect("violations")
        .iter()
        .map(|v| v["detail"].as_str().unwrap_or("?").to_string())
        .collect()
}

/// The pair differs by one tip, so the exit code is the article's and no other check's.
#[test]
fn a_repository_violating_its_genesis_article_fails_lint() {
    let held = repository(&["ma/a@1111111", "ma/b@2222222"]);
    let (out, report) = lint(held.path());
    assert!(violations(&report, "domain-article-violated").is_empty());
    let held_code = out.status.code();

    let broken = repository(&["ma/a@1111111"]);
    let (out, report) = lint(broken.path());
    let found = violations(&report, "domain-article-violated");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("reads 1 tip(s)"), "{found:?}");
    assert!(!out.status.success(), "a violated article must fail lint");
    assert_eq!(
        held_code,
        Some(0),
        "the held repository must pass, or the failure above is not the article's"
    );
}

/// **`examples/genealogy` carries this article, and lint runs its tests there** (#2141).
///
/// The test above builds a repository from the seed set. This one reads the example as it
/// ships: the article, its rule and the rule's cases under `.yidam/constitution/`, sealed by
/// the materialised genesis commit. A clean lint there means the cases ran and passed — a
/// failing or missing case is a `domain-article-unproven` finding — and a resolution reading
/// one tip, committed afterwards, is refused by the rule the example carries rather than by a
/// copy of it.
#[test]
fn the_genealogy_example_runs_its_article_and_the_rule_refuses() {
    let e = common::Example::materialize("genealogy");
    let root = e.path();
    for suffix in [".md", ".rego", "_test.rego"] {
        let rel = format!(".yidam/constitution/identity-needs-two-lines{suffix}");
        assert!(root.join(&rel).is_file(), "examples/genealogy ships {rel}");
    }

    let (out, report) = lint(&root);
    for id in [
        "domain-article-unproven",
        "domain-article-violated",
        "domain-article-edited",
        "domain-article-unverifiable",
    ] {
        let found = violations(&report, id);
        assert!(found.is_empty(), "{id} on examples/genealogy: {found:?}");
    }
    assert!(out.status.success(), "examples/genealogy lints clean");

    write(
        &root,
        ".yidam/sangha/resolutions/1881-04-03-ellen.md",
        "---\nevolution: ellen\ndate: 1881-04-03\nsynthesized-by: ma/a\n\
         tips:\n  - ma/a@1111111\n---\n\n## What was resolved\n",
    );
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-q", "-m", "resolve: ellen"]);
    let (out, report) = lint(&root);
    let found = violations(&report, "domain-article-violated");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("1881-04-03-ellen.md reads 1 tip(s)"),
        "{found:?}"
    );
    assert!(!out.status.success(), "a violated article must fail lint");
}

/// **`examples/language-documentation` carries an article with no rule, and it binds anyway**
/// (#2141).
///
/// The seed set ships `a-source-states-what-it-forbids` as prose and nothing beside it: what it
/// governs is how a source is read, which no rule over `yidam sangha` can see. Lint has nothing
/// to evaluate there and must not report the absence as a missing case, but the prose is still
/// sealed by genesis, so an edit made afterwards is named rather than taken as the article.
#[test]
fn the_language_documentation_example_seals_an_article_with_no_rule() {
    const ARTICLE: &str = ".yidam/constitution/a-source-states-what-it-forbids.md";
    let e = common::Example::materialize("language-documentation");
    let root = e.path();
    assert!(
        root.join(ARTICLE).is_file(),
        "examples/language-documentation ships {ARTICLE}"
    );
    assert!(
        !root.join(ARTICLE.replace(".md", ".rego")).exists(),
        "the seed set ships this article without a rule"
    );

    let (out, report) = lint(&root);
    for id in [
        "domain-article-unproven",
        "domain-article-violated",
        "domain-article-edited",
        "domain-article-unverifiable",
    ] {
        let found = violations(&report, id);
        assert!(
            found.is_empty(),
            "{id} on examples/language-documentation: {found:?}"
        );
    }
    assert!(
        out.status.success(),
        "examples/language-documentation lints clean"
    );

    let text = std::fs::read_to_string(root.join(ARTICLE)).unwrap();
    write(&root, ARTICLE, &format!("{text}\nA later amendment.\n"));
    let (out, report) = lint(&root);
    let found = violations(&report, "domain-article-edited");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("changed since the genesis commit"),
        "{found:?}"
    );
    assert!(!out.status.success(), "an edited article must fail lint");
}

/// A provision in force names the resolution that adopted it: a rule that reads a property and
/// a link of each node, which the sangha report says nothing about.
const ADOPTED: &str = r#"package constitution.provisions_are_adopted

deny contains msg if {
	some n in input.nodes
	n.class == "provision"
	not n.properties.adopted_on
	msg := sprintf("%s states no adopted_on", [n.file])
}

deny contains msg if {
	some n in input.nodes
	n.class == "provision"
	not adopted(n)
	msg := sprintf("%s names no resolution that adopted it", [n.file])
}

adopted(n) if {
	some l in n.links
	l.relationship == "adopted-by"
	some r in input.nodes
	r.file == l.to
	r.class == "resolution"
}
"#;

/// **An article's rule reads what a node says** (#2301). The three provisions differ only in
/// the property and the link, so each refusal is that difference and names its node.
#[test]
fn a_rule_reads_a_nodes_properties_and_links() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, ".yidam/constitution/adopted.rego", ADOPTED);
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "tester@example.org"]);
    git(root, &["config", "user.name", "Tester"]);
    git(root, &["add", "-A"]);
    git(
        root,
        &["commit", "-q", "-m", "genesis: born with an article"],
    );

    let provision = |name: &str, property: &str, link: &str| {
        write(
            root,
            &format!(".yidam/corpus/provision/{name}.yml"),
            &format!("class: provision\nlabel: {name}\n{property}{link}"),
        );
    };
    let on = "properties:\n  adopted_on: 2026-03-01\n";
    let by = "links:\n  - target: ../resolution/march.yml\n    relationship: adopted-by\n";
    write(
        root,
        ".yidam/corpus/resolution/march.yml",
        "class: resolution\nlabel: March\n",
    );
    provision("held", on, by);

    let (_, report) = lint(root);
    let found = violations(&report, "domain-article-violated");
    assert!(found.is_empty(), "{found:?}");

    provision("undated", "", by);
    let (_, report) = lint(root);
    let found = violations(&report, "domain-article-violated");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains(".yidam/corpus/provision/undated.yml states no adopted_on"),
        "{found:?}"
    );

    provision("undated", on, "");
    let (_, report) = lint(root);
    let found = violations(&report, "domain-article-violated");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("provision/undated.yml names no resolution"),
        "{found:?}"
    );
}
