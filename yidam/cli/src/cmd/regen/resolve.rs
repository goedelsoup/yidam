//! `yidam regen --resolve`: settle the merge conflicts that lie inside REGEN blocks (#2538).
//!
//! Two branches that each add a node and refresh their blocks conflict in the node index.
//! Neither author wrote those lines, and no choice between the sides is right: the merged tree
//! has both nodes. The answer is the block regenerated over the merge.
//!
//! **What it touches.** A hunk is regenerated when both sides place it in the body of the same
//! block, or when its lines differ only in the bodies of inline blocks. Every other hunk stays
//! byte for byte, markers included. That holds for a hunk that reaches a block's tags, since
//! part of it is authored, and for a block another program writes.
//!
//! **What it refuses.** A block is a function of the tree. While a node, a source or the
//! workflow is still in conflict there is no tree to generate from, and the block written would
//! be wrong with nothing left to say so. So an unresolved input stops the run before a byte is
//! written, whichever generator reads it.
//!
//! **What it leaves to the person.** Nothing is staged: `git add` is how somebody tells git
//! that a file is resolved, and this command does not say it for them.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use super::Selected;
use crate::conflict::{self, Hold, Hunk};
use crate::regen::Carrier;
use yidam_core::markers::RegenSpan;

/// What stands in a conflicted block's body until its generator writes it.
///
/// Never a side of the conflict. A generator's content always differs from this, so check mode
/// names every block it would write, and one still here at the end is a block nothing wrote.
const PENDING: &str = "\u{E000}regen --resolve\u{E000}";

/// What becomes of one hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Fate {
    /// Regenerate the blocks these commands name; `text` takes the hunk's place until then.
    Regenerate { commands: Vec<String>, text: String },
    /// Leave it, for this reason.
    Leave(String),
}

/// One unmerged path.
struct Unmerged {
    rel: String,
    path: PathBuf,
    state: State,
}

enum State {
    /// Conflict hunks, each with its fate.
    Hunks(String, Vec<(Hunk, Fate)>),
    /// Unmerged in the index with no marker in the file: resolved by hand, or by an earlier run.
    Unmarked,
    /// A conflict with no hunks to judge, and why.
    Whole(&'static str),
}

impl Unmerged {
    fn hunks(&self) -> &[(Hunk, Fate)] {
        match &self.state {
            State::Hunks(_, hunks) => hunks,
            _ => &[],
        }
    }

    /// The hunks left as they are, with the reason for each.
    fn left(&self) -> impl Iterator<Item = (&Hunk, &str)> {
        self.hunks().iter().filter_map(|(hunk, fate)| match fate {
            Fate::Leave(why) => Some((hunk, why.as_str())),
            Fate::Regenerate { .. } => None,
        })
    }

    fn regenerated(&self) -> impl Iterator<Item = (&Hunk, &[String])> {
        self.hunks().iter().filter_map(|(hunk, fate)| match fate {
            Fate::Regenerate { commands, .. } => Some((hunk, commands.as_slice())),
            Fate::Leave(_) => None,
        })
    }

    /// Write the file with every regenerated hunk replaced and every other one as it was.
    fn write(&self) -> Result<()> {
        let State::Hunks(text, hunks) = &self.state else {
            return Ok(());
        };
        let only: Vec<Hunk> = hunks.iter().map(|(hunk, _)| hunk.clone()).collect();
        let (out, _) = conflict::replace(text, &only, |i, hunk| match &hunks[i].1 {
            Fate::Regenerate { text, .. } => text.clone(),
            Fate::Leave(_) => text[hunk.at.clone()].to_string(),
        });
        std::fs::write(&self.path, out).with_context(|| format!("writing {}", self.rel))
    }

    /// Why a block may not be generated while this path is as it is, or `None`.
    fn blocks_generation(&self) -> Option<String> {
        let why = match &self.state {
            State::Unmarked => {
                "holds no conflict marker and is still unmerged; `git add` it if it is resolved"
                    .to_string()
            }
            State::Whole(why) => (*why).to_string(),
            State::Hunks(..) => {
                let lines: Vec<String> =
                    self.left().map(|(hunk, _)| hunk.line.to_string()).collect();
                if lines.is_empty() {
                    return None;
                }
                format!("conflict at line {}", lines.join(", "))
            }
        };
        let read = is_input(&self.rel) || (is_corpus_page(&self.rel) && self.may_cite());
        read.then_some(why)
    }

    /// Whether what is undecided here may link a catalog entry, which `catalog-audit` counts
    /// from the corpus's own pages.
    fn may_cite(&self) -> bool {
        match &self.state {
            State::Whole(_) => true,
            State::Unmarked => false,
            State::Hunks(..) => self
                .left()
                .any(|(h, _)| h.ours.contains("catalog") || h.theirs.contains("catalog")),
        }
    }
}

/// Whether a generator may read `rel`, so that a block written while it is undecided is a
/// guess.
///
/// Wide on purpose: everything under `.yidam/` but the READMEs, which hold blocks and feed
/// none, and the lint baseline, which no generator reads. Then the agents, the package
/// manifests, and the workflow behind the gate table. A file named here that turns out not to
/// matter costs a second run. One missed costs a wrong block.
fn is_input(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if rel.starts_with(".yidam/.vendor/") {
        return true;
    }
    if name == "README.md" || rel == ".yidam/lint-baseline.yml" {
        return false;
    }
    let manifest = matches!(name, "Cargo.toml" | "package.json" | "pyproject.toml");
    rel.starts_with(".yidam/")
        || rel.starts_with("agents/")
        || rel == crate::cmd::gates::WORKFLOW
        || rel == "Cargo.toml"
        || (manifest && (rel.starts_with("crates/") || rel.starts_with("packages/")))
}

fn is_corpus_page(rel: &str) -> bool {
    rel.starts_with(".yidam/corpus/") && rel.ends_with("/README.md")
}

/// The blocks a generator could write in `text`, by the scan it writes with.
fn spans(text: &str, node: bool) -> Vec<RegenSpan> {
    if node {
        yidam_core::markers::node_regen_spans(text)
    } else {
        yidam_core::markers::scan_markers(text).regen
    }
}

/// One side of a hunk: the lines it covers in that side's whole text.
struct Side {
    text: String,
    spans: Vec<RegenSpan>,
}

impl Side {
    /// The command of the block whose body holds all of `at`.
    fn enclosing(&self, at: &std::ops::Range<usize>) -> Option<&str> {
        self.spans
            .iter()
            .find(|s| s.body <= at.start && at.end <= s.close)
            .map(|s| s.command.as_str())
    }

    /// The lines at `at` with each inline block's body replaced by [`PENDING`], and the
    /// commands of those blocks. Equal on both sides means the sides differ only in bodies.
    fn without_bodies(
        &self,
        at: &std::ops::Range<usize>,
        claimed: &dyn Fn(&str) -> bool,
    ) -> (String, Vec<String>) {
        let mut out = String::new();
        let mut commands = Vec::new();
        let mut cursor = at.start;
        for s in self
            .spans
            .iter()
            .filter(|s| s.inline && at.start <= s.open && s.close <= at.end && claimed(&s.command))
        {
            out.push_str(&self.text[cursor..s.body]);
            out.push_str(PENDING);
            commands.push(s.command.clone());
            cursor = s.close;
        }
        out.push_str(&self.text[cursor..at.end]);
        (out, commands)
    }
}

/// The fate of each hunk in `text`. `claimed` says whether this run writes a command's block.
///
/// Judged on the two whole files the merge had, not on the conflicted one: a block is what the
/// marker scan says it is, and that scan reads a file, not the lines between two markers.
fn judge(
    text: &str,
    hunks: Vec<Hunk>,
    node: bool,
    claimed: &dyn Fn(&str) -> bool,
) -> Vec<(Hunk, Fate)> {
    let side = |pick: fn(&Hunk) -> &String| {
        let (text, at) = conflict::replace(text, &hunks, |_, h| pick(h).clone());
        let spans = spans(&text, node);
        (Side { text, spans }, at)
    };
    let (ours, ours_at) = side(|h| &h.ours);
    let (theirs, theirs_at) = side(|h| &h.theirs);
    let fates: Vec<Fate> = ours_at
        .iter()
        .zip(&theirs_at)
        .map(|(a, b)| match (ours.enclosing(a), theirs.enclosing(b)) {
            (Some(x), Some(y)) if x == y => {
                if claimed(x) {
                    Fate::Regenerate {
                        commands: vec![x.to_string()],
                        text: format!("{PENDING}\n"),
                    }
                } else {
                    Fate::Leave(format!(
                        "in a `{x}` block, which this command does not write"
                    ))
                }
            }
            _ => {
                let (left, commands) = ours.without_bodies(a, claimed);
                let (right, _) = theirs.without_bodies(b, claimed);
                if !commands.is_empty() && left == right {
                    Fate::Regenerate {
                        commands,
                        text: left,
                    }
                } else {
                    Fate::Leave("not wholly inside a REGEN block".to_string())
                }
            }
        })
        .collect();
    hunks.into_iter().zip(fates).collect()
}

/// Every unmerged path, read and judged.
fn unmerged(root: &Path, claimed: &dyn Fn(&str) -> bool) -> Result<Vec<Unmerged>> {
    let listed = crate::git::Git::new(root)
        .args(["ls-files", "--unmerged", "-z"])
        .run()
        .context("listing the unmerged paths")?;
    // `<mode> <sha> <stage>\t<path>`, one per stage, a path's stages together.
    let mut paths: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for entry in listed.split('\0') {
        let Some((meta, rel)) = entry.split_once('\t') else {
            continue;
        };
        let mut fields = meta.split_whitespace();
        let mode = fields.next().unwrap_or_default().to_string();
        let stage = fields.nth(1).unwrap_or_default().to_string();
        match paths.last_mut() {
            Some((last, stages)) if last == rel => stages.push((mode, stage)),
            _ => paths.push((rel.to_string(), vec![(mode, stage)])),
        }
    }
    Ok(paths
        .into_iter()
        .map(|(rel, stages)| {
            let path = root.join(&rel);
            let state = state(&rel, &path, &stages, claimed);
            Unmerged { rel, path, state }
        })
        .collect())
}

fn state(
    rel: &str,
    path: &Path,
    stages: &[(String, String)],
    claimed: &dyn Fn(&str) -> bool,
) -> State {
    if !["2", "3"]
        .iter()
        .all(|n| stages.iter().any(|(_, s)| s == n))
    {
        return State::Whole("one side has no such file");
    }
    if !stages.iter().all(|(mode, _)| mode.starts_with("100")) {
        return State::Whole("not a regular file on both sides");
    }
    let text = match std::fs::read(path).map(String::from_utf8) {
        Ok(Ok(text)) if !text.contains('\0') => text,
        _ => return State::Whole("not a text file git could merge"),
    };
    match conflict::hunks(&text) {
        Err(conflict::Unreadable) => State::Whole("its conflict markers do not pair up"),
        Ok(hunks) if hunks.is_empty() => State::Unmarked,
        Ok(hunks) => {
            let node = crate::regen::is_node_file(rel);
            let judged = judge(&text, hunks, node, claimed);
            State::Hunks(text, judged)
        }
    }
}

/// Stop while something a generator reads is undecided.
fn require_inputs(files: &[Unmerged]) -> Result<()> {
    let undecided: Vec<String> = files
        .iter()
        .filter_map(|f| {
            f.blocks_generation()
                .map(|why| format!("  {}  ({why})", f.rel))
        })
        .collect();
    if undecided.is_empty() {
        return Ok(());
    }
    anyhow::bail!(
        "REGEN blocks are generated from these files, and they are not resolved yet:\n{}\n\n  \
         A block written now could be wrong, so no conflict was touched. Resolve these, \
         `git add` them, and run `yidam regen --resolve` again.",
        undecided.join("\n")
    )
}

/// The conflicted files' bytes, put back when this is dropped with [`Restore::keep`] uncalled:
/// a generator that failed leaves the conflicts to be resolved another way.
struct Restore(Vec<(PathBuf, String)>);

impl Restore {
    fn of(files: &[Unmerged]) -> Self {
        Self(
            files
                .iter()
                .filter_map(|f| match &f.state {
                    State::Hunks(text, _) => Some((f.path.clone(), text.clone())),
                    _ => None,
                })
                .collect(),
        )
    }

    fn keep(mut self) {
        self.0.clear();
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        for (path, text) in &self.0 {
            if let Err(e) = std::fs::write(path, text) {
                eprintln!(
                    "could not put the conflict back in {} ({e}); `git checkout -m -- <file>` does",
                    path.display()
                );
            }
        }
    }
}

/// `yidam regen --resolve`.
pub(super) fn resolve(
    generators: Selected,
    root: Option<&Path>,
    resolved: &Path,
    claimed: &dyn Fn(&str) -> bool,
) -> Result<()> {
    let mut files = unmerged(resolved, claimed)?;
    if files.is_empty() {
        println!("No unmerged paths. Nothing to resolve.");
        return Ok(());
    }
    require_inputs(&files)?;

    let restore = Restore::of(&files);
    for f in &files {
        f.write()?;
    }
    let _held = conflict::hold(
        files
            .iter()
            .filter_map(|f| match f.state {
                State::Hunks(..) => Some((f.path.clone(), Hold::Hunks)),
                State::Whole(_) => Some((f.path.clone(), Hold::Whole)),
                State::Unmarked => None,
            })
            .collect(),
    );

    // Which blocks the generators write, asked before any is written. A command names a
    // generator and not a file, so a `yidam status` block outside the root README is a
    // conflict nothing here can answer.
    let stale = written(&generators, root, resolved)?;
    for f in &mut files {
        let mut moved = false;
        if let State::Hunks(_, hunks) = &mut f.state {
            for (_, fate) in hunks {
                let Fate::Regenerate { commands, .. } = fate else {
                    continue;
                };
                let unwritten = commands
                    .iter()
                    .find(|c| !stale.iter().any(|(rel, by)| *rel == f.rel && by == *c));
                if let Some(c) = unwritten {
                    *fate = Fate::Leave(format!("in a `{c}` block no generator writes here"));
                    moved = true;
                }
            }
        }
        if moved {
            f.write()?;
        }
    }
    require_inputs(&files)?;

    {
        let _quiet = crate::regen::begin_quiet();
        let run = || -> Result<()> {
            for (name, run) in &generators {
                run(root).with_context(|| format!("running {name}"))?;
            }
            Ok(())
        };
        crate::regen::with_carrier(Carrier::Next, run)?;
        // A block in a node's prose is read by the generators that ran before it was written.
        if !written(&generators, root, resolved)?.is_empty() {
            crate::regen::with_carrier(Carrier::Next, run)?;
        }
    }
    for f in files.iter().filter(|f| f.regenerated().next().is_some()) {
        let text =
            std::fs::read_to_string(&f.path).with_context(|| format!("reading {} back", f.rel))?;
        if text.contains(PENDING) {
            anyhow::bail!(
                "a conflicted block in {} was not regenerated, so every conflict was put back",
                f.rel
            );
        }
    }
    restore.keep();

    let refreshed: Vec<&(String, String)> = stale
        .iter()
        .filter(|(rel, by)| {
            !files
                .iter()
                .any(|f| f.rel == *rel && f.regenerated().any(|(_, c)| c.contains(by)))
        })
        .collect();
    print!("{}", render(&files, &refreshed));
    if files
        .iter()
        .any(|f| matches!(f.state, State::Whole(_)) || f.left().next().is_some())
    {
        return Err(crate::report::GateFailed.into());
    }
    Ok(())
}

/// The `(file, command)` of every block a run would change, writing nothing.
fn written(
    generators: &Selected,
    root: Option<&Path>,
    resolved: &Path,
) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for s in super::stale_in(generators.clone(), root, Carrier::Next)? {
        for rel in super::repository_paths(resolved, std::slice::from_ref(&s))? {
            out.push((rel, format!("yidam {}", s.generator)));
        }
    }
    Ok(out)
}

fn render(files: &[Unmerged], refreshed: &[&(String, String)]) -> String {
    let regenerated: Vec<String> = files
        .iter()
        .flat_map(|f| {
            f.regenerated()
                .map(|(h, c)| format!("  {}:{}  ({})", f.rel, h.line, c.join(", ")))
        })
        .collect();
    let left: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let whole = match f.state {
                State::Whole(why) => Some(format!("  {}  ({why})", f.rel)),
                _ => None,
            };
            whole.into_iter().chain(
                f.left()
                    .map(|(h, why)| format!("  {}:{}  ({why})", f.rel, h.line)),
            )
        })
        .collect();
    let unmarked: Vec<String> = files
        .iter()
        .filter(|f| matches!(f.state, State::Unmarked))
        .map(|f| format!("  {}", f.rel))
        .collect();
    let also: Vec<String> = refreshed
        .iter()
        .map(|(rel, by)| format!("  {rel}  ({by})"))
        .collect();
    let sections = [
        (
            "conflict(s) resolved by regenerating the block",
            regenerated,
        ),
        ("conflict(s) left as they were", left),
        ("unmerged file(s) holding no conflict marker", unmarked),
        ("other block(s) refreshed for the merged tree", also),
    ];
    let mut out = String::new();
    for (what, lines) in sections.iter().filter(|(_, lines)| !lines.is_empty()) {
        out.push_str(&format!(
            "{} {what}:\n{}\n\n",
            lines.len(),
            lines.join("\n")
        ));
    }
    out.push_str(
        "Line numbers are the conflicted file's, before this run. Nothing was staged: \
         `git add` each file once it is right, then finish the merge.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fates(text: &str, node: bool) -> Vec<Fate> {
        let claimed = |c: &str| c.starts_with("yidam ");
        judge(text, conflict::hunks(text).unwrap(), node, &claimed)
            .into_iter()
            .map(|(_, fate)| fate)
            .collect()
    }

    fn regenerates(fate: &Fate) -> bool {
        matches!(fate, Fate::Regenerate { .. })
    }

    const HUNK: &str = "<<<<<<< HEAD\n| a |\n=======\n| b |\n>>>>>>> b\n";

    fn block(command: &str, body: &str) -> String {
        format!("<!-- REGEN: {command}\nFields: x\n-->\n{body}<!-- /REGEN -->\n")
    }

    #[test]
    fn a_hunk_in_a_body_is_regenerated_and_one_beside_it_is_not() {
        let text = format!("{HUNK}{}{HUNK}", block("yidam status", HUNK));
        let fates = fates(&text, false);
        assert_eq!(
            fates.iter().map(regenerates).collect::<Vec<_>>(),
            [false, true, false]
        );
    }

    #[test]
    fn a_hunk_that_reaches_a_tag_is_left() {
        // Over the close tag, over the open tag, and in the open tag's own comment.
        let close = "<!-- REGEN: yidam status\n-->\n<<<<<<< HEAD\na\n<!-- /REGEN -->\nmine\n\
                     =======\nb\n<!-- /REGEN -->\nyours\n>>>>>>> b\n";
        let open = "<<<<<<< HEAD\nmine\n<!-- REGEN: yidam status\n-->\na\n=======\nyours\n\
                    <!-- REGEN: yidam status\n-->\nb\n>>>>>>> b\n<!-- /REGEN -->\n";
        let header = "<!-- REGEN: yidam status\n<<<<<<< HEAD\nFields: a\n=======\nFields: b\n\
                      >>>>>>> b\n-->\nbody\n<!-- /REGEN -->\n";
        for text in [close, open, header] {
            assert!(!regenerates(&fates(text, false)[0]), "{text}");
        }
    }

    #[test]
    fn a_hunk_the_sides_place_in_different_blocks_is_left() {
        let text = format!(
            "<<<<<<< HEAD\n<!-- REGEN: yidam status -->\n=======\n<!-- REGEN: yidam gates -->\n\
             >>>>>>> b\nshared\n{HUNK}<!-- /REGEN -->\n"
        );
        assert!(fates(&text, false).iter().all(|f| !regenerates(f)));
    }

    #[test]
    fn another_programs_block_is_left_and_named() {
        let fates = fates(&block("edfund claim-totals", HUNK), false);
        assert_eq!(
            fates,
            [Fate::Leave(
                "in a `edfund claim-totals` block, which this command does not write".to_string()
            )]
        );
    }

    /// An inline block's whole line is the hunk, so the authored words on it decide.
    #[test]
    fn an_inline_block_is_regenerated_only_where_the_words_around_it_agree() {
        let line = |words: &str, n: u8| {
            format!("{words} <!-- REGEN: yidam count concept -->{n}<!-- /REGEN --> nodes\n")
        };
        let conflict = |a: String, b: String| format!("<<<<<<< HEAD\n{a}=======\n{b}>>>>>>> b\n");
        for node in [false, true] {
            let same = fates(&conflict(line("Of", 3), line("Of", 4)), node);
            assert_eq!(
                same,
                [Fate::Regenerate {
                    commands: vec!["yidam count concept".to_string()],
                    text: format!(
                        "Of <!-- REGEN: yidam count concept -->{PENDING}<!-- /REGEN --> nodes\n"
                    ),
                }]
            );
            let differ = fates(&conflict(line("Of", 3), line("Among", 4)), node);
            assert!(!regenerates(&differ[0]));
        }
    }

    #[test]
    fn what_generators_read_is_an_input() {
        for rel in [
            ".yidam/corpus/concept/a.yml",
            ".yidam/catalog/source.md",
            ".yidam/config.toml",
            ".yidam/tonpa.lock",
            ".yidam/.vendor/prelude/kuten/README.md",
            ".github/workflows/ci.yml",
            "crates/x/Cargo.toml",
            "agents/reader.md",
        ] {
            assert!(is_input(rel), "{rel}");
        }
        for rel in [
            "README.md",
            "AGENTS.md",
            "docs/notes.md",
            ".yidam/corpus/README.md",
            ".yidam/lint-baseline.yml",
            "crates/x/src/lib.rs",
        ] {
            assert!(!is_input(rel), "{rel}");
        }
    }
}
