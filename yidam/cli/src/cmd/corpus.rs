use anyhow::Result;

use super::regen::say_of;
use crate::corpus::graph_check::{graph_check_data, render_graph_check_text, GraphCheckReport};
use crate::corpus::views::{render_corpus_index, slash_path};
use crate::corpus::Corpus;
use crate::regen::update_file_regen;

pub(crate) mod args;

/// Render the open-questions list.
///
/// Root-relative, and correct: [`open_questions`] writes it into the root README, so the
/// directory a link resolves against *is* the root. The asymmetry with
/// [`render_corpus_index`] is the point — each renderer is relative to where its output
/// lands, and neither may assume the other's depth.
pub(crate) fn render_open_questions(corpus: &Corpus) -> String {
    let root = corpus.root();
    let fields = crate::claims::ClaimFields::from_classes(corpus.classes());
    // Owed entries first, then the unanswerable ones under their own heading (RFC-0061 §2.5).
    // The grouping is presentation only: `--format json` keeps one list in today's order.
    let (mut items, mut terminal) = (Vec::new(), Vec::new());
    let mut place = |line: String, t: crate::claims::Terminal| match t.unanswerable {
        Some(_) => terminal.push(format!("{line} — {}", t.reasons.join("; "))),
        None if t.reasons.is_empty() => items.push(line),
        None => items.push(format!(
            "{line} (unanswerable in part: {})",
            t.reasons.join("; ")
        )),
    };
    for node in corpus.nodes() {
        let (path, text) = (&node.path, &node.text);
        let label = node.inst.label.clone().unwrap_or_default();
        let class = node.inst.class.clone().unwrap_or_default();
        let rel = path.strip_prefix(root).unwrap_or(path);
        let fields = fields.for_class(&class);
        if crate::claims::has_open_claim(&label, text, fields) {
            place(
                format!("- [{label}]({})", slash_path(rel)),
                crate::claims::Terminal::of_node(&label, text, fields),
            );
        }
        // An edge tagged `open` is a question in its own right (#857), and it is listed as
        // one rather than promoting the node that authors it: a node may author a dozen
        // edges, and a line that said only *this node has something open* would send the
        // reader to find out which. The link still points at the node, because that is the
        // file the edge is written in.
        for claim in crate::claims::edge_claims(text) {
            if claim.standing != "open" {
                continue;
            }
            let t = crate::claims::Terminal::of_edge(&claim);
            place(
                format!("- [{label}]({}) — `{}`", slash_path(rel), claim.text),
                t,
            );
        }
    }
    // After the nodes, and among the owed: a record is never terminal. By its check and not its
    // words, which may hold a link that would not resolve from here.
    for q in class_questions(corpus) {
        items.push(format!("- [{}]({}) — `{}`", q.label, q.file, q.check));
    }
    // A corpus with no terminal claim renders exactly what it rendered before, so no README
    // churns on the upgrade.
    let mut out = match (items.is_empty(), terminal.is_empty()) {
        (true, true) => "_No open questions._".to_string(),
        (true, false) => "_No owed questions._".to_string(),
        (false, _) => items.join("\n"),
    };
    if !terminal.is_empty() {
        out.push_str("\n\nUnanswerable, and off the questions clock:\n\n");
        out.push_str(&terminal.join("\n"));
    }
    // Questions this repository put to the corpora it depends on (#1467), listed beside its
    // own questions rather than mixed into them. An ask is open on the far side, and an
    // undecided claim here is not the same thing. A repository with no open asks renders
    // exactly what it rendered before, so no README churns on the upgrade.
    let mut asks = open_asks(root);
    asks.retain(|a| !corpus.left_out().names(&a.ask));
    if !asks.is_empty() {
        out.push_str("\n\nAsked of the corpora this one depends on:\n\n");
        let lines: Vec<String> = asks
            .iter()
            .map(|a| {
                let at = a
                    .node
                    .as_deref()
                    .map(|n| format!(" `{n}`"))
                    .unwrap_or_default();
                format!(
                    "- [{}]({}) — `{}`{at} at `{}`",
                    a.title, a.ask, a.package, a.pin
                )
            })
            .collect();
        out.push_str(&lines.join("\n"));
    }
    out
}

/// Every open finding record a class file holds, in file order.
///
/// Records and nothing else: an `[open]` in a class's prose is about what the class means, and
/// no claim of the corpus.
pub(crate) fn class_questions(corpus: &Corpus) -> Vec<ClassQuestion> {
    corpus
        .classes()
        .iter()
        .flat_map(|c| {
            crate::findings::parse(&c.text)
                .into_iter()
                .filter(crate::findings::Finding::is_open)
                .map(|f| ClassQuestion {
                    file: c.rel.clone(),
                    label: if c.label.is_empty() {
                        c.name.clone()
                    } else {
                        c.label.clone()
                    },
                    id: f.id,
                    check: f.check,
                    question: f.detail,
                })
        })
        .collect()
}

/// The open asks under `.yidam/asks/`, as `open-questions` lists them.
///
/// An ask that `lint` would reject is left out: one with no package or no pin cannot say what
/// it is waiting on, and listing it would present a malformed record as a question.
pub(crate) fn open_asks(root: &std::path::Path) -> Vec<OpenAsk> {
    crate::asks::read(root)
        .into_iter()
        .filter(crate::asks::Ask::is_open)
        .filter_map(|a| {
            Some(OpenAsk {
                package: a.package.clone()?,
                pin: a.header.pin.clone().filter(|p| !p.trim().is_empty())?,
                node: a.header.node.clone(),
                title: a.title.clone(),
                ask: a.rel.clone(),
            })
        })
        .collect()
}

/// One row of the corpus index.
#[derive(Debug, serde::Serialize)]
pub struct IndexRow {
    pub node: String,
    pub class: String,
    pub label: String,
    pub links_out: usize,
    pub claims_verified: usize,
    pub claims_inference: usize,
    pub claims_open: usize,
    /// The same three over the node's **edges** (#857) — its links' `claim_tag`.
    ///
    /// Three more fields rather than three larger ones: a consumer that adds them gets the
    /// corpus-wide total, and one that does not keeps the number it has been reading. Folding
    /// them in would have moved every derived repository's figures to describe a denominator
    /// nobody asked for.
    pub edge_claims_verified: usize,
    pub edge_claims_inference: usize,
    pub edge_claims_open: usize,
    pub lines: usize,
}

#[derive(Debug, serde::Serialize)]
pub struct CorpusIndexReport {
    /// Repository-relative corpus root, so a consumer building a path from a row does not
    /// have to hardcode `.yidam/corpus`. Rows are relative to *this*.
    pub corpus_dir: String,
    pub nodes: Vec<IndexRow>,
}

pub(crate) fn corpus_index_data(corpus: &Corpus) -> CorpusIndexReport {
    let fields = crate::claims::ClaimFields::from_classes(corpus.classes());
    let nodes = corpus
        .nodes()
        .iter()
        .map(|node| {
            let (path, text, inst) = (&node.path, &node.text, &node.inst);
            let claims = crate::claims::node_claims(node, &fields);
            let edges = crate::claims::count_in_edges(text);
            let rel = path.strip_prefix(corpus.dir()).unwrap_or(path);
            IndexRow {
                node: slash_path(rel),
                class: inst.class.clone().unwrap_or_else(|| "—".to_string()),
                label: inst.label.clone().unwrap_or_else(|| "—".to_string()),
                links_out: inst.links.as_deref().unwrap_or_default().len(),
                claims_verified: claims.verified,
                claims_inference: claims.inference,
                claims_open: claims.open,
                edge_claims_verified: edges.verified,
                edge_claims_inference: edges.inference,
                edge_claims_open: edges.open,
                // The bytes the node was parsed from — see [`render_corpus_index`].
                lines: text.lines().count(),
            }
        })
        .collect();
    CorpusIndexReport {
        corpus_dir: slash_path(
            corpus
                .dir()
                .strip_prefix(corpus.root())
                .unwrap_or(corpus.dir()),
        ),
        nodes,
    }
}

#[derive(Debug, serde::Serialize)]
pub struct OpenQuestion {
    pub node: String,
    pub label: String,
    /// `node` or `edge` — which of the two asked it (#857).
    ///
    /// On every entry rather than only the new ones, so a consumer tells the two apart by
    /// reading a field rather than by noticing that `relationship` is missing.
    pub scope: &'static str,
    /// The edge's relationship and target, for a `scope: edge` question. `None` for a node's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relationship: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// `unanswerable` and `reasons` (RFC-0061). Both absent on an entry with no terminal claim,
    /// which is every entry in a corpus that has not written the form.
    #[serde(flatten)]
    pub terminal: crate::claims::Terminal,
}

/// A question carried in a class file, as `yidam propose` records one.
#[derive(Debug, serde::Serialize)]
pub struct ClassQuestion {
    /// Repo-relative path of the class file.
    pub file: String,
    /// The class's label, or its name where it has none.
    pub label: String,
    /// The record's id, which tells two on one class file apart.
    pub id: String,
    /// The check it was opened from, such as `usage/class-unpopulated/well`.
    pub check: String,
    /// The record's words.
    pub question: String,
}

/// A question this repository put to a corpus it depends on (#1467).
#[derive(Debug, serde::Serialize)]
pub struct OpenAsk {
    /// Repo-relative path of the ask, under `.yidam/asks/<package>/`.
    pub ask: String,
    /// The dependency it is addressed to, as `.yidam/tonpa.toml` names it.
    pub package: String,
    /// The far-side node it is about. `None` for a question to the corpus as a whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// The far side's commit the question was read against.
    pub pin: String,
    /// The ask's first heading, or its file stem.
    pub title: String,
}

#[derive(Debug, serde::Serialize)]
pub struct OpenQuestionsReport {
    pub open_questions: Vec<OpenQuestion>,
    /// Questions carried in class files, one entry per record.
    ///
    /// Beside `open_questions` and not in it: that list is the MCP tool's, whose arms are frozen
    /// in `tools.json`, and an entry only this command lists would make the two disagree.
    pub class_questions: Vec<ClassQuestion>,
    /// Questions addressed to other corpora, kept beside this one's own and never counted in
    /// them: whether one is settled is decided on the far side.
    pub asks: Vec<OpenAsk>,
}

pub(crate) fn open_questions_data(corpus: &Corpus) -> OpenQuestionsReport {
    let root = corpus.root();
    let fields = crate::claims::ClaimFields::load(corpus.dir());
    let mut open_questions = Vec::new();
    for node in corpus.nodes() {
        let (path, text) = (&node.path, &node.text);
        let label = node.inst.label.clone().unwrap_or_default();
        let class = node.inst.class.clone().unwrap_or_default();
        let rel = path.strip_prefix(root).unwrap_or(path);
        if crate::claims::has_open_claim(&label, text, fields.for_class(&class)) {
            open_questions.push(OpenQuestion {
                node: slash_path(rel),
                label: label.clone(),
                scope: "node",
                relationship: None,
                target: None,
                terminal: crate::claims::Terminal::of_node(&label, text, fields.for_class(&class)),
            });
        }
        // See [`render_open_questions`]: the edge is the subject, and the triple is what it
        // asserted. The label stays the node's, because that is where the reader opens.
        for claim in crate::claims::edge_claims(text) {
            if claim.standing != "open" {
                continue;
            }
            let terminal = crate::claims::Terminal::of_edge(&claim);
            open_questions.push(OpenQuestion {
                node: slash_path(rel),
                label: label.clone(),
                scope: "edge",
                relationship: claim.relationship,
                target: claim.target,
                terminal,
            });
        }
    }
    OpenQuestionsReport {
        open_questions,
        class_questions: class_questions(corpus),
        asks: open_asks(root),
    }
}

pub fn corpus_index(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let read = Corpus::open(&crate::paths::resolve_root(root)?);
    if format.is_json() {
        return crate::report::emit(read.root(), corpus_index_data(&read));
    }
    corpus_index_from(&read, true)
}

/// The generator of the block, over the corpus it is given: see [`say_of`].
pub(crate) fn corpus_index_from(read: &Corpus, report: bool) -> Result<()> {
    // Prefix "": the README this writes to sits in `corpus/`, so a row's path relative
    // to `corpus/` is already the link a reader's client resolves.
    let content = say_of(read, report, |c| Ok(render_corpus_index("", c)))?;
    update_file_regen(
        &read.dir().join("README.md"),
        "yidam corpus-index",
        &content,
    )
}

pub fn open_questions(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let read = Corpus::open(&crate::paths::resolve_root(root)?);
    if format.is_json() {
        return crate::report::emit(read.root(), open_questions_data(&read));
    }
    open_questions_from(&read, true)
}

/// The generator of the block, over the corpus it is given: see [`say_of`].
pub(crate) fn open_questions_from(read: &Corpus, report: bool) -> Result<()> {
    let content = say_of(read, report, |c| Ok(render_open_questions(c)))?;
    update_file_regen(
        &read.root().join("README.md"),
        "yidam open-questions",
        &content,
    )
}

pub fn graph_check(
    root: Option<&std::path::Path>,
    format: crate::annotate::GateFormat,
) -> Result<()> {
    if format.is_annotated() {
        return crate::annotate::finish(format, || graph_check_run(root));
    }
    let root = crate::paths::resolve_root(root)?;
    // Before anything is counted: a gate that cannot see the repository must say so rather
    // than report the nothing it found as a clean bill of health. See `require_yidam_repo`.
    crate::paths::require_yidam_repo(&root)?;
    let corpus = Corpus::open(&root);
    let data = graph_check_data(&corpus);
    let failure = graph_check_failure(&data);

    if format.is_json() {
        crate::report::emit(&root, data)?;
    } else {
        println!("{}", render_graph_check_text(&data, corpus.dir()));
    }

    // The gate, shared: the verdict cannot depend on the rendering.
    match failure {
        None => Ok(()),
        Some(why) => Err(crate::report::GateFailed::saying(why).into()),
    }
}

/// Why the gate failed, or `None`. Both counts are named in the message rather than summed,
/// because they are findings about different things and a single number would leave a reader
/// guessing which.
fn graph_check_failure(data: &GraphCheckReport) -> Option<String> {
    match (data.nodes_with_issues.len(), data.classes_with_issues.len()) {
        (0, 0) => None,
        (n, 0) => Some(format!("{n} instance(s) have issues")),
        (0, c) => Some(format!("{c} class file(s) could not be read")),
        (n, c) => Some(format!(
            "{n} instance(s) have issues and {c} class file(s) could not be read"
        )),
    }
}

/// [`graph_check`]'s findings, placed for a forge (#2540).
///
/// Every one is an error, whatever `lint` declares its check at, because every one fails this
/// gate.
fn graph_check_run(root: Option<&std::path::Path>) -> Result<crate::annotate::Run> {
    use crate::annotate::{Finding, Level, Placer, Rule, Run};
    use crate::cmd::lint::{json::span_for, model::SpanScope};

    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    let corpus = Corpus::open(&root);
    let data = graph_check_data(&corpus);
    let placer = Placer::new(&root);

    let rules = crate::corpus::graph_check::CHECKS
        .iter()
        .filter_map(|id| crate::cmd::lint::spec(id))
        .map(|s| Rule {
            id: s.id,
            title: s.title,
            rationale: s.rationale,
            level: Level::Error,
        })
        .collect();
    let mut findings = Vec::new();
    for n in data
        .classes_with_issues
        .iter()
        .chain(&data.nodes_with_issues)
    {
        for issue in &n.issues {
            let scope = match crate::corpus::graph_check::ABOUT_LINKS.contains(&issue.check) {
                true => SpanScope::Links,
                false => SpanScope::Body,
            };
            findings.push(Finding {
                rule: issue.check,
                level: Level::Error,
                baselined: false,
                node: n.node.clone(),
                path: placer.place(&n.node),
                line: span_for(&root, &n.node, &issue.text, scope).map(|s| s.line),
                detail: issue.text.clone(),
            });
        }
    }

    let mut notes = Vec::new();
    if !data.classes_without_instances.is_empty() {
        notes.push(format!(
            "graph-check: classes with schema but no instances: {}",
            data.classes_without_instances.join(", ")
        ));
    }
    let failure = graph_check_failure(&data);
    let passed = failure.is_none();
    let verdict = failure.unwrap_or_else(|| match data.corpus_empty {
        true => format!("no corpus content found in {}", corpus.dir().display()),
        false => format!(
            "{} instances across {} classes, all clean",
            data.total_instances, data.classes_defined
        ),
    });
    Ok(Run {
        gate: "graph-check",
        rules,
        findings,
        notes,
        verdict: match passed {
            true => format!("graph-check: {verdict}"),
            // The text route's error, word for word.
            false => verdict,
        },
        passed,
    })
}

/// `yidam open-questions`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct OpenQuestionsArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl OpenQuestionsArgs {
    /// Run `yidam open-questions` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| open_questions(self.root.as_deref(), self.format.value))
    }
}

/// `yidam corpus-index`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct CorpusIndexArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl CorpusIndexArgs {
    /// Run `yidam corpus-index` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| corpus_index(self.root.as_deref(), self.format.value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::graph_check::tests::{
        check, repo_with, BROKEN_INSTANCE, BROKEN_SCHEMA, SOUND_INSTANCE, SOUND_SCHEMA,
    };
    use crate::corpus::views::tests::assert_links_resolve;

    /// **The sharper assertion from #721**: `lint` and `graph-check` on the identical
    /// corpus must not disagree about whether a file is readable.
    ///
    /// Two commands describing the same file two different ways is worse than either answer
    /// on its own, and it is the state this repository was in — `lint` reporting one
    /// `malformed-yaml` finding while `graph-check` reported three findings that the file
    /// refutes. Written against both reports rather than against either one's wording, so
    /// it stays true if either changes how it phrases the finding.
    #[test]
    fn lint_and_graph_check_agree_about_which_files_are_readable() {
        for (instance, schema) in [
            (SOUND_INSTANCE, SOUND_SCHEMA),
            (BROKEN_INSTANCE, SOUND_SCHEMA),
            (SOUND_INSTANCE, BROKEN_SCHEMA),
            (BROKEN_INSTANCE, BROKEN_SCHEMA),
        ] {
            let tmp = repo_with(instance, schema);
            let root = tmp.path();

            let lint_says: std::collections::BTreeSet<String> =
                crate::cmd::lint::run_checks(root, &crate::cmd::lint::Options::default())
                    .into_iter()
                    .find(|c| c.id == "malformed-yaml")
                    .expect("malformed-yaml reports even when it passes")
                    .violations
                    .iter()
                    .map(|v| crate::paths::slash_str(&v.node))
                    .collect();

            let r = check(root);
            let graph_says: std::collections::BTreeSet<String> = r
                .nodes_with_issues
                .iter()
                .chain(r.classes_with_issues.iter())
                .filter(|n| n.issues.iter().any(|i| i.text.starts_with("unreadable: ")))
                .map(|n| n.node.clone())
                .collect();

            assert_eq!(
                lint_says, graph_says,
                "lint and graph-check disagree about which files are readable"
            );
        }
    }

    /// Hold the three counts of each node together: the table's `Claims` cell, the JSON row and
    /// what `status` adds up. Returns how many nodes the prose alone would count differently,
    /// which is how many could have shown the table's old count to be wrong.
    fn assert_every_claim_count_agrees(corpus: &Corpus) -> usize {
        use crate::claims::{
            count_edges_of, count_in_node, status_counts, ClaimCounts, ClaimFields,
        };
        let table = render_corpus_index("", corpus);
        let with_edges = table.starts_with("| Instance | Class | Label | Links out | Claims | E");
        let json = corpus_index_data(corpus).nodes;
        let rows: Vec<&str> = table.lines().skip(2).collect();
        assert_eq!(
            (rows.len(), json.len()),
            (corpus.nodes().len(), corpus.nodes().len())
        );
        let fields = ClaimFields::from_classes(corpus.classes());
        let mut structural = 0;
        for ((node, row), json) in corpus.nodes().iter().zip(rows).zip(json) {
            let counts = ClaimCounts {
                verified: json.claims_verified,
                inference: json.claims_inference,
                open: json.claims_open,
            };
            let declared = fields.for_class(node.inst.class.as_deref().unwrap_or_default());
            assert_eq!(counts, status_counts(node, declared).1, "{}", node.rel);
            assert_eq!(counts, count_in_node(&node.text, declared), "{}", node.rel);
            let edges = match with_edges {
                true => format!(" {} |", count_edges_of(&node.inst).cell()),
                false => String::new(),
            };
            let tail = format!("| {} |{edges} {} |", counts.cell(), json.lines);
            assert!(row.ends_with(&tail), "{}: {row} has no {tail}", node.rel);
            structural += usize::from(counts != count_in_node(&node.text, &[]));
        }
        structural
    }

    /// The table, the JSON and `status` count the same claims on each node of every example
    /// (#3271). The table read a node's prose and not the properties its class declares.
    #[test]
    fn every_example_index_counts_the_claims_its_json_and_status_do() {
        let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let (mut corpora, mut structural) = (0, 0);
        for entry in std::fs::read_dir(&examples).unwrap() {
            let root = entry.unwrap().path();
            if !root.join(".yidam").join("corpus").is_dir() {
                continue;
            }
            structural += assert_every_claim_count_agrees(&Corpus::open(&root));
            corpora += 1;
        }
        assert!(corpora > 0, "no example under {}", examples.display());
        assert!(
            structural > 0,
            "no example node holds a claim outside its prose, so this held nothing"
        );
    }

    /// The shapes the examples do not all hold, each with the count it should have.
    #[test]
    fn the_index_counts_every_shape_of_claim_as_its_json_does() {
        let record = crate::findings::fixture::carrying(
            "class: lead\ndescription: Seen. [inference]\n",
            crate::findings::fixture::LOADED,
        );
        let nodes = [
            ("both", "class: lead\ndescription: Paid. [open]\nproperties:\n  standing: open\n", "0v / 0i / 2o"),
            ("bracketed", "class: lead\nproperties:\n  standing: '[verified]'\n", "1v / 0i / 0o"),
            ("entries", "class: lead\nproperties:\n  effects:\n    - tag: open\n    - tag: inference\n", "0v / 1i / 1o"),
            ("scoped", "class: lead\ndescription: Paid. [verified — as introduced]\nproperties:\n  standing: '[open — as amended]'\n", "1v / 0i / 1o"),
            ("record", &record, "0v / 1i / 0o"),
            ("edge", "class: lead\nproperties:\n  standing: verified\nlinks:\n  - target: both.yml\n    relationship: cites\n    claim_tag: '[open]'\n", "1v / 0i / 0o"),
            ("bare", "class: place\ndescription: Here. [verified]\nproperties:\n  standing: open\n", "1v / 0i / 0o"),
            ("no-class-file", "class: nobody\ndescription: Here. [verified]\nproperties:\n  standing: open\n", "1v / 0i / 0o"),
            ("no-class", "description: Here. [verified]\nproperties:\n  standing: open\n", "1v / 0i / 0o"),
            ("unreadable", "class: lead\ndescription: |\n  Here. [verified]\nproperties: {standing: open\n", "1v / 0i / 0o"),
            ("plain", "class: lead\nlabel: nothing claimed\n", "—"),
        ];
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".yidam").join("corpus");
        std::fs::create_dir_all(dir.join("lead")).unwrap();
        std::fs::write(
            dir.join("lead.ont.yml"),
            "class: lead\nproperties:\n  - name: standing\n    type: claim\n  - name: effects\n    type: list\n    fields:\n      - name: tag\n        type: claim\n",
        )
        .unwrap();
        std::fs::write(dir.join("place.ont.yml"), "class: place\nlabel: Place\n").unwrap();
        std::fs::write(dir.join("broken.ont.yml"), "class: [\n").unwrap();
        for (name, text, _) in &nodes {
            std::fs::write(dir.join("lead").join(format!("{name}.yml")), text).unwrap();
        }

        let corpus = Corpus::open(tmp.path());
        assert_every_claim_count_agrees(&corpus);
        let table = render_corpus_index("", &corpus);
        for (name, _, cell) in nodes {
            let row = table
                .lines()
                .find(|l| l.contains(&format!("(lead/{name}.yml)")))
                .unwrap_or_else(|| panic!("no row for {name}:\n{table}"));
            assert!(row.contains(&format!("| {cell} |")), "{name}: {row}");
        }
    }

    /// Unanswerable entries are listed after the owed ones with their reasons, and the JSON
    /// keeps one list in today's order with two fields that are absent where nothing is
    /// terminal (RFC-0061 §2.5).
    #[test]
    fn unanswerable_questions_are_grouped_after_the_owed_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let d = root.join(".yidam/corpus/concept");
        std::fs::create_dir_all(&d).unwrap();
        for (name, body) in [
            ("a.yml", "it is [open — unanswerable: superseded]"),
            (
                "b.yml",
                "it is [open] and [open — unanswerable: out of scope]",
            ),
            ("c.yml", "it is [open]"),
        ] {
            std::fs::write(
                d.join(name),
                format!("class: concept\nlabel: {name}\ndescription: \"{body}\"\n"),
            )
            .unwrap();
        }
        let corpus = Corpus::open(root);

        let text = render_open_questions(&corpus);
        let (owed, terminal) = text
            .split_once("Unanswerable, and off the questions clock:")
            .unwrap_or_else(|| panic!("no unanswerable heading:\n{text}"));
        assert!(
            owed.contains("b.yml) (unanswerable in part: out of scope)"),
            "{text}"
        );
        assert!(
            owed.contains("c.yml)\n") || owed.trim_end().ends_with("c.yml)"),
            "{text}"
        );
        assert!(!owed.contains("a.yml"), "{text}");
        assert!(terminal.contains("a.yml) — superseded"), "{text}");

        let json = serde_json::to_value(open_questions_data(&corpus)).unwrap();
        let entries = json["open_questions"].as_array().unwrap();
        let by = |n: &str| {
            entries
                .iter()
                .find(|e| e["node"].as_str().unwrap().ends_with(n))
                .unwrap()
                .clone()
        };
        assert_eq!(entries.len(), 3);
        assert_eq!(by("a.yml")["unanswerable"], "superseded");
        assert_eq!(by("a.yml")["reasons"], serde_json::json!(["superseded"]));
        assert!(by("b.yml").get("unanswerable").is_none());
        assert_eq!(by("b.yml")["reasons"], serde_json::json!(["out of scope"]));
        assert!(by("c.yml").get("reasons").is_none());
    }

    /// The root README's list is root-relative, and that is correct rather than
    /// inconsistent: it is written to the root.
    #[test]
    fn open_question_links_resolve_from_the_root_readme() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let corpus = root.join(".yidam").join("corpus");
        let d = corpus.join("question");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("gamma.yml"),
            "class: question\nlabel: ?what is gamma\n",
        )
        .unwrap();

        assert_links_resolve(&render_open_questions(&Corpus::open(root)), root);
    }

    /// A record in a class file is listed after the nodes and never among them: `open_questions`
    /// is the list the MCP tool answers with. A record a person gave another standing is not
    /// open, and an `[open]` in the class's prose is no record.
    #[test]
    fn a_record_in_a_class_file_is_listed_beside_the_nodes() {
        use crate::findings::{add, Finding};
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = root.join(".yidam/corpus/site");
        std::fs::create_dir_all(&dir).unwrap();
        let class = "class: site\nlabel: Site\ndescription: a tag here is `[open]`\n";
        let ont = root.join(".yidam/corpus/site.ont.yml");
        std::fs::write(&ont, class).unwrap();
        assert_eq!(
            render_open_questions(&Corpus::open(root)),
            "_No open questions._"
        );

        let asked = Finding::open("usage/class-unpopulated/site", "Should it?", "abc");
        let mut settled = Finding::open("orphan-in", "settled", "abc");
        settled.standing = "settled".into();
        let text = add(&add(class, &asked).unwrap(), &settled).unwrap();
        std::fs::write(&ont, text).unwrap();
        std::fs::write(dir.join("a.yml"), "class: site\nlabel: ?a\n").unwrap();

        let corpus = Corpus::open(root);
        let text = render_open_questions(&corpus);
        assert_eq!(
            text,
            "- [?a](.yidam/corpus/site/a.yml)\n\
             - [Site](.yidam/corpus/site.ont.yml) — `usage/class-unpopulated/site`"
        );
        assert_links_resolve(&text, root);

        let data = open_questions_data(&corpus);
        assert_eq!(data.open_questions.len(), 1, "{:?}", data.open_questions);
        let [q] = &data.class_questions[..] else {
            panic!("one record is open: {:?}", data.class_questions)
        };
        assert_eq!(q.file, ".yidam/corpus/site.ont.yml");
        assert_eq!((&q.id, q.question.as_str()), (&asked.id, "Should it?"));
    }

    /// An open ask is listed beside the corpus's own questions, and its link resolves from the
    /// root README like theirs. An answered ask and one with no pin are not listed; a corpus with
    /// no asks renders exactly what it rendered before they existed.
    #[test]
    fn open_asks_are_listed_beside_the_questions_and_never_among_them() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        assert_eq!(
            render_open_questions(&Corpus::open(root)),
            "_No open questions._"
        );

        let asks = root.join(".yidam/asks/up");
        std::fs::create_dir_all(&asks).unwrap();
        std::fs::write(
            asks.join("base-flow.md"),
            "---\npin: 8d35441\nnode: concept/base-flow\nstatus: open\n---\n# Does base flow include bank storage?\n",
        )
        .unwrap();
        std::fs::write(
            asks.join("done.md"),
            "---\npin: 8d35441\nstatus: answered\nanswered_at: 9e0\n---\n# Done?\n",
        )
        .unwrap();
        std::fs::write(asks.join("unpinned.md"), "---\nstatus: open\n---\n").unwrap();

        let corpus = Corpus::open(root);
        let text = render_open_questions(&corpus);
        assert!(text.starts_with("_No open questions._\n\n"), "{text}");
        assert!(
            text.contains(
                "- [Does base flow include bank storage?](.yidam/asks/up/base-flow.md) — `up` \
                 `concept/base-flow` at `8d35441`"
            ),
            "{text}"
        );
        assert!(
            !text.contains("Done?") && !text.contains("unpinned"),
            "{text}"
        );
        assert_links_resolve(&text, root);

        let data = open_questions_data(&corpus);
        assert!(data.open_questions.is_empty(), "never counted among them");
        assert_eq!(data.asks.len(), 1, "{:?}", data.asks);
        assert_eq!(data.asks[0].package, "up");
        assert_eq!(data.asks[0].node.as_deref(), Some("concept/base-flow"));
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{CorpusIndexArgs, OpenQuestionsArgs};

    #[derive(Parser)]
    struct OpenQuestionsArgsHarness {
        #[command(flatten)]
        args: OpenQuestionsArgs,
    }

    fn open_questions_args(argv: &[&str]) -> Result<OpenQuestionsArgs, clap::Error> {
        OpenQuestionsArgsHarness::try_parse_from(
            std::iter::once("open-questions").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn open_questions_bare_reads_here_as_text() {
        let a = open_questions_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn open_questions_flags_land_in_their_own_fields() {
        let a = open_questions_args(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn open_questions_refuses_a_format_it_does_not_have() {
        let e = open_questions_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[derive(Parser)]
    struct CorpusIndexArgsHarness {
        #[command(flatten)]
        args: CorpusIndexArgs,
    }

    fn corpus_index_args(argv: &[&str]) -> Result<CorpusIndexArgs, clap::Error> {
        CorpusIndexArgsHarness::try_parse_from(
            std::iter::once("corpus-index").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn corpus_index_bare_reads_here_as_text() {
        let a = corpus_index_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn corpus_index_flags_land_in_their_own_fields() {
        let a = corpus_index_args(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn corpus_index_refuses_a_format_it_does_not_have() {
        let e = corpus_index_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
