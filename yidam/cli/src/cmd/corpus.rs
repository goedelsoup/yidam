use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;

use crate::corpus::Corpus;
use crate::regen::update_file_regen;

pub(crate) mod args;

/// A path as a markdown link target: `/`-separated on every platform.
///
/// `Path::display` emits the host separator. This table is committed and then compared
/// byte-for-byte by CI, and a generator whose output depends on the machine it ran on
/// cannot be committed in a form CI reproduces.
fn slash_path(p: &Path) -> String {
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
/// [`render_open_questions`] below *does* strip the root and is correct, because the file
/// it writes is the root README. One renderer serving two destinations is what let this sit.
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
    for node in corpus.nodes() {
        let (path, text) = (&node.path, &node.text);
        // Masked, like every other node-scoped reading: a link that wrote `claim_tag:
        // "[open]"` is visible to the byte scan and is the edge's claim, not the node's.
        let claims = crate::claims::count_in_source(&crate::claims::mask_links(text)).cell();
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

/// Render the open-questions list.
///
/// Root-relative, and correct: [`open_questions`] writes it into the root README, so the
/// directory a link resolves against *is* the root. The asymmetry with
/// [`render_corpus_index`] is the point — each renderer is relative to where its output
/// lands, and neither may assume the other's depth.
pub(crate) fn render_open_questions(corpus: &Corpus) -> String {
    let root = corpus.root();
    let fields = crate::claims::ClaimFields::load(corpus.dir());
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
    let asks = open_asks(root);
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

/// Returns (report_text, issue_count). issue_count > 0 means the graph has problems.
/// One node's integrity findings.
#[derive(Debug, serde::Serialize)]
pub struct NodeIssues {
    /// Repo-relative path.
    pub node: String,
    pub issues: Vec<String>,
}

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
                issues: vec![format!("unreadable: {why}")],
            });
        }
    }

    let mut nodes_with_issues: Vec<NodeIssues> = Vec::new();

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
                issues: vec![format!("unreadable: {why}")],
            });
            continue;
        }

        match &inst.class {
            None => node_issues.push("missing 'class:' field".to_string()),
            Some(class) if !defined_classes.is_empty() && !defined_classes.contains(class) => {
                node_issues.push(format!(
                    "unknown class '{class}': no matching {class}.ont.yml"
                ));
            }
            _ => {}
        }
        if inst.label.is_none() {
            node_issues.push("missing 'label:' field".to_string());
        }

        // Borrowed rather than moved: `inst` belongs to the loaded node now.
        let links = inst.links.as_deref().unwrap_or_default();
        if links.is_empty() {
            node_issues.push("orphan node: no outgoing links".to_string());
        } else {
            let dir = path.parent().unwrap_or(path);
            for link in links {
                match &link.target {
                    None => node_issues.push("link entry missing 'target:' field".to_string()),
                    Some(target) => {
                        let resolved = dir.join(target);
                        if !resolved.exists() {
                            node_issues.push(format!("broken link: {target}"));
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
        .filter_map(|p| {
            p.parent()
                .and_then(|d| d.file_name())
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
        })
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
                *issue = format!("{issue} — {note}");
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
    let fields = crate::claims::ClaimFields::load(corpus.dir());
    let nodes = corpus
        .nodes()
        .iter()
        .map(|node| {
            let (path, text, inst) = (&node.path, &node.text, &node.inst);
            let claims = crate::claims::count_in_node(
                text,
                fields.for_class(inst.class.as_deref().unwrap_or_default()),
            );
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
        asks: open_asks(root),
    }
}

pub fn corpus_index(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let corpus = Corpus::open(&root);
    if format.is_json() {
        return crate::report::emit(&root, corpus_index_data(&corpus));
    }
    // Prefix "": the README this writes to sits in `corpus/`, so a row's path relative
    // to `corpus/` is already the link a reader's client resolves.
    let content = render_corpus_index("", &corpus);
    crate::regen::emit(&content);
    update_file_regen(
        &corpus.dir().join("README.md"),
        "yidam corpus-index",
        &content,
    )
}

pub fn open_questions(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let corpus = Corpus::open(&root);
    if format.is_json() {
        return crate::report::emit(&root, open_questions_data(&corpus));
    }
    let content = render_open_questions(&corpus);
    crate::regen::emit(&content);
    update_file_regen(&root.join("README.md"), "yidam open-questions", &content)
}

pub fn graph_check(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    // Before anything is counted: a gate that cannot see the repository must say so rather
    // than report the nothing it found as a clean bill of health. See `require_yidam_repo`.
    crate::paths::require_yidam_repo(&root)?;
    let corpus = Corpus::open(&root);
    let data = graph_check_data(&corpus);
    let issue_count = data.nodes_with_issues.len();
    let unreadable_classes = data.classes_with_issues.len();

    if format.is_json() {
        crate::report::emit(&root, data)?;
    } else {
        println!("{}", render_graph_check_text(&data, corpus.dir()));
    }

    // The gate, shared: the verdict cannot depend on the rendering. Both counts are named
    // in the message rather than summed, because they are findings about different things
    // and a single number would leave a reader guessing which.
    match (issue_count, unreadable_classes) {
        (0, 0) => Ok(()),
        (n, 0) => anyhow::bail!("{n} instance(s) have issues"),
        (0, c) => anyhow::bail!("{c} class file(s) could not be read"),
        (n, c) => {
            anyhow::bail!("{n} instance(s) have issues and {c} class file(s) could not be read")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── #721: a file that does not parse ────────────────────────────────────────

    /// A corpus of two linked instances and one class, with control over the bytes of one
    /// instance and of the class file.
    ///
    /// The pair is the measurement: an arm hands over sound bytes or the same bytes with
    /// one unclosed quote, and **nothing else differs**. A fixture per outcome would prove
    /// only that two different corpora produce two different reports.
    fn repo_with(instance: &str, schema: &str) -> tempfile::TempDir {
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

    const SOUND_INSTANCE: &str = "class: gage\nlabel: canyon-outlet\ndescription: A gage.\nlinks:\n  - target: valley-bridge.yml\n    relationship: refines\n";
    /// The same instance with one unclosed quote in `label:`. Nothing else differs.
    const BROKEN_INSTANCE: &str = "class: gage\nlabel: \"canyon-outlet\ndescription: A gage.\nlinks:\n  - target: valley-bridge.yml\n    relationship: refines\n";
    const SOUND_SCHEMA: &str = "class: gage\nlabel: Gage\n";
    /// The same class file with one unclosed quote in `label:`.
    const BROKEN_SCHEMA: &str = "class: gage\nlabel: \"Gage\n";

    fn check(root: &Path) -> GraphCheckReport {
        graph_check_data(&Corpus::open(root))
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
        assert!(n.issues[0].starts_with("unreadable: "), "{}", n.issues[0]);
        // The three the file itself refutes.
        let joined = n.issues.join(" ");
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
        assert!(r.classes_with_issues[0].issues[0].starts_with("unreadable: "));
        assert!(
            r.nodes_with_issues.is_empty(),
            "the instances are readable and resolve: {:?}",
            r.nodes_with_issues
        );
    }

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
                .filter(|n| n.issues.iter().any(|i| i.starts_with("unreadable: ")))
                .map(|n| n.node.clone())
                .collect();

            assert_eq!(
                lint_says, graph_says,
                "lint and graph-check disagree about which files are readable"
            );
        }
    }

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
    fn assert_links_resolve(rendered: &str, from_dir: &Path) {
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
}
