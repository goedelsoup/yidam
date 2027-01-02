//! `yidam rename` — moving a node without severing the edges into it.
//!
//! RFC-0014 proposal 2. Proposal 1 already landed: `dangling_edge` is `Severity::Error`, so a
//! corpus with a link to a nonexistent target *fails*. What was missing is the operation that
//! lets a legitimate rename not trip it — and until now the reverse rewrite was manual, which
//! made *"choose the name well"* the whole defence. The hazard is documented three times and
//! guarded zero.
//!
//! # Six edits, not one
//!
//! The obvious one is inbound: every other node's `target:` that resolves to the old path.
//!
//! The second is the moved node's **own outgoing** links. Instances all sit at
//! `corpus/<class>/<file>`, so a `../other/x.yml` survives a move between classes — but a
//! same-directory `./sibling.yml` or a bare `sibling.yml` does not, and only the moved file
//! knows about it. A rename that fixed every other file and broke the one it moved would be a
//! strange kind of correct.
//!
//! Only the ones the move actually breaks, though. The test is whether the target still lands
//! where it did once resolved from the destination — so a `./sibling.yml` in a node renamed
//! *within* its class passes it, and keeps the words its author wrote. Re-relativizing it to
//! the equivalent long form put a line in the diff nobody had asked for, in a commit whose
//! subject counted the other three (#920). `migrate` reached the same rule by its own route:
//! a link changes when its target moved, never merely because its owner did.
//!
//! The third is the file itself. It is moved and not `git mv`d, so the index is left alone: a
//! staged move beside unstaged links is a commit of broken ones (#2847). Git pairs the two halves
//! by their content once both are staged.
//!
//! The fourth is one line in the moved node: `moved-from:`, naming the path it left the way a
//! `target:` would. `git log --follow` pairs a move's two halves by similarity, and the age
//! replay deliberately does not: it reads every move as a delete plus an add, so that a move
//! made by hand answers the same (#1171). So without the line, an orphan or an open question that was only renamed
//! restarts its count of commits, and `orphan-in` and `due` read that count as neglect. With
//! it, the age folds carry the count across the move (#1180). The line replaces any earlier
//! one, because each move names only the path it left.
//!
//! The fifth is every other reference to the node that a check reads (#3253): a Markdown link in
//! prose, a `cites:` entry of this corpus, and a `references:` entry. RFC-0014 left the prose
//! links to the author, and each one was then an error `lint` reported. [`super::rename_refs`]
//! reads them with the checks' own readers, and says whose file each is to edit.
//!
//! The sixth is for a move between classes: the node's `class:` and its `instance-of` edge, in
//! [`super::rename_class`].
//!
//! A link is read off its line, in block style or in a flow mapping that opens and closes on
//! it. One written any other way that the graph still reads (a flow mapping over several
//! lines, a folded scalar) refuses the rename and names its line: [`respell`] parses what the
//! edits produce, and an edge left behind is a refusal rather than a count that omits it.
//!
//! # What it deliberately does not do
//!
//! **It does not commit.** RFC-0014 asks for one atomic commit so the tree never passes
//! through the broken state the gate forbids. That property holds without committing: the
//! gate reads the working tree, every edit lands together, and the working tree is never
//! broken. Committing on a user's behalf — from an editor's F2, say — is a bigger surprise
//! than printing the message and letting them. The `git add` that stages what it wrote is printed
//! with it, in [`super::to_stage`].
//!
//! **It does not rewrite words.** A line that names the node and is not a link (a code span, a
//! `low-flow.yml:12`, the definition of a reference-style link) is *reported*: what the sentence
//! should say now is its author's. So is a link in a file that is not ours to edit, one that
//! another record holds as it was written or that `.yidam/authorship.yml` gives to somebody else.
//! Only a line that refers to the node is reported, and `other-low-flow.yml` does not refer to
//! `low-flow.yml`.
//!
//! //! # The question set and the goal set
//!
//! `.yidam/bench/questions.yml` cites nodes by id and not by path, and `goals.yml` beside it
//! expects them by id, so each is an edit too (#2670, #2718): the old id becomes the new one, in
//! [`super::rename_questions`]. Those edits are counted apart from the inbound links. A set that
//! cannot be read is left alone and named in the report.
//!
//! # Catalog entries
//!
//! A catalog entry is renamed the same way (#1159). The edges into it are every corpus
//! `source:` that resolves to it, every quotation's `of:` (RFC-0046), in either spelling `edge-source-unresolved` admits: the
//! entry's stem, or a path written the way a `target:` is, and every `target:` that is itself a
//! path to the entry (#1692). Each is rewritten in the spelling
//! its author chose — a stem stays a stem, a path is re-relativized — because the two mean
//! the same thing and a rename is not the moment to change how a corpus writes it. Nothing
//! else about the entry changes, and there is no class to move it between: the catalog is one
//! directory deep, and a name with a slash in it is refused.
//!
//! A Markdown link follows as it does for a node, and the two share the walk. A link from a
//! node's prose is the second of the three forms `catalog-uncited` and `verified-unsourced`
//! count as a citation, and the first real corpus this was tried on carried seventy of them
//! against thirty-seven `source:` lines; a link from another entry, a decision record or the
//! catalog README is one `broken-prose-link` fails the build over, at Error.
//!
//! The entry's own `name:` follows where it is the old stem (#3271). One that a person wrote as a
//! title is not a name for the file, and the report says it was left.
//!
//! The old name is reached as `catalog/old`, `catalog/old.md` or `.yidam/catalog/old.md`. A
//! class that is itself called `catalog` is reached by its repository-relative path, which is
//! the one spelling the two cannot share.

use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;

use super::rename_class;
use super::rename_questions;
use super::rename_refs as refs;
use super::to_stage::{self, ToStage};
use crate::cmd::lint::checks::{line_links, source_targets};
use crate::corpus::resolve_target;
use crate::paths::yidam_corpus_dir;
use crate::walk::walk_corpus_instances;
use crate::yaml_text::scalar_on;
use yidam_core::uri::Kind;

/// One `target:` rewrite, located.
#[derive(Debug, serde::Serialize)]
pub struct Edit {
    /// Repository-relative.
    pub file: String,
    /// 1-based.
    pub line: usize,
    pub from: String,
    pub to: String,
    /// Where on the line, and what it is. Not emitted: a consumer has the line and both texts.
    #[serde(skip)]
    pub(crate) place: Spot,
}

/// Where an [`Edit`] is on its line, and what it edits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Spot {
    /// The bytes of the line that hold `from`. `migrate` has none, and finds its edits again.
    pub at: Option<(usize, usize)>,
    pub what: What,
}

/// What kind of reference an [`Edit`] is to, for the counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum What {
    /// A link's `target:` or `source:`, or a quotation's `of:`.
    #[default]
    Edge,
    /// A Markdown link.
    Prose,
    /// A `cites:` entry.
    Cite,
    /// A `references:` entry.
    Reference,
    /// An id in the question set, and one in the goal set.
    Question,
    Goal,
    /// The moved node's own class: its `class:` and its `instance-of` edge.
    Class,
    /// A catalog entry's own `name:`.
    Name,
}

/// A reference this command will not touch, and the caller should know about.
#[derive(Debug, serde::Serialize)]
pub struct Unhandled {
    pub file: String,
    pub line: usize,
    /// The line, trimmed: prose links carry their own syntax and their own intent. For a goal, or
    /// The line, trimmed: prose carries its own syntax and its own intent. For a goal, a bench
    /// set that cannot be read, or what the node's new class does not allow, the reason.
    pub text: String,
    /// Not emitted: it says which heading the line goes under.
    #[serde(skip)]
    pub(crate) why: Left,
}

/// Why something is [`Unhandled`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Left {
    /// It names the old file and is not a link this can rewrite.
    #[default]
    Mention,
    /// Another record holds the file as it was written.
    Sealed,
    /// The file is in a region that is not this repository's to edit.
    Region,
    /// The class a node moved to does not allow something it carries.
    Class,
    /// A catalog entry's `name:` that is not its old file name.
    Name,
    /// A bench set, or a goal in one.
    Set,
}

#[derive(Debug, serde::Serialize)]
pub struct RenameReport {
    /// What [`Self::from`] and [`Self::to`] are relative to: the corpus for a node, `.yidam`
    /// for a catalog entry, so that the moved file is always `corpus_dir/to`.
    pub corpus_dir: String,
    /// Corpus-relative source, or empty when it did not resolve.
    pub from: String,
    /// Corpus-relative destination.
    pub to: String,
    /// Whether the thing being moved is a catalog entry, whose inbound edges are `source:`
    /// values rather than `target:` ones. Not emitted: a consumer can read it off
    /// [`Self::corpus_dir`], and a new field is a contract change the wording is not worth.
    #[serde(skip)]
    pub(crate) catalog: bool,
    /// Whether anything was written. False for `--dry-run`, and false whenever `blocked` is
    /// non-empty.
    pub applied: bool,
    /// Repository-relative move. One entry, or none when blocked.
    pub moves: Vec<Edit>,
    pub edits: Vec<Edit>,
    /// The `moved-from:` line written into the moved node, so that its ages carry across the
    /// move (#1180). Reported under the node's new path. `line` is where the line lands: past
    /// the end when the node declared none, and replacing the old line when it did, whose
    /// value `from` then carries. Absent for a catalog entry, which has no age, and when
    /// blocked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved_from: Option<Edit>,
    /// What still names the old path, and anything else the author has to look at.
    pub unhandled: Vec<Unhandled>,
    /// Why this cannot proceed. Non-empty means nothing was touched.
    pub blocked: Vec<String>,
    /// A commit subject in the closed vocabulary.
    ///
    /// `migrate` and not `rename`: RFC-0014's own example says `rename:`, which is in no verb
    /// list — `lint --commits` reports it and `classify_commit` files an operational commit as
    /// Epistemic, the exact double cost GRAPH.md describes. `migrate` is "Data or schema
    /// moved", and GRAPH.md is explicit that reaching for the closest existing verb beats
    /// inventing one.
    pub commit_subject: String,
    /// What to stage before that commit: the paths the printed `git add` names. JSON has it on
    /// every run, empty where there is nothing to stage (#2898).
    pub(crate) to_stage: ToStage,
}

impl RenameReport {
    /// The moved node, repository-relative, at the name it ends up with.
    ///
    /// Every edit is reported under the path its file has once the command finishes, so this
    /// is the one path in [`Self::edits`] that belongs to the renamed node itself.
    fn moved_file(&self) -> String {
        format!("{}/{}", self.corpus_dir, self.to)
    }

    /// The name the file at `rel` is reported under: the moved one at the name it ends up with.
    fn named(&self, called: &refs::Called, rel: &str) -> String {
        match rel == called.rel {
            true => self.moved_file(),
            false => rel.to_string(),
        }
    }

    /// Edits in files other than the one being moved.
    ///
    /// The summary line and the commit subject both count *this*, so the number the reader
    /// sees printed and the number the commit message claims cannot disagree — they did, and
    /// the difference was a link the rename had no business touching.
    fn inbound(&self) -> impl Iterator<Item = &Edit> {
        let moved = self.moved_file();
        self.edits.iter().filter(move |e| e.file != moved)
    }

    /// What [`Self::inbound`] counts, as the summary and the commit subject both say it: a number
    /// for each kind of reference, and none for a kind there is none of. An edge is always said.
    fn counted(&self) -> String {
        if self.catalog {
            return format!("{} citation(s)", self.inbound().count());
        }
        let of = |what| self.inbound().filter(|e| e.place.what == what).count();
        let mut each = vec![format!("{} inbound link(s)", of(What::Edge))];
        for (what, name) in [
            (What::Prose, "prose link(s)"),
            (What::Cite, "local citation(s)"),
            (What::Reference, "`references:` entry(s)"),
            (What::Question, "question citation(s)"),
            (What::Goal, "expected answer(s)"),
        ] {
            if of(what) > 0 {
                each.push(format!("{} {name}", of(what)));
            }
        }
        let last = each.pop().unwrap_or_default();
        match each.is_empty() {
            true => last,
            false => format!("{} and {last}", each.join(", ")),
        }
    }

    /// Take a file's edits, and the refusal for each that could not be made.
    fn take(&mut self, (edits, refused): refs::Edits) {
        self.edits.extend(edits);
        self.blocked.extend(refused);
    }
}

pub(super) fn slash(p: &Path) -> String {
    crate::paths::slash(p)
}

/// Whether what a file wrote lands on `rel`. A `\` in it is a separator (#1951), or a character
/// of the entry's own name.
fn lands_on(landed: &Path, rel: &str) -> bool {
    let landed = slash(landed);
    landed == rel || crate::paths::slash_str(&landed) == rel
}

/// Accept `concept/old.yml`, `concept/old`, or a repository-relative path.
///
/// The same tolerance `neighbors` and the MCP surface offer: an id is written by hand at least
/// as often as it is copied.
pub(crate) fn corpus_id(corpus_dir: &str, id: &str) -> String {
    let want = id.trim().trim_start_matches('/');
    let stripped = want.strip_prefix(&format!("{corpus_dir}/")).unwrap_or(want);
    match stripped.ends_with(".yml") {
        true => stripped.to_string(),
        false => format!("{stripped}.yml"),
    }
}

/// `concept/a.yml` seen from `gauge/b.yml` → `../concept/a.yml`.
///
/// Always relative and always explicit about the class directory, even for a sibling: a bare
/// `a.yml` is legal and the corpus writes the long form, so producing it keeps a rewritten
/// line looking like the ones around it.
pub(crate) fn relative_target(from_id: &str, to_id: &str) -> String {
    let from = from_id.split('/').collect::<Vec<_>>();
    let to = to_id.split('/').collect::<Vec<_>>();
    let up = "../".repeat(from.len().saturating_sub(1));
    format!("{up}{}", to.join("/"))
}

/// `catalog/old`, `catalog/old.md` or `.yidam/catalog/old.md` → `catalog/old.md`. A corpus
/// id, or anything else, is none.
///
/// `.yidam/corpus/catalog/x.yml` is a node in a class called `catalog`, and stays one: only
/// the leading `.yidam/` is stripped before the prefix is read.
pub(crate) fn catalog_id(id: &str) -> Option<String> {
    let want = id.trim().trim_start_matches('/');
    let want = want.strip_prefix(".yidam/").unwrap_or(want);
    let name = want.strip_prefix("catalog/")?;
    Some(catalog_entry(name))
}

/// A new name for a catalog entry, in every form the old one is accepted in and as a bare
/// stem besides: `new`, `new.md`, `catalog/new`, `.yidam/catalog/new.md` → `catalog/new.md`.
fn catalog_entry(name: &str) -> String {
    let name = name.trim().trim_start_matches('/');
    let name = name.strip_prefix(".yidam/").unwrap_or(name);
    let name = name.strip_prefix("catalog/").unwrap_or(name);
    match name.ends_with(".md") {
        true => format!("catalog/{name}"),
        false => format!("catalog/{name}.md"),
    }
}

/// `.yidam/catalog/new.md` seen from `.yidam/corpus/concept/x.yml` → `../../catalog/new.md`.
///
/// The general case of [`relative_target`], which can assume every node sits exactly one
/// class directory below the corpus. A catalog entry and a node share only `.yidam/`.
pub(crate) fn relative_from(node: &str, target: &str) -> String {
    let node: Vec<&str> = node.split('/').collect();
    let dir = &node[..node.len().saturating_sub(1)];
    let target: Vec<&str> = target.split('/').collect();
    let common = dir.iter().zip(&target).take_while(|(a, b)| a == b).count();
    format!(
        "{}{}",
        "../".repeat(dir.len() - common),
        target[common..].join("/")
    )
}

/// Every `target:` value on this line, with its byte range.
pub(crate) fn targets_on(line: &str) -> Vec<(usize, usize, String)> {
    values_on(line, "target")
}

/// Every value of `key:` on this line: the one [`scalar_on`] reads, or each one in a flow
/// collection that opens on the line, `- {relationship: x, target: ../concept/b.yml}`.
fn values_on(line: &str, key: &str) -> Vec<(usize, usize, String)> {
    match scalar_on(line, key) {
        Some(v) => vec![v],
        None => flow_pairs(line)
            .into_iter()
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| v)
            .collect(),
    }
}

/// Each `key: scalar` pair in the flow collection this line opens, with the scalar's byte
/// range inside any quotes. Empty where the line opens none: the collection has to start the
/// line's entry or be the value of its key, so a brace in a sentence is not one.
///
/// A scalar is reported as written, so one with an escape in it does not read as its value.
/// [`respell`] compares against the parse, and refuses what this did not find.
fn flow_pairs(line: &str) -> Vec<(&str, (usize, usize, String))> {
    let mut out = vec![];
    let body = line.trim_start_matches(|c: char| c.is_whitespace() || c == '-');
    if body.starts_with('#') {
        return out;
    }
    let opens = |s: &str| s.starts_with(['{', '[']);
    let body = super::migrate_blocks::key_token(body)
        .filter(|_| !opens(body))
        .and_then(|k| body[k.len()..].trim_start().strip_prefix(':'))
        .map_or(body, str::trim_start);
    if !opens(body) {
        return out;
    }
    let mut at = line.len() - body.len();
    let mut depth = 0usize;
    let mut key = None;
    loop {
        at = line.len() - line[at..].trim_start().len();
        let Some(c) = line[at..].chars().next() else {
            return out;
        };
        if matches!(c, '{' | '[' | '}' | ']' | ',') {
            match c {
                '{' | '[' => depth += 1,
                ',' => {}
                _ => depth -= 1,
            }
            if depth == 0 {
                return out;
            }
            key = None;
            at += 1;
            continue;
        }
        let Some((start, end, next)) = flow_scalar(line, at) else {
            return out;
        };
        let quoted = start > at;
        let rest = line[next..].trim_start();
        match rest.strip_prefix(':') {
            Some(value) if quoted || ends_plain_key(value) => {
                key = Some(&line[start..end]);
                at = line.len() - value.len();
            }
            _ => {
                if let Some(k) = key.take() {
                    out.push((k, (start, end, line[start..end].to_string())));
                }
                at = next;
            }
        }
    }
}

/// Whether a `:` with `rest` after it ends a plain key in a flow collection, which the one in
/// `https://` does not.
pub(super) fn ends_plain_key(rest: &str) -> bool {
    rest.chars()
        .next()
        .is_none_or(|c| c.is_whitespace() || matches!(c, ',' | '[' | ']' | '{' | '}'))
}

/// The scalar at `at` in a flow collection: where its text starts and ends, and where the scan
/// resumes. None at a comment, or where a quote does not close on the line.
pub(super) fn flow_scalar(line: &str, at: usize) -> Option<(usize, usize, usize)> {
    let rest = &line[at..];
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
    if quote.is_some() {
        let end = crate::yaml_text::closing_quote(rest)?;
        return Some((at + 1, at + end - 1, at + end));
    }
    let mut end = rest.len();
    let mut spaced = true;
    for (i, c) in rest.char_indices() {
        if matches!(c, ',' | '[' | ']' | '{' | '}')
            || (c == ':' && ends_plain_key(&rest[i + 1..]))
            || (c == '#' && spaced)
        {
            end = i;
            break;
        }
        spaced = c.is_whitespace();
    }
    let len = rest[..end].trim_end().len();
    (len > 0).then_some((at, at + len, at + end))
}

/// Where `from` is the value of one of `keys` on this line: the first such value, so that two
/// edits to one line each find their own once the first is made.
pub(crate) fn place(line: &str, keys: &[&str], from: &str) -> Option<(usize, usize)> {
    keys.iter()
        .flat_map(|k| values_on(line, k))
        .find(|(_, _, v)| v == from)
        .map(|(start, end, _)| (start, end))
}

/// Every reference the parsed node makes, with the key it is written under: each link's
/// `target:` and `source:`, and each quotation's `of:`.
fn references(text: &str) -> Vec<(&'static str, String)> {
    use yidam_core::yaml::Value;
    fn quoted(value: &Value, out: &mut Vec<(&'static str, String)>) {
        if let Ok(quotations) = crate::corpus::quotation::read(value) {
            out.extend(quotations.into_iter().map(|q| ("of", q.of)));
            return;
        }
        match value {
            Value::Mapping(m) => m.iter().for_each(|(_, v)| quoted(v, out)),
            Value::Sequence(items) => items.iter().for_each(|v| quoted(v, out)),
            _ => {}
        }
    }
    let node = crate::parse::parse_instance(text);
    let mut out = vec![];
    for link in node.links.into_iter().flatten() {
        out.extend(link.target.map(|t| ("target", t)));
        out.extend(link.source.map(|s| ("source", s)));
    }
    for (_, value) in node.properties.iter().flat_map(|m| m.iter()) {
        quoted(value, &mut out);
    }
    out
}

/// One node's references respelled by `rule`, and a refusal for each one that could not be.
///
/// The edits are found a line at a time, so that a rewrite leaves every other byte alone. What
/// a node *says* is what the parse reads, and the two can disagree: a flow mapping over several
/// lines, a folded scalar, an anchor. So the edits are made to a copy, the copy is parsed, and
/// every reference in it has to be the one `rule` asked for. One that is not would be an edge
/// left dangling, and is refused by line instead.
///
/// `file` is the name the edits are reported under; `on_disk` is where the reader finds the
/// line now.
pub(crate) fn respell(
    file: &str,
    on_disk: &str,
    text: &str,
    keys: &[&str],
    rule: impl Fn(&str, &str) -> Option<String>,
) -> (Vec<Edit>, Vec<String>) {
    let mut before = references(text);
    before.retain(|(k, _)| keys.contains(k));
    // A record's words are not an edge (#2374): a `detail` written by hand as a block scalar
    // can open a line with `target:`, and the edit rewrote what the record said.
    let masked = crate::findings::mask(text);
    let mut edits = vec![];
    for (i, line) in masked.lines().enumerate() {
        for key in keys {
            let flow = scalar_on(line, key).is_none();
            for (start, end, value) in values_on(line, key) {
                // A brace opens a property's value and a quoted example as readily as a link.
                if flow && !before.iter().any(|(k, v)| k == key && *v == value) {
                    continue;
                }
                if let Some(to) = rule(key, &value) {
                    edits.push(Edit {
                        place: Spot {
                            at: Some((start, end)),
                            what: What::Edge,
                        },
                        file: file.to_string(),
                        line: i + 1,
                        from: value,
                        to,
                    });
                }
            }
        }
    }

    let planned: Vec<&Edit> = edits.iter().collect();
    let (edited, _) = refs::put(text, &planned);
    let mut after = references(&edited);
    after.retain(|(k, _)| keys.contains(k));
    let mut named = vec![];
    let mut refused = vec![];
    for (i, (key, value)) in before.iter().enumerate() {
        let want = rule(key, value).unwrap_or_else(|| value.clone());
        if after.get(i).is_some_and(|(k, v)| k == key && *v == want) {
            continue;
        }
        let at = match line_naming(&masked, key, value, &edits, &named) {
            Some(line) => {
                named.push(line);
                format!("{on_disk}:{line}")
            }
            None => on_disk.to_string(),
        };
        refused.push(format!(
            "{at}: the `{key}:` naming `{value}` is written in a form this cannot rewrite — \
             write `{key}:` and its value on one line of their own, and run this again"
        ));
    }
    (edits, refused)
}

/// The 1-based line a refused reference is written on, as near as a text search can say: one
/// under the block that holds it which names the value, or its file, and which no edit took.
fn line_naming(
    text: &str,
    key: &str,
    value: &str,
    edits: &[Edit],
    named: &[usize],
) -> Option<usize> {
    let block = if key == "of" { "properties" } else { "links" };
    let lines: Vec<&str> = text.lines().collect();
    let from = lines
        .iter()
        .position(|l| super::migrate_blocks::key_of(l) == Some(block))
        .unwrap_or(0);
    let file = value.rsplit('/').next().unwrap_or(value);
    let find = |word: &str, edited: bool| {
        (from..lines.len()).find(|&i| {
            names(lines[i], word)
                && !named.contains(&(i + 1))
                && (edited || edits.iter().all(|e| e.line != i + 1))
        })
    };
    find(value, false)
        .or_else(|| find(file, false))
        .or_else(|| find(file, true))
        .map(|i| i + 1)
}

/// Whether `word` is on this line and is not part of a longer one: `acs` is not in `acsii`.
pub(super) fn names(line: &str, word: &str) -> bool {
    let inside = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    !word.is_empty()
        && line.match_indices(word).any(|(i, _)| {
            !inside(line[..i].chars().next_back()) && !inside(line[i + word.len()..].chars().next())
        })
}

pub(crate) fn plan(root: &Path, corpus: &Path, old: &str, new: &str) -> RenameReport {
    if let Some(from) = catalog_id(old) {
        return plan_catalog(root, corpus, from, new);
    }
    let corpus_dir = slash(corpus.strip_prefix(root).unwrap_or(corpus));
    let from = corpus_id(&corpus_dir, old);
    let to = corpus_id(&corpus_dir, new);
    let mut report = RenameReport {
        commit_subject: String::new(),
        to_stage: ToStage::default(),
        corpus_dir,
        from: from.clone(),
        to: to.clone(),
        catalog: false,
        applied: false,
        moves: vec![],
        edits: vec![],
        moved_from: None,
        unhandled: vec![],
        blocked: vec![],
    };

    let old_path = corpus.join(&from);
    let new_path = corpus.join(&to);
    // Instance, not merely a file under the corpus. `walk_corpus_instances`'s rule: depth ≥ 2,
    // and `<class>.ont.yml` at depth 1 is a class definition rather than a node.
    //
    // Found by a test on the LSP's `prepareRename`, which offered F2 on `concept.ont.yml` —
    // and this would have moved it. Renaming a class definition without renaming the directory
    // beside it breaks every instance in that class at once, because `graph-check` matches the
    // two by name. That is a different operation and it is not this one.
    let is_instance = from.contains('/') && !from.ends_with(".ont.yml");
    if !old_path.is_file() || !is_instance {
        report.blocked.push(format!("{from} is not a corpus node"));
    }
    if new_path.exists() {
        report.blocked.push(format!(
            "{to} already exists — renaming onto it would lose it"
        ));
    }
    if from == to {
        report
            .blocked
            .push("the two names are the same".to_string());
    }
    // A destination class with no `.ont.yml` is a `graph-check` failure the moment the file
    // lands. Refusing here beats moving the node and letting the gate explain it afterwards.
    let class = crate::paths::class_of_path(Path::new(&to));
    if !class.is_empty() && to.contains('/') && !corpus.join(format!("{class}.ont.yml")).is_file() {
        report
            .blocked
            .push(format!("class `{class}` has no {class}.ont.yml"));
    }
    if !report.blocked.is_empty() {
        return report;
    }

    let moved_rel = report.moved_file();
    let node = |id: &str| id.strip_suffix(".yml").unwrap_or(id).to_string();
    let (old_node, new_node) = (node(&from), node(&to));
    let nodes = walk_corpus_instances(corpus);
    // A `references:` entry has room for two segments, and names a node in a directory below its
    // class by its last two. Where another node has them too, it is not this one's to answer.
    let (old_short, new_short) = (refs::short(&old_node), refs::short(&new_node));
    let shared = nodes.iter().filter(|p| {
        let id = node(&slash(p.strip_prefix(corpus).unwrap_or(p)));
        id != old_node && refs::short(&id) == old_short
    });
    let shared = shared.count() > 0;
    let reclassed = rename_class::Reclassed::of(corpus, &from, &to);
    for path in nodes {
        let id = slash(path.strip_prefix(corpus).unwrap_or(&path));
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // The moved node's own links are re-relativized from where it lands; everybody else's
        // are rewritten only when they point at the node being moved. Either way the edit is
        // reported under the path its file has when the command finishes — for the mover that
        // is the new name, not the one it is leaving.
        let moving = id == from;
        let on_disk = slash(path.strip_prefix(root).unwrap_or(&path));
        let rel = match moving {
            true => moved_rel.clone(),
            false => on_disk.clone(),
        };
        let (owner, owner_id) = if moving {
            (&new_path, &to)
        } else {
            (&path, &id)
        };
        let files = (rel.as_str(), on_disk.as_str());
        let class = reclassed.as_ref().filter(|_| moving);
        let own = match class.map(|c| c.edges(&path, &text)) {
            Some(Ok(own)) => own,
            Some(Err(why)) => {
                report.blocked.push(format!("{on_disk}: {why}"));
                continue;
            }
            None => Default::default(),
        };
        // A `source:` or an `of:` is a path into the catalog, or the name of an entry. Only the
        // moved node's own can break, and only where it goes up or down a directory.
        let keys: &[&str] = if moving { &CATALOG_KEYS } else { &["target"] };
        let (mut edits, refused) = respell(&rel, &on_disk, &text, keys, |key, value| {
            // An empty target is no edge, and there is nothing to spell.
            if value.is_empty() {
                return None;
            }
            if key != "target" {
                return refs::source_path(root, (&path, owner), value);
            }
            if let Some(class) = class.filter(|_| own.contains(value)) {
                return Some(class.spelled(value, owner));
            }
            // Resolve from the same full paths as graph. Starting at a corpus id
            // loses the parent of the corpus when ../../corpus/unit/b.yml climbs
            // out and back in. A self-link follows the move just like an inbound one.
            let resolved = resolve_target(&path, value);
            let target = if resolved == old_path {
                &new_path
            } else if moving {
                &resolved
            } else {
                return None;
            };
            // Keep the author's spelling if it still lands on the intended file.
            if resolve_target(owner, value) == *target {
                return None;
            }
            // Instance targets use the explicit class directory. A target outside
            // the corpus (e.g. a catalog entry) can share a more distant ancestor.
            Some(match target.strip_prefix(corpus) {
                Ok(dest) => relative_target(owner_id, &slash(dest)),
                Err(_) => relative_from(&slash(owner), &slash(target)),
            })
        });
        for e in edits.iter_mut().filter(|e| own.contains(&e.from)) {
            e.place.what = What::Class;
        }
        report.take((edits, refused));
        report.take(refs::cites(files, &text, &|id| {
            (id == old_node).then(|| new_node.clone())
        }));
        report.take(refs::references(files, &text, Kind::Node, &|id| {
            let ours = id == old_node || (id == old_short && !shared);
            ours.then(|| new_short.to_string())
        }));
        if let Some(class) = class {
            match class.declared(files, &text) {
                rename_class::Declared::Set(edit) => report.edits.push(edit),
                rename_class::Declared::Left(line) => report.unhandled.push(line),
                rename_class::Declared::Refused(why) => report.blocked.push(why),
                rename_class::Declared::Absent => {}
            }
        }
    }
    let change = rename_questions::Change {
        ids: &|id| (id == old_node).then(|| new_node.clone()),
        class: None,
    };
    for set in rename_questions::SETS {
        match rename_questions::respell(root, set, &change) {
            rename_questions::Outcome::Untouched => {}
            rename_questions::Outcome::Unreadable(left) => report.unhandled.push(left),
            rename_questions::Outcome::Edited { edits, .. } => report.edits.extend(edits),
            rename_questions::Outcome::Refused(why) => report.blocked.extend(why),
        }
    }
    let called = refs::Called {
        rel: &slash(old_path.strip_prefix(root).unwrap_or(&old_path)),
        base: &report.corpus_dir.clone(),
    };
    prose(root, (&old_path, &new_path), &called, &mut report);
    if let Some(class) = reclassed.filter(|_| report.blocked.is_empty()) {
        let found = class.not_allowed(root, corpus, &report.edits);
        report.unhandled.extend(found);
    }
    if !report.blocked.is_empty() {
        report.edits.clear();
        report.unhandled.clear();
        return report;
    }

    report.moves.push(Edit {
        place: Spot::default(),
        file: slash(old_path.strip_prefix(root).unwrap_or(&old_path)),
        line: 0,
        from: from.clone(),
        to: to.clone(),
    });
    let old_text = std::fs::read_to_string(&old_path).unwrap_or_default();
    report.moved_from = Some(moved_from_line(
        report.moved_file(),
        &old_text,
        relative_target(&to, &from),
    ));
    report.commit_subject = format!("migrate: {from} → {to} ({} rewritten)", report.counted());
    report
}

/// The half of a plan that is the same for a node and a catalog entry: every Markdown link to the
/// file that moves, and the moved file's own, and then what still names it.
///
/// One walk, because the second list is defined against the first: a line is shown where it names
/// the old file in a place no edit takes.
fn prose(root: &Path, file: (&Path, &Path), called: &refs::Called, report: &mut RenameReport) {
    let (old_path, new_path) = file;
    let moved = refs::Moved::new(root, [(old_path.to_path_buf(), new_path.to_path_buf())]);
    let mut pages: Vec<_> = refs::sources(root)
        .into_iter()
        .map(|source| {
            let text = std::fs::read_to_string(&source.path).unwrap_or_default();
            let links = refs::links(&moved, &source.path, &text);
            (source, text, links)
        })
        .collect();
    // What a `cites:` span quotes has to change as the text it is quoted from did.
    let ours = pages
        .iter()
        .filter(|(source, _, (edits, _))| {
            source.standing == refs::Standing::Ours && !edits.is_empty()
        })
        .map(|(source, _, (edits, _))| {
            let made = edits.iter().map(|e| (e.from.clone(), e.to.clone()));
            (source.rel.clone(), made.collect())
        });
    let respelled: refs::Respelled = ours.collect();
    for (source, text, (edits, _)) in &mut pages {
        refs::requote(
            &respelled,
            (&report.named(called, &source.rel), source),
            text,
            edits,
        );
    }
    for (source, text, (edits, refused)) in pages {
        let file = report.named(called, &source.rel);
        let mut lines = std::collections::BTreeSet::new();
        match source.standing {
            refs::Standing::Ours => report.take((edits, refused)),
            _ => lines.extend(edits.iter().map(|e| e.line)),
        }
        if source.words {
            let made: Vec<&Edit> = report.edits.iter().filter(|e| e.file == file).collect();
            lines.extend(refs::mentions(root, called, &source, &text, &made));
        }
        // An id in a set that could not be read is not prose, and the report names the set apart.
        let unread = |u: &Unhandled| u.why == Left::Set && u.file == file;
        let unread = report.unhandled.iter().any(unread);
        let left = |line| {
            let named = refs::left(&file, line, &text, &source.standing);
            let why = if unread { Left::Set } else { named.why };
            Unhandled { why, ..named }
        };
        report.unhandled.extend(lines.into_iter().map(left));
    }
}

/// Where the `moved-from:` line goes in `text`, and what it replaces.
///
/// Top level only: the key starts its line. A new line goes at the end, which is top level
/// whatever the file ends with, and leaves every edit's line number where it was.
///
/// `migrate`'s class rename places one per instance it moves (#1192).
pub(crate) fn moved_from_line(file: String, text: &str, to: String) -> Edit {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|l| l.starts_with("moved-from:"));
    Edit {
        place: Spot::default(),
        file,
        line: at.unwrap_or(lines.len()) + 1,
        from: at
            .and_then(|i| scalar_on(lines[i], "moved-from"))
            .map(|(_, _, v)| v)
            .unwrap_or_default(),
        to,
    }
}

/// The line [`moved_from_line`] placed.
pub(crate) fn moved_from_text(e: &Edit) -> String {
    format!("moved-from: {}", e.to)
}

/// Write the line [`moved_from_line`] placed into the moved file, at `path`.
///
/// After the link edits, which it cannot disturb: it replaces one line of its own or adds one
/// past the last.
pub(crate) fn write_moved_from(path: &Path, e: &Edit) -> Result<()> {
    let text = std::fs::read_to_string(path)?;
    let mut lines = split_lines(&text);
    // A line added past the end takes the file's own line ending, as the rest of it has.
    let eol = lines
        .iter()
        .map(|(_, eol)| *eol)
        .find(|eol| !eol.is_empty())
        .unwrap_or("\n");
    match e.line.checked_sub(1).and_then(|i| lines.get_mut(i)) {
        Some((line, _)) => *line = moved_from_text(e),
        None => lines.push((moved_from_text(e), eol)),
    }
    if let Some((_, last)) = lines.last_mut() {
        if last.is_empty() {
            *last = eol;
        }
    }
    std::fs::write(path, join_lines(&lines))?;
    Ok(())
}

/// `text`'s lines as [`str::lines`] numbers them, each with the ending it had: `"\r\n"`, `"\n"`,
/// or `""` for a last line with none.
///
/// The line rewriters edit the first half and put the second back, so a CRLF file is written
/// back CRLF (#1614). Splitting with `lines()` and joining with `"\n"` rewrote every line of
/// it for an edit to one.
pub(crate) fn split_lines(text: &str) -> Vec<(String, &'static str)> {
    text.split_inclusive('\n')
        .map(|l| {
            if let Some(line) = l.strip_suffix("\r\n") {
                (line.to_string(), "\r\n")
            } else if let Some(line) = l.strip_suffix('\n') {
                (line.to_string(), "\n")
            } else {
                (l.to_string(), "")
            }
        })
        .collect()
}

/// The text [`split_lines`] read, with whatever edits were made to its lines.
pub(crate) fn join_lines(lines: &[(String, &str)]) -> String {
    lines.iter().map(|(l, eol)| format!("{l}{eol}")).collect()
}

/// `edits` made to `text`, each at the span `locate` finds for it on its line, and the edits
/// that could not be placed.
///
/// `migrate` and `rename` both plan a list of edits and make them on a second read of each
/// file, re-locating each one rather than trusting a recorded span. An edit whose line is gone,
/// or whose line `locate` finds nothing on, used to be dropped while the report and the commit
/// subject still counted it (#1614). The caller refuses and writes nothing when the second
/// list is not empty.
pub(crate) fn apply_edits<'a>(
    text: &str,
    edits: &[&'a Edit],
    locate: impl Fn(&str, &Edit) -> Option<(usize, usize)>,
) -> (String, Vec<&'a Edit>) {
    let mut lines = split_lines(text);
    let mut skipped = vec![];
    for &e in edits {
        let Some((line, _)) = e.line.checked_sub(1).and_then(|i| lines.get_mut(i)) else {
            skipped.push(e);
            continue;
        };
        let Some((start, end)) = locate(line, e) else {
            skipped.push(e);
            continue;
        };
        line.replace_range(start..end, &e.to);
    }
    (join_lines(&lines), skipped)
}

/// The refusal for an edit [`apply_edits`] could not place.
pub(crate) fn unplaced(e: &Edit) -> String {
    format!(
        "{}:{}: `{}` could not be rewritten on that line, so nothing was written",
        e.file, e.line, e.from
    )
}

/// The keys whose value names a catalog entry: an edge's `source:`, a quotation's `of:`
/// (RFC-0046), which lint resolves through the same function, and an edge's `target:`, which
/// resolves as a path from the node like any other (#1692).
const CATALOG_KEYS: [&str; 3] = ["source", "of", "target"];

/// The catalog half of [`plan`]. `from` is `catalog/old.md`, as [`catalog_id`] spells it.
///
/// A `source:` on a corpus edge, a quotation's `of:`, or an edge's own `target:` (a path, never a
/// stem) resolves the way `edge-source-unresolved` resolves it — the bare stem, or a path from the
/// node's own directory — and is rewritten in the form it was written in. [`prose`] has the links.
///
/// A `source:` that resolves to nothing is not touched — it was broken before the rename and
/// the rename did not break it — but the prose scan still shows it when it names the old
/// file, which is the reader's cue to check.
fn plan_catalog(root: &Path, corpus: &Path, from: String, new: &str) -> RenameReport {
    let to = catalog_entry(new);
    let mut report = RenameReport {
        commit_subject: String::new(),
        to_stage: ToStage::default(),
        corpus_dir: ".yidam".to_string(),
        from: from.clone(),
        to: to.clone(),
        catalog: true,
        applied: false,
        moves: vec![],
        edits: vec![],
        moved_from: None,
        unhandled: vec![],
        blocked: vec![],
    };

    let yidam = root.join(".yidam");
    let old_path = yidam.join(&from);
    let new_path = yidam.join(&to);
    let name = |id: &str| id.strip_prefix("catalog/").unwrap_or(id).to_string();
    let (old_name, new_name) = (name(&from), name(&to));
    // `README.md` is the one file in the directory the catalog walk does not read as an entry.
    let is_entry = |n: &str| n != "README.md" && !n.contains('/');
    if !old_path.is_file() || !is_entry(&old_name) {
        report
            .blocked
            .push(format!("{from} is not a catalog entry"));
    }
    if !is_entry(&new_name) {
        report.blocked.push(format!(
            "{to} is not a catalog entry name — the catalog is one directory deep"
        ));
    }
    if new_path.exists() {
        report.blocked.push(format!(
            "{to} already exists — renaming onto it would lose it"
        ));
    }
    if from == to {
        report
            .blocked
            .push("the two names are the same".to_string());
    }
    if !report.blocked.is_empty() {
        return report;
    }

    let stem = |name: &str| name.strip_suffix(".md").unwrap_or(name).to_string();
    let (old_stem, new_stem) = (stem(&old_name), stem(&new_name));
    let old_rel = format!(".yidam/{from}");
    let new_rel = format!(".yidam/{to}");
    for path in walk_corpus_instances(corpus) {
        let rel = slash(path.strip_prefix(root).unwrap_or(&path));
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // The mention scan below reads a finding record on purpose, where this does not
        // (#2374): its words name the old file and are shown, not edited.
        let dir = Path::new(&rel).parent().unwrap_or(Path::new(""));
        let (edits, refused) = respell(&rel, &rel, &text, &CATALOG_KEYS, |key, value| {
            // The two readings `edge-source-unresolved` admits, from the function it reads
            // them with, so this cannot rewrite a value that check would not have resolved.
            // A `target:` has only the second: it is a path from the node, as `dangling-edge`
            // resolves it, and never a bare stem.
            let [by_stem, by_path] = source_targets(dir, Path::new(".yidam/catalog"), value);
            if key != "target" && lands_on(&by_stem, &old_rel) {
                Some(new_stem.clone())
            } else if lands_on(&by_path, &old_rel) {
                Some(relative_from(&rel, &new_rel))
            } else {
                None
            }
        });
        report.take((edits, refused));
        report.take(refs::references(
            (&rel, &rel),
            &text,
            Kind::Catalog,
            &|entry| (entry == old_stem).then(|| new_stem.clone()),
        ));
    }
    match entry_name(
        &old_rel,
        &old_path,
        &report.moved_file(),
        &old_stem,
        &new_stem,
    ) {
        EntryName::Follows(edit) => report.edits.push(edit),
        EntryName::Left(line) => report.unhandled.push(line),
        EntryName::Refused(why) => report.blocked.push(why),
        EntryName::Absent => {}
    }

    let called = refs::Called {
        rel: &old_rel,
        base: ".yidam",
    };
    prose(root, (&old_path, &new_path), &called, &mut report);
    if !report.blocked.is_empty() {
        report.edits.clear();
        report.unhandled.clear();
        return report;
    }

    report.moves.push(Edit {
        place: Spot::default(),
        file: slash(old_path.strip_prefix(root).unwrap_or(&old_path)),
        line: 0,
        from: from.clone(),
        to: to.clone(),
    });
    report.commit_subject = format!(
        "migrate: {from} → {to} ({} citation(s) rewritten)",
        report.inbound().count()
    );
    report
}

/// What a catalog entry's own `name:` does when its file is renamed.
enum EntryName {
    Absent,
    Follows(Edit),
    Left(Unhandled),
    Refused(String),
}

/// A `name:` that is the old file name follows it (#3271). One that a person wrote as a title says
/// what the source is, and is left.
fn entry_name(on_disk: &str, path: &Path, file: &str, old: &str, new: &str) -> EntryName {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let read = |text: &str| crate::parse::parse_frontmatter(text).name;
    let Some(name) = read(&text) else {
        return EntryName::Absent;
    };
    // The header is the lines between the first two `---`.
    let ends = text.lines().skip(1).position(|l| l.trim_end() == "---");
    let within = 1..ends.map_or(0, |n| n + 1);
    if name != old {
        let at = |line: &str| super::migrate_blocks::key_of(line) == Some("name");
        let line = text.lines().take(within.end).position(at).unwrap_or(0);
        return EntryName::Left(Unhandled {
            file: file.to_string(),
            line: line + 1,
            text: format!("name: {name}"),
            why: Left::Name,
        });
    }
    let key = refs::Key {
        key: "name",
        within,
        what: What::Name,
        read: &read,
    };
    match refs::header((file, on_disk), &text, &key, (old, new)) {
        Ok(edit) => EntryName::Follows(edit),
        Err(why) => EntryName::Refused(why),
    }
}

/// The bytes of its line in `text` that an edit replaces: the ones the plan read, or, where the
/// line has changed since, the first reference of that kind on it that still says what the edit
/// takes away. `free` says whether a place is still to be taken, so that two edits never share one.
///
/// For the editor, whose buffer may not be what is on disk.
pub(crate) fn locate(text: &str, e: &Edit, free: impl Fn(usize) -> bool) -> Option<(usize, usize)> {
    let line = text.lines().nth(e.line.checked_sub(1)?)?;
    let again: Vec<(usize, usize)> = match e.place.what {
        What::Edge | What::Class => targets_on(line)
            .into_iter()
            .map(|(start, end, _)| (start, end))
            .collect(),
        What::Prose => {
            let masked = crate::markdown::mask_code_spans(line);
            line_links(&masked).into_iter().map(|l| l.path).collect()
        }
        // The question set and the goal set name a node by id, under keys of their own (#2670).
        What::Question | What::Goal => rename_questions::set_at(&e.file)?
            .citations(text)
            .into_iter()
            .filter(|c| c.line == e.line)
            .map(|c| (c.start, c.end))
            .collect(),
        What::Cite | What::Reference | What::Name => vec![],
    };
    let held = |&(start, end): &(usize, usize)| {
        line.get(start..end) == Some(e.from.as_str()) && free(start)
    };
    e.place.at.into_iter().chain(again).find(held)
}

/// Apply the plan.
///
/// Every edit is placed before anything is written, and one that cannot be placed blocks the
/// whole rename (#1614). Every edit is recorded under the path its file has when the command
/// finishes, so the moved node's are read from the name it is leaving; the move then goes
/// before the writes, which land at the names in the plan.
///
/// Nothing observes a half-state. A gate that reads the working tree reads it once the command
/// returns, and one that reads the index (`--staged`) finds it as it was: nothing here stages.
fn apply(root: &Path, report: &mut RenameReport) -> Result<()> {
    let base = root.join(&report.corpus_dir);
    let old_path = base.join(&report.from);
    let new_path = base.join(&report.to);

    // Every file's new text first, and the move and the writes only once each edit has been
    // placed: an edit that cannot be is a refusal with nothing touched, not a count that
    // includes it over a file that does not.
    let moved = report.moved_file();
    let mut by_file: std::collections::BTreeMap<&str, Vec<&Edit>> = Default::default();
    for e in &report.edits {
        by_file.entry(&e.file).or_default().push(e);
    }
    let mut written = vec![];
    let mut skipped = vec![];
    for (file, edits) in by_file {
        // The mover's edits are filed under its new name, and it is still at its old one.
        let read = if file == moved {
            old_path.clone()
        } else {
            root.join(file)
        };
        let text = std::fs::read_to_string(&read)?;
        // A second read of the file the plan read. Where the bytes an edit replaces are no longer
        // the ones it read, the edit is missed and the rename refused.
        let (out, missed) = refs::put(&text, &edits);
        skipped.extend(missed.into_iter().map(unplaced));
        written.push((root.join(file), out));
    }
    if !skipped.is_empty() {
        report.blocked = skipped;
        report.moves.clear();
        report.moved_from = None;
        return Ok(());
    }

    if let Some(parent) = new_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(&old_path, &new_path)?;
    for (path, out) in written {
        std::fs::write(&path, out)?;
    }

    if let Some(e) = &report.moved_from {
        write_moved_from(&new_path, e)?;
    }

    let left = slash(old_path.strip_prefix(root).unwrap_or(&old_path));
    let files: Vec<String> = report.edits.iter().map(|e| e.file.clone()).collect();
    report.to_stage = to_stage::to_stage(root, files.into_iter().chain([left, moved]));
    report.applied = true;
    Ok(())
}

pub(crate) fn render_rename(r: &RenameReport) -> String {
    if !r.blocked.is_empty() {
        let mut out = format!("Cannot rename {} → {}:\n", r.from, r.to);
        for b in &r.blocked {
            let _ = writeln!(out, "  {b}");
        }
        return out.trim_end().to_string();
    }
    // Inbound and the mover's own are counted apart, because only inbound reaches the commit
    // subject. One number for both is a summary that says four over a message that says three.
    let inbound: Vec<&Edit> = r.inbound().collect();
    let mut out = format!(
        "{} {} → {}\n{} rewritten across {} file(s)\n",
        if r.applied { "Renamed" } else { "Would rename" },
        r.from,
        r.to,
        r.counted(),
        inbound
            .iter()
            .map(|e| e.file.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    );
    for e in &inbound {
        let _ = writeln!(out, "  {}:{}  {} → {}", e.file, e.line, e.from, e.to);
    }
    let moved = r.moved_file();
    let own = |what: fn(What) -> bool| {
        let of = |e: &&Edit| e.file == moved && what(e.place.what);
        r.edits.iter().filter(of).collect::<Vec<_>>()
    };
    let list = |out: &mut String, edits: &[&Edit]| {
        for e in edits {
            let _ = writeln!(out, "  {}:{}  {} → {}", e.file, e.line, e.from, e.to);
        }
    };
    let class = own(|what| what == What::Class);
    if !class.is_empty() {
        let _ = writeln!(out, "\nThe moved node says which class it is in now:");
        list(&mut out, &class);
    }
    let name = own(|what| what == What::Name);
    if !name.is_empty() {
        let _ = writeln!(
            out,
            "\nThe entry's `name:` was its file name, and follows it:"
        );
        list(&mut out, &name);
    }
    let links = own(|what| !matches!(what, What::Class | What::Name));
    if !links.is_empty() {
        let _ = writeln!(
            out,
            "\n{} link(s) inside the moved {} re-relativized:",
            links.len(),
            if r.catalog { "entry" } else { "node" }
        );
        list(&mut out, &links);
    }
    if let Some(e) = &r.moved_from {
        let _ = writeln!(
            out,
            "\nThe moved node records where it came from, so its ages carry:\n  {}:{}  {}",
            e.file,
            e.line,
            moved_from_text(e)
        );
    }
    let (mut left, prose) = rename_questions::apart(&r.unhandled);
    left.sort_by_key(|u| &u.file);
    out.push_str(&rename_questions::render_unread(&left, "ids"));
    for (why, heading) in [
        (
            Left::Mention,
            "prose reference(s) NOT rewritten — check these by hand:",
        ),
        (
            Left::Sealed,
            "reference(s) NOT rewritten, in a record that stays as it was written:",
        ),
        (
            Left::Region,
            "reference(s) NOT rewritten, in a region `.yidam/authorship.yml` says is not yours:",
        ),
        (
            Left::Class,
            "finding(s) the new class makes, NOT fixed — `yidam lint` will report them:",
        ),
    ] {
        let under: Vec<_> = prose.iter().filter(|u| u.why == why).collect();
        if !under.is_empty() {
            let _ = writeln!(out, "\n{} {heading}", under.len());
        }
        for u in under {
            let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, u.text);
        }
    }
    for u in prose.iter().filter(|u| u.why == Left::Name) {
        let _ = writeln!(
            out,
            "\nThe entry's `name:` was not its file name, so it stays:\n  {}:{}  {}",
            u.file, u.line, u.text
        );
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// Rename a corpus node or a catalog entry, rewriting every edge into it.
pub fn rename(old: &str, new: &str, dry_run: bool, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    crate::projection::refuse_if_projection(&root, "rename")?;
    let corpus = yidam_corpus_dir(&root);
    let mut report = plan(&root, &corpus, old, new);

    if report.blocked.is_empty() && !dry_run {
        apply(&root, &mut report)?;
    }

    let blocked = !report.blocked.is_empty();
    crate::report::gate(&root, format, report, !blocked, |r| {
        println!("{}", render_rename(r))
    })
}

/// `yidam rename`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct RenameArgs {
    /// Node to rename, e.g. `concept/old.yml` or `concept/old`; or a catalog entry, `catalog/old`
    old: String,
    /// Its new id, e.g. `concept/new` — may move it to another class. For a catalog entry, `new`
    new: String,
    /// Print the plan and change nothing
    #[arg(long)]
    dry_run: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl RenameArgs {
    /// Run `yidam rename` as these arguments ask.
    pub fn run(self) -> Result<()> {
        rename(&self.old, &self.new, self.dry_run, self.format.value)
    }
}

#[cfg(test)]
mod args_tests {
    use super::RenameArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: RenameArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<RenameArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("rename").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn the_first_name_is_the_old_one_and_a_bare_rename_writes_as_text() {
        let a = try_parse(&["concept/before", "concept/after"]).unwrap();
        assert_eq!(a.old, "concept/before");
        assert_eq!(a.new, "concept/after");
        assert!(!a.dry_run);
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn each_flag_lands_in_its_own_field() {
        let a = try_parse(&["--dry-run", "a", "--format", "json", "b"]).unwrap();
        assert_eq!((a.old.as_str(), a.new.as_str()), ("a", "b"));
        assert!(a.dry_run);
        assert!(a.format.value.is_json());
    }

    #[test]
    fn a_rename_needs_both_names() {
        let e = try_parse(&["concept/only"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use tempfile::TempDir;

    fn corpus() -> (TempDir, PathBuf, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        let corpus = root.join(".yidam/corpus");
        for class in ["concept", "gauge"] {
            std::fs::create_dir_all(corpus.join(class)).unwrap();
            std::fs::write(
                corpus.join(format!("{class}.ont.yml")),
                format!("class: {class}\nlabel: {class}\n"),
            )
            .unwrap();
        }
        (tmp, root, corpus)
    }

    fn write(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn an_id_is_accepted_bare_or_with_the_corpus_prefix() {
        assert_eq!(corpus_id(".yidam/corpus", "concept/a"), "concept/a.yml");
        assert_eq!(corpus_id(".yidam/corpus", "concept/a.yml"), "concept/a.yml");
        assert_eq!(
            corpus_id(".yidam/corpus", ".yidam/corpus/concept/a.yml"),
            "concept/a.yml"
        );
    }

    #[test]
    fn a_target_is_written_the_long_way_even_for_a_sibling() {
        assert_eq!(
            relative_target("concept/a.yml", "concept/b.yml"),
            "../concept/b.yml"
        );
        assert_eq!(
            relative_target("concept/a.yml", "gauge/g.yml"),
            "../gauge/g.yml"
        );
    }

    #[test]
    fn every_inbound_edge_is_rewritten() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlabel: Old\n",
        );
        write(
            &corpus.join("concept/b.yml"),
            "class: concept\nlinks:\n  - target: ../concept/old.yml\n    relationship: r\n",
        );
        write(
            &corpus.join("gauge/g.yml"),
            "class: gauge\nlinks:\n  - target: ../concept/old.yml\n    relationship: r\n",
        );

        let mut r = plan(&root, &corpus, "concept/old", "concept/new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.edits.len(), 2);
        apply(&root, &mut r).unwrap();

        assert!(corpus.join("concept/new.yml").is_file());
        assert!(!corpus.join("concept/old.yml").exists());
        assert!(read(&corpus.join("concept/b.yml")).contains("target: ../concept/new.yml"));
        assert!(read(&corpus.join("gauge/g.yml")).contains("target: ../concept/new.yml"));
    }

    /// The half only the moved file knows about.
    ///
    /// A same-directory target survives a rename inside one class and breaks the moment the
    /// node moves to another. Fixing every other file and breaking the one you moved would be
    /// a strange kind of correct.
    #[test]
    fn the_moved_nodes_own_links_are_re_relativized() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlinks:\n  - target: sibling.yml\n    relationship: r\n",
        );
        write(&corpus.join("concept/sibling.yml"), "class: concept\n");

        let mut r = plan(&root, &corpus, "concept/old", "gauge/moved");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &mut r).unwrap();

        let moved = read(&corpus.join("gauge/moved.yml"));
        assert!(
            moved.contains("target: ../concept/sibling.yml"),
            "the moved node still points at its old sibling: {moved}"
        );
    }

    #[test]
    fn only_the_link_that_reenters_the_corpus_follows_the_move() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/old.yml"), "class: concept\n");
        // The same suffix also names a real file outside the corpus.
        std::fs::create_dir_all(root.join(".yidam/concept")).unwrap();
        write(&root.join(".yidam/concept/old.yml"), "other file\n");
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlinks:\n  - target: ../../corpus/concept/old.yml\n  - target: ../../concept/old.yml\n",
        );

        let mut r = plan(&root, &corpus, "concept/old", "gauge/moved");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &mut r).unwrap();
        assert_eq!(
            read(&corpus.join("concept/a.yml")),
            "class: concept\nlinks:\n  - target: ../gauge/moved.yml\n  - target: ../../concept/old.yml\n"
        );
    }

    /// The fourth edit. The moved node names the path it left, so the age folds can carry
    /// its counts across the move (#1180). It is not a link, so it is counted apart from the
    /// links: the summary and the commit subject still count the same thing.
    #[test]
    fn the_moved_node_records_the_path_it_left() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlabel: Old\n",
        );

        let mut r = plan(&root, &corpus, "concept/old", "gauge/moved");
        let links = r.edits.iter().filter(|e| e.place.what != What::Class);
        assert_eq!(links.count(), 0, "not a link edit: {:?}", r.edits);
        apply(&root, &mut r).unwrap();

        assert_eq!(
            read(&corpus.join("gauge/moved.yml")),
            "class: gauge\nlabel: Old\nmoved-from: ../concept/old.yml\n"
        );
        let e = r.moved_from.as_ref().unwrap();
        assert_eq!(
            (e.file.as_str(), e.line),
            (".yidam/corpus/gauge/moved.yml", 3)
        );
        assert!(render_rename(&r).contains("gauge/moved.yml:3  moved-from: ../concept/old.yml"));
        assert!(r.commit_subject.ends_with("(0 inbound link(s) rewritten)"));
    }

    /// Each move names only the path it left, so a second rename replaces the line rather
    /// than adding another.
    #[test]
    fn a_second_move_replaces_the_line_the_first_wrote() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/mid.yml"),
            "class: concept\nmoved-from: ../concept/first.yml\nlabel: Mid\n",
        );

        let mut r = plan(&root, &corpus, "concept/mid", "concept/last");
        apply(&root, &mut r).unwrap();

        assert_eq!(
            read(&corpus.join("concept/last.yml")),
            "class: concept\nmoved-from: ../concept/mid.yml\nlabel: Mid\n"
        );
        assert_eq!(r.moved_from.as_ref().unwrap().from, "../concept/first.yml");
    }

    /// The line `rename` writes is the one the history fold reads. Rename an uncited open
    /// question, commit it, and both of its ages are still the ones it had.
    #[test]
    fn a_renamed_node_keeps_its_ages() {
        use crate::cmd::lint::history::{open_question_age, uncited_age};
        use crate::git::fixture::{commit_at, init};

        let (_t, root, corpus) = corpus();
        init(&root);
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlabel: Old\ndescription: it is `[open]`\n",
        );
        commit_at(&root, "open: old", "2026-01-01T00:00:00Z");
        write(&corpus.join("gauge/g.yml"), "class: gauge\n");
        commit_at(&root, "establish: g", "2026-01-05T00:00:00Z");

        let mut r = plan(&root, &corpus, "concept/old", "gauge/moved");
        apply(&root, &mut r).unwrap();
        commit_at(&root, &r.commit_subject, "2026-01-09T00:00:00Z");

        let key = ".yidam/corpus/gauge/moved.yml";
        assert_eq!(uncited_age(&root).get(key).map(|a| a.commits), Some(3));
        assert_eq!(
            open_question_age(&root).get(key).map(|a| a.commits),
            Some(3)
        );
    }

    /// The other half: a link the move does not break is left alone.
    ///
    /// `concept/low-flow.yml` pointed at `./base-flow-separation.yml`, and renaming it within
    /// `concept/` churned that into the equivalent `../concept/base-flow-separation.yml` —
    /// a fourth line in a diff whose commit message said three (#920).
    #[test]
    fn a_link_the_move_does_not_break_keeps_the_words_it_was_written_with() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlinks:\n  - target: ./sibling.yml\n    relationship: r\n",
        );
        write(&corpus.join("concept/sibling.yml"), "class: concept\n");

        let mut r = plan(&root, &corpus, "concept/old", "concept/new");
        assert!(
            r.edits.is_empty(),
            "nothing broke, so nothing moves: {:?}",
            r.edits
        );
        apply(&root, &mut r).unwrap();
        assert!(read(&corpus.join("concept/new.yml")).contains("target: ./sibling.yml"));
    }

    /// An edit inside the renamed file is reported at the name the reader will find it under.
    ///
    /// The plan runs before the move, so the obvious path to record is the one being left —
    /// and a reader who opened it found nothing there (#920).
    #[test]
    fn the_moved_nodes_own_edits_are_reported_under_its_new_path() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlinks:\n  - target: sibling.yml\n    relationship: r\n",
        );
        write(&corpus.join("concept/sibling.yml"), "class: concept\n");

        let r = plan(&root, &corpus, "concept/old", "gauge/moved");
        assert_eq!(r.edits.len(), 2, "its link and its class: {:?}", r.edits);
        let moved = |e: &Edit| e.file == ".yidam/corpus/gauge/moved.yml";
        assert!(r.edits.iter().all(moved), "{:?}", r.edits);
    }

    /// The summary and the commit subject count the same thing.
    ///
    /// They disagreed: the summary counted every rewrite and the subject counted the inbound
    /// ones, so a rename that touched the moved node printed four over a message saying three
    /// with nothing to explain the gap (#920). Now the moved node's own rewrites are a second
    /// stanza with its own count.
    #[test]
    fn the_summary_count_and_the_commit_count_are_the_same_number() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlinks:\n  - target: sibling.yml\n    relationship: r\n",
        );
        write(&corpus.join("concept/sibling.yml"), "class: concept\n");
        write(
            &corpus.join("concept/b.yml"),
            "class: concept\nlinks:\n  - target: ../concept/old.yml\n    relationship: r\n",
        );

        let r = plan(&root, &corpus, "concept/old", "gauge/moved");
        assert_eq!(r.edits.len(), 3, "one inbound, and its own link and class");
        let rendered = render_rename(&r);
        assert!(
            rendered.contains("1 inbound link(s) rewritten across 1 file(s)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("(1 inbound link(s) rewritten)"),
            "the subject must carry the number the summary printed: {rendered}"
        );
        assert!(
            rendered.contains("1 link(s) inside the moved node re-relativized:"),
            "the rewrite the subject does not count must still be shown: {rendered}"
        );
    }

    /// A node linking to itself keeps linking to itself.
    #[test]
    fn a_self_edge_follows_the_node() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlinks:\n  - target: ../concept/old.yml\n    relationship: r\n",
        );
        let mut r = plan(&root, &corpus, "concept/old", "concept/new");
        apply(&root, &mut r).unwrap();
        assert!(read(&corpus.join("concept/new.yml")).contains("target: ../concept/new.yml"));
    }

    #[test]
    fn renaming_onto_an_existing_node_is_refused() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/a.yml"), "class: concept\n");
        write(&corpus.join("concept/b.yml"), "class: concept\n");
        let r = plan(&root, &corpus, "concept/a", "concept/b");
        assert!(r.blocked.iter().any(|b| b.contains("already exists")));
        assert!(r.edits.is_empty(), "a blocked plan touches nothing");
    }

    /// A class definition is not a node.
    ///
    /// Renaming `<class>.ont.yml` without the directory beside it breaks every instance in
    /// that class at once — `graph-check` matches the two by name. Found by a test on the
    /// LSP's `prepareRename`, which offered F2 on one; this refused nothing until it did.
    #[test]
    fn a_class_definition_is_not_renameable_as_a_node() {
        let (_t, root, corpus) = corpus();
        let r = plan(&root, &corpus, "concept.ont.yml", "notion.ont.yml");
        assert!(r.blocked.iter().any(|b| b.contains("not a corpus node")));
    }

    #[test]
    fn renaming_something_that_is_not_a_node_is_refused() {
        let (_t, root, corpus) = corpus();
        let r = plan(&root, &corpus, "concept/ghost", "concept/x");
        assert!(r.blocked.iter().any(|b| b.contains("not a corpus node")));
    }

    /// Moving into a class with no `.ont.yml` is a `graph-check` failure the moment the file
    /// lands. Refusing beats moving the node and letting the gate explain it afterwards.
    #[test]
    fn moving_into_an_undeclared_class_is_refused() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/a.yml"), "class: concept\n");
        let r = plan(&root, &corpus, "concept/a", "invented/a");
        assert!(r.blocked.iter().any(|b| b.contains("invented.ont.yml")));
    }

    /// Reported, never rewritten — and the report is the whole point.
    #[test]
    fn a_prose_link_is_rewritten_and_a_mention_beside_it_is_reported() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/old.yml"), "class: concept\n");
        std::fs::write(
            root.join(".yidam/corpus/README.md"),
            "See [Old](concept/old.yml) for the details.\nIt was concept/old.yml.\n",
        )
        .unwrap();
        let r = plan(&root, &corpus, "concept/old", "concept/new");
        assert_eq!(r.edits.len(), 1, "{:?}", r.edits);
        assert_eq!(r.edits[0].to, "concept/new.yml");
        assert_eq!(r.unhandled.len(), 1, "{:?}", r.unhandled);
        assert_eq!(r.unhandled[0].line, 2);
        assert!(render_rename(&r).contains("1 prose reference(s) NOT rewritten"));
    }

    /// Neither built-in region is scanned: the prelude is read-only here, and an unpacked
    /// dependency is rewritten by the next `tonpa install` (#1483). The corpus README is the
    /// control.
    #[test]
    fn prose_in_a_built_in_region_is_neither_reported_nor_rewritten() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/old.yml"), "class: concept\n");
        catalog(&root, "old.md", "---\nobtained: true\n---\n");
        for rel in [
            ".yidam/corpus/README.md",
            ".yidam/.vendor/prelude/x.md",
            ".yidam/tonpa/sibling/corpus/README.md",
        ] {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            write(
                &root.join(rel),
                "See [Old](concept/old.yml) and [it](../catalog/old.md).\n",
            );
        }
        let files = |r: &RenameReport| -> Vec<String> {
            let mut f: Vec<String> = r.unhandled.iter().map(|u| u.file.clone()).collect();
            f.extend(r.edits.iter().map(|e| e.file.clone()));
            f
        };
        let r = plan(&root, &corpus, "concept/old", "concept/new");
        assert_eq!(files(&r), vec![".yidam/corpus/README.md"]);
        let r = plan(&root, &corpus, "catalog/old", "new");
        assert_eq!(files(&r), vec![".yidam/corpus/README.md"]);
    }

    /// The suggested subject has to be one `lint --commits` accepts.
    ///
    /// RFC-0014's own example says `rename:`, which is in no verb list — reported by the lint
    /// *and* filed as Epistemic, which is the double cost GRAPH.md names.
    #[test]
    fn the_suggested_commit_verb_is_in_the_vocabulary() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/old.yml"), "class: concept\n");
        let r = plan(&root, &corpus, "concept/old", "concept/new");
        let verb = r.commit_subject.split(": ").next().unwrap();
        assert!(
            yidam_core::git::is_recognized_verb(verb),
            "suggested `{verb}:`, which the lint rejects"
        );
        assert_eq!(
            yidam_core::git::classify_commit("", &r.commit_subject).kind,
            yidam_core::git::CommitKind::Operational,
            "a rename is infrastructure, not a change in understanding"
        );
    }

    /// A dry run is a plan and nothing else.
    #[test]
    fn a_dry_run_touches_nothing() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/old.yml"), "class: concept\n");
        write(
            &corpus.join("concept/b.yml"),
            "class: concept\nlinks:\n  - target: ../concept/old.yml\n    relationship: r\n",
        );
        let r = plan(&root, &corpus, "concept/old", "concept/new");
        assert!(!r.applied);
        assert_eq!(r.edits.len(), 1);
        assert!(corpus.join("concept/old.yml").is_file());
        assert!(read(&corpus.join("concept/b.yml")).contains("../concept/old.yml"));
    }

    /// Quoted targets and trailing comments are rewritten in place, not flattened.
    #[test]
    fn a_quoted_target_keeps_its_quotes_and_its_comment() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/old.yml"), "class: concept\n");
        write(
            &corpus.join("concept/b.yml"),
            "class: concept\nlinks:\n  - target: \"../concept/old.yml\" # why\n    relationship: r\n",
        );
        let mut r = plan(&root, &corpus, "concept/old", "concept/new");
        apply(&root, &mut r).unwrap();
        assert!(
            read(&corpus.join("concept/b.yml")).contains("target: \"../concept/new.yml\" # why")
        );
    }

    /// A link the graph reads is rewritten however its line spells it: a flow mapping, a list of
    /// them on one line, a quoted key. The line reader took only a bare key behind indentation
    /// and dashes, so each of these was left dangling and the report said 0 links.
    #[test]
    fn a_link_in_a_flow_mapping_or_under_a_quoted_key_is_rewritten() {
        for links in [
            "links:\n  - {relationship: x, target: ../concept/old.yml}\n",
            "links:\n  - {target: ../concept/old.yml, relationship: x} # why\n",
            "links:\n  - { \"relationship\": \"x, y\", \"target\": \"../concept/old.yml\" }\n",
            "links:\n  - {relationship: x, 'target':'../concept/old.yml'}\n",
            "links: [{relationship: x, target: old.yml}, {relationship: y, target: old.yml}]\n",
            "links:\n  - relationship: x\n    \"target\": ../concept/old.yml\n",
            "links:\n  - 'target' : ../concept/old.yml\n    relationship: x\n",
        ] {
            let (_t, root, corpus) = corpus();
            write(&corpus.join("concept/old.yml"), "class: concept\n");
            let text = format!("class: concept\n{links}");
            write(&corpus.join("concept/b.yml"), &text);
            let mut r = plan(&root, &corpus, "concept/old", "concept/new");
            assert!(r.blocked.is_empty(), "{links}: {:?}", r.blocked);
            assert_eq!(r.edits.len(), links.matches("old.yml").count(), "{links}");
            apply(&root, &mut r).unwrap();
            assert!(r.applied, "{links}: {:?}", r.blocked);
            let want = text
                .replace("../concept/old.yml", "old.yml")
                .replace("old.yml", "../concept/new.yml");
            assert_eq!(read(&corpus.join("concept/b.yml")), want);
        }
    }

    /// A link the graph reads and no line reader can place refuses the rename, names its line,
    /// and touches nothing. The scan and the parse are compared, so a form nobody thought of is
    /// refused rather than dropped.
    #[test]
    fn a_link_that_cannot_be_rewritten_blocks_the_rename_and_names_its_line() {
        for (links, line) in [
            (
                "links:\n  - {relationship: x,\n     target: ../concept/old.yml}\n",
                4,
            ),
            (
                "links:\n  - relationship: x\n    target: >-\n      ../concept/old.yml\n",
                5,
            ),
            (
                "links:\n  - relationship: x\n    target: &t ../concept/old.yml\n",
                4,
            ),
            (
                "links:\n  - {relationship: x, target: \"..\\/concept/old.yml\"}\n",
                3,
            ),
        ] {
            let (_t, root, corpus) = corpus();
            write(&corpus.join("concept/old.yml"), "class: concept\n");
            let text = format!("class: concept\n{links}");
            write(&corpus.join("concept/b.yml"), &text);
            let r = plan(&root, &corpus, "concept/old", "concept/new");
            assert_eq!(r.blocked.len(), 1, "{links}: {:?}", r.blocked);
            let at = format!(".yidam/corpus/concept/b.yml:{line}: ");
            assert!(r.blocked[0].starts_with(&at), "{links}: {:?}", r.blocked);
            assert!(r.edits.is_empty() && r.moves.is_empty(), "{links}");
        }
    }

    /// Text that only looks like a flow link is not one: a block scalar quoting the syntax, and
    /// a property that happens to be called `target`.
    #[test]
    fn flow_text_that_is_not_a_link_is_left_alone() {
        let (_t, root, corpus) = corpus();
        let text = "class: concept\nproperties:\n  aim: {target: five}\ndescription: |\n  - {relationship: x, target: ../concept/z.yml}\n";
        write(&corpus.join("concept/old.yml"), text);
        let mut r = plan(&root, &corpus, "concept/old", "gauge/new");
        let class = |e: &Edit| e.place.what == What::Class;
        assert!(r.edits.iter().all(class), "{:?}", r.edits);
        apply(&root, &mut r).unwrap();
        let text = text.replacen("concept", "gauge", 1);
        assert!(read(&corpus.join("gauge/new.yml")).starts_with(&text));
    }

    /// The mover's own flow links, and a catalog entry's three keys in one flow mapping.
    #[test]
    fn a_flow_mapping_is_read_for_the_movers_links_and_for_a_catalog_entry() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/a.yml"), "class: concept\n");
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlinks:\n  - {relationship: x, target: a.yml}\n",
        );
        let mut r = plan(&root, &corpus, "concept/old", "gauge/new");
        apply(&root, &mut r).unwrap();
        assert!(read(&corpus.join("gauge/new.yml")).contains("target: ../concept/a.yml}"));

        catalog(&root, "acs.md", "---\nobtained: true\n---\n# ACS\n");
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlinks:\n  - {relationship: x, target: ../../catalog/acs.md, source: acs}\n",
        );
        let mut r = plan(&root, &corpus, "catalog/acs", "census");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &mut r).unwrap();
        assert!(read(&corpus.join("concept/a.yml"))
            .contains("{relationship: x, target: ../../catalog/census.md, source: census}"));

        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlinks:\n  - relationship: x\n    source: >-\n      census\n    target: ../gauge/new.yml\n",
        );
        let r = plan(&root, &corpus, "catalog/census", "acs");
        assert_eq!(r.blocked.len(), 1, "{:?}", r.blocked);
        assert!(r.blocked[0].starts_with(".yidam/corpus/concept/a.yml:5: "));
    }

    /// The rewrite must not reflow a file it happens to touch.
    #[test]
    fn a_file_keeps_its_shape() {
        let (_t, root, corpus) = corpus();
        write(&corpus.join("concept/old.yml"), "class: concept\n");
        let original =
            "class: concept\n\n# a comment\nlinks:\n  - target: ../concept/old.yml\n    relationship: r\n";
        write(&corpus.join("concept/b.yml"), original);
        let mut r = plan(&root, &corpus, "concept/old", "concept/new");
        apply(&root, &mut r).unwrap();
        assert_eq!(
            read(&corpus.join("concept/b.yml")),
            original.replace("old.yml", "new.yml")
        );
    }

    /// A CRLF file is written back CRLF: the edited line, and the `moved-from:` line added to
    /// the mover (#1614). Both were written LF, which rewrote every line of the file.
    #[test]
    fn a_crlf_file_keeps_its_line_endings() {
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\r\nlabel: Old\r\n",
        );
        let inbound =
            "class: concept\r\nlinks:\r\n  - target: ../concept/old.yml\r\n    relationship: r\r\n";
        write(&corpus.join("concept/b.yml"), inbound);
        let mut r = plan(&root, &corpus, "concept/old", "concept/new");
        apply(&root, &mut r).unwrap();
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(
            read(&corpus.join("concept/b.yml")),
            inbound.replace("old.yml", "new.yml")
        );
        assert_eq!(
            read(&corpus.join("concept/new.yml")),
            "class: concept\r\nlabel: Old\r\nmoved-from: ../concept/old.yml\r\n"
        );
    }

    /// An edit the plan found and the apply cannot place blocks the rename, and nothing is
    /// moved or written (#1614). Here the line the plan read has changed under it, which is
    /// the one way left for a link the parser read to be unplaceable (#1691). It used to be
    /// counted as rewritten, and left pointing at a file the rename moved.
    #[test]
    fn an_edit_the_apply_cannot_place_blocks_the_rename() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n# Old\n");
        let citing = "---\nobtained: true\n---\nSee [Old](old.md \"the old one\").\n";
        catalog(&root, "other.md", citing);
        let mut r = plan(&root, &corpus, "catalog/old", "new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.edits.len(), 1, "{:?}", r.edits);
        let citing = "---\nobtained: true\n---\nSee the old one.\n";
        catalog(&root, "other.md", citing);
        apply(&root, &mut r).unwrap();
        assert!(!r.applied);
        assert_eq!(
            r.blocked,
            [".yidam/catalog/other.md:4: `old.md` could not be rewritten on that line, so nothing was written"]
        );
        assert!(r.moves.is_empty());
        assert!(root.join(".yidam/catalog/old.md").is_file());
        assert!(!root.join(".yidam/catalog/new.md").exists());
        assert_eq!(read(&root.join(".yidam/catalog/other.md")), citing);
        assert!(render_rename(&r).starts_with("Cannot rename"));
    }

    /// The first link on a line whose path is `target`, where a buffer that changed has it now.
    fn link_span(line: &str, target: &str) -> Option<(usize, usize)> {
        let e = Edit {
            file: "f.md".into(),
            line: 1,
            from: target.into(),
            to: String::new(),
            place: Spot {
                at: None,
                what: What::Prose,
            },
        };
        locate(line, &e, |_| true)
    }

    /// Every link form the planner's parser reads is placed, with the title or brackets
    /// kept (#1691). The forms are those `link_parts` reads: a title in any of the three
    /// quotings, an angle-bracket target with or without a title, a fragment inside or
    /// outside the brackets, and whitespace around the target.
    #[test]
    fn a_titled_or_bracketed_link_is_rewritten_in_place() {
        let forms = [
            "[x](old.md)",
            "[x](old.md#top)",
            "[x](old.md \"the old one\")",
            "[x](old.md 'the old one')",
            "[x](old.md (the old one))",
            "[x](old.md   \"spaced\")",
            "[x]( old.md )",
            "[x](old.md#top \"t\")",
            "[x](<old.md>)",
            "[x](<old.md#top>)",
            "[x](<old.md> \"t\")",
            "[x](<old.md#top> \"t\")",
        ];
        for form in forms {
            let line = format!("See {form} here.");
            let planned = crate::prose_link::prose_links("f.md", Path::new(""), &line);
            assert_eq!(planned.len(), 1, "{form}: the planner reads one link");
            assert_eq!(planned[0].target, "old.md", "{form}");
            let (s, e) = link_span(&line, "old.md").unwrap_or_else(|| panic!("{form}: unplaced"));
            assert_eq!(&line[s..e], "old.md", "{form}");
            let mut out = line.clone();
            out.replace_range(s..e, "new.md");
            assert_eq!(out, line.replace("old.md", "new.md"), "{form}");
        }
    }

    /// Several links on one line, and one target twice: each placement finds the first link
    /// still spelled the old way, and a link to something else is left alone.
    #[test]
    fn a_line_with_several_links_places_each_in_turn() {
        let mut line =
            "[a](<old.md>) [b](other.md \"t\") [c](old.md 'x') and [d](old.md#f)".to_string();
        let mut seen = 0;
        while let Some((s, e)) = link_span(&line, "old.md") {
            line.replace_range(s..e, "new.md");
            seen += 1;
            assert!(seen < 10, "{line}");
        }
        assert_eq!(seen, 3);
        assert_eq!(
            line,
            "[a](<new.md>) [b](other.md \"t\") [c](new.md 'x') and [d](new.md#f)"
        );
    }

    /// What the planner does not read is not placed: a link inside an inline code span, a
    /// target that only begins with the one asked for, and a title that names it.
    #[test]
    fn a_link_the_planner_does_not_read_is_not_placed() {
        assert_eq!(link_span("`[x](old.md)` is code", "old.md"), None);
        assert_eq!(link_span("[x](old.md.bak)", "old.md"), None);
        assert_eq!(link_span("[x](other.md \"old.md\")", "old.md"), None);
        let line = "`[x](old.md)` then [y](<old.md>)";
        let (s, e) = link_span(line, "old.md").unwrap();
        assert_eq!(&line[..s], "`[x](old.md)` then [y](<");
        assert_eq!(&line[e..], ">)");
    }

    /// A rename of an entry cited by a titled link and by an angle-bracket link rewrites
    /// both, byte for byte, and counts each once (#1691).
    #[test]
    fn a_rename_rewrites_a_titled_and_an_angle_bracket_link() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n# Old\n");
        let citing = "---\nobtained: true\n---\nSee [Old](old.md \"the old one\") and [again](<old.md#top> 'x').\r\nAlso [p](old.md).\n";
        catalog(&root, "other.md", citing);
        let mut r = plan(&root, &corpus, "catalog/old", "new");
        assert_eq!(r.edits.len(), 3, "{:?}", r.edits);
        apply(&root, &mut r).unwrap();
        assert!(r.applied, "{:?}", r.blocked);
        assert_eq!(
            read(&root.join(".yidam/catalog/other.md")),
            citing.replace("old.md", "new.md")
        );
    }

    /// A line that is gone, or a line 0, is an edit not made — not an index panic and not a
    /// silent drop.
    #[test]
    fn an_edit_off_the_end_of_the_file_is_reported_unplaced() {
        let edit = |line| Edit {
            place: Spot::default(),
            file: "f".into(),
            line,
            from: "a".into(),
            to: "b".into(),
        };
        let (gone, zero, here) = (edit(3), edit(0), edit(1));
        let (out, skipped) = apply_edits("a\r\n", &[&gone, &zero, &here], |line, e| {
            line.find(&e.from).map(|s| (s, s + e.from.len()))
        });
        assert_eq!(out, "b\r\n");
        assert_eq!(skipped.iter().map(|e| e.line).collect::<Vec<_>>(), [3, 0]);
    }

    /// The ending each line had, including none on the last and a lone `\r` inside one.
    #[test]
    fn split_lines_round_trips() {
        for text in ["", "a", "a\n", "a\r\nb\nc", "a\r\n\r\n", "a\rb\n"] {
            let lines = split_lines(text);
            assert_eq!(join_lines(&lines), text);
            assert_eq!(
                lines.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(),
                text.lines().collect::<Vec<_>>(),
                "{text:?}"
            );
        }
    }

    /// A catalog entry is renamed with its own tolerance for how the name is written.
    #[test]
    fn a_catalog_entry_is_reached_by_any_of_its_spellings() {
        for id in [
            "catalog/old",
            "catalog/old.md",
            ".yidam/catalog/old.md",
            "/.yidam/catalog/old",
        ] {
            assert_eq!(catalog_id(id).as_deref(), Some("catalog/old.md"), "{id}");
        }
        assert_eq!(catalog_id("concept/old"), None);
        assert_eq!(
            catalog_id(".yidam/corpus/catalog/x.yml"),
            None,
            "a class called catalog"
        );
        for new in ["new", "new.md", "catalog/new", ".yidam/catalog/new.md"] {
            assert_eq!(catalog_entry(new), "catalog/new.md", "{new}");
        }
    }

    #[test]
    fn a_source_path_is_relative_to_the_node_that_writes_it() {
        assert_eq!(
            relative_from(".yidam/corpus/concept/x.yml", ".yidam/catalog/new.md"),
            "../../catalog/new.md"
        );
        assert_eq!(
            relative_from(".yidam/corpus/a/b/x.yml", ".yidam/catalog/new.md"),
            "../../../catalog/new.md"
        );
    }

    /// #2703: any run of dashes before a key was skipped, so `-target:`, which YAML reads as the
    /// key `-target`, was rewritten as a link.
    #[test]
    fn a_key_that_only_ends_in_the_name_is_not_a_link() {
        let text = "class: concept\nproperties:\n  -target: ../concept/a.yml\nlinks:\n  \
                    - relationship: r\n    target: ../concept/a.yml\n";
        let (edits, refused) = respell("f.yml", "f.yml", text, &["target"], |_, value| {
            (value == "../concept/a.yml").then(|| "../concept/b.yml".to_string())
        });
        assert!(refused.is_empty(), "{refused:?}");
        let lines: Vec<usize> = edits.iter().map(|e| e.line).collect();
        assert_eq!(lines, [6]);
    }

    /// `resource:` is not `source:`, and a value that mentions the key is not the key.
    #[test]
    fn a_key_is_read_only_in_key_position() {
        assert_eq!(
            scalar_on("    source: acs # why", "source").map(|v| v.2),
            Some("acs".to_string())
        );
        assert_eq!(
            scalar_on("  - source: \"../../catalog/a.md\"", "source").map(|v| v.2),
            Some("../../catalog/a.md".to_string())
        );
        assert_eq!(scalar_on("    resource: acs", "source"), None);
        assert_eq!(scalar_on("    note: the source: of it", "source"), None);
        assert_eq!(
            targets_on("  - target: ../concept/a.yml")
                .pop()
                .map(|v| v.2),
            Some("../concept/a.yml".to_string())
        );
    }

    /// A record written by hand, its `detail` a block scalar that opens a line with `key:`.
    /// The tool writes a `detail` on one line behind its own key, where no key is read.
    fn by_hand(node: &str, key: &str, value: &str) -> String {
        format!(
            "{node}yidam:\n  findings:\n    - id: 4f2a1c9d0e11\n      check: reader-doubt\n      detail: |\n        the edge in doubt is\n        {key}: {value}\n      standing: open\n"
        )
    }

    /// A record's words are not an edge a rename rewrites (#2374), beside the readers of
    /// #2360 in `cmd/lint/records_are_not_prose.rs`. Each node's own edge still moves.
    #[test]
    fn a_node_rename_leaves_a_records_words_as_they_were() {
        use crate::findings::fixture::{carrying, LOADED};
        let (_t, root, corpus) = corpus();
        write(
            &corpus.join("concept/old.yml"),
            "class: concept\nlabel: Old\n",
        );
        let node = "class: concept\nlinks:\n  - target: ../concept/old.yml\n    relationship: r\n";
        let written = carrying(node, &format!("{LOADED} target: ../concept/old.yml"));
        let hand = by_hand(node, "target", "../concept/old.yml");
        write(&corpus.join("concept/b.yml"), &written);
        write(&corpus.join("gauge/g.yml"), &hand);

        let mut r = plan(&root, &corpus, "concept/old", "concept/new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.edits.len(), 2, "{:?}", r.edits);
        assert!(r.edits.iter().all(|e| e.line == 3), "{:?}", r.edits);
        apply(&root, &mut r).unwrap();

        let moved = |t: &str| t.replacen("../concept/old.yml", "../concept/new.yml", 1);
        assert_eq!(read(&corpus.join("concept/b.yml")), moved(&written));
        assert_eq!(read(&corpus.join("gauge/g.yml")), moved(&hand));
    }

    /// The same for a catalog entry's three keys. The record's line is still shown among the
    /// mentions nobody rewrote, because it names the old file: that scan reads the block on
    /// purpose, and a person decides what the record should say now.
    #[test]
    fn a_catalog_rename_shows_a_records_words_and_does_not_edit_them() {
        use crate::findings::fixture::carrying;
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n# Old\n");
        let node = "class: concept\nlinks:\n  - target: ../concept/a.yml\n    relationship: r\n    source: ../../catalog/old.md\n";
        let written = carrying(
            node,
            "the node rests on [the entry](../../catalog/old.md) and I doubt it",
        );
        let hand = by_hand(node, "source", "old");
        write(&corpus.join("concept/a.yml"), &written);
        write(&corpus.join("gauge/g.yml"), &hand);

        let mut r = plan(&root, &corpus, "catalog/old", "new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.edits.len(), 2, "{:?}", r.edits);
        assert!(r.edits.iter().all(|e| e.line == 5), "{:?}", r.edits);
        let shown: Vec<(&str, &str)> = r
            .unhandled
            .iter()
            .map(|u| (u.file.as_str(), u.text.as_str()))
            .collect();
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert_eq!(shown[0].0, ".yidam/corpus/concept/a.yml");
        assert!(shown[0].1.starts_with("detail: "), "{shown:?}");
        apply(&root, &mut r).unwrap();

        let moved = |t: &str| t.replacen("../../catalog/old.md", "../../catalog/new.md", 1);
        assert_eq!(read(&corpus.join("concept/a.yml")), moved(&written));
        assert_eq!(read(&corpus.join("gauge/g.yml")), moved(&hand));
    }

    fn catalog(root: &Path, name: &str, text: &str) {
        let dir = root.join(".yidam/catalog");
        std::fs::create_dir_all(&dir).unwrap();
        write(&dir.join(name), text);
    }

    /// A quotation's `of:` names a catalog entry the way a `source:` does, and moves with it
    /// (RFC-0046) — a rename that left it behind would turn every quotation of the entry into
    /// `quotation-unresolved`.
    #[test]
    fn a_quotation_of_a_catalog_entry_is_rewritten_with_it() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n# Old\n");
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nanchors:\n  - of: old\n    span: the words\n  - of: ../../catalog/old.md\n    span: more words\n",
        );

        let mut r = plan(&root, &corpus, "catalog/old", "new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.edits.len(), 2, "{:?}", r.edits);
        assert!(r.unhandled.is_empty(), "{:?}", r.unhandled);
        apply(&root, &mut r).unwrap();

        let a = read(&corpus.join("concept/a.yml"));
        assert!(a.contains("  - of: new\n"), "{a}");
        assert!(a.contains("  - of: ../../catalog/new.md\n"), "{a}");
    }

    /// Both spellings `edge-source-unresolved` admits, each rewritten in the form it was
    /// written in (#1159).
    #[test]
    fn every_edge_source_into_a_catalog_entry_is_rewritten_in_its_own_spelling() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n# Old\n");
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlinks:\n  - target: ../concept/b.yml\n    relationship: r\n    source: ../../catalog/old.md\n",
        );
        write(
            &corpus.join("gauge/g.yml"),
            "class: gauge\nlinks:\n  - target: ../concept/b.yml\n    relationship: r\n    source: old # by stem\n",
        );
        write(&corpus.join("concept/b.yml"), "class: concept\n");

        let mut r = plan(&root, &corpus, "catalog/old", "new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.corpus_dir, ".yidam");
        assert_eq!(
            (r.from.as_str(), r.to.as_str()),
            ("catalog/old.md", "catalog/new.md")
        );
        assert_eq!(r.edits.len(), 2, "{:?}", r.edits);
        assert!(r.unhandled.is_empty(), "{:?}", r.unhandled);
        assert_eq!(
            r.commit_subject,
            "migrate: catalog/old.md → catalog/new.md (2 citation(s) rewritten)"
        );
        apply(&root, &mut r).unwrap();

        assert!(root.join(".yidam/catalog/new.md").is_file());
        assert!(!root.join(".yidam/catalog/old.md").exists());
        assert!(read(&corpus.join("concept/a.yml")).contains("source: ../../catalog/new.md\n"));
        assert!(read(&corpus.join("gauge/g.yml")).contains("source: new # by stem\n"));
        assert!(!read(&corpus.join("concept/a.yml")).contains("target: ../concept/new"));
    }

    /// An edge whose `target:` is the catalog entry is a citation of it like a `source:`, and is
    /// re-relativized from the node that holds it, at whatever depth that is (#1692). A
    /// `target:` that names something else is not touched.
    #[test]
    fn a_target_edge_into_a_catalog_entry_is_rewritten_from_where_it_is_written() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n# Old\n");
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlinks:\n  - target: ../../catalog/old.md\n    relationship: r\n  - target: b.yml\n    relationship: r\n",
        );
        std::fs::create_dir_all(corpus.join("gauge/deep")).unwrap();
        write(
            &corpus.join("gauge/deep/g.yml"),
            "class: gauge\nlinks:\n  - target: ../../../catalog/old.md\n    relationship: r\n  - target: ../../../catalog/older.md\n    relationship: r\n",
        );
        write(&corpus.join("concept/b.yml"), "class: concept\n");
        catalog(&root, "older.md", "---\nobtained: true\n---\n");

        let mut r = plan(&root, &corpus, "catalog/old", "new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.edits.len(), 2, "{:?}", r.edits);
        assert!(r.unhandled.is_empty(), "{:?}", r.unhandled);
        assert!(r.commit_subject.contains("(2 citation(s)"), "{r:?}");
        apply(&root, &mut r).unwrap();

        let a = read(&corpus.join("concept/a.yml"));
        assert!(a.contains("target: ../../catalog/new.md\n"), "{a}");
        assert!(a.contains("target: b.yml\n"), "{a}");
        let g = read(&corpus.join("gauge/deep/g.yml"));
        assert!(g.contains("target: ../../../catalog/new.md\n"), "{g}");
        assert!(g.contains("target: ../../../catalog/older.md\n"), "{g}");
    }

    /// A `source:` that resolved to nothing is not the rename's to fix — but the reader is
    /// shown it when it names the old file, and a stem that merely contains the old one is
    /// not it.
    #[test]
    fn an_unresolving_source_is_left_but_shown() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n");
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\nlinks:\n  - target: ../concept/a.yml\n    relationship: r\n    source: old.md\n  - target: ../concept/a.yml\n    relationship: r\n    source: older\n",
        );
        let r = plan(&root, &corpus, "catalog/old", "new");
        assert!(r.edits.is_empty(), "{:?}", r.edits);
        assert_eq!(r.unhandled.len(), 1, "{:?}", r.unhandled);
        assert!(r.unhandled[0].text.contains("source: old.md"));
    }

    /// A markdown link in a node's prose is a citation the gate reads, and is rewritten; `.md`
    /// prose is reported and never rewritten, the entry's own under the name it ends up with.
    /// A rewritten line is not also reported, unless it names the old file once more.
    #[test]
    fn prose_naming_a_catalog_entry_is_reported_under_the_name_it_ends_up_with() {
        let (_t, root, corpus) = corpus();
        catalog(
            &root,
            "old.md",
            "---\nobtained: true\n---\nSee also [itself](old.md).\n",
        );
        catalog(
            &root,
            "other.md",
            "---\nobtained: true\n---\nSupersedes [old](old.md), formerly old.md.\n",
        );
        write(
            &corpus.join("concept/a.yml"),
            "class: concept\ndescription: Drawn from [old](../../catalog/old.md) and [again](../../catalog/old.md#L3), see old.md.\nlinks:\n  - target: ../concept/a.yml\n    relationship: r\n    source: ../../catalog/old.md\n",
        );
        let mut r = plan(&root, &corpus, "catalog/old", "new");
        assert_eq!(r.edits.len(), 5, "{:?}", r.edits);
        let files: Vec<(&str, usize)> = r
            .unhandled
            .iter()
            .map(|u| (u.file.as_str(), u.line))
            .collect();
        assert_eq!(
            files,
            vec![
                (".yidam/catalog/other.md", 4),
                (".yidam/corpus/concept/a.yml", 2),
            ],
            "{:?}",
            r.unhandled
        );
        let rendered = render_rename(&r);
        assert!(
            rendered.contains("4 citation(s) rewritten across 2 file(s)"),
            "{rendered}"
        );
        assert!(
            rendered.contains("1 link(s) inside the moved entry re-relativized:"),
            "{rendered}"
        );
        assert!(
            rendered.contains("2 prose reference(s) NOT rewritten"),
            "{rendered}"
        );
        apply(&root, &mut r).unwrap();
        let a = read(&corpus.join("concept/a.yml"));
        assert!(
            a.contains(
                "[old](../../catalog/new.md) and [again](../../catalog/new.md#L3), see old.md."
            ),
            "{a}"
        );
        assert!(a.contains("source: ../../catalog/new.md\n"), "{a}");
        assert!(read(&root.join(".yidam/catalog/new.md")).contains("[itself](new.md)"));
        assert!(
            read(&root.join(".yidam/catalog/other.md")).contains("[old](new.md), formerly old.md.")
        );
    }

    #[test]
    fn a_catalog_rename_is_refused_where_it_would_lose_or_nest_something() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "a.md", "---\nobtained: true\n---\n");
        catalog(&root, "b.md", "---\nobtained: true\n---\n");
        let r = plan(&root, &corpus, "catalog/a", "b");
        assert!(
            r.blocked.iter().any(|b| b.contains("already exists")),
            "{:?}",
            r.blocked
        );
        let r = plan(&root, &corpus, "catalog/a", "sub/a");
        assert!(
            r.blocked.iter().any(|b| b.contains("one directory deep")),
            "{:?}",
            r.blocked
        );
        let r = plan(&root, &corpus, "catalog/ghost", "a");
        assert!(
            r.blocked.iter().any(|b| b.contains("not a catalog entry")),
            "{:?}",
            r.blocked
        );
        let r = plan(&root, &corpus, "catalog/README", "a");
        assert!(
            r.blocked.iter().any(|b| b.contains("not a catalog entry")),
            "{:?}",
            r.blocked
        );
        let r = plan(&root, &corpus, "catalog/a", "a.md");
        assert!(
            r.blocked.iter().any(|b| b.contains("the same")),
            "{:?}",
            r.blocked
        );
    }

    /// A catalog rename's suggested subject is in the vocabulary too.
    #[test]
    fn a_catalog_renames_commit_verb_is_in_the_vocabulary() {
        let (_t, root, corpus) = corpus();
        catalog(&root, "old.md", "---\nobtained: true\n---\n");
        let r = plan(&root, &corpus, "catalog/old", "new");
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        let verb = r.commit_subject.split(": ").next().unwrap();
        assert!(yidam_core::git::is_recognized_verb(verb), "{verb}");
    }
}

/// `rename` and back is where it started (#2544), over corpora nobody wrote by hand.
#[cfg(test)]
mod properties {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeMap;

    const NODES: [&str; 4] = [
        "concept/a.yml",
        "concept/b.yml",
        "gauge/a.yml",
        "gauge/c.yml",
    ];

    /// One edge: the node it leaves, the node it names, and how the line is written.
    type Edge = (usize, usize, usize);

    /// `to` as `from` might spell it. The short forms only reach a sibling.
    fn spelled(from: &str, to: &str, how: usize) -> String {
        let (class, file) = to.split_once('/').unwrap();
        let sibling = from.starts_with(&format!("{class}/"));
        match how {
            0 if sibling => file.to_string(),
            1 if sibling => format!("./{file}"),
            2 => format!("\"../{to}\""),
            3 => format!("'../{to}' # why"),
            _ => format!("../{to}"),
        }
    }

    fn write(root: &Path, edges: &[Edge], crlf: bool) {
        let corpus = root.join(".yidam/corpus");
        for class in ["concept", "gauge"] {
            std::fs::create_dir_all(corpus.join(class)).unwrap();
            std::fs::write(corpus.join(format!("{class}.ont.yml")), "label: C\n").unwrap();
        }
        for (i, node) in NODES.iter().enumerate() {
            let mut text = format!("label: N{i}\nlinks:\n");
            for (_, to, how) in edges.iter().filter(|e| e.0 == i) {
                let target = spelled(node, NODES[*to], *how);
                let _ = match how {
                    5 => writeln!(text, "  - {{relationship: r, target: {target}}}"),
                    _ => writeln!(text, "  - target: {target}\n    relationship: r"),
                };
            }
            if crlf {
                text = text.replace('\n', "\r\n");
            }
            std::fs::write(corpus.join(node), text).unwrap();
        }
    }

    /// Every node's lines, with each `target:` replaced by the node it resolves to and the
    /// `moved-from:` line left out: what a rename and its reverse must give back. The spelling
    /// of a rewritten target is the long form, so the bytes are not compared.
    fn read(root: &Path) -> BTreeMap<String, Vec<String>> {
        let corpus = root.join(".yidam/corpus");
        walk_corpus_instances(&corpus)
            .into_iter()
            .map(|path| {
                let id = slash(path.strip_prefix(&corpus).unwrap());
                let text = std::fs::read_to_string(&path).unwrap();
                let lines = split_lines(&text)
                    .into_iter()
                    .filter(|(l, _)| !l.starts_with("moved-from:"))
                    .map(|(l, eol)| match targets_on(&l).pop() {
                        Some((_, _, v)) => {
                            format!("-> {}{eol}", slash(&resolve_target(Path::new(&id), &v)))
                        }
                        None => format!("{l}{eol}"),
                    })
                    .collect();
                (id, lines)
            })
            .collect()
    }

    /// What [`read`] should give once `from` is `to`: its key, and every edge that names it.
    fn renamed(
        graph: &BTreeMap<String, Vec<String>>,
        from: &str,
        to: &str,
    ) -> BTreeMap<String, Vec<String>> {
        let (old, new) = (format!("-> {from}"), format!("-> {to}"));
        graph
            .iter()
            .map(|(id, lines)| {
                let id = if id == from { to } else { id };
                let lines = lines.iter().map(|l| l.replace(&old, &new)).collect();
                (id.to_string(), lines)
            })
            .collect()
    }

    fn moved(root: &Path, from: &str, to: &str) {
        let mut report = plan(root, &root.join(".yidam/corpus"), from, to);
        assert!(report.blocked.is_empty(), "{:?}", report.blocked);
        apply(root, &mut report).unwrap();
        assert!(report.applied, "{:?}", report.blocked);
    }

    #[test]
    fn a_rename_and_its_reverse_give_back_the_same_graph() {
        let edges = proptest::collection::vec((0..4usize, 0..4usize, 0..6usize), 0..10);
        let to = prop_oneof![Just("concept/z.yml"), Just("gauge/z.yml")];
        let config = ProptestConfig {
            cases: 48,
            failure_persistence: None,
            ..Default::default()
        };
        // Through the runner and not `proptest!`, for the reason `regen.rs` gives.
        proptest::test_runner::TestRunner::new(config)
            .run(
                &(edges, 0..4usize, to, any::<bool>()),
                |(edges, which, to, crlf)| {
                    let tmp = tempfile::tempdir().unwrap();
                    write(tmp.path(), &edges, crlf);
                    let before = read(tmp.path());
                    moved(tmp.path(), NODES[which], to);
                    // Checked here too: an edge the move left behind is right again after the
                    // reverse, so the round trip alone cannot see it.
                    prop_assert_eq!(read(tmp.path()), renamed(&before, NODES[which], to));
                    moved(tmp.path(), to, NODES[which]);
                    prop_assert_eq!(read(tmp.path()), before);
                    Ok(())
                },
            )
            .unwrap();
    }
}
