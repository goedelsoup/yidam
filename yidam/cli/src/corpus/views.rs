//! The generated tables a yidam repository commits, rendered from what is on disk.
//!
//! [`crate::model`] renders each of them into the export bundle's `index/`, and the commands
//! that write them to their READMEs (`corpus-index`, `decisions-log`, `skills-index`) are
//! built on `model`, so they live below both.

use std::path::Path;

use super::{load_decisions, Corpus};
use crate::ignored::Ignored;
use crate::parse::parse_frontmatter;
use crate::walk::walk_md_files;

/// A path as a markdown link target: `/`-separated on every platform.
///
/// `Path::display` emits the host separator. This table is committed and then compared
/// byte-for-byte by CI, and a generator whose output depends on the machine it ran on
/// cannot be committed in a form CI reproduces.
pub(crate) fn slash_path(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Render the corpus index table.
///
/// `link_prefix` is prepended to each row's corpus-relative path. It exists because a
/// markdown link resolves against the directory of the file it sits in, not against the
/// repository root, and this table is written to two destinations at different depths:
/// the README inside the corpus directory (prefix `""`), and `index/corpus.md` in the
/// export bundle, whose corpus sits one directory over (prefix `"../corpus/"`).
///
/// It used to strip the repository root and hand the same string to both. In a derived
/// repository every row of the committed index resolved to `.yidam/corpus/.yidam/corpus/…`
/// — 84 dead links, and that repo's own link checker had to carry an exemption for them.
/// [`crate::cmd::corpus::render_open_questions`] *does* strip the root and is correct,
/// because the file it writes is the root README. One renderer serving two destinations is
/// what let this sit.
pub(crate) fn render_corpus_index(link_prefix: &str, corpus: &Corpus) -> String {
    if corpus.nodes().is_empty() {
        return "_No corpus instances yet._".to_string();
    }
    // `Claims` is verified / inference / open. It tells a reader how much of a node is
    // measured against how much is supposed, without opening the file.
    //
    // `Edges` is the same three over the node's links (#857), and it is a **column that
    // appears only where some node tags an edge**. Two figures rather than one because the
    // denominators differ — a node's claims are measured over its text, and an edge is in no
    // node's text — and hidden when empty because this table is committed and gated: a
    // permanent `—` column would redden `yidam regen --check` in every derived repository on
    // upgrade, over a distinction none of them had made.
    let with_edges = corpus
        .nodes()
        .iter()
        .any(|n| crate::claims::count_in_edges(&n.text).total() > 0);
    let (head, rule) = if with_edges {
        (
            "| Instance | Class | Label | Links out | Claims | Edges | Lines |",
            "|---|---|---|---|---|---|---|",
        )
    } else {
        (
            "| Instance | Class | Label | Links out | Claims | Lines |",
            "|---|---|---|---|---|---|",
        )
    };
    let mut rows = vec![head.to_string(), rule.to_string()];
    // Once, and from the corpus's own classes: a class file that git ignores is left out of a
    // committed block, as its nodes are (#3232), so its `type: claim` is not counted in one
    // checkout and missing in every clone.
    let fields = crate::claims::ClaimFields::from_classes(corpus.classes());
    for node in corpus.nodes() {
        let (path, text) = (&node.path, &node.text);
        // The count the JSON form reports and `status` adds up, by the same function (#3271).
        let claims = crate::claims::node_claims(node, &fields).cell();
        let edges = if with_edges {
            format!(" {} |", crate::claims::count_in_edges(text).cell())
        } else {
            String::new()
        };
        let inst = &node.inst;
        let class = inst.class.clone().unwrap_or_else(|| "—".to_string());
        let label = inst.label.clone().unwrap_or_else(|| "—".to_string());
        let links = inst.links.as_deref().unwrap_or_default().len();
        // The bytes the node was parsed from, rather than a third read of the same file.
        let lines = text.lines().count();
        let rel = path.strip_prefix(corpus.dir()).unwrap_or(path);
        let filename = path.file_name().unwrap_or_default().to_string_lossy();
        rows.push(format!(
            "| [{filename}]({link_prefix}{}) | {class} | {label} | {links} | {claims} |{edges} \
             {lines} |",
            slash_path(rel)
        ));
    }
    rows.join("\n")
}

/// The records under `decisions_dir`, read through the corpus model.
///
/// Read there rather than here since #1056: this module's own reader was
/// `yidam_core::yaml::from_str(&text).unwrap_or_default()`, which is the one construction #676 spent
/// itself removing — it turns a record nobody can read into a record that declares nothing, and
/// the log below then renders it with its file stem and an em dash. Going through
/// [`crate::corpus::DecisionRecord`] keeps the parse outcome attached to the record, so
/// `malformed-yaml` has a file to report and this log has one reader rather than a second one.
///
/// The directory is taken rather than a root because both callers hold one already, and `due`
/// resolves it from a path of its own.
pub(crate) fn records(decisions_dir: &Path) -> Vec<crate::corpus::DecisionRecord> {
    // The parent of `.yidam/decisions/`, which is what a repo-relative `rel` is relative to.
    // Only `malformed-yaml` reads it, and it opens the corpus rather than coming through here.
    let root = decisions_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or(decisions_dir);
    load_decisions(root, decisions_dir)
}

pub(crate) fn render_decisions_log(decisions_dir: &Path, left_out: &Ignored) -> String {
    let mut decisions = records(decisions_dir);
    decisions.retain(|d| !left_out.holds(&decisions_dir.join(d.filename())));
    if decisions.is_empty() {
        return "_No decisions recorded yet._".to_string();
    }
    let mut rows = vec![
        "| Decision | Summary |".to_string(),
        "|---|---|".to_string(),
    ];
    for d in &decisions {
        let summary = d
            .decision
            .summary
            .clone()
            .unwrap_or_else(|| "—".to_string());
        rows.push(format!("| [{}]({}) | {summary} |", d.id(), d.filename()));
    }
    rows.join("\n")
}

/// What a skill's `status:` says it is (#1063).
///
/// Seven derived repositories held 45 local skills, most of them stubs, and an index that
/// listed name and description could not say which: it read as 45 capabilities. **Absent is
/// `Unstated`, not `Built`.** Every skill written before the field existed is absent, and
/// reading them as built is the flattering direction — the one `obtained` took, and #1056 is
/// what it cost.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SkillStatus {
    Built,
    Stub,
    Unstated,
    /// A value that is neither word, reported as written so the typo is visible in the index.
    Other(String),
}

impl SkillStatus {
    /// Read by `skills-index` and by `lint`'s `skill-status-unstated` (#1182), so the two agree
    /// on what counts as stated.
    pub(crate) fn of(value: Option<&yidam_core::yaml::Value>) -> Self {
        use yidam_core::yaml::Value;
        match value {
            None | Some(Value::Null) => Self::Unstated,
            Some(Value::String(s)) if s == "built" => Self::Built,
            Some(Value::String(s)) if s == "stub" => Self::Stub,
            Some(Value::String(s)) => Self::Other(s.clone()),
            Some(other) => Self::Other(
                yidam_core::yaml::to_string(other)
                    .unwrap_or_default()
                    .trim()
                    .replace('\n', " "),
            ),
        }
    }

    fn cell(&self) -> &str {
        match self {
            Self::Built => "built",
            Self::Stub => "stub",
            Self::Unstated => "unstated",
            Self::Other(s) => s,
        }
    }
}

pub(crate) fn render_skills_index(skills_dir: &Path, left_out: &Ignored) -> String {
    let skills = left_out.keep(walk_md_files(skills_dir));
    if skills.is_empty() {
        return "_No domain-specific skills yet._".to_string();
    }
    let mut rows = vec![
        "| Skill | Status | Description |".to_string(),
        "|---|---|---|".to_string(),
    ];
    let mut statuses = Vec::with_capacity(skills.len());
    for path in &skills {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let fm = parse_frontmatter(&text);
        let name = fm.name.unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        });
        let status = SkillStatus::of(fm.status.as_ref());
        let desc = fm.description.unwrap_or_else(|| "—".to_string());
        let filename = path.file_name().unwrap_or_default().to_string_lossy();
        rows.push(format!(
            "| [{name}]({filename}) | {} | {desc} |",
            status.cell()
        ));
        statuses.push(status);
    }
    format!("{}\n\n{}", status_summary(&statuses), rows.join("\n"))
}

/// The line above the table: how many of the listed skills an agent can actually follow.
///
/// A count and not only the column, because the column is what a reader scanning 45 rows
/// does not add up — and the total is the number the index used to leave standing alone.
fn status_summary(statuses: &[SkillStatus]) -> String {
    let count = |want: &SkillStatus| statuses.iter().filter(|s| *s == want).count();
    let other = statuses
        .iter()
        .filter(|s| matches!(s, SkillStatus::Other(_)))
        .count();
    let total = statuses.len();
    let noun = if total == 1 { "skill" } else { "skills" };
    let mut parts = vec![
        format!("{} built", count(&SkillStatus::Built)),
        format!("{} stub", count(&SkillStatus::Stub)),
        format!("{} unstated", count(&SkillStatus::Unstated)),
    ];
    if other > 0 {
        parts.push(format!("{other} neither `built` nor `stub`"));
    }
    format!("{total} {noun}: {}.", parts.join(", "))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn node(dir: &Path, class: &str, name: &str) {
        let d = dir.join(class);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join(format!("{name}.yml")),
            format!("class: {class}\nlabel: {name}\nlinks:\n  - target: other.yml\n"),
        )
        .unwrap();
    }

    /// Every link in a generated table is resolved against the directory the table is
    /// written into — which is what a reader's markdown client does.
    ///
    /// The defect this pins passed a prefix check: the rows *contained* the right path,
    /// spelled from the wrong place. Assert by resolving, never by string-matching.
    pub(crate) fn assert_links_resolve(rendered: &str, from_dir: &Path) {
        let mut checked = 0;
        for line in rendered.lines() {
            let Some(open) = line.find("](") else {
                continue;
            };
            let rest = &line[open + 2..];
            let Some(close) = rest.find(')') else {
                continue;
            };
            let target = from_dir.join(&rest[..close]);
            assert!(
                target.exists(),
                "link {:?} does not resolve from {:?} (tried {:?})",
                &rest[..close],
                from_dir,
                target
            );
            checked += 1;
        }
        assert!(checked > 0, "no links found in:\n{rendered}");
    }

    #[test]
    fn index_links_resolve_from_the_corpus_readme() {
        let tmp = tempfile::tempdir().unwrap();
        let corpus = tmp.path().join(".yidam").join("corpus");
        node(&corpus, "person", "alpha");
        node(&corpus, "event", "beta");

        // The README lives in `corpus/`, so that is the directory its links resolve from.
        assert_links_resolve(&render_corpus_index("", &Corpus::open(tmp.path())), &corpus);
    }

    /// The bundle lays the same table out at `index/corpus.md` with the nodes at
    /// `corpus/<class>/<file>`, so its links are one directory up and over.
    #[test]
    fn index_links_resolve_from_the_bundle_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let corpus = tmp.path().join(".yidam").join("corpus");
        node(&corpus, "person", "alpha");

        let bundle = tmp.path().join("bundle");
        std::fs::create_dir_all(bundle.join("index")).unwrap();
        std::fs::create_dir_all(bundle.join("corpus").join("person")).unwrap();
        std::fs::write(bundle.join("corpus").join("person").join("alpha.yml"), "x").unwrap();

        assert_links_resolve(
            &render_corpus_index("../corpus/", &Corpus::open(tmp.path())),
            &bundle.join("index"),
        );
    }

    /// A row's link is `/`-separated whatever the host does, because the rendered table is
    /// committed and CI compares it byte-for-byte.
    #[test]
    fn link_targets_are_slash_separated() {
        let tmp = tempfile::tempdir().unwrap();
        let corpus = tmp.path().join(".yidam").join("corpus");
        node(&corpus, "person", "alpha");

        let rendered = render_corpus_index("", &Corpus::open(tmp.path()));
        assert!(rendered.contains("(person/alpha.yml)"), "{rendered}");
        assert!(!rendered.contains('\\'), "{rendered}");
    }

    /// A finding record on a node is not a claim the node makes (#2360): the `Claims` cell
    /// counts the node's own tags and none quoted in a record's `detail`.
    #[test]
    fn the_claims_cell_counts_no_tag_a_finding_record_holds() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".yidam").join("corpus").join("concept");
        std::fs::create_dir_all(&dir).unwrap();
        let bare =
            "class: concept\nlabel: Canyon\ndescription: |\n  It measures flow. [inference]\n";
        let carried = crate::findings::fixture::carrying(bare, crate::findings::fixture::LOADED);
        std::fs::write(dir.join("canyon.yml"), &carried).unwrap();

        let rendered = render_corpus_index("", &Corpus::open(tmp.path()));
        let own = crate::claims::count_in_source(bare).cell();
        assert_ne!(own, crate::claims::count_in_source(&carried).cell());
        assert!(rendered.contains(&format!("| {own} |")), "{rendered}");
    }

    /// The whole table, byte for byte, where no edge carries a tag and so no `Edges` column
    /// shows. The report golden holds the other branch.
    #[test]
    fn the_index_without_tagged_edges_has_no_edges_column() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(
            render_corpus_index("", &Corpus::open(tmp.path())),
            "_No corpus instances yet._"
        );

        let corpus = tmp.path().join(".yidam").join("corpus");
        node(&corpus, "person", "alpha");
        assert_eq!(
            render_corpus_index("../", &Corpus::open(tmp.path())),
            "| Instance | Class | Label | Links out | Claims | Lines |\n\
             |---|---|---|---|---|---|\n\
             | [alpha.yml](../person/alpha.yml) | person | alpha | 1 | — | 4 |"
        );
    }

    /// An instance that declares no `class:` has a cell that says so with an em dash, the same
    /// mark the label and description columns use, and not an empty cell or a hyphen.
    #[test]
    fn an_instance_with_no_class_reads_as_an_em_dash_in_the_class_column() {
        let tmp = tempfile::tempdir().unwrap();
        let corpus = tmp.path().join(".yidam").join("corpus");
        let dir = corpus.join("person");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("alpha.yml"),
            "label: alpha\nlinks:\n  - target: o.yml\n",
        )
        .unwrap();
        assert_eq!(
            render_corpus_index("", &Corpus::open(tmp.path())),
            "| Instance | Class | Label | Links out | Claims | Lines |\n\
             |---|---|---|---|---|---|\n\
             | [alpha.yml](person/alpha.yml) | — | alpha | 1 | — | 3 |"
        );
    }

    fn index(skills: &[(&str, &str)]) -> String {
        let dir = tempfile::tempdir().unwrap();
        for (file, text) in skills {
            std::fs::write(dir.path().join(file), text).unwrap();
        }
        render_skills_index(dir.path(), &Ignored::default())
    }

    /// The four answers, each in its own row, and the count above them adding up to the rows.
    #[test]
    fn the_index_reports_each_skill_status_and_counts_them() {
        let out = index(&[
            ("a.md", "---\nname: a\nstatus: built\n---\n"),
            ("b.md", "---\nname: b\nstatus: stub\n---\n"),
            ("c.md", "---\nname: c\n---\n"),
            ("d.md", "---\nname: d\nstatus: done\n---\n"),
        ]);
        assert!(out.contains("| [a](a.md) | built |"), "{out}");
        assert!(out.contains("| [b](b.md) | stub |"), "{out}");
        assert!(out.contains("| [c](c.md) | unstated |"), "{out}");
        assert!(out.contains("| [d](d.md) | done |"), "{out}");
        assert!(
            out.starts_with("4 skills: 1 built, 1 stub, 1 unstated, 1 neither `built` nor `stub`."),
            "{out}"
        );
    }

    /// The regression the field exists to prevent: a skill that never said is not counted
    /// as a capability. Absent, and a file with no frontmatter at all, are both `unstated`.
    #[test]
    fn a_skill_that_does_not_say_is_not_read_as_built() {
        let out = index(&[("a.md", "---\nname: a\n---\n"), ("b.md", "# prose only\n")]);
        assert!(
            out.starts_with("2 skills: 0 built, 0 stub, 2 unstated."),
            "{out}"
        );
    }

    /// The count line puts each number against its own word. Every other test gives `built`
    /// and `stub` the same count, so a line that swapped them would read the same.
    #[test]
    fn the_count_line_gives_built_and_stub_their_own_counts() {
        let out = index(&[
            ("a.md", "---\nname: a\nstatus: built\n---\n"),
            ("b.md", "---\nname: b\nstatus: built\n---\n"),
            ("c.md", "---\nname: c\nstatus: stub\n---\n"),
        ]);
        assert!(
            out.starts_with("3 skills: 2 built, 1 stub, 0 unstated.\n\n"),
            "{out}"
        );
    }

    /// A non-string `status:` must not cost the skill its name — which it would, typed as a
    /// `String`, because the whole header would fail to parse.
    #[test]
    fn a_non_string_status_keeps_the_rest_of_the_header() {
        let out = index(&[("a.md", "---\nname: kept\nstatus: true\n---\n")]);
        assert!(out.contains("| [kept](a.md) | true |"), "{out}");
    }

    /// The whole index, byte for byte: the count, a blank line, then one row per skill in
    /// filename order, named by `name:` or else its stem, with an em dash for no description.
    #[test]
    fn the_index_is_the_count_then_the_table() {
        let out = index(&[
            ("b.md", "---\nstatus: stub\n---\n"),
            (
                "a.md",
                "---\nname: alpha\nstatus: built\ndescription: Does a\n---\n",
            ),
        ]);
        assert_eq!(
            out,
            "2 skills: 1 built, 1 stub, 0 unstated.\n\n\
             | Skill | Status | Description |\n\
             |---|---|---|\n\
             | [alpha](a.md) | built | Does a |\n\
             | [b](b.md) | stub | — |"
        );
    }

    #[test]
    fn an_empty_directory_says_so_and_counts_nothing() {
        assert_eq!(index(&[]), "_No domain-specific skills yet._");
    }

    /// One row per record in filename order, named by its `id:` or else its stem, linked by its
    /// filename, with an em dash for a record that gives no summary.
    #[test]
    fn the_decisions_log_lists_each_record_by_its_name_in_filename_order() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".yidam/decisions");
        assert_eq!(
            render_decisions_log(&dir, &Ignored::default()),
            "_No decisions recorded yet._"
        );

        std::fs::create_dir_all(&dir).unwrap();
        for (file, text) in [
            ("0003-gamma.yml", "id: drop-gamma\n"),
            ("0001-alpha.yml", "summary: Alpha first\n"),
            ("0002-beta.yml", "id: adopt-beta\nsummary: Beta wins\n"),
        ] {
            std::fs::write(dir.join(file), text).unwrap();
        }
        assert_eq!(
            render_decisions_log(&dir, &Ignored::default()),
            "| Decision | Summary |\n|---|---|\n\
             | [0001-alpha](0001-alpha.yml) | Alpha first |\n\
             | [adopt-beta](0002-beta.yml) | Beta wins |\n\
             | [drop-gamma](0003-gamma.yml) | — |"
        );
    }
}
