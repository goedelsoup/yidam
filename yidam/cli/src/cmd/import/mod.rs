//! `yidam import` — material from outside the corpus, drafted onto a proposal branch (#1675).
//!
//! One subcommand, `notes`: a folder of Markdown notes with `[[wikilinks]]`, each note a draft
//! node of one `--class`. It is the same act as `source import`, which drafts catalog entries
//! from a bibliography, and the two share [`land`]: one commit, built on `HEAD` in a temporary
//! index, on `propose/import/<name>/<head>`. The checkout and `HEAD` are not touched, and the
//! branch is reviewed and merged like any proposal.
//!
//! # What an import asserts, which is nothing
//!
//! A note says what a person wrote, and the node says the same words. No claim is tagged: a
//! note whose prose already carries an evidence tag is refused, because writing it would have
//! the import assert a standing. A link says only that two notes were linked, so every edge
//! carries [`RELATIONSHIP`], which no ontology declares. `lint` then names each edge as one
//! to type, and typing them is the review. A class `lint` would stay silent about, one with no
//! `edges:` or with `edge_policy: characteristic`, is refused for a run that would write an
//! edge, because the placeholder would then pass unseen.
//!
//! # Names
//!
//! A note's node is named by its file stem as [`crate::cmd::source::slug`] writes it, and
//! labelled with the stem as written. The folder a note sits in names nothing. Anything that
//! makes a name a guess is refused by note, with the reason: two notes with one name, a name
//! an existing node of the class already has, and a stem with no letter or digit in it.

mod wikilink;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde::Serialize;

use crate::cmd::operational::{Commit, Detached, Who, Writer};
use crate::cmd::propose::write;
use crate::cmd::source::slug;
use crate::corpus::{Class, Corpus, EdgePolicy};
use crate::report::Format;

/// The relationship every imported edge carries.
///
/// Chosen to be unmistakable and to be in no ontology: it names where the edge came from and
/// says it has no type yet. `lint` reports it on every class that declares its edges.
pub const RELATIONSHIP: &str = "untyped-wikilink";

/// The author an import's commit carries. See `propose`'s module doc for why it is not a
/// person's.
fn who() -> crate::git::Author {
    crate::git::author("import")
}

#[derive(Debug, Subcommand)]
pub enum ImportCommand {
    /// Draft a node per Markdown note in a folder, and an edge per resolved `[[wikilink]]`
    ///
    /// Every note becomes a node of `--class`, named after its file stem, with its body as the
    /// description. Each wikilink to another note, or to an existing node, becomes an edge
    /// whose relationship is `untyped-wikilink`, for `lint` to name. A link to nothing stays as
    /// text and is reported by note and line. No claim is tagged. A note that cannot be drafted
    /// is refused with the reason, and the run exits nonzero. The nodes land as one `migrate:`
    /// commit on `propose/import/<folder>/<head>`.
    Notes {
        /// The folder of notes. Read at any depth; files that are not `.md` are skipped.
        dir: PathBuf,
        /// The class every note becomes. It must be one the corpus declares.
        #[arg(long, value_name = "CLASS")]
        class: String,
        /// Replace the proposal branch when it already holds a different import.
        #[arg(long, conflicts_with = "dry_run")]
        force: bool,
        /// Read and draft every note, and report; write nothing.
        #[arg(long)]
        dry_run: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

pub fn run(root: Option<&Path>, sub: ImportCommand) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    match sub {
        ImportCommand::Notes {
            dir,
            class,
            force,
            dry_run,
            format,
        } => notes(&root, &dir, &class, force, dry_run, format),
    }
}

// ── landing, shared with `source import` ─────────────────────────────────────────────────

/// Where an import's one commit goes.
pub(crate) struct Proposal<'a> {
    /// The full sha the commit is built on.
    pub head: &'a str,
    pub branch: &'a str,
    pub force: bool,
}

fn tree_of(root: &Path, rev: &str) -> Option<String> {
    write::git(root, None, &["rev-parse", &format!("{rev}^{{tree}}")], None).ok()
}

/// Write `files` as one commit built on `HEAD` in a temporary index, and move the branch to
/// it. `None` when the branch already holds exactly these files.
///
/// The checkout is not touched. A branch holding something else is refused unless `force`,
/// for the reason `propose` refuses: it may be somebody's review in progress.
///
/// **The refusal is the write, not the check before it** (#2216). The branch is read once, as
/// a sha, and the ref moves only if it still stands there. A writer that arrived in between
/// with these same files is the `None` result; one with other files is the check's refusal.
/// A new branch is counted again once it lands, and withdrawn if that left too many open.
pub(crate) fn land(
    root: &Path,
    to: &Proposal,
    who: Who,
    subject: &str,
    body: &str,
    files: &[(String, String)],
) -> Result<Option<Commit>> {
    write::require_committed_corpus(root)?;
    let mut writer = Writer::Detached(Detached::new(root, to.head)?);
    let commit = writer.commit(root, who, subject, body, files)?;
    let tip = match &writer {
        Writer::Detached(d) => d.tip().to_string(),
        Writer::WorkingTree => to.head.to_string(),
    };
    let branch = to.branch;
    let standing = write::branch_tip(root, branch);
    let existing = standing.as_deref().and_then(|sha| tree_of(root, sha));
    let ours = tree_of(root, &tip);
    if existing.is_some() && existing == ours {
        return Ok(None);
    }
    if existing.is_some() && !to.force {
        bail!("{}", holds_another_import(branch));
    }
    write::require_room(root, branch)?;
    match write::swap_branch(root, branch, &tip, standing.as_deref())? {
        write::Swap::Moved => {}
        write::Swap::Lost { now } => {
            if ours
                .as_deref()
                .is_some_and(|t| write::holds_tree(root, now.as_deref(), t))
            {
                return Ok(None);
            }
            bail!("{}", holds_another_import(branch));
        }
    }
    if standing.is_none() {
        write::settle_room(root, branch, &tip)?;
    }
    Ok(commit)
}

/// The refusal of an import branch that holds something else: from the check, and from a
/// write that lost the race to it.
fn holds_another_import(branch: &str) -> String {
    format!(
        "{branch} already exists and holds a different import: the input changed, or the \
         branch was edited.\n  Review it with `git log --reverse HEAD..{branch}`, delete it, \
         or re-run with --force to replace it. Nothing was written."
    )
}

/// `propose/import/<name>/<short head>`, with `fallback` when `name` slugs to nothing.
pub(crate) fn branch_for(name: &str, fallback: &str, short_head: &str) -> String {
    let stem = slug(name);
    format!(
        "propose/import/{}/{short_head}",
        if stem.is_empty() { fallback } else { &stem }
    )
}

// ── notes ────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct NotesReport {
    notes: Notes,
}

/// What `import notes` made of a folder.
#[derive(Serialize)]
struct Notes {
    /// The folder, as it was named on the command line.
    dir: String,
    class: String,
    /// The relationship every edge was written with.
    relationship: &'static str,
    /// How many `.md` notes the folder holds: `nodes` and `refused` together.
    found: usize,
    nodes: Vec<NoteNode>,
    refused: Vec<RefusedNote>,
    /// Links that name no note in the import and no node, kept in the body as text.
    dangling: Vec<DanglingLink>,
    /// Files under the folder that are not notes, relative to it. Not read.
    skipped: Vec<String>,
    /// The proposal branch the nodes are on, or would be on under `--dry-run`. Null when no
    /// note could be drafted.
    branch: Option<String>,
    /// The `migrate:` commit this run wrote. Null on `--dry-run`, when nothing was drafted,
    /// and when the branch already held these nodes.
    commit: Option<Commit>,
    /// The branch already held exactly these nodes, so nothing moved.
    unchanged: bool,
}

#[derive(Serialize, Clone)]
struct NoteNode {
    /// The note, relative to the folder.
    note: String,
    /// The node's file stem: the note's stem, as a slug.
    node: String,
    path: String,
    label: String,
    /// Each edge's target, as the node's `links:` writes it.
    edges: Vec<String>,
    /// The keys of the note's frontmatter, which is not carried into the node.
    frontmatter: Vec<String>,
}

#[derive(Serialize)]
struct RefusedNote {
    note: String,
    /// The line the reason is about, when it is about one.
    line: Option<usize>,
    reason: String,
}

#[derive(Serialize)]
struct DanglingLink {
    note: String,
    line: usize,
    /// The target, as the note wrote it.
    link: String,
    reason: String,
}

/// A note read from disk, before anything is resolved.
struct Note {
    /// Relative to the folder, with `/`.
    rel: String,
    label: String,
    node: String,
    frontmatter: Vec<String>,
    read: wikilink::Read,
}

fn notes(
    root: &Path,
    dir: &Path,
    class: &str,
    force: bool,
    dry_run: bool,
    format: Format,
) -> Result<()> {
    if !dir.is_dir() {
        bail!("{} is not a folder. Nothing was written.", dir.display());
    }
    let corpus = Corpus::open(root);
    let Some(target_class) = corpus.classes().iter().find(|c| c.name == class) else {
        let mut known: Vec<&str> = corpus.defined_classes().collect();
        known.sort_unstable();
        bail!(
            "`{class}` is not a class this corpus declares: there is no \
             .yidam/corpus/{class}.ont.yml. The classes are: {}. Nothing was written.",
            if known.is_empty() {
                "none".to_string()
            } else {
                known.join(", ")
            }
        );
    };

    let (files, skipped) = walk(dir);
    let mut refused = Vec::new();
    let mut read = Vec::new();
    for path in &files {
        let rel = crate::paths::slash(path.strip_prefix(dir).unwrap_or(path));
        match read_note(path, &rel) {
            Ok(n) => read.push(n),
            Err((line, reason)) => refused.push(RefusedNote {
                note: rel,
                line,
                reason,
            }),
        }
    }

    // Existing nodes by file stem, across every class: what a link may resolve to.
    let mut existing: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for path in corpus.instance_paths() {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let of = crate::paths::class_of_path(path);
        let rel = crate::paths::slash(path.strip_prefix(root).unwrap_or(path));
        existing
            .entry(stem.into_owned())
            .or_default()
            .push((of, rel));
    }

    // Names first: a name that is a guess is refused before any link is read.
    let mut by_node: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, n) in read.iter().enumerate() {
        by_node.entry(n.node.clone()).or_default().push(i);
    }
    let mut out: BTreeSet<usize> = BTreeSet::new();
    for (i, n) in read.iter().enumerate() {
        let reason = if n.node.is_empty() {
            Some(format!(
                "`{}` has no letter or digit in its name, so there is no node name to give it",
                n.label
            ))
        } else if by_node[&n.node].len() > 1 {
            let others: Vec<&str> = by_node[&n.node]
                .iter()
                .filter(|j| **j != i)
                .map(|j| read[*j].rel.as_str())
                .collect();
            Some(format!(
                "names the node `{}`, and so does {}",
                n.node,
                others.join(", ")
            ))
        } else {
            existing
                .get(&n.node)
                .and_then(|v| v.iter().find(|(c, _)| c == class))
                .map(|(_, at)| format!("names the node `{}`, which {at} already is", n.node))
        };
        if let Some(reason) = reason {
            out.insert(i);
            refused.push(RefusedNote {
                note: n.rel.clone(),
                line: None,
                reason,
            });
        }
    }

    // Then links, until no refusal moves: a note refused here makes a link to it dangle.
    let (nodes, dangling) = loop {
        let mut nodes = Vec::new();
        let mut dangling = Vec::new();
        let mut newly = Vec::new();
        for (i, n) in read.iter().enumerate() {
            if out.contains(&i) {
                continue;
            }
            match resolve(n, class, &read, &out, &by_node, &existing) {
                Ok((node, d)) => {
                    nodes.push(node);
                    dangling.extend(d);
                }
                Err((line, reason)) => newly.push((i, line, reason)),
            }
        }
        if newly.is_empty() {
            break (nodes, dangling);
        }
        for (i, line, reason) in newly {
            out.insert(i);
            refused.push(RefusedNote {
                note: read[i].rel.clone(),
                line,
                reason,
            });
        }
    };
    refused.sort_by(|a, b| a.note.cmp(&b.note));

    if nodes.iter().any(|n| !n.edges.is_empty()) {
        refuse_silent_class(target_class)?;
    }

    let mut report = Notes {
        dir: dir.display().to_string(),
        class: class.to_string(),
        relationship: RELATIONSHIP,
        found: files.len(),
        nodes,
        refused,
        dangling,
        skipped,
        branch: None,
        commit: None,
        unchanged: false,
    };
    if !report.nodes.is_empty() {
        let (full, short) = write::head(root)?;
        let name = std::fs::canonicalize(dir)
            .ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let branch = branch_for(&name, "notes", &short);
        if !dry_run {
            let files: Vec<(String, String)> = report
                .nodes
                .iter()
                .map(|n| {
                    let note = read
                        .iter()
                        .find(|r| r.rel == n.note)
                        .ok_or_else(|| anyhow::anyhow!("{} was drafted but not read", n.note))?;
                    Ok((n.path.clone(), node_text(class, n, note)?))
                })
                .collect::<Result<_>>()?;
            let (subject, body) = message(&name, &report);
            let proposal = Proposal {
                head: &full,
                branch: &branch,
                force,
            };
            let landed = land(root, &proposal, who().pair(), &subject, &body, &files)?;
            report.unchanged = landed.is_none();
            report.commit = landed;
        }
        report.branch = Some(branch);
    }
    let passed = report.refused.is_empty();
    crate::report::gate(root, format, NotesReport { notes: report }, passed, |r| {
        render(&r.notes, dry_run);
    })
}

/// Refuse a class whose undeclared edges `lint` would not report.
fn refuse_silent_class(class: &Class) -> Result<()> {
    let why = if class.edges.is_empty() {
        "declares no `edges:`"
    } else if class.edge_policy == EdgePolicy::Characteristic {
        "sets `edge_policy: characteristic`"
    } else {
        return Ok(());
    };
    bail!(
        "`{}` {why}, so `lint` would not name the `{RELATIONSHIP}` edges this import writes \
         for review.\n  Declare the class's edges, import into a class that declares them, or \
         remove the links. Nothing was written.",
        class.name
    )
}

/// Every file under `dir`, sorted: the `.md` notes, and the rest relative to `dir`.
///
/// A file or folder whose name starts with `.` is passed over unlisted. That is where a notes
/// app keeps its settings and its trash, and neither is a note.
fn walk(dir: &Path) -> (Vec<PathBuf>, Vec<String>) {
    let mut notes = Vec::new();
    let mut skipped = Vec::new();
    for e in walkdir::WalkDir::new(dir)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| e.ok())
    {
        if !e.file_type().is_file() {
            continue;
        }
        if e.path().extension().is_some_and(|x| x == "md") {
            notes.push(e.path().to_path_buf());
        } else {
            skipped.push(crate::paths::slash(
                e.path().strip_prefix(dir).unwrap_or(e.path()),
            ));
        }
    }
    (notes, skipped)
}

/// A value, or why the note is refused: the line the reason is about, and the reason.
type Refusable<T> = std::result::Result<T, (Option<usize>, String)>;

/// A note's name, frontmatter keys and links, or why it cannot be read.
fn read_note(path: &Path, rel: &str) -> Refusable<Note> {
    let bytes = std::fs::read(path).map_err(|e| (None, format!("could not be read: {e}")))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| (None, "is not UTF-8 text".to_string()))?
        .replace("\r\n", "\n");
    let (frontmatter, body, first) = split_frontmatter(&text)?;
    let label = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let read = wikilink::read(body, first);
    Ok(Note {
        rel: rel.to_string(),
        node: slug(&label),
        label,
        frontmatter,
        read,
    })
}

/// The frontmatter's keys, the body after it, and the line the body starts on.
///
/// The fences are where [`crate::parse::split_frontmatter`] finds them, the one rule every
/// reader of a header goes by (#2703): the note opens with a `---` line and the next one closes
/// it.
fn split_frontmatter(text: &str) -> Refusable<(Vec<String>, &str, usize)> {
    use yidam_core::yaml::Value;
    let split = match crate::parse::split_frontmatter(text) {
        Ok(Some(split)) => split,
        Ok(None) => return Ok((vec![], text, 1)),
        Err(_) => {
            return Err((
                Some(1),
                "its frontmatter opens on line 1 and never closes".into(),
            ))
        }
    };
    let keys = match yidam_core::yaml::from_str::<Value>(split.yaml) {
        Ok(Value::Mapping(m)) => m
            .keys()
            .map(|k| match k {
                Value::String(s) => s.clone(),
                other => yidam_core::yaml::to_string(other)
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
            })
            .collect(),
        Ok(Value::Null) => vec![],
        Ok(_) => {
            return Err((Some(1), "its frontmatter is not a mapping of keys".into()));
        }
        Err(e) => return Err((Some(1), format!("its frontmatter is not YAML: {e}"))),
    };
    let first = text[..split.body_offset].matches('\n').count() + 1;
    Ok((keys, split.body, first))
}

/// A note's node, and the links in it that dangle; or why the note is refused.
fn resolve(
    n: &Note,
    class: &str,
    read: &[Note],
    out: &BTreeSet<usize>,
    by_node: &BTreeMap<String, Vec<usize>>,
    existing: &BTreeMap<String, Vec<(String, String)>>,
) -> Refusable<(NoteNode, Vec<DanglingLink>)> {
    for (line, text) in &n.read.prose_lines {
        if crate::claims::count_in_source(text).total() > 0 {
            return Err((
                Some(*line),
                "carries an evidence tag, and an import leaves every claim untagged".into(),
            ));
        }
    }
    let mut edges: Vec<String> = Vec::new();
    let mut dangling = Vec::new();
    for l in &n.read.links {
        if l.embed {
            return Err((
                Some(l.line),
                format!(
                    "embeds `{}`, and a node's prose cannot include another file",
                    l.written
                ),
            ));
        }
        if l.target.is_empty() {
            continue;
        }
        let name = l.target.rsplit('/').next().unwrap_or(&l.target);
        let name = name
            .strip_suffix(".md")
            .or_else(|| name.strip_suffix(".MD"))
            .unwrap_or(name);
        let key = slug(name);
        if key == n.node {
            continue;
        }
        let in_import = by_node.get(&key).filter(|_| !key.is_empty());
        let mut candidates: Vec<String> = Vec::new();
        if let Some(is) = in_import {
            if is.iter().all(|i| out.contains(i)) {
                dangling.push(DanglingLink {
                    note: n.rel.clone(),
                    line: l.line,
                    link: l.target.clone(),
                    reason: format!("`{}` is a note this import refused", read[is[0]].rel),
                });
                continue;
            }
            candidates.push(format!("../{class}/{key}.yml"));
        }
        if let Some(found) = existing.get(&key).filter(|_| !key.is_empty()) {
            candidates.extend(found.iter().map(|(c, _)| format!("../{c}/{key}.yml")));
        }
        candidates.dedup();
        match candidates.len() {
            0 => dangling.push(DanglingLink {
                note: n.rel.clone(),
                line: l.line,
                link: l.target.clone(),
                reason: format!("no note in the import and no node is named `{name}`"),
            }),
            1 => {
                let t = candidates.remove(0);
                if !edges.contains(&t) {
                    edges.push(t);
                }
            }
            _ => {
                return Err((
                    Some(l.line),
                    format!(
                        "links `{}`, which names more than one node: {}",
                        l.target,
                        candidates
                            .iter()
                            .map(|c| c.trim_start_matches("../"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ));
            }
        }
    }
    Ok((
        NoteNode {
            note: n.rel.clone(),
            node: n.node.clone(),
            path: format!(".yidam/corpus/{class}/{}.yml", n.node),
            label: n.label.clone(),
            edges,
            frontmatter: n.frontmatter.clone(),
        },
        dangling,
    ))
}

#[derive(Serialize)]
struct NodeFile<'a> {
    class: &'a str,
    label: &'a str,
    description: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    links: Vec<NodeLink<'a>>,
}

#[derive(Serialize)]
struct NodeLink<'a> {
    target: &'a str,
    relationship: &'static str,
}

fn node_text(class: &str, n: &NoteNode, note: &Note) -> Result<String> {
    let file = NodeFile {
        class,
        label: &n.label,
        description: note.read.text.trim_matches('\n'),
        links: n
            .edges
            .iter()
            .map(|t| NodeLink {
                target: t,
                relationship: RELATIONSHIP,
            })
            .collect(),
    };
    yidam_core::yaml::to_string(&file).with_context(|| format!("writing {}", n.path))
}

fn message(name: &str, r: &Notes) -> (String, String) {
    let n = r.nodes.len();
    let edges: usize = r.nodes.iter().map(|n| n.edges.len()).sum();
    let subject = format!(
        "migrate: {n} note{} from {} as draft {} nodes",
        if n == 1 { "" } else { "s" },
        if name.is_empty() { "a folder" } else { name },
        r.class
    );
    let mut body = format!(
        "Each note's text, moved as it was written. No claim is tagged, and each of the \
         {edges} edge{} is `{RELATIONSHIP}` until a person gives it a relationship.\n\n",
        if edges == 1 { "" } else { "s" }
    );
    for node in &r.nodes {
        let _ = writeln!(body, "- {} ({})", node.node, node.note);
    }
    if !r.dangling.is_empty() {
        let _ = writeln!(body, "\nLinks to nothing, kept as text:");
        for d in &r.dangling {
            let _ = writeln!(body, "- {} line {}: {}", d.note, d.line, d.link);
        }
    }
    if !r.refused.is_empty() {
        let _ = writeln!(body, "\nRefused, and not written:");
        for f in &r.refused {
            let _ = writeln!(body, "- {}: {}", f.note, f.reason);
        }
    }
    (subject, body)
}

fn render(r: &Notes, dry_run: bool) {
    let verb = if dry_run { "would write" } else { "drafted" };
    println!(
        "{}: {} note{}, {} drafted as {}, {} refused.",
        r.dir,
        r.found,
        if r.found == 1 { "" } else { "s" },
        r.nodes.len(),
        r.class,
        r.refused.len()
    );
    for n in &r.nodes {
        println!(
            "  {verb} {}  {} edge{}",
            n.path,
            n.edges.len(),
            if n.edges.len() == 1 { "" } else { "s" }
        );
    }
    if !r.dangling.is_empty() {
        println!();
        println!("Links to nothing, kept as text:");
        for d in &r.dangling {
            println!("  {} (line {}): {}", d.note, d.line, d.reason);
        }
    }
    if !r.skipped.is_empty() {
        println!();
        println!("Not notes, and not read: {}", r.skipped.join(", "));
    }
    if !r.refused.is_empty() {
        println!();
        println!("Refused, and not written:");
        for f in &r.refused {
            match f.line {
                Some(l) => println!("  {} (line {l}): {}", f.note, f.reason),
                None => println!("  {}: {}", f.note, f.reason),
            }
        }
    }
    let Some(branch) = &r.branch else {
        return;
    };
    println!();
    if dry_run {
        println!("Would commit them on {branch}. Nothing was written.");
    } else if r.unchanged {
        println!("{branch} already holds these nodes; nothing was written.");
    } else {
        if let Some(c) = &r.commit {
            println!("{} {} on {branch}", &c.sha[..c.sha.len().min(7)], c.subject);
        }
        println!("  review: git log --reverse -p HEAD..{branch}");
        println!("  then:   type each `{RELATIONSHIP}` edge `lint` names, and git merge {branch}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2703: the opening fence was the bytes `---\n` and a `...` line closed the block, neither
    /// of which is the parser's rule. A note opening `--- ` kept its header as its first lines of
    /// prose.
    #[test]
    fn the_fences_are_the_ones_every_reader_of_a_header_finds() {
        let (keys, body, first) = split_frontmatter("--- \ntags: [a]\n--- \nline four\n").unwrap();
        assert_eq!(
            (keys, body, first),
            (vec!["tags".to_string()], "line four\n", 4)
        );
        let err = split_frontmatter("---\ntags: [a]\n...\nbody\n").unwrap_err();
        assert!(err.1.contains("never closes"), "{}", err.1);
    }

    #[test]
    fn frontmatter_is_read_for_its_keys_and_the_body_line_is_counted() {
        let (keys, body, first) =
            split_frontmatter("---\ntags: [a]\naliases: []\n---\nline four\n").unwrap();
        assert_eq!(keys, vec!["tags", "aliases"]);
        assert_eq!(body, "line four\n");
        assert_eq!(first, 5);
    }

    #[test]
    fn an_unclosed_frontmatter_is_refused() {
        let err = split_frontmatter("---\ntags: [a]\nbody\n").unwrap_err();
        assert_eq!(err.0, Some(1));
        assert!(err.1.contains("never closes"), "{}", err.1);
    }

    #[test]
    fn no_frontmatter_starts_the_body_on_line_one() {
        let (keys, body, first) = split_frontmatter("just text").unwrap();
        assert!(keys.is_empty());
        assert_eq!((body, first), ("just text", 1));
    }
}

/// `yidam import`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct ImportArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: ImportCommand,
}

impl ImportArgs {
    /// Run `yidam import` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.root.as_deref(), self.sub)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::error::ErrorKind;
    use clap::Parser;
    use std::path::Path;

    use super::{ImportArgs, ImportCommand};

    #[derive(Parser)]
    struct ImportArgsHarness {
        #[command(flatten)]
        args: ImportArgs,
    }

    fn import_args(argv: &[&str]) -> Result<ImportArgs, clap::Error> {
        ImportArgsHarness::try_parse_from(std::iter::once("import").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn import_declares_root_and_one_required_subcommand() {
        assert_eq!(
            crate::cmd::args::declared::<ImportArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<ImportArgsHarness>();
        assert!(required);
        assert_eq!(names, ["notes"]);
    }

    #[test]
    fn import_root_and_notes_land_in_their_own_fields() {
        let a = import_args(&[
            "--root",
            "there",
            "notes",
            "vault",
            "--class",
            "concept",
            "--dry-run",
            "--format",
            "json",
        ])
        .unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        let ImportCommand::Notes {
            dir,
            class,
            force,
            dry_run,
            format,
        } = a.sub;
        assert_eq!(dir, Path::new("vault"));
        assert_eq!(class, "concept");
        assert!(!force && dry_run && format.is_json());
    }

    #[test]
    fn import_refuses_no_subcommand_an_unknown_one_root_after_it_and_a_conflict() {
        let e = import_args(&[]).unwrap_err();
        assert_eq!(
            e.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let e = import_args(&["bib"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidSubcommand);
        let e = import_args(&["notes", "vault", "--class", "c", "--root", "there"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnknownArgument);
        let e = import_args(&["notes", "vault"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
        let e =
            import_args(&["notes", "vault", "--class", "c", "--force", "--dry-run"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::ArgumentConflict);
    }
}
