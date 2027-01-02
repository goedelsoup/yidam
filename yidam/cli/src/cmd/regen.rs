//! `yidam regen` — refresh every REGEN block in one pass.

use anyhow::{Context, Result};
use std::fmt::Write as _;

use super::{build, native_skills};
use crate::corpus::Corpus;
use crate::ignored::Ignored;
use crate::walk::OWN_FILES;

mod resolve;

/// The files of the repository at `root` that git ignores, of those a block is generated from
/// (#3232).
///
/// What is asked about is what [`READS`] says a generator reads, and the settings beside it. A
/// folder outside `.yidam/` and `.agents/` may hold a program and all it was built from, so there
/// only the files a generator would open are named. Git lists what it is asked about, and would
/// otherwise walk every `node_modules/` under `packages/` to say that it is ignored.
pub(super) fn ignored(root: &std::path::Path) -> Result<Ignored> {
    let mut wanted: Vec<String> = SETTINGS.iter().map(|s| s.to_string()).collect();
    for dir in READS.iter().flat_map(|r| r.dirs) {
        if dir.path.starts_with('.') {
            wanted.push(dir.path.to_string());
        } else {
            let found = build::manifests(&root.join(dir.path), dir.depth, dir.names);
            wanted.extend(found.iter().map(|p| crate::paths::rel_to(root, p)));
        }
    }
    wanted.sort_unstable();
    wanted.dedup();
    Ignored::among(root, &wanted)
}

/// What a generator reads beside what it lists: settings that change what a block says.
const SETTINGS: &[&str] = &[
    build::ROOT_MANIFEST,
    crate::capabilities::MANIFEST,
    crate::config::FILE,
    crate::vault::PRIVATE_PATHS,
    ".yidam/index.lock",
];

/// [`ignored`], for a report command. It prints its answer without this, so where git cannot say
/// it goes on, and only its word on a stale block may be wrong.
pub(super) fn for_report(root: &std::path::Path) -> Ignored {
    ignored(root).unwrap_or_else(|why| {
        crate::stderr::log_line!(
            "warning: git could not be asked which files it ignores, so a block is compared with \
             all of them: {why:#}"
        );
        Ignored::default()
    })
}

/// Print what a generator says, and hand back the text of its block (#3232).
///
/// `render` answers for the files here less those it is given. With `left_out` this is `yidam
/// regen`, which prints the block it writes. Without it this is the generator run as a command:
/// that prints an answer about every file here, ignored or not, and the block it is compared with
/// is still the one `regen` would write.
pub(super) fn say(
    root: &std::path::Path,
    left_out: Option<&Ignored>,
    render: impl Fn(&Ignored) -> Result<String>,
) -> Result<String> {
    let said = render(left_out.unwrap_or(&Ignored::default()))?;
    crate::regen::emit(&said);
    if left_out.is_some() {
        return Ok(said);
    }
    match for_report(root) {
        out if out.is_empty() => Ok(said),
        out => render(&out),
    }
}

/// [`say`], for a generator that reads a corpus. `read` is the one `regen` opened for its blocks,
/// or with `report` the whole one.
pub(super) fn say_of(
    read: &Corpus,
    report: bool,
    render: impl Fn(&Corpus) -> Result<String>,
) -> Result<String> {
    let said = render(read)?;
    crate::regen::emit(&said);
    match report {
        true => beside(read, said, render),
        false => Ok(said),
    }
}

/// The block that goes with a report over the whole corpus, where `said` is what `render` makes
/// of that. A second reading is made only where git ignores a file of the corpus.
pub(super) fn beside(
    read: &Corpus,
    said: String,
    render: impl FnOnce(&Corpus) -> Result<String>,
) -> Result<String> {
    match for_report(read.root()) {
        out if out.touches_corpus() => render(&Corpus::for_blocks(read.root(), out)),
        _ => Ok(said),
    }
}

/// A named generator: the block's name, and the function behind it.
///
/// The name is the command's, bar the two #2446 moved under a group: the `index-status` block
/// is printed by `yidam index status` and `catalog-audit` by `yidam catalog audit`. A block
/// name is written into every derived README's markers, so it did not move with the command;
/// [`generator_command`] is the one place the two spellings meet.
///
/// Every generator takes the corpus rather than resolving one, because `regen --root` has to
/// mean the same thing as running each of these commands with `--root` (#918). A generator
/// that resolved its own root would refresh *this* repository's blocks while the reader had
/// named another — and the nineteen would not even agree with each other about which.
type Generator = (&'static str, fn(&mut Batch) -> Result<()>);

/// Scoped to one generator pass. Count is the last graph reader and takes
/// ownership of the loaded vectors for its query graph.
struct Batch<'a> {
    root: Option<&'a std::path::Path>,
    /// What git ignores, asked once for the pass and by the first generator that needs it.
    left_out: Option<Ignored>,
    corpus: Option<Corpus>,
    /// The corpus of a caller that reads it too, in place of one opened here (#2701). Count
    /// builds its graph from a corpus it owns, so beside a lent one it opens its own, and
    /// only where a `count` block exists. Where git ignores a file of the corpus the lent one is
    /// not used, since it holds that file.
    lent: Option<&'a Corpus>,
}
impl<'a> Batch<'a> {
    fn new(root: Option<&'a std::path::Path>) -> Self {
        Self {
            root,
            left_out: None,
            corpus: None,
            lent: None,
        }
    }
    fn lent(read: &'a Corpus) -> Self {
        Self {
            root: Some(read.root()),
            left_out: None,
            corpus: None,
            lent: Some(read),
        }
    }
    fn left_out(&mut self) -> Result<&Ignored> {
        if self.left_out.is_none() {
            let root = crate::paths::resolve_root(self.root)?;
            self.left_out = Some(ignored(&root)?);
        }
        Ok(self.left_out.get_or_insert_default())
    }
    fn read(&mut self) -> Result<&Corpus> {
        let left_out = self.left_out()?.clone();
        // The lender's holds every file, and a block may hold none that git ignores.
        if let Some(read) = self.lent.filter(|_| !left_out.touches_corpus()) {
            return Ok(read);
        }
        if self.corpus.is_none() {
            let root = crate::paths::resolve_root(self.root)?;
            self.corpus = Some(Corpus::for_blocks(&root, left_out));
        }
        self.corpus.as_ref().context("a corpus was just opened")
    }
}

/// Every generator that writes a REGEN block.
///
/// **This is the list**, and it is one list on purpose. There used to be two: a `regen`
/// mise task that ran eight generators, and a derived-repo CI step that ran two of them
/// and then failed with *"Run 'mise run regen' and commit the result"*. Six generators'
/// blocks could go stale indefinitely without CI noticing, and the remedy CI prescribed
/// regenerated more than CI had checked — so following the instruction could produce a
/// diff the gate never asked for.
///
/// `status` and `open-questions` were in neither list, and both write blocks into the
/// root README: refreshed by no task, verified by no gate. `status` only became safe to
/// include once [`crate::git::phase_refs`] stopped counting local branches, because until
/// then its output differed between a fresh clone and a developer machine.
///
/// A generator whose target file does not exist is a no-op — `update_file_regen` returns
/// early — so this runs unchanged in a repository that has no `agents/` or `packages/`
/// yet. That is why the list is unconditional.
const GENERATORS: &[Generator] = &[
    // Text, always. These write REGEN blocks into markdown; `--format json` is a
    // reporting mode and has nothing to regenerate.
    ("status", |batch| super::status::status_from(batch.read()?)),
    ("open-questions", |batch| {
        super::corpus::open_questions_from(batch.read()?, false)
    }),
    ("corpus-index", |batch| {
        super::corpus::corpus_index_from(batch.read()?, false)
    }),
    ("index-status", |batch| {
        super::index_status(batch.root, crate::report::Format::Text)
    }),
    ("catalog-audit", |batch| {
        super::catalog::audit::catalog_audit_from(batch.read()?, false)
    }),
    ("agents-index", |batch| {
        super::registry::agents_index(batch.root, Some(batch.left_out()?))
    }),
    ("skills-index", |batch| {
        super::registry::skills_index(batch.root, Some(batch.left_out()?))
    }),
    // The only one that writes files as well as its block: an entry under `.agents/skills/` for
    // each built skill (#2562). A repository without that block is its own no-op.
    ("native-skills", |batch| {
        super::native_skills::native_skills(batch.root, Some(batch.left_out()?))
    }),
    ("crates-index", |batch| {
        super::build::crates_index(batch.root, Some(batch.left_out()?))
    }),
    ("packages-index", |batch| {
        super::build::packages_index(batch.root, Some(batch.left_out()?))
    }),
    ("bundle-status", |batch| super::bundle_status(batch.root)),
    // The gate table, from `.github/workflows/ci.yml` (#1066). The sentence it replaces was
    // hand-maintained in three files of the reporting corpus and wrong in all three.
    ("gates", |batch| {
        super::gates::gates(batch.root, Some(batch.left_out()?))
    }),
    // The reading routes, into `AGENTS.md` (RFC-0039, #972). That file is installed once at
    // genesis, and of sixteen route lines the template added later, two reached a derivation.
    ("routes", |batch| {
        super::routes::routes(batch.root, Some(batch.left_out()?))
    }),
    // `vault-status` and `decisions-log` were generators that this list did not name (#831),
    // so `yidam regen` did not populate their blocks and `--check` did not report them stale.
    // In the corpus that reported it, the vault block held its "run this to populate"
    // placeholder from genesis through sixty-two phases — it went from empty to *wrong* the
    // day a vault was declared, and no gate had an opinion either way.
    ("vault-status", |batch| {
        super::vault::vault_status(batch.root, Some(batch.left_out()?))
    }),
    ("decisions-log", |batch| {
        super::decisions::decisions_log(batch.root, Some(batch.left_out()?))
    }),
    // The declaration a corpus makes about its own practice, into the file an agent reads
    // at session start. Regenerated rather than hand-copied: a hand-copied declaration is
    // one re-vendor away from being silently wrong.
    ("kuten", |batch| {
        super::kuten::block(batch.root, Some(batch.left_out()?))
    }),
    // What this corpus has practiced, into `PRACTICE.md` — a document, regenerated rather
    // than authored (#287). A repository keeping no `PRACTICE.md` has opted out, and the
    // generator is its own no-op there, before `update_file_regen`'s.
    ("practice", |batch| super::practice::block(batch.root)),
    // One of the two generators that are not handed their file. The other seventeen write a
    // block at a path they know; this one reads the tracked markdown set for blocks whose
    // command is `yidam count <query>` and answers each with a number (RFC-0043). A repository
    // with no such block is its own no-op, which is every repository the day this lands.
    (super::count::NAME, |batch| {
        let root = crate::paths::resolve_root(batch.root)?;
        let read = batch.corpus.take();
        super::count::block_from(&root, read, batch.left_out()?)
    }),
    // The other: blocks whose command is `yidam signal …`, in markdown and in node files,
    // answered from the signal tables in `.yidam/computed/` (RFC-0058).
    (super::signal::NAME, |batch| {
        let root = crate::paths::resolve_root(batch.root)?;
        super::signal::block(&root, batch.left_out()?)
    }),
];

/// The generators whose command carries an argument, and what the argument is called.
///
/// Two entries, and the shape is general because the reason is. Every other generator's command
/// is its name and nothing else, so `unclaimed_in` can ask whether a block's command *is* a
/// generator. `count`'s is `count <query>`: the bare name writes nothing, and the name plus an
/// argument writes the block. Both halves matter.
///
/// Without the split, registering `count` would make `<!-- REGEN: yidam count -->` — a block
/// naming no query, which no generator can ever write — go from correctly reported by #1062's
/// gate to silently claimed by a generator that will never visit it. That is the exact defect
/// that gate exists to close, so the name is kept out of the whole-match set and matched only
/// with its separator.
///
/// The label is for the reader of a failed `--check`: [`render_regen_check`] prints the
/// generators as `count <query>`, so a bare block's remedy is visible in the list rather than
/// described in a sentence.
const PARAMETERISED: &[(&str, &str)] = &[
    (super::count::NAME, "<query>"),
    (super::signal::NAME, "[<node-ref>] <name> [modifiers]"),
];

/// The generator names `unclaimed_in` matches whole, and the prefixes it matches with an
/// argument. See [`PARAMETERISED`].
fn claimable() -> (Vec<&'static str>, Vec<&'static str>) {
    let prefixes: Vec<&'static str> = PARAMETERISED.iter().map(|(name, _)| *name).collect();
    let whole = generator_names()
        .into_iter()
        .filter(|name| !prefixes.contains(name))
        .collect();
    (whole, prefixes)
}

/// How each generator is spelled in the remedy a failed `--check` prints.
///
/// `count <query>` rather than `count`, because a reader whose block says `yidam count` has
/// been told it names no generator this binary can write for, and the list is where they find
/// out what is missing.
fn generator_usages() -> Vec<String> {
    generator_names()
        .into_iter()
        .map(
            |name| match PARAMETERISED.iter().find(|(n, _)| *n == name) {
                Some((_, argument)) => format!("{name} {argument}"),
                None => name.to_string(),
            },
        )
        .collect()
}

/// The names of every generator this command runs, in order.
///
/// Public because the guards on the other end of the chain live outside this module: `help.rs`
/// declares which commands write, and `main.rs` is a separate compilation unit from this
/// library, so a `#[cfg(test)]` item here is invisible to it; the suite's
/// `report_commands_read` gate runs each name as a command. The chain is the crate's own
/// `update_file_regen` call sites → [`GENERATORS`] → no `*` marker in `--help`, and a direct
/// run that leaves its block alone (#2445). Each link is asserted rather than described,
/// because a generator can be missing from either end and #831 found it missing from both.
pub fn generator_names() -> Vec<&'static str> {
    GENERATORS.iter().map(|(name, _)| *name).collect()
}

/// The command line that prints the block a generator is named for, without `yidam`.
///
/// `[name]` for every generator but the two whose commands moved under a group (#2446) while
/// their blocks kept their names. Public for the same reason [`generator_names`] is: the
/// guards that run each generator as a command live in `help.rs` and the suite.
pub fn generator_command(name: &str) -> Vec<&str> {
    match name {
        "index-status" => vec!["index", "status"],
        "catalog-audit" => vec!["catalog", "audit"],
        other => vec![other],
    }
}

#[derive(serde::Serialize)]
pub struct RegenReport {
    /// Whether every REGEN block already holds what its generator produces.
    pub passed: bool,
    /// The blocks that do not. Empty when `passed`.
    pub stale: Vec<crate::regen::Stale>,
    /// The blocks no generator answers for. Empty when `passed`.
    ///
    /// A second list rather than more rows in `stale`, because the two verdicts have
    /// different remedies and `stale`'s is printed as an instruction. `yidam regen` fixes a
    /// stale block; it cannot fix a block it has no generator for, and a gate whose
    /// prescribed remedy does not clear it is the unsatisfiable gate
    /// [`require_whole_history`] refuses for the same reason.
    pub unclaimed: Vec<crate::regen::Unclaimed>,
}

pub(crate) fn render_regen_check(r: &RegenReport) -> String {
    if r.passed {
        return "Every REGEN block is current.".to_string();
    }
    let mut out = String::new();
    if !r.stale.is_empty() {
        let _ = writeln!(out, "{} REGEN block(s) stale:", r.stale.len());
        for s in &r.stale {
            let _ = writeln!(out, "  {}  ({})", s.file, s.generator);
        }
        out.push_str(
            "\nRun `yidam regen --commit` to refresh them and author the `regen:` commit, or \
             `yidam regen --fold` to refresh them into HEAD while it is unpushed.\n",
        );
    }
    if !r.unclaimed.is_empty() {
        if !r.stale.is_empty() {
            out.push('\n');
        }
        let _ = writeln!(
            out,
            "{} REGEN block(s) name a command no generator writes:",
            r.unclaimed.len()
        );
        for u in &r.unclaimed {
            let _ = writeln!(out, "  {}  (yidam {})", u.file, u.generator);
        }
        // "a command no generator writes" rather than "a generator that does not exist",
        // because since RFC-0043 those are two things. `yidam statsu` names nothing; `yidam
        // count` names a generator that exists and cannot write a block with no query in it.
        // The old wording contradicted itself on the second — it said `count` did not exist,
        // above a list containing `count`.
        let _ = writeln!(
            out,
            "\n`yidam regen` writes no block for those, so they keep whatever they hold. \
             Correct the command or delete the block.\n\
             The generators are: {}",
            generator_usages().join(", ")
        );
    }
    out.trim_end().to_string()
}

/// Which REGEN blocks are not what their generators produce. **Writes nothing.**
///
/// Extracted so `yidam doctor` can ask the same question through the same [`GENERATORS`]
/// list. A second list there would be the third list this command exists to have
/// prevented — see the note above.
///
/// The check is this thread's own, so callers on other threads do not disturb it (#3235). It is
/// not reentrant on one thread, and nothing calls it so: a generator starts no check.
///
/// `carrier` is the commit the blocks are asked about (RFC-0054 §2.4): `--check` and
/// `doctor` ask about the one in the checkout, a writer about the commit it is about to make.
pub(crate) fn stale_blocks(
    root: Option<&std::path::Path>,
    carrier: crate::regen::Carrier,
) -> Result<Vec<crate::regen::Stale>> {
    stale_in(GENERATORS.iter().collect(), root, carrier)
}

/// [`stale_blocks`] of the repository `read` was opened at, read through `read`.
///
/// For `doctor`, whose other checks read the same corpus: the generators that take a corpus
/// take this one, so one run reads it once (#2701). Nothing is written in check mode, which
/// is what lets a corpus the caller goes on reading be lent here.
pub(crate) fn stale_blocks_from(
    read: &Corpus,
    carrier: crate::regen::Carrier,
) -> Result<Vec<crate::regen::Stale>> {
    stale_over(GENERATORS.iter().collect(), Batch::lent(read), carrier)
}

/// [`stale_blocks`] over the generators `yidam regen <block>` selected.
fn stale_in(
    generators: Selected,
    root: Option<&std::path::Path>,
    carrier: crate::regen::Carrier,
) -> Result<Vec<crate::regen::Stale>> {
    stale_over(generators, Batch::new(root), carrier)
}

/// [`stale_in`], over the batch its generators read through.
fn stale_over(
    generators: Selected,
    mut batch: Batch,
    carrier: crate::regen::Carrier,
) -> Result<Vec<crate::regen::Stale>> {
    crate::regen::with_carrier(carrier, || {
        // Dropped on the `?` below as well, which leaves check mode before propagating: the
        // next caller must not inherit a write path that silently records instead of writes.
        let check = crate::regen::begin_check();
        for (name, run) in generators {
            run(&mut batch).with_context(|| format!("running {name}"))?;
        }
        Ok(check.end())
    })
}

/// The generators one invocation runs: every one, or the one `yidam regen <block>` named.
type Selected = Vec<&'static Generator>;

/// The generators `yidam regen` runs, given the block it was asked for (#2445).
///
/// A name is one of [`generator_names`], whole. `yidam regen status` is how a person refreshes
/// the one block a report command told them was stale, now that the report command does not
/// write it; `count` and `signal` refresh every block of theirs, whatever query each names.
fn select(only: Option<&str>) -> Result<Selected> {
    let Some(name) = only else {
        return Ok(GENERATORS.iter().collect());
    };
    let found: Selected = GENERATORS.iter().filter(|(n, _)| *n == name).collect();
    if found.is_empty() {
        anyhow::bail!(
            "`{name}` is not a REGEN generator.\n  The generators are: {}",
            generator_names().join(", ")
        );
    }
    Ok(found)
}

/// Refresh every REGEN block and say nothing on stdout.
///
/// What `yidam regen` does, minus the `── name` headings and the *updated* lines, for a
/// caller whose stdout is its own report: `phase settle` refreshes the blocks and stages them
/// on the way to closing a phase (#1066), and under `--format json` its output has to stay
/// one document. Same [`GENERATORS`] list, so what this refreshes is exactly what `--check`
/// would have reported — a second list here would be the one this module exists to prevent.
///
/// [`require_whole_history`] applies, for the reason given there: a block generated from a
/// truncated history holds a date the clone invented, and staging it would commit it.
///
/// For the commit about to be made — [`crate::regen::Carrier::Next`] — which is the only
/// carrier its callers write for: `settle`'s merge and `yidam run`'s `compute:` both have
/// `HEAD` as a parent.
pub(crate) fn refresh_quietly(root: &std::path::Path) -> Result<()> {
    require_whole_history(root)?;
    let _quiet = crate::regen::begin_quiet();
    crate::regen::with_carrier(crate::regen::Carrier::Next, || {
        let mut batch = Batch::new(Some(root));
        GENERATORS
            .iter()
            .try_for_each(|(name, run)| run(&mut batch).with_context(|| format!("running {name}")))
    })
}

/// Which REGEN blocks name a command no generator writes. **Writes nothing.**
///
/// The other half of [`stale_blocks`], and it runs the other way round. That one asks each
/// generator what its block should hold; this one asks each document what it claims a
/// generator for. Neither question finds the other's answer: a block nothing is pushed into
/// is a block nothing records, which is how `<!-- REGEN: yidam statsu -->` survived
/// `yidam regen` and was called current by `yidam regen --check` (#1062).
///
/// **The tracked set, and markdown within it.** `git ls-files` rather than a walk, for the
/// reason [`crate::cmd::tracked`] gives at length: a list of what to skip grows one entry per
/// accident, and the entry is always written after the accident. It also lands the walk on
/// the right population — this gate answers about the commit, so an uncommitted document is
/// not yet a block this repository has. The prose walk `lint` uses would have been the near
/// miss: it reads `.yidam/`, `docs/` and the root `README.md`, and five generators write
/// outside all three (`crates/`, `packages/`, `web/`, `AGENTS.md`, `PRACTICE.md`).
///
/// [`crate::cmd::tracked::list`] and not [`crate::cmd::tracked::paths`]: the latter refuses
/// an empty tracked set, because a *copy* from one is a copy of nothing. A read from one is
/// a read of nothing, which is a fine thing to report. Borrowing the refusal made this gate
/// tell an initialised-but-uncommitted derived repository to run somewhere else.
pub(crate) fn unclaimed_blocks(root: &std::path::Path) -> Result<Vec<crate::regen::Unclaimed>> {
    let (known, parameterised) = claimable();
    let mut found = Vec::new();
    for rel in super::tracked::list(root)? {
        if !crate::regen::reads_regen(&rel) {
            continue;
        }
        let path = root.join(&rel);
        // Tracked and not in the worktree — a deleted file staged but not committed. There
        // is nothing to read and nothing to say about it.
        if !path.exists() {
            continue;
        }
        let text = std::fs::read_to_string(&path).with_context(|| format!("reading {rel}"))?;
        found.extend(unclaimed_of(&rel, &text, &known, &parameterised));
    }
    Ok(found)
}

/// [`unclaimed_blocks`] of the commit `rev`, whatever the working tree holds.
pub(crate) fn unclaimed_blocks_at(
    root: &std::path::Path,
    rev: &str,
) -> Result<Vec<crate::regen::Unclaimed>> {
    let entries = crate::git::Git::new(root)
        .args(["ls-tree", "-r", rev])
        .nul_fields()?;
    // `<mode> <type> <object>`, a tab and the path. A file has a mode that begins `100`: a link
    // holds a path and a submodule a commit.
    let files: Vec<(String, &str)> = entries
        .iter()
        .filter(|entry| entry.starts_with("100"))
        .filter_map(|entry| entry.split_once('\t'))
        .filter(|(_, rel)| crate::regen::reads_regen(rel))
        .filter_map(|(meta, rel)| Some((meta.split(' ').nth(2)?.to_string(), rel)))
        .collect();
    let objects: Vec<String> = files.iter().map(|(object, _)| object.clone()).collect();
    let blobs = super::lint::history::read_blobs(root, &objects);
    let (known, parameterised) = claimable();
    let mut found = Vec::new();
    for (object, rel) in files {
        let text = blobs
            .get(&object)
            .with_context(|| format!("reading {rel} at {rev}"))?;
        found.extend(unclaimed_of(rel, text, &known, &parameterised));
    }
    Ok(found)
}

/// The blocks of one file, `rel` holding `text`, that no generator writes.
fn unclaimed_of(
    rel: &str,
    text: &str,
    known: &[&str],
    parameterised: &[&str],
) -> Vec<crate::regen::Unclaimed> {
    // A node file holds inline blocks only (RFC-0058 §2.3): its prose is a YAML scalar.
    let unclaimed = if crate::regen::is_node_file(rel) {
        let inline = crate::regen::block_commands(text, true);
        crate::regen::unclaimed_among(inline, known, parameterised)
    } else {
        crate::regen::unclaimed_in(text, known, parameterised)
    };
    unclaimed
        .into_iter()
        .map(|generator| crate::regen::Unclaimed {
            file: rel.to_string(),
            generator,
        })
        .collect()
}

/// What a generator reads that a submodule can hold.
struct Reads {
    generator: &'static str,
    /// The file its block is in, or `None` for one that writes wherever a block names it.
    file: Option<&'static str>,
    dirs: &'static [Dir],
}

/// A directory a generator reads, or one file.
struct Dir {
    path: &'static str,
    /// How many directories below it are read.
    depth: usize,
    /// The files read there: a whole name, or an ending that starts with a dot. Empty for any.
    names: &'static [&'static str],
}

const fn dir(path: &'static str, depth: usize, names: &'static [&'static str]) -> Dir {
    Dir { path, depth, names }
}

/// The one file at `path`.
const fn file(path: &'static str) -> Dir {
    dir(path, 0, &[])
}

/// Every depth, and the documents beside the nodes: `catalog-audit` counts what those cite.
const CORPUS: Dir = dir(".yidam/corpus", usize::MAX, &[".yml", ".md"]);
const CATALOG: Dir = dir(".yidam/catalog", OWN_FILES, &[".md"]);
const SKILLS: Dir = dir(".yidam/skills", OWN_FILES, &[".md"]);
const COMPUTED: Dir = dir(".yidam/computed", OWN_FILES, &[".yml"]);

const fn reads(generator: &'static str, file: Option<&'static str>, dirs: &'static [Dir]) -> Reads {
    Reads {
        generator,
        file,
        dirs,
    }
}

/// What each generator reads that can be in a submodule. A generator is here or in
/// [`READS_NOTHING`]. A depth or a name comes from the generator where it has one to share.
const READS: &[Reads] = &[
    reads(
        "crates-index",
        Some("crates/README.md"),
        &[dir("crates", build::MANIFEST_DEPTH, build::CRATE_MANIFESTS)],
    ),
    reads(
        "packages-index",
        Some("packages/README.md"),
        &[dir(
            "packages",
            build::MANIFEST_DEPTH,
            build::PACKAGE_MANIFESTS,
        )],
    ),
    reads(
        "agents-index",
        Some("agents/README.md"),
        &[dir("agents", OWN_FILES, &[".md"])],
    ),
    reads("skills-index", Some(".yidam/skills/README.md"), &[SKILLS]),
    reads(
        "native-skills",
        Some(native_skills::README),
        &[
            SKILLS,
            dir(
                native_skills::DIR,
                native_skills::DEPTH,
                &[native_skills::ENTRY],
            ),
        ],
    ),
    reads(
        "decisions-log",
        Some(".yidam/decisions/README.md"),
        &[dir(".yidam/decisions", OWN_FILES, &[".yml"])],
    ),
    reads("status", Some("README.md"), &[CORPUS, CATALOG]),
    reads(
        "open-questions",
        Some("README.md"),
        &[CORPUS, dir(".yidam/asks", 1, &[".md"])],
    ),
    reads("corpus-index", Some(".yidam/corpus/README.md"), &[CORPUS]),
    reads(
        "catalog-audit",
        Some(".yidam/catalog/README.md"),
        &[CATALOG, CORPUS],
    ),
    reads("vault-status", Some("README.md"), &[CATALOG]),
    reads("gates", Some("README.md"), &[file(super::gates::WORKFLOW)]),
    reads(
        "routes",
        Some("AGENTS.md"),
        &[file(super::routes::VENDORED)],
    ),
    reads(
        "kuten",
        Some("AGENTS.md"),
        &[
            file(crate::kuten::DECISION_PATH),
            dir(crate::kuten::VENDORED_DIR, 1, &["kuten.yml"]),
        ],
    ),
    reads(super::count::NAME, None, &[CORPUS]),
    reads(super::signal::NAME, None, &[CORPUS, COMPUTED]),
];

/// The generators that read no file a submodule can hold. The first two write a fixed text, and
/// `practice` reads history.
#[cfg(test)]
const READS_NOTHING: &[&str] = &["index-status", "bundle-status", "practice"];

impl Dir {
    /// Whether what is missing of a submodule is something read here.
    fn wants(&self, unread: &crate::staged::Unread) -> bool {
        use std::path::Path;
        let (dir, at) = (Path::new(self.path), Path::new(&unread.path));
        if unread.files.is_empty() {
            return dir.starts_with(at)
                || at
                    .strip_prefix(dir)
                    .is_ok_and(|below| below.components().count() <= self.depth);
        }
        unread.files.iter().any(|file| {
            let file = at.join(file);
            let Ok(below) = file.strip_prefix(dir) else {
                return false;
            };
            let name = below.file_name().and_then(std::ffi::OsStr::to_str);
            below.components().count() <= self.depth.saturating_add(1)
                && (self.names.is_empty()
                    || name.is_some_and(|n| {
                        let is = |want: &&str| {
                            *want == n || (want.starts_with('.') && n.ends_with(*want))
                        };
                        self.names.iter().any(is)
                    }))
        })
    }
}

/// The blocks a staged `--check` would answer for without files that they read (#2946), each as
/// a phrase that names the block and its file. `only` is the block the person asked for.
///
/// `roots` is the corpus in the scratch checkout and here. A block in the submodule that is
/// missing is looked for here, since the checkout has no copy of it.
fn blocks_reading(
    roots: &[std::path::PathBuf; 2],
    only: Option<&str>,
    unread: &crate::staged::Unread,
) -> Vec<String> {
    let [staged, here] = roots;
    let mut found = Vec::new();
    for r in READS {
        if only.is_some_and(|name| name != r.generator) || !r.dirs.iter().any(|d| d.wants(unread)) {
            continue;
        }
        let files = match r.file {
            Some(file) => vec![file.to_string()],
            None => super::tracked::list(staged).unwrap_or_default(),
        };
        for file in files.iter().filter(|f| crate::regen::reads_regen(f)) {
            let inside = std::path::Path::new(file).starts_with(&unread.path);
            let text = std::fs::read_to_string(staged.join(file)).or_else(|e| match inside {
                true => std::fs::read_to_string(here.join(file)),
                false => Err(e),
            });
            let commands =
                text.map(|t| crate::regen::block_commands(&t, crate::regen::is_node_file(file)));
            let named = |command: &String| {
                let name = command.strip_prefix("yidam ").unwrap_or_default();
                name.split(' ').next() == Some(r.generator)
            };
            if commands.unwrap_or_default().iter().any(named) {
                found.push(format!("the `{}` block in {file}", r.generator));
            }
        }
    }
    found
}

/// What `yidam regen` was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Refresh every block in the working tree.
    Write,
    /// Report which blocks are stale and write nothing.
    Check,
    /// Refresh them and author the `regen:` commit.
    Commit,
    /// Refresh them into `HEAD` by amending it (RFC-0054 §2.3).
    Fold,
    /// Regenerate the blocks a merge left in conflict ([`resolve`]).
    Resolve,
}

/// Refresh every REGEN block, or — with `check` — report which ones would change, or — with
/// `commit` — refresh them and author the `regen:` commit, or — with `fold` — amend them into
/// `HEAD`.
///
/// `--check` runs the same [`GENERATORS`] list, which is the whole point: a check that
/// walked its own list would be the third list this command exists to have prevented.
///
/// `only` names one generator, and every mode then runs that one alone (#2445). `--check`
/// with a name leaves out the unclaimed blocks: which commands a document names is a question
/// about the whole repository, not about one generator's blocks.
pub fn regen(
    root: Option<&std::path::Path>,
    only: Option<&str>,
    mode: Mode,
    format: crate::report::Format,
) -> Result<()> {
    let generators = select(only)?;
    let resolved = crate::paths::resolve_root(root)?;
    // With no corpus a block has nothing to be generated from, and a directory holding no block
    // would pass (#2596).
    if mode == Mode::Check {
        crate::paths::require_yidam_repo(&resolved)?;
    }
    require_whole_history(&resolved)?;
    match mode {
        Mode::Check => {
            let stale = stale_in(generators, root, crate::regen::Carrier::Checked)?;
            let unclaimed = match only {
                Some(_) => Vec::new(),
                None => unclaimed_blocks(&resolved)?,
            };
            report_check(&resolved, stale, unclaimed, format)
        }
        Mode::Commit => refresh_and_commit(generators, root, &resolved),
        Mode::Fold => fold(generators, root, &resolved),
        Mode::Resolve => {
            let claimed = |command: &str| writes(only, command);
            resolve::resolve(generators, root, &resolved, &claimed)
        }
        Mode::Write => run_all(&generators, root),
    }
}

/// Whether a run of `yidam regen [only]` writes blocks whose command is `command`.
///
/// [`claimable`]'s partition, so a bare `yidam count` is no more written here than there.
fn writes(only: Option<&str>, command: &str) -> bool {
    let (mut whole, mut prefixes) = claimable();
    if let Some(only) = only {
        whole.retain(|name| *name == only);
        prefixes.retain(|name| *name == only);
    }
    command.starts_with("yidam ")
        && crate::regen::unclaimed_among(vec![command.to_string()], &whole, &prefixes).is_empty()
}

fn run_all(generators: &[&'static Generator], root: Option<&std::path::Path>) -> Result<()> {
    let mut batch = Batch::new(root);
    for (name, run) in generators {
        println!("── {name}");
        run(&mut batch).with_context(|| format!("running {name}"))?;
    }
    Ok(())
}

/// Who a `regen:` commit is authored by. See [`crate::cmd::operational`].
fn who() -> crate::git::Author {
    crate::git::author("regen")
}

/// `regen --commit`: refresh every block and commit exactly the files that changed (#1215).
///
/// **The files are known before anything is written.** [`stale_blocks`] is `--check`, and its
/// answer is the set of files the write is about to change. That set is what
/// [`require_clean`](crate::cmd::operational::require_clean) is asked about. It has to be asked
/// before the write, because afterwards a hand edit and a refreshed block are the same diff.
/// It is also the set the commit is limited to, so a person's unrelated work stays staged and
/// out of the `regen:` commit.
///
/// `phase settle` does not come here. It refreshes the blocks through [`refresh_quietly`] and
/// stages them. Without `--merge` a person commits them, which
/// `settle_authors_no_commit_and_moves_no_ref` pins; with it, `settle` commits them itself.
fn refresh_and_commit(
    generators: Selected,
    root: Option<&std::path::Path>,
    resolved: &std::path::Path,
) -> Result<()> {
    let stale = stale_in(generators.clone(), root, crate::regen::Carrier::Next)?;
    let paths = repository_paths(resolved, &stale)?;
    crate::cmd::operational::require_clean(resolved, &paths)?;
    run_all(&generators, root)?;
    match crate::cmd::operational::author(
        resolved,
        who().pair(),
        &commit_subject(&stale),
        &commit_body(&stale),
        &paths,
    )? {
        Some(c) => println!("\ncommitted {} {}", c.sha, c.subject),
        None => println!("\nEvery REGEN block was current. Nothing to commit."),
    }
    Ok(())
}

/// `regen --fold`: refresh the blocks `HEAD` should carry and amend them into it (RFC-0054 §2.3).
///
/// **Only a commit nobody else has.** An amend rewrites `HEAD`, which is harmless while the
/// commit is this branch's alone and a rewritten history once anything else points at it — a
/// remote-tracking ref after a push, another branch, a tag. So `HEAD` must be reachable from
/// no ref but the branch checked out. A merge is refused too: amending one rewrites a commit
/// two histories share, and the merge `phase settle --merge` writes carries its blocks already.
///
/// **Exactly the block files.** The same [`require_clean`](crate::cmd::operational::require_clean)
/// as `--commit`, asked before the write, so a hand edit to a block file is refused rather than
/// folded. The amend's pathspec is those files, so whatever else is staged stays staged.
///
/// The author, the author date and the subject stay; the body gains one `Regen:` trailer naming
/// the generators whose blocks moved. The blocks are generated for `HEAD` as the carrier, so
/// the practice block reads `HEAD`'s parents and `regen --check` passes on the amended commit.
fn fold(
    generators: Selected,
    root: Option<&std::path::Path>,
    resolved: &std::path::Path,
) -> Result<()> {
    let git = |args: &[&str]| crate::git::Git::new(resolved).args(args.iter().copied());
    if git(&["rev-parse", "--verify", "--quiet", "HEAD^2"]).succeeded() {
        anyhow::bail!(
            "HEAD is a merge, and `--fold` amends only a commit with one parent.\n  \
             Run `yidam regen --commit` to refresh the blocks in a `regen:` commit of their own."
        );
    }
    let branch = git(&["symbolic-ref", "--quiet", "HEAD"])
        .try_run()
        .map(|r| r.trim().to_string());
    let holders: Vec<String> = git(&["for-each-ref", "--contains", "HEAD", "--format=%(refname)"])
        .try_run()
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        // A stash is built on top of `HEAD`, and applies as well to the amended commit.
        .filter(|r| !r.is_empty() && *r != "refs/stash" && Some(*r) != branch.as_deref())
        .map(str::to_string)
        .collect();
    if !holders.is_empty() {
        anyhow::bail!(
            "HEAD is reachable from {}, so amending it would rewrite a commit that is not this \
             branch's alone:\n{}\n  \
             Run `yidam regen --commit` to refresh the blocks in a `regen:` commit instead.",
            if holders.len() == 1 {
                "another ref"
            } else {
                "other refs"
            },
            holders
                .iter()
                .map(|h| format!("    {h}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    let stale = stale_in(generators.clone(), root, crate::regen::Carrier::Head)?;
    if stale.is_empty() {
        println!("Every REGEN block is current for HEAD. Nothing to fold.");
        return Ok(());
    }
    let paths = repository_paths(resolved, &stale)?;
    crate::cmd::operational::require_clean(resolved, &paths)?;
    crate::regen::with_carrier(crate::regen::Carrier::Head, || run_all(&generators, root))?;

    git(&["add"])
        .paths(&paths)
        .run()
        .context("staging the refreshed REGEN blocks")?;
    let trailer = format!("Regen: {}", generators_of(&stale).join(", "));
    let amend = [
        "commit",
        "--amend",
        "--no-edit",
        "--no-verify",
        "--quiet",
        "--trailer",
        &trailer,
    ];
    git(&amend)
        .paths(&paths)
        .run()
        .context("amending HEAD with the refreshed blocks")?;
    let head = git(&["log", "-1", "--format=%h %s"]).run()?;
    println!("\nfolded into {}  ({trailer})", head.trim());
    Ok(())
}

/// The REGEN blocks a commit about to be built on `parent` should carry, for `yidam run` to
/// fold into its `compute:` commit (RFC-0054 §2.2).
///
/// **Generated in a checkout of its own.** `run` touches neither the working tree nor the
/// index (RFC-0026 §5), so the person's checkout is not the tree the commit will hold, and a
/// block generated from it would describe something else. A detached worktree at `parent`
/// with `landing` written into it *is* that tree, with `parent` as `HEAD` — the next-commit
/// carrier, so the practice block reads the commit's strict ancestors. It is also the fresh
/// checkout `regen --check` runs on in CI. The worktree is removed before this returns.
///
/// `None` where no block can be generated: a shallow clone, which [`require_whole_history`]
/// refuses for the reason given there. Nothing stale is `Some` of an empty fold. A
/// repository that tracks no block at `parent` is answered without a checkout.
pub(crate) fn fold_for(
    root: &std::path::Path,
    parent: &str,
    landing: &[(String, Vec<u8>)],
) -> Result<Option<Fold>> {
    if crate::git::is_shallow(root) {
        return Ok(None);
    }
    if !carries_a_block(root, parent) {
        return Ok(Some(Fold::default()));
    }

    let scratch = crate::staged::Scratch::checkout(root, parent)?;
    let roots = [scratch.path().to_path_buf(), root.to_path_buf()];
    let mut unread = Vec::new();
    for u in scratch.unread() {
        for block in blocks_reading(&roots, None, u) {
            unread.push(format!("{} at {}, read by {block}", u.path, u.short()));
        }
    }
    let fold = generate_fold(scratch.path(), landing)?;
    Ok(Some(Fold { unread, ..fold }))
}

/// Whether a file a REGEN block is read in holds one at `rev`.
pub(crate) fn carries_a_block(root: &std::path::Path, rev: &str) -> bool {
    crate::git::Git::new(root)
        .args(["grep", "-q", "--fixed-strings", "<!-- REGEN:", rev, "--"])
        .args(["*.md", ".yidam/corpus/*.yml"])
        .succeeded()
}

/// `regen` could not write the blocks: a generator refused what it read.
///
/// Its own type, so that `phase settle` can call the phase not ready for it (#2893). A scratch
/// checkout that could not be made is another failure, and says nothing of the phase.
#[derive(Debug)]
pub(crate) struct RegenFailed(pub String);

impl std::fmt::Display for RegenFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`yidam regen` fails {}", self.0)
    }
}

impl std::error::Error for RegenFailed {}

/// A checkout of `HEAD` alone, with every REGEN block and native skill entry refreshed for the
/// commit about to be built on it.
pub(crate) struct Refreshed {
    scratch: crate::staged::Scratch,
    /// The tree that commit holds when a refresh is all it changes.
    ///
    /// What `phase settle --merge` holds its index to (#2843). Asking which files hold a block
    /// says where a refresh may land and not what it is, so text typed beside a block passed as
    /// one. The object is written into the repository and nothing refers to it.
    pub tree: String,
    /// The blocks `HEAD` holds that were not current, each file relative to the repository.
    pub stale: Vec<crate::regen::Stale>,
}

impl Refreshed {
    /// Check `HEAD` out and refresh it. A generator that refuses what `HEAD` holds is
    /// [`RegenFailed`].
    pub(crate) fn head(root: &std::path::Path) -> Result<Self> {
        require_whole_history(root)?;
        let scratch = crate::staged::Scratch::checkout(root, "HEAD")?;
        let at = scratch.path();
        let failed = |e: anyhow::Error| {
            // Named as the repository's files, since the checkout is gone when this is read.
            let mut said = format!("{e:#}");
            for sep in ['/', std::path::MAIN_SEPARATOR] {
                said = said.replace(&format!("{}{sep}", at.display()), "");
            }
            anyhow::Error::from(RegenFailed(format!("on the commit at HEAD: {said}")))
        };
        let mut stale = Vec::new();
        for s in stale_blocks(Some(at), crate::regen::Carrier::Next).map_err(failed)? {
            for file in repository_paths(at, std::slice::from_ref(&s))? {
                let generator = s.generator.clone();
                stale.push(crate::regen::Stale { file, generator });
            }
        }
        if !stale.is_empty() {
            refresh_quietly(at).map_err(failed)?;
        }
        // The checkout's own index. An entry `regen` added or removed is staged with the rest.
        crate::git::Git::new(at)
            .args(["add", "--all"])
            .run()
            .context("staging the refreshed blocks in the scratch checkout")?;
        let tree = crate::git::Git::new(at).arg("write-tree").run()?;
        Ok(Self {
            scratch,
            tree,
            stale,
        })
    }

    /// Which of `files`, held by the checkout at `root` and by no commit, change what `regen`
    /// writes here.
    ///
    /// Each is copied in once, and asked by moving it away from the rest, in halves. So a hundred
    /// notes beside one node cost a few passes over the generators and no second checkout. Where any one of
    /// several would do, taking one away changes nothing, and all of them are named.
    pub(crate) fn read_by_regen(
        &self,
        root: &std::path::Path,
        files: &[String],
    ) -> Result<Vec<String>> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let at = self.scratch.path();
        copy_in(root, at, files)?;
        if !self.others_stale(files) {
            return Ok(Vec::new());
        }
        // A generator that refuses one of the files has read it, and leaves nothing to compare.
        if refresh_quietly(at).is_err() || self.others_stale(files) {
            return Ok(files.to_vec());
        }
        self.narrow(files, files)
    }

    /// The files of `group` whose absence changes a block, where all of `files` are in place.
    fn narrow(&self, files: &[String], group: &[String]) -> Result<Vec<String>> {
        let at = self.scratch.path();
        // At the top of the checkout, where no generator looks, and gone with it.
        let aside = at.join(".yidam-aside");
        std::fs::create_dir_all(&aside).context("making room in the scratch checkout")?;
        let mut moved = Vec::new();
        for (n, rel) in group.iter().enumerate() {
            let (here, there) = (at.join(rel), aside.join(n.to_string()));
            match std::fs::rename(&here, &there) {
                Ok(()) => moved.push((there, here)),
                // The refresh took it: a native skill entry whose skill is gone (#2919).
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e).with_context(|| format!("moving {rel} aside")),
            }
        }
        let read = self.others_stale(files);
        for (there, here) in &moved {
            std::fs::rename(there, here)
                .with_context(|| format!("putting {} back", here.display()))?;
        }
        if !read {
            return Ok(Vec::new());
        }
        if group.len() == 1 {
            return Ok(group.to_vec());
        }
        let (left, right) = group.split_at(group.len() / 2);
        let mut found = self.narrow(files, left)?;
        found.extend(self.narrow(files, right)?);
        Ok(if found.is_empty() {
            group.to_vec()
        } else {
            found
        })
    }

    /// Whether a block outside `files` is stale in the checkout, or cannot be generated there.
    pub(crate) fn others_stale(&self, files: &[String]) -> bool {
        let at = self.scratch.path();
        stale_blocks(Some(at), crate::regen::Carrier::Next)
            .and_then(|stale| repository_paths(at, &stale))
            .map_or(true, |stale| stale.iter().any(|f| !files.contains(f)))
    }
}

/// Copy each of `files`, relative to both, from `from` to the scratch checkout `to`.
fn copy_in(from: &std::path::Path, to: &std::path::Path, files: &[String]) -> Result<()> {
    for rel in files {
        let to = crate::staged::make_way(to, rel)?;
        std::fs::copy(from.join(rel), &to).with_context(|| format!("copying {rel}"))?;
    }
    Ok(())
}

/// [`fold_for`]'s half that runs inside the scratch checkout.
fn generate_fold(tree: &std::path::Path, landing: &[(String, Vec<u8>)]) -> Result<Fold> {
    for (rel, bytes) in landing {
        let path = crate::staged::make_way(tree, rel)?;
        std::fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
    }
    // The commit will hold what lands even where a rule matches it, and is what the blocks are
    // generated for. Git keeps a file it was told of, so it is told of those.
    let ignored = ignored(tree)?;
    let landed: Vec<&str> = landing
        .iter()
        .map(|(rel, _)| rel.as_str())
        .filter(|rel| ignored.names(rel))
        .collect();
    if !landed.is_empty() {
        crate::git::Git::new(tree)
            .args(["add", "--force", "--intent-to-add"])
            .paths(landed)
            .run()
            .context("staging what lands in the scratch checkout")?;
    }
    let stale = stale_blocks(Some(tree), crate::regen::Carrier::Next)?;
    if stale.is_empty() {
        return Ok(Fold::default());
    }
    let paths = repository_paths(tree, &stale)?;
    // Named relative to the repository, not to this scratch checkout, which is gone by the
    // time anybody reads the commit.
    let mut lines = Vec::new();
    for s in &stale {
        for rel in repository_paths(tree, std::slice::from_ref(s))? {
            lines.push(format!("{rel}  (yidam {})", s.generator));
        }
    }
    refresh_quietly(tree)?;
    let mut files = Vec::new();
    for rel in paths {
        // A native skill entry whose skill is gone. The landing did not remove the skill, so the
        // entry was stale before it, and `yidam regen` removes it.
        if !tree.join(&rel).exists() {
            continue;
        }
        let bytes = std::fs::read(tree.join(&rel)).with_context(|| format!("reading {rel}"))?;
        files.push((rel, bytes));
    }
    Ok(Fold {
        files,
        lines,
        ..Fold::default()
    })
}

/// What [`fold_for`] refreshed: each block file's new bytes, and one line per block in the
/// shape a `regen:` commit's body uses.
#[derive(Debug, Default)]
pub(crate) struct Fold {
    pub files: Vec<(String, Vec<u8>)>,
    pub lines: Vec<String>,
    /// Each submodule that a block reads and the checkout could not hold, with the block (#2974).
    pub unread: Vec<String>,
}

/// The generators whose blocks moved, each named once, in the order they ran.
fn generators_of(stale: &[crate::regen::Stale]) -> Vec<&str> {
    let mut generators: Vec<&str> = Vec::new();
    for s in stale {
        if !generators.contains(&s.generator.as_str()) {
            generators.push(&s.generator);
        }
    }
    generators
}

/// The subject a `regen:` commit carries: which generators' blocks moved.
///
/// Named up to three, because a subject that says `status, corpus-index` tells a reader of
/// `git log --oneline` which reports changed. Past three the list stops being readable in a
/// subject line, and the body names every one.
fn commit_subject(stale: &[crate::regen::Stale]) -> String {
    let generators = generators_of(stale);
    if generators.len() <= 3 {
        format!("regen: refresh {}", generators.join(", "))
    } else {
        format!("regen: refresh {} generators' blocks", generators.len())
    }
}

/// One line per stale block: the file and the generator that wrote it.
fn commit_body(stale: &[crate::regen::Stale]) -> String {
    stale
        .iter()
        .map(|s| format!("{}  (yidam {})", s.file, s.generator))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Each stale block's file, relative to `root`.
///
/// [`crate::regen::Stale::file`] is written for a person to read. It is relative to the
/// repository the *process* stands in, or absolute when that is not `root`. That is the wrong
/// base for a pathspec when `--root` names another repository, so this undoes it.
fn repository_paths(root: &std::path::Path, stale: &[crate::regen::Stale]) -> Result<Vec<String>> {
    let base = root
        .canonicalize()
        .with_context(|| format!("resolving {}", root.display()))?;
    let here = crate::paths::working_root().ok();
    let mut out: Vec<String> = Vec::new();
    for s in stale {
        let named = std::path::Path::new(&s.file);
        let absolute = match (&here, named.is_absolute()) {
            (Some(here), false) => here.join(named),
            _ => named.to_path_buf(),
        };
        let absolute = crate::regen::canonical(&absolute);
        let rel = absolute.strip_prefix(&base).with_context(|| {
            format!(
                "`yidam {}` wrote {}, which is outside {}",
                s.generator,
                absolute.display(),
                base.display()
            )
        })?;
        let rel = crate::paths::slash(rel);
        if !out.contains(&rel) {
            out.push(rel);
        }
    }
    Ok(out)
}

/// Refuse to run against a truncated history — in either mode.
///
/// **The block's contract has two halves and only one of them is about content.** A REGEN block
/// held by `--check` has to be a function of what every checkout of a commit has in common, and
/// most of what `status` reports is: the node count, the open questions, the claim counts all read
/// the corpus. `genesis` reads the repository's *first commit*, and a shallow clone does not have
/// it — nor does it say so. `rev-list --max-parents=0 HEAD` answers with the boundary commit,
/// which from the inside is indistinguishable from a root, so the generator writes a date the
/// clone invented. Measured: one commit of `allen-county-ohio` renders `genesis 2026-08-28` from a
/// full clone and `2026-09-07` from a `--depth 1` clone of the same commit.
///
/// The two ways out were making every generator depth-invariant, or making the command state what
/// it needs. Invariance is the wrong trade: it would cost `genesis` and the catalog's TTL ages,
/// both of which are history by definition and both of which readers want. So this is a
/// precondition, and it is checked in **both** modes for different reasons — `--check` would
/// otherwise report a diff nobody can commit their way out of, and the writing mode would commit
/// the invented date.
///
/// **Refusing, not skipping.** A report may say it found nothing; a gate may not. `doctor` is the
/// report, and it warns here instead — see [`crate::cmd::doctor`].
fn require_whole_history(root: &std::path::Path) -> Result<()> {
    if !crate::git::is_shallow(root) {
        return Ok(());
    }
    anyhow::bail!(
        "this is a shallow clone, and a REGEN block cannot be generated from one.\n\
         `genesis` reads the repository's first commit; a truncated history's oldest commit\n\
         is whatever was checked out, and git reports it as a root. The block would hold a\n\
         date this clone invented, and the gate would ask you to commit it.\n\n\
         Fetch the whole history first:\n\
         \x20 locally   git fetch --unshallow\n\
         \x20 in CI     actions/checkout with `fetch-depth: 0`"
    )
}

fn report_check(
    root: &std::path::Path,
    stale: Vec<crate::regen::Stale>,
    unclaimed: Vec<crate::regen::Unclaimed>,
    format: crate::report::Format,
) -> Result<()> {
    let report = RegenReport {
        passed: stale.is_empty() && unclaimed.is_empty(),
        stale,
        unclaimed,
    };
    let passed = report.passed;
    // The root is the caller's, not `repo_root()`'s. It was the latter until #918, which is
    // the one place `--root` could be accepted and the envelope still name the directory the
    // process happened to start in — `root_flag.rs` measured it. The blocks were always read
    // from the right corpus; only the envelope disagreed, which is exactly the class of
    // defect a report nobody reads by hand keeps.
    crate::report::gate(root, format, report, passed, |r| {
        println!("{}", render_regen_check(r))
    })
}

/// `yidam regen`'s arguments (#1629).
///
/// The variant, the dispatch and the decision below are one file, so the precedence among
/// `--check`, `--commit` and `--fold`, and the `--staged` guard ahead of all three, are a
/// function a unit test can call rather than a match in the binary that none could reach.
#[derive(clap::Args, Debug)]
pub struct RegenArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Refresh only this generator's blocks, e.g. `status`. Every flag below applies to it
    /// alone. Omit it for every block.
    #[arg(value_name = "BLOCK")]
    generator: Option<String>,
    /// Report which blocks are stale and write nothing. Exits nonzero when any is.
    #[arg(long)]
    check: bool,
    /// Refresh the blocks and author the `regen:` commit for exactly the files that changed.
    /// Refuses if one of those files has uncommitted edits.
    #[arg(long, conflicts_with = "check")]
    commit: bool,
    /// Refresh the blocks into HEAD by amending it, keeping its author and subject and
    /// adding a `Regen:` trailer. Refuses a merge, a commit any other ref holds, or a block
    /// file with uncommitted edits.
    #[arg(long, conflicts_with_all = ["check", "commit"])]
    fold: bool,
    /// Resolve a merge's conflicts that lie wholly inside a REGEN block, by regenerating it.
    /// Every other conflict stays as it is and is listed, and the exit is nonzero while one
    /// remains. Refuses while a file the blocks are generated from is unresolved. Stages
    /// nothing: `git add` the files yourself.
    #[arg(long, conflicts_with_all = ["check", "commit", "fold"])]
    resolve: bool,
    /// Check the tree the next commit would hold — the index — not the working tree.
    /// Needs a commit at HEAD.
    #[arg(long, requires = "check")]
    staged: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

/// What `yidam regen`'s flags ask for, decided before anything is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plan {
    /// `--staged`: this same invocation again, over the tree the next commit would hold
    /// ([`crate::staged::rerun`]).
    Staged,
    /// Run here, in this mode.
    Here(Mode),
}

impl RegenArgs {
    /// The plan these flags select. `--staged` is decided first, whatever else is set: the
    /// rerun carries the other flags to the child, which decides again without it.
    ///
    /// Clap refuses any two of `--check`, `--commit`, `--fold` and `--resolve` together;
    /// the order here is what a caller that skipped clap would get, `check` first.
    pub(crate) fn plan(&self) -> Plan {
        if self.staged {
            return Plan::Staged;
        }
        Plan::Here(match (self.check, self.commit, self.fold, self.resolve) {
            (true, _, _, _) => Mode::Check,
            (_, true, _, _) => Mode::Commit,
            (_, _, true, _) => Mode::Fold,
            (_, _, _, true) => Mode::Resolve,
            _ => Mode::Write,
        })
    }

    /// Run `yidam regen` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.plan() {
            Plan::Staged => crate::staged::rerun(
                self.root.as_deref(),
                std::env::args_os().skip(1).collect(),
                &crate::env::Env::process(),
                &|roots, unread| blocks_reading(roots, self.generator.as_deref(), unread),
            ),
            Plan::Here(mode) => regen(
                self.root.as_deref(),
                self.generator.as_deref(),
                mode,
                self.format.value,
            ),
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{Mode, Plan, RegenArgs};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: RegenArgs,
    }

    fn parse(argv: &[&str]) -> RegenArgs {
        Harness::try_parse_from(std::iter::once("regen").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn no_flag_writes() {
        assert_eq!(parse(&[]).plan(), Plan::Here(Mode::Write));
    }

    #[test]
    fn each_flag_selects_its_mode() {
        assert_eq!(parse(&["--check"]).plan(), Plan::Here(Mode::Check));
        assert_eq!(parse(&["--commit"]).plan(), Plan::Here(Mode::Commit));
        assert_eq!(parse(&["--fold"]).plan(), Plan::Here(Mode::Fold));
        assert_eq!(parse(&["--resolve"]).plan(), Plan::Here(Mode::Resolve));
    }

    #[test]
    fn a_block_name_is_positional_and_keeps_the_flags() {
        let args = parse(&["status", "--check"]);
        assert_eq!(args.generator.as_deref(), Some("status"));
        assert_eq!(args.plan(), Plan::Here(Mode::Check));
        assert_eq!(parse(&[]).generator, None);
    }

    #[test]
    fn a_block_name_selects_its_generator_alone() {
        let one = super::select(Some("status")).unwrap();
        assert_eq!(one.iter().map(|(n, _)| *n).collect::<Vec<_>>(), ["status"]);
        assert_eq!(
            super::select(None).unwrap().len(),
            super::generator_names().len()
        );
        let err = super::select(Some("statsu")).unwrap_err().to_string();
        assert!(err.contains("`statsu` is not a REGEN generator"), "{err}");
        assert!(err.contains("corpus-index"), "{err}");
    }

    #[test]
    fn staged_is_decided_before_the_mode() {
        assert_eq!(parse(&["--check", "--staged"]).plan(), Plan::Staged);
        // Clap requires `--check` beside `--staged`; the guard does not depend on it.
        let mut args = parse(&[]);
        args.staged = true;
        assert_eq!(args.plan(), Plan::Staged);
    }

    #[test]
    fn check_outranks_commit_and_commit_outranks_fold() {
        // Combinations clap refuses, set directly: the order is the decision's, not clap's.
        let mut args = parse(&[]);
        args.check = true;
        args.commit = true;
        args.fold = true;
        assert_eq!(args.plan(), Plan::Here(Mode::Check));
        args.check = false;
        assert_eq!(args.plan(), Plan::Here(Mode::Commit));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every generator this crate has, discovered from its own source.
    ///
    /// Returns the distinct `<command>` each `update_file_regen` call site names, how many
    /// call sites were found, and how many of them named their generator with a literal. The
    /// last two are what stop a call whose command is computed from passing as a silently
    /// smaller set.
    ///
    /// **Discovered rather than listed**, and that is the whole point of it. The test this
    /// replaced compared [`GENERATORS`] against a second hardcoded array, so it agreed with
    /// itself for as long as both were edited together and reported nothing when they were
    /// not — which is how `vault-status` and `decisions-log` came to be generators that
    /// `yidam regen` did not run and `--check` did not check (#831). A guard whose subject is
    /// a list cannot see a hole in that list; this one's subject is the crate.
    ///
    /// Comment lines are dropped before the scan. Several doc comments here and under
    /// `lint/` name `update_file_regen` and quote generator strings, and a guard that
    /// counts prose as code is satisfied by prose.
    fn generators_in_source() -> (std::collections::BTreeSet<String>, usize, usize) {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = std::collections::BTreeSet::new();
        let mut call_sites = 0usize;
        let mut named = 0usize;
        for entry in walkdir::WalkDir::new(&src).into_iter().flatten() {
            if entry.path().extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(entry.path()).expect("a source file reads");
            let code: String = text
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for (at, _) in code.match_indices("update_file_regen(") {
                // Two things that are not call sites. `fn ` is the definition — it takes
                // `command: &str` and names no generator. A leading quote is this scanner's
                // own needle, in this very file: a guard that matches its own source finds a
                // generator named the empty string and reports it missing.
                if code[..at].ends_with("fn ") || code[..at].ends_with('"') {
                    continue;
                }
                call_sites += 1;
                // A generous window: the widest call here spreads the path, the command and
                // the content over four lines.
                let window = &code[at..code.len().min(at + 400)];
                if let Some(start) = window.find("\"yidam ") {
                    let rest = &window[start + 1..];
                    if let Some(end) = rest.find('"') {
                        named += 1;
                        found.insert(generator_named_by(&rest[..end]).to_string());
                    }
                }
            }
        }
        (found, call_sites, named)
    }

    /// The generator a `"yidam …"` literal names.
    ///
    /// Fourteen call sites spell their command whole — `"yidam status"` — and the name is
    /// what follows the prefix. `count`'s cannot: its command carries a query the *document*
    /// wrote, so the literal at the call site is a `format!` template, `"yidam count {}"`.
    ///
    /// The amendment RFC-0043 specifies is to read a brace-bearing literal as a **prefix**:
    /// take what precedes the first `{` and require it, below, to be a listed generator. That
    /// keeps the site inside this scan rather than exempt from it, which is the whole of what
    /// the `named == call_sites` clause is for. A site naming neither — no literal, or a
    /// template whose prefix is not a generator — still fails.
    fn generator_named_by(literal: &str) -> &str {
        let name = literal.trim_start_matches("yidam ");
        match name.find('{') {
            Some(brace) => name[..brace].trim_end(),
            None => name,
        }
    }

    /// The prefix rule reads a template as its generator, and reads nothing else differently.
    ///
    /// Written against the helper rather than against the scan, because the scan's answer is
    /// the union over the crate: a bug that returned the empty string for every literal would
    /// still leave `found` non-empty and `missing` empty as long as one site happened to
    /// parse. This is the case-by-case version, including the two that must still fail.
    #[test]
    fn a_template_literal_names_its_generator() {
        assert_eq!(generator_named_by("yidam status"), "status");
        assert_eq!(generator_named_by("yidam open-questions"), "open-questions");
        assert_eq!(generator_named_by("yidam count {}"), "count");
        // Nothing before the brace is nothing named, and the assertion below rejects it.
        assert_eq!(generator_named_by("yidam {}"), "");
        assert!(!generator_names().contains(&""));
    }

    /// A new generator says what it reads, or that it reads nothing (#2946).
    #[test]
    fn every_generator_says_what_it_reads() {
        let mut said: Vec<&str> = READS.iter().map(|r| r.generator).collect();
        said.extend(READS_NOTHING);
        said.sort_unstable();
        let mut listed = generator_names();
        listed.sort_unstable();
        assert_eq!(
            said, listed,
            "READS and READS_NOTHING name each generator once"
        );
    }

    /// A submodule is read where the block's walk reaches it, and a missing file only where the
    /// walk reads a file of that name (#2946).
    #[test]
    fn a_missing_submodule_is_read_only_where_the_walk_goes() {
        let wants = |generator: &str, path: &str, files: &[&str]| {
            let unread = crate::staged::Unread {
                path: path.to_string(),
                commit: "1".repeat(40),
                files: files.iter().map(|f| f.to_string()).collect(),
                matters: true,
                leads: None,
            };
            let row = READS.iter().find(|r| r.generator == generator).unwrap();
            row.dirs.iter().any(|d| d.wants(&unread))
        };
        assert!(wants("crates-index", "crates", &[]));
        assert!(wants("crates-index", "crates/held", &[]));
        assert!(!wants("crates-index", "crates/held/inner", &[]));
        assert!(!wants("crates-index", "crates-old/held", &[]));
        assert!(!wants("crates-index", "vendor/held", &[]));
        assert!(wants(
            "crates-index",
            "crates/held",
            &["a.rs", "Cargo.toml"]
        ));
        assert!(!wants("crates-index", "crates/held", &["src/Cargo.toml"]));
        assert!(!wants("crates-index", "crates/held", &["NotCargo.toml"]));
        assert!(wants("crates-index", "crates", &["held/Cargo.toml"]));

        assert!(wants("native-skills", ".agents/skills/vendor/pack", &[]));
        assert!(wants("native-skills", ".agents/skills/a/b/c/d/e/f", &[]));
        assert!(!wants("native-skills", ".agents/skills/a/b/c/d/e/f/g", &[]));

        for (generator, own) in [
            ("catalog-audit", ".yidam/catalog"),
            ("skills-index", ".yidam/skills"),
            ("decisions-log", ".yidam/decisions"),
            ("agents-index", "agents"),
        ] {
            assert!(wants(generator, own, &[]), "{generator}");
            assert!(!wants(generator, &format!("{own}/x"), &[]), "{generator}");
        }
        assert!(wants("catalog-audit", ".yidam/catalog", &["a.md"]));
        assert!(!wants("catalog-audit", ".yidam/catalog", &["a.pdf"]));
        assert!(wants("corpus-index", ".yidam/corpus/a/b/c", &[]));

        assert!(wants("gates", ".github", &[]));
        assert!(wants("gates", ".github", &["workflows/ci.yml"]));
        assert!(!wants("gates", ".github", &["workflows/other.yml"]));
        assert!(!wants("gates", ".github/actions", &[]));
    }

    /// Every generator the crate has is one this command runs.
    ///
    /// A generator absent from [`GENERATORS`] has a REGEN block refreshed by nothing and
    /// checked by nothing — which is the defect this command exists to close, and which it
    /// had two instances of while a hardcoded pair of lists guarded the set.
    #[test]
    fn every_generator_in_the_crate_is_listed() {
        let (found, call_sites, named) = generators_in_source();
        // A floor on the scanner, not a count of the crate. It says the match still finds a
        // population; what the population *is* is the assertion below. A guard that reports
        // "nothing is missing" after matching nothing is the failure this whole test replaced.
        assert!(
            found.len() > 5,
            "the scan found only {} generator(s), so it is no longer reading call sites — the \
             shape it matches on has changed: {found:?}",
            found.len()
        );
        assert_eq!(
            named,
            call_sites,
            "{} of {call_sites} `update_file_regen` call sites do not name their generator \
             with a literal, so this scan cannot see which block they write. Name it, or \
             this guard is smaller than it reads.",
            call_sites - named
        );
        let listed = generator_names();
        let missing: Vec<&String> = found
            .iter()
            .filter(|g| !listed.contains(&g.as_str()))
            .collect();
        assert!(
            missing.is_empty(),
            "{missing:?} write REGEN blocks and are not in GENERATORS — `yidam regen` will \
             not populate them and `--check` will not report them stale"
        );
    }

    /// Every parameterised generator is a generator.
    ///
    /// [`PARAMETERISED`] subtracts from the set `unclaimed_in` matches whole, so an entry
    /// naming nothing would remove nothing and quietly do so — and one naming a generator
    /// that was later renamed would leave the old name matched-with-an-argument forever,
    /// which is a block claimed by nothing.
    #[test]
    fn every_parameterised_generator_is_one() {
        let listed = generator_names();
        for (name, argument) in PARAMETERISED {
            assert!(
                listed.contains(name),
                "`{name}` is parameterised and is not a generator: {listed:?}"
            );
            assert!(!argument.is_empty(), "`{name}`'s argument has no name");
        }
    }

    /// The partition is a partition: every generator is in exactly one half.
    #[test]
    fn the_two_halves_cover_the_generators_once_each() {
        let (whole, prefixes) = claimable();
        let mut both: Vec<&str> = whole.iter().chain(prefixes.iter()).copied().collect();
        both.sort_unstable();
        let mut listed = generator_names();
        listed.sort_unstable();
        assert_eq!(both, listed);
        assert!(
            !whole.contains(&super::super::count::NAME),
            "`count` is matched whole, so a block naming it with no query is claimed by a \
             generator that cannot write one"
        );
        assert!(prefixes.contains(&super::super::count::NAME));
        assert!(!whole.contains(&super::super::signal::NAME));
        assert!(prefixes.contains(&super::super::signal::NAME));
    }

    /// The remedy names the argument a parameterised generator needs.
    #[test]
    fn the_usage_list_shows_a_parameterised_generator_its_argument() {
        let usages = generator_usages();
        assert!(usages.contains(&"status".to_string()), "{usages:?}");
        assert!(usages.contains(&"count <query>".to_string()), "{usages:?}");
        assert_eq!(usages.len(), generator_names().len());
    }

    #[test]
    fn names_are_unique() {
        let names = generator_names();
        let mut seen: Vec<&str> = names.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), names.len(), "duplicate generator in the list");
    }
}

#[cfg(test)]
#[test]
fn regen_and_lint_open_one_corpus_each() {
    use crate::corpus::read::OPENS;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let dir = root.join(".yidam/corpus/example");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("one.yml"), "class: example\nlabel: One\n").unwrap();
    std::fs::write(dir.with_extension("ont.yml"), "class: example\n").unwrap();
    std::fs::write(dir.with_file_name("other.ont.yml"), "class: other\n").unwrap();
    std::fs::write(root.join("README.md"),"A <!-- REGEN: yidam count example -->0<!-- /REGEN --> and B <!-- REGEN: yidam count other -->0<!-- /REGEN -->\n").unwrap();
    crate::git::Git::new(root)
        .args(["init", "-q"])
        .run()
        .unwrap();
    crate::git::Git::new(root).args(["add", "."]).run().unwrap();
    OPENS.set(0);
    let stale = stale_blocks(Some(root), crate::regen::Carrier::Next).unwrap();
    assert_eq!(OPENS.get(), 1, "regen");
    // One node of `example`, and `other` has none, so its `0` is current.
    let named: Vec<&str> = stale.iter().map(|s| s.generator.as_str()).collect();
    assert_eq!(named, ["count example"]);
    OPENS.set(0);
    super::lint::run_checks(root, &Default::default());
    assert_eq!(OPENS.get(), 1, "lint");
}

/// What a stale check found, and what it wrote, is the caller's own while other threads check and
/// write too (#3235).
///
/// The check mode was one flag for the process. The first check to end ended it for every other,
/// and a generator still to run there wrote its file and recorded nothing.
#[cfg(test)]
#[test]
fn a_check_and_a_refresh_on_other_threads_leave_each_other_alone() {
    const CHECKS: usize = 5;
    const ROUNDS: usize = 12;
    const STALE: &str = "<!-- REGEN: yidam status -->\nstale\n<!-- /REGEN -->\n\
                         <!-- REGEN: yidam open-questions -->\nstale\n<!-- /REGEN -->\n";
    let fixture = || {
        let tmp = tempfile::tempdir().unwrap();
        crate::git::fixture::init(tmp.path());
        for (rel, text) in [
            (".yidam/corpus/example.ont.yml", "class: example\n"),
            (
                ".yidam/corpus/example/one.yml",
                "class: example\nlabel: One\n",
            ),
            ("README.md", STALE),
        ] {
            crate::git::fixture::write(tmp.path(), rel, text);
        }
        tmp
    };
    let start = std::sync::Barrier::new(CHECKS + 1);
    std::thread::scope(|threads| {
        for _ in 0..CHECKS {
            threads.spawn(|| {
                let tmp = fixture();
                start.wait();
                for round in 0..ROUNDS {
                    let found =
                        stale_blocks(Some(tmp.path()), crate::regen::Carrier::Next).unwrap();
                    let named: Vec<&str> = found.iter().map(|s| s.generator.as_str()).collect();
                    assert_eq!(named, ["status", "open-questions"], "round {round}");
                    let readme = std::fs::read_to_string(tmp.path().join("README.md")).unwrap();
                    assert_eq!(readme, STALE, "round {round}: a check wrote");
                }
            });
        }
        threads.spawn(|| {
            let tmp = fixture();
            let readme = tmp.path().join("README.md");
            start.wait();
            for round in 0..ROUNDS {
                std::fs::write(&readme, STALE).unwrap();
                refresh_quietly(tmp.path()).unwrap();
                let written = std::fs::read_to_string(&readme).unwrap();
                assert!(!written.contains("stale"), "round {round}: {written}");
            }
        });
    });
}
