//! What `yidam graph-check` finds in a corpus, and the prose it prints.
//!
//! Below the command layer because [`crate::model`] renders it into the export bundle's
//! `index/graph.md`, and the command is built on `model`. `cmd::corpus` keeps the command.

use std::fmt::Write as _;
use std::path::Path;

use super::views::slash_path;
use super::Corpus;

/// Returns (report_text, issue_count). issue_count > 0 means the graph has problems.
/// One node's integrity findings.
#[derive(Debug, serde::Serialize)]
pub struct NodeIssues {
    /// Repo-relative path.
    pub node: String,
    pub issues: Vec<Issue>,
}

/// One integrity finding: the sentence the report prints, and the `lint` check it is.
///
/// Every invariant this gate holds is one `lint` holds too, so the id is `lint`'s and so is
/// the rationale behind it (#2540). On the wire an issue is its text, as it always was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub check: &'static str,
    pub text: String,
}

impl Issue {
    fn new(check: &'static str, text: impl Into<String>) -> Self {
        Self {
            check,
            text: text.into(),
        }
    }
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl serde::Serialize for Issue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.text)
    }
}

/// Every [`Issue::check`] this gate can report.
pub(crate) const CHECKS: &[&str] = &[
    MALFORMED_YAML,
    MISSING_CLASS,
    UNKNOWN_CLASS,
    MISSING_LABEL,
    ORPHAN_OUT,
    DANGLING_EDGE,
    EDGE_LEAVES_THE_CORPUS,
];
const MALFORMED_YAML: &str = "malformed-yaml";
const MISSING_CLASS: &str = "missing-class";
const UNKNOWN_CLASS: &str = "unknown-class";
const MISSING_LABEL: &str = "missing-label";
const ORPHAN_OUT: &str = "orphan-out";
const DANGLING_EDGE: &str = "dangling-edge";
const EDGE_LEAVES_THE_CORPUS: &str = "edge-leaves-the-corpus";

/// The checks whose issues are about a `links:` entry, and so whose line is in that block.
pub(crate) const ABOUT_LINKS: &[&str] = &[DANGLING_EDGE, EDGE_LEAVES_THE_CORPUS];

/// What `yidam graph-check` found.
///
/// The data is gathered once and the prose is rendered *from* it — see
/// [`render_graph_check`]. Computing the text separately would let the two answers drift,
/// and a gate whose JSON and prose disagree is worse than either alone.
#[derive(Debug, serde::Serialize)]
pub struct GraphCheckReport {
    /// Whether the gate passed. No issues, and it is a gate: `graph_check` exits nonzero.
    pub passed: bool,
    /// True when the corpus directory holds neither instances nor class definitions —
    /// a fresh repository, which is not a failure.
    pub corpus_empty: bool,
    pub total_instances: usize,
    pub clean_instances: usize,
    pub classes_defined: usize,
    pub nodes_with_issues: Vec<NodeIssues>,
    /// Class files whose bytes did not parse, and why — #721.
    ///
    /// Its own list rather than a row in [`Self::nodes_with_issues`], because that list is
    /// about instances and `clean_instances` is counted against it. A class file in there
    /// would be filed under a heading that says "instances" and would make the arithmetic
    /// wrong at the same time.
    ///
    /// **Reported here as well as by `lint`, deliberately.** The alternative — leave it to
    /// `malformed-yaml` and say nothing — is what left this gate green over a corpus with an
    /// unreadable class file, and `graph-check` is the one job a derived repository's CI runs
    /// unconditionally. Two gates disagreeing about whether a file is readable is the defect;
    /// both answering the same way is the fix.
    pub classes_with_issues: Vec<NodeIssues>,
    /// Classes with a schema and no instances. Reported, never gated.
    pub classes_without_instances: Vec<String>,
}

pub(crate) fn graph_check_data(corpus: &Corpus) -> GraphCheckReport {
    let root = corpus.root();
    let instances = corpus.instance_paths();

    if instances.is_empty() && corpus.ont_paths().is_empty() {
        return GraphCheckReport {
            passed: true,
            corpus_empty: true,
            total_instances: 0,
            clean_instances: 0,
            classes_defined: 0,
            nodes_with_issues: vec![],
            classes_with_issues: vec![],
            classes_without_instances: vec![],
        };
    }

    let defined_classes: std::collections::HashSet<String> =
        corpus.defined_classes().map(str::to_string).collect();

    // Class files, read for one question only: did they parse? Their *contents* are not
    // consulted — `defined_classes` above is derived from filenames, and deliberately stays
    // that way, so a typo inside `gage.ont.yml` does not make every instance of `gage`
    // report an unknown class. That would be the same contradiction one layer up.
    let mut classes_with_issues: Vec<NodeIssues> = Vec::new();
    for class in corpus.classes() {
        if let Some(why) = &class.malformed {
            classes_with_issues.push(NodeIssues {
                node: slash_path(Path::new(&class.rel)),
                issues: vec![Issue::new(MALFORMED_YAML, format!("unreadable: {why}"))],
            });
        }
    }

    let mut nodes_with_issues: Vec<NodeIssues> = Vec::new();
    let bounds = corpus.link_bounds();

    // Through the lint model's loader rather than this command's own read-and-deserialize.
    // The two were the same three lines, and this copy was the one that still ended in
    // `unwrap_or_default()` after #676 fixed the other: a file nobody could read arrived
    // here as an *empty record*, and the checks below then reported `missing 'class:'`
    // about a file whose first line is a `class:` field (#721). `Node::parse` records the
    // parse outcome where the parse happens, so going through it gets the answer for free.
    for node in corpus.nodes() {
        let path = &node.path;
        let inst = &node.inst;
        let mut node_issues = Vec::new();

        // Everything below reads fields off a record. When the bytes did not parse, that
        // record is empty and describes nothing, so this is the whole finding for the file
        // — the same suppression `lint` applies, for the same reason: adding six findings
        // derived from the emptiness buries the one that can be acted on.
        if let Some(why) = &node.malformed {
            nodes_with_issues.push(NodeIssues {
                node: slash_path(path.strip_prefix(root).unwrap_or(path)),
                issues: vec![Issue::new(MALFORMED_YAML, format!("unreadable: {why}"))],
            });
            continue;
        }

        match &inst.class {
            None => node_issues.push(Issue::new(MISSING_CLASS, "missing 'class:' field")),
            Some(class) if !defined_classes.is_empty() && !defined_classes.contains(class) => {
                node_issues.push(Issue::new(
                    UNKNOWN_CLASS,
                    format!("unknown class '{class}': no matching {class}.ont.yml"),
                ));
            }
            _ => {}
        }
        if inst.label.is_none() {
            node_issues.push(Issue::new(MISSING_LABEL, "missing 'label:' field"));
        }

        // Borrowed rather than moved: `inst` belongs to the loaded node now.
        let links = inst.links.as_deref().unwrap_or_default();
        if links.is_empty() {
            node_issues.push(Issue::new(ORPHAN_OUT, "orphan node: no outgoing links"));
        } else {
            for link in links {
                match &link.target {
                    None => node_issues.push(Issue::new(
                        DANGLING_EDGE,
                        "link entry missing 'target:' field",
                    )),
                    Some(target) => {
                        let resolved = crate::corpus::resolve_target(path, target);
                        if !resolved.exists() {
                            node_issues
                                .push(Issue::new(DANGLING_EDGE, format!("broken link: {target}")));
                        } else if !bounds.hold(&resolved) {
                            node_issues.push(Issue::new(
                                EDGE_LEAVES_THE_CORPUS,
                                format!("link leaves the corpus: {target}"),
                            ));
                        }
                    }
                }
            }
        }

        if !node_issues.is_empty() {
            let rel = path.strip_prefix(root).unwrap_or(path);
            nodes_with_issues.push(NodeIssues {
                node: slash_path(rel),
                issues: node_issues,
            });
        }
    }

    let classes_with_instances: std::collections::HashSet<String> = instances
        .iter()
        .map(|p| crate::paths::class_of_path(p))
        .collect();
    let mut classes_without_instances: Vec<String> = defined_classes
        .iter()
        .filter(|c| !classes_with_instances.contains(*c))
        .cloned()
        .collect();
    classes_without_instances.sort();

    // Every finding here is under the corpus, so in a projection every one names who wrote it
    // (RFC-0064 §4). Added to the issue rather than to the report, so each surface that prints
    // an issue prints the attribution with it.
    if let Some(by) = crate::projection::producer(root) {
        let note = crate::projection::attribution(&by);
        for found in nodes_with_issues.iter_mut().chain(&mut classes_with_issues) {
            for issue in &mut found.issues {
                issue.text = format!("{issue} — {note}");
            }
        }
    }

    let total = instances.len();
    let issue_count = nodes_with_issues.len();
    GraphCheckReport {
        // An unreadable class file gates too. It is not an instance, so it is not in
        // `clean_instances` — but a corpus whose schema cannot be read is not a graph
        // anyone has checked, and returning `passed: true` over one is the false negative
        // this fix exists to remove.
        passed: issue_count == 0 && classes_with_issues.is_empty(),
        corpus_empty: false,
        total_instances: total,
        clean_instances: total - issue_count,
        classes_defined: defined_classes.len(),
        nodes_with_issues,
        classes_with_issues,
        classes_without_instances,
    }
}

/// Render [`graph_check_data`] as the prose this command has always printed.
///
/// Byte-identical to the pre-contract output, which the report goldens pin.
pub(crate) fn render_graph_check(corpus: &Corpus) -> (String, usize) {
    let r = graph_check_data(corpus);
    (
        render_graph_check_text(&r, corpus.dir()),
        r.nodes_with_issues.len(),
    )
}

pub(crate) fn render_graph_check_text(r: &GraphCheckReport, corpus: &Path) -> String {
    if r.corpus_empty {
        return format!("No corpus content found in {}.", corpus.display());
    }

    let mut out = String::new();
    if r.nodes_with_issues.is_empty() {
        let _ = write!(
            out,
            "Checked {} instances across {} classes — all clean.",
            r.total_instances, r.classes_defined
        );
    } else {
        let _ = writeln!(
            out,
            "Checked {} instances across {} classes — {} clean, {} with issues:",
            r.total_instances,
            r.classes_defined,
            r.clean_instances,
            r.nodes_with_issues.len()
        );
        for n in &r.nodes_with_issues {
            let _ = write!(out, "\n  {}", n.node);
            for issue in &n.issues {
                let _ = write!(out, "\n    - {issue}");
            }
        }
    }

    // Before the advisory line below, because this one gates and that one does not.
    if !r.classes_with_issues.is_empty() {
        let _ = write!(
            out,
            "\n\n{} class file(s) could not be read:",
            r.classes_with_issues.len()
        );
        for c in &r.classes_with_issues {
            let _ = write!(out, "\n\n  {}", c.node);
            for issue in &c.issues {
                let _ = write!(out, "\n    - {issue}");
            }
        }
    }

    if !r.classes_without_instances.is_empty() {
        let _ = write!(
            out,
            "\n\nClasses with schema but no instances: {}",
            r.classes_without_instances.join(", ")
        );
    }

    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    // ── #721: a file that does not parse ────────────────────────────────────────

    /// A corpus of two linked instances and one class, with control over the bytes of one
    /// instance and of the class file.
    ///
    /// The pair is the measurement: an arm hands over sound bytes or the same bytes with
    /// one unclosed quote, and **nothing else differs**. A fixture per outcome would prove
    /// only that two different corpora produce two different reports.
    pub(crate) fn repo_with(instance: &str, schema: &str) -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let corpus = tmp.path().join(".yidam/corpus");
        let class = corpus.join("gage");
        std::fs::create_dir_all(&class).unwrap();
        std::fs::write(corpus.join("gage.ont.yml"), schema).unwrap();
        std::fs::write(class.join("canyon-outlet.yml"), instance).unwrap();
        std::fs::write(
            class.join("valley-bridge.yml"),
            "class: gage\nlabel: valley-bridge\ndescription: A gage.\nlinks:\n  \
             - target: canyon-outlet.yml\n    relationship: refines\n",
        )
        .unwrap();
        tmp
    }

    pub(crate) const SOUND_INSTANCE: &str = "class: gage\nlabel: canyon-outlet\ndescription: A gage.\nlinks:\n  - target: valley-bridge.yml\n    relationship: refines\n";
    /// The same instance with one unclosed quote in `label:`. Nothing else differs.
    pub(crate) const BROKEN_INSTANCE: &str = "class: gage\nlabel: \"canyon-outlet\ndescription: A gage.\nlinks:\n  - target: valley-bridge.yml\n    relationship: refines\n";
    pub(crate) const SOUND_SCHEMA: &str = "class: gage\nlabel: Gage\n";
    /// The same class file with one unclosed quote in `label:`.
    pub(crate) const BROKEN_SCHEMA: &str = "class: gage\nlabel: \"Gage\n";

    pub(crate) fn check(root: &Path) -> GraphCheckReport {
        graph_check_data(&Corpus::open(root))
    }

    /// #1951: `graph-check` reads a `\` in a target as the model does, a separator, so a
    /// node at the slashed path is a link that is there and one that is not is broken.
    #[test]
    fn a_backslash_target_is_a_link_to_the_slashed_path() {
        let broken = |with_node: bool| {
            let tmp = repo_with(SOUND_INSTANCE, SOUND_SCHEMA);
            let gage = tmp.path().join(".yidam/corpus/gage");
            std::fs::write(
                gage.join("valley-bridge.yml"),
                "class: gage\nlabel: v\ndescription: A gage.\nlinks:\n  \
                 - target: 'sub\\x.yml'\n    relationship: refines\n",
            )
            .unwrap();
            if with_node {
                std::fs::create_dir_all(gage.join("sub")).unwrap();
                std::fs::write(gage.join("sub/x.yml"), SOUND_INSTANCE).unwrap();
            }
            check(tmp.path())
                .nodes_with_issues
                .iter()
                .flat_map(|n| &n.issues)
                .any(|i| i.text.starts_with("broken link: sub"))
        };
        assert!(!broken(true));
        assert!(broken(false));
    }

    /// #1958: a class whose only instances sit in a directory below its own still has
    /// instances, because a node's class is the first directory under the corpus.
    #[test]
    fn a_class_whose_instances_are_all_nested_is_not_without_instances() {
        let tmp = repo_with(SOUND_INSTANCE, SOUND_SCHEMA);
        let gage = tmp.path().join(".yidam/corpus/gage");
        std::fs::create_dir_all(gage.join("sub")).unwrap();
        for name in ["canyon-outlet.yml", "valley-bridge.yml"] {
            std::fs::rename(gage.join(name), gage.join("sub").join(name)).unwrap();
        }
        let r = check(tmp.path());
        assert!(r.passed, "{:?}", r.nodes_with_issues);
        assert!(
            r.classes_without_instances.is_empty(),
            "{:?}",
            r.classes_without_instances
        );
    }

    /// **The report contradicted the file.** An instance nobody could read arrived here as
    /// an empty record, and the checks below then described the emptiness: `missing
    /// 'class:'` about a file whose first line is a `class:` field, plus `missing 'label:'`
    /// and `orphan node: no outgoing links` about a file that has both.
    ///
    /// Asserted as *suppression* rather than as "one issue is present", because a fix that
    /// added a fourth issue beside the three wrong ones would satisfy the weaker form while
    /// leaving the reader everything they had before.
    #[test]
    fn an_unreadable_instance_is_reported_once_and_not_described_from_its_emptiness() {
        let sound = repo_with(SOUND_INSTANCE, SOUND_SCHEMA);
        assert!(check(sound.path()).passed, "the sound arm must be clean");

        let broken = repo_with(BROKEN_INSTANCE, SOUND_SCHEMA);
        let r = check(broken.path());
        assert!(!r.passed);
        assert_eq!(r.nodes_with_issues.len(), 1, "{:?}", r.nodes_with_issues);
        let n = &r.nodes_with_issues[0];
        assert!(n.node.ends_with("canyon-outlet.yml"), "{}", n.node);
        assert_eq!(n.issues.len(), 1, "one finding, not four: {:?}", n.issues);
        assert!(
            n.issues[0].text.starts_with("unreadable: "),
            "{}",
            n.issues[0]
        );
        // The three the file itself refutes.
        let joined = n.issues[0].text.clone();
        for wrong in ["missing 'class:'", "missing 'label:'", "orphan node"] {
            assert!(!joined.contains(wrong), "{wrong} still reported: {joined}");
        }
    }

    /// A class file nobody can read gates, and does not take its instances down with it.
    ///
    /// `defined_classes` is derived from filenames, so the class is still *defined* and its
    /// instances still resolve. That is deliberate: making the class vanish would report
    /// `unknown class 'gage'` against every instance of it — the same contradiction one
    /// layer up, and the shape #676 found in `lint`.
    #[test]
    fn an_unreadable_class_file_gates_without_orphaning_its_instances() {
        let broken = repo_with(SOUND_INSTANCE, BROKEN_SCHEMA);
        let r = check(broken.path());
        assert!(
            !r.passed,
            "a schema nothing can read is not a checked graph"
        );
        assert_eq!(
            r.classes_with_issues.len(),
            1,
            "{:?}",
            r.classes_with_issues
        );
        assert!(r.classes_with_issues[0].node.ends_with("gage.ont.yml"));
        assert!(r.classes_with_issues[0].issues[0]
            .text
            .starts_with("unreadable: "));
        assert!(
            r.nodes_with_issues.is_empty(),
            "the instances are readable and resolve: {:?}",
            r.nodes_with_issues
        );
    }

    /// The prose the export bundle's `index/graph.md` carries, and its issue count, in full:
    /// the counts, each issue under its node, and the classes with no instance in name order.
    #[test]
    fn the_rendering_names_each_issue_and_counts_the_nodes_that_have_one() {
        let tmp = tempfile::tempdir().unwrap();
        let corpus = tmp.path().join(".yidam/corpus");
        std::fs::create_dir_all(&corpus).unwrap();
        for class in ["gage", "basin", "river", "delta"] {
            std::fs::write(
                corpus.join(format!("{class}.ont.yml")),
                format!("class: {class}\n"),
            )
            .unwrap();
        }
        let write = |rel: &str, text: &str| {
            let path = corpus.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "gage/a.yml",
            "class: gage\nlabel: a\nlinks:\n  - target: b.yml\n",
        );
        write(
            "gage/b.yml",
            "class: gage\nlabel: b\nlinks:\n  - target: a.yml\n",
        );
        write(
            "basin/c.yml",
            "class: basin\nlinks:\n  - target: nowhere.yml\n",
        );

        let (text, issues) = render_graph_check(&Corpus::open(tmp.path()));
        assert_eq!(
            text,
            "Checked 3 instances across 4 classes — 2 clean, 1 with issues:\n\n  \
             .yidam/corpus/basin/c.yml\n    - missing 'label:' field\n    - broken link: \
             nowhere.yml\n\nClasses with schema but no instances: delta, river"
        );
        assert_eq!(issues, 1);
    }

    /// A corpus with nothing in it says so, naming the directory it looked in.
    #[test]
    fn an_empty_corpus_says_no_corpus_content_was_found_in_the_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let corpus = Corpus::open(tmp.path());
        let (text, issues) = render_graph_check(&corpus);
        assert_eq!(
            text,
            format!("No corpus content found in {}.", corpus.dir().display())
        );
        assert_eq!(issues, 0);
    }

    /// The whole text for a corpus with class files nobody can read, in full: the heading, its
    /// count, and a blank line above each file. Two class files and one instance with an issue,
    /// so the count in the heading cannot be read off the count of instances.
    #[test]
    fn the_rendering_counts_the_class_files_it_could_not_read_under_their_own_heading() {
        let tmp = repo_with(BROKEN_INSTANCE, BROKEN_SCHEMA);
        std::fs::write(
            tmp.path().join(".yidam/corpus/basin.ont.yml"),
            "class: basin\nlabel: \"Basin\n",
        )
        .unwrap();

        let (text, issues) = render_graph_check(&Corpus::open(tmp.path()));
        let unreadable = |file: &str| {
            let detail = check(tmp.path())
                .classes_with_issues
                .into_iter()
                .find(|c| c.node.ends_with(file))
                .unwrap()
                .issues
                .remove(0);
            format!("\n\n  .yidam/corpus/{file}\n    - {detail}")
        };
        assert_eq!(
            text,
            format!(
                "Checked 2 instances across 2 classes — 1 clean, 1 with issues:\n\n  \
                 .yidam/corpus/gage/canyon-outlet.yml\n    - {}\n\n2 class file(s) could \
                 not be read:{}{}\n\nClasses with schema but no instances: basin",
                check(tmp.path()).nodes_with_issues[0].issues[0],
                unreadable("basin.ont.yml"),
                unreadable("gage.ont.yml"),
            )
        );
        assert_eq!(issues, 1);
    }

    /// In a projection every finding under the corpus names who wrote it, an instance's and a
    /// class file's alike; in an authored corpus none does.
    #[test]
    fn a_finding_in_a_projection_names_the_producer_and_one_in_an_authored_corpus_does_not() {
        let note = " — written by `site mirror`; fix it there and re-run the projection";
        let authored = repo_with(BROKEN_INSTANCE, BROKEN_SCHEMA);
        let r = check(authored.path());
        assert!(!r.nodes_with_issues[0].issues[0].text.contains("written by"));
        assert!(!r.classes_with_issues[0].issues[0]
            .text
            .contains("written by"));

        let projected = repo_with(BROKEN_INSTANCE, BROKEN_SCHEMA);
        std::fs::write(
            projected.path().join(".yidam/config.toml"),
            "[corpus]\nmode = \"projection\"\ngenerated_by = \"site mirror\"\n",
        )
        .unwrap();
        let r = check(projected.path());
        assert_eq!(
            r.nodes_with_issues[0].issues[0].text,
            format!(
                "{}{note}",
                check(authored.path()).nodes_with_issues[0].issues[0]
            )
        );
        assert_eq!(
            r.classes_with_issues[0].issues[0].text,
            format!(
                "{}{note}",
                check(authored.path()).classes_with_issues[0].issues[0]
            )
        );
    }
}
