use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};

/// A REGEN block whose committed content is not what its generator produces.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Stale {
    /// The file holding the block, as its generator opened it.
    ///
    /// Which means it carries whatever `--root` was spelled as: `README.md` run from inside
    /// the repository, `../other/README.md` from outside it. [`Unclaimed::file`] is always
    /// repository-relative, and says why.
    pub file: String,
    /// The generator whose block it is — the `<command>` in `<!-- REGEN: <command> -->`.
    pub generator: String,
}

/// A REGEN block whose command names no generator this binary has.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Unclaimed {
    /// Repository-relative path of the file holding the block.
    ///
    /// Always relative, which [`Stale::file`] is not. That one is the path its generator was
    /// handed; this one comes from `git ls-files --full-name`, which answers about the
    /// repository rather than about the directory the command was run from. The envelope's
    /// `root` names what it is relative to.
    pub file: String,
    /// The `<name>` in `<!-- REGEN: yidam <name> -->`, with the `yidam ` stripped.
    pub generator: String,
}

/// The `yidam ` commands in `text` that name no generator in `known`.
///
/// **Nothing else asks this question, and that is the defect.** Every other part of the
/// contract is *pushed*: a generator names a file and a command, [`update_regen`] finds that
/// command's open tag or returns the text unchanged, and [`record`] logs the block when the
/// two disagree. A block whose command no generator carries is never anybody's tag, so it is
/// never found, never recorded, and never written — it keeps its genesis placeholder through
/// every `yidam regen` and every gate. Measured on the reporting fixture at `3111beb`: a
/// `<!-- REGEN: yidam statsu -->` block survived `yidam regen` unchanged and
/// `yidam regen --check` printed *"Every REGEN block is current."* So this is the one thing
/// in the contract that has to be *pulled* — read off the document rather than off the list.
///
/// **Only the `yidam ` prefix, because the marker namespace is not yidam's.** The name after
/// `<!-- REGEN:` is whatever program writes the block, and a derived repository's own binary
/// writes its own: `ohio-education-funding` carries fourteen blocks under thirteen distinct
/// `edfund-connect <name>` commands — `repository-overview`, `claim-totals`,
/// `connector-registry` and ten more — none of which is a yidam generator and every one of
/// which is refreshed by a command yidam has never heard of. Judging those would report a
/// working repository as broken, with no remedy yidam could print that would be true.
/// `yidam` answers for its own prefix and for nothing else, which is also why the prefix is
/// load-bearing enough to be worth stating: every `update_file_regen` call site in this crate
/// passes `"yidam <name>"`.
///
/// **Masked first.** A document explaining the marker syntax shows blocks it does not own,
/// and [`crate::markdown::mask_code`] is this repository's one answer to *shown versus said*.
/// [`crate::cmd::lint::checks::malformed_regen_block`] is a `Warn` rather than an `Error`
/// precisely because it does not mask and so cannot tell the two apart; this is a gate, so it
/// masks.
///
/// Measured across the 22 repositories on disk carrying REGEN blocks, 2026-09-27: 235 blocks
/// open with `<!-- REGEN: yidam ` at the start of a line, of which 20 sit inside a code
/// fence and 215 are scanned. The 20 are one document — `yidam/sdks/README.md`,
/// which explains the marker format and is vendored into every derived repository — and it
/// shows `corpus-index`, a real generator, so masking changes no verdict today. It is here
/// for the day somebody documents the syntax with a name that is not.
///
/// The same run says the gate reddens nothing on adoption: **zero** of those 215 blocks names
/// a generator that does not exist.
///
/// [`yidam_core::markers::parse_markers`] and not a reader of its own. A second scanner would
/// be a second answer to *where does a block begin*, which is the argument
/// `malformed_regen_block` already makes one module over.
///
/// **Two ways to be claimed, because since RFC-0043 there are two shapes of command.**
/// `known` holds the generators whose command is their name and nothing else, matched whole.
/// `parameterised` holds the ones whose command carries an argument — `count` — matched as a
/// name followed by a **space** and something. The separator is the whole of the rule: without
/// it `yidam counterexamples` would be claimed by `count`, and `yidam status-quo` by `status`,
/// which is the prefix-versus-equality confusion #1094 removed from `update_regen`.
///
/// A parameterised generator's **bare** name is claimed by neither, deliberately. `count`
/// exists, and no run of it can ever write `<!-- REGEN: yidam count -->`, because that block
/// names no query. Reporting it is this gate's entire purpose; the caller keeps the bare name
/// out of `known` — see `regen::claimable` — so that registering a parameterised generator
/// cannot turn a reported block into a silent one.
pub fn unclaimed_in(text: &str, known: &[&str], parameterised: &[&str]) -> Vec<String> {
    unclaimed_among(block_commands(text, false), known, parameterised)
}

/// [`unclaimed_in`] over commands already read, so a node file's inline-only scan answers the
/// same question as a document's.
pub fn unclaimed_among(
    commands: Vec<String>,
    known: &[&str],
    parameterised: &[&str],
) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for command in commands {
        let Some(name) = command.strip_prefix("yidam ") else {
            continue;
        };
        let claimed = known.contains(&name)
            || parameterised.iter().any(|p| {
                name.strip_prefix(p)
                    .is_some_and(|rest| rest.starts_with(' '))
            });
        // Deduped the way `record` dedupes: two blocks in one file naming the same missing
        // generator are one thing to fix.
        if claimed || found.iter().any(|f| f == name) {
            continue;
        }
        found.push(name.to_string());
    }
    found
}

/// Whether `rel` is a node file: a tracked `*.yml` in a class directory under
/// `.yidam/corpus/`, which is not an ontology (RFC-0058 §2.3).
///
/// The rule [`crate::walk::walk_corpus_instances`] walks by: depth two or more, so
/// `universal.yml` and the `.ont.yml` files beside it are not nodes. A node's `description` is
/// markdown, so a figure quoted there can be a block like one in a document. Only its inline
/// blocks are read — see [`block_commands`].
pub fn is_node_file(rel: &str) -> bool {
    rel.strip_prefix(".yidam/corpus/")
        .is_some_and(|inner| inner.contains('/'))
        && rel.ends_with(".yml")
        && !rel.ends_with(".ont.yml")
}

/// Whether REGEN blocks are read in the tracked file `rel`: markdown, and node files.
///
/// One predicate for the readers RFC-0058 §2.3 widens together — `count`, `signal` and
/// `unclaimed` — so none of them sees a block another misses.
pub fn reads_regen(rel: &str) -> bool {
    rel.ends_with(".md") || is_node_file(rel)
}

/// The command of every REGEN block in `text`, in document order, masked first.
///
/// `inline_only` is a node file's rule. A block there has its open tag, body and close tag on
/// one line, because a line-shaped block in a YAML scalar would be a second document inside it,
/// and nobody has written one. A block form that does appear is left alone, as text.
pub fn block_commands(text: &str, inline_only: bool) -> Vec<String> {
    if inline_only {
        return yidam_core::markers::scan_markers(&node_prose_mask(text))
            .regen
            .into_iter()
            .filter(|span| span.inline)
            .map(|span| span.command)
            .collect();
    }
    let masked = crate::markdown::mask_code(text);
    yidam_core::markers::parse_markers(&masked)
        .into_iter()
        .filter_map(|marker| match marker {
            yidam_core::markers::Marker::Regen { command, .. } => Some(command),
            yidam_core::markers::Marker::Template { .. } => None,
        })
        .collect()
}

/// Node prose with every inline REGEN block's tags removed and its body kept (RFC-0058 §2.5).
///
/// A rendered node hides an HTML comment, so a reader sees `0.75 s`. Every reader that takes
/// node prose as *text* — `embed`, the exports, `lint`'s prose checks, `serve` — would otherwise
/// see `<!-- REGEN: yidam signal … -->0.75<!-- /REGEN --> s`, and read the command's words as
/// the node's argument. So this is applied where a node is loaded, and a new reader gets it
/// without asking.
///
/// Masked first, so a block a node only *shows* in a code span is left as written. A block with
/// no close tag is not one the scan returns, so it is left as it is, for
/// `malformed-regen-block` to report. Lines are preserved, because an inline block holds no
/// newline.
pub fn strip_markers(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains("<!-- REGEN:") {
        return std::borrow::Cow::Borrowed(text);
    }
    let spans = inline_spans(text);
    if spans.is_empty() {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for span in spans {
        out.push_str(&text[cursor..span.open]);
        out.push_str(&text[span.body..span.close]);
        cursor = span.close + CLOSE.len();
    }
    out.push_str(&text[cursor..]);
    std::borrow::Cow::Owned(out)
}

/// `text`, the content of `rel`, with every REGEN block emptied: what a refresh does not write.
///
/// The tags stay, so a block added, removed or renamed is a difference. It is somebody's: `regen`
/// writes only between tags that are there.
pub(crate) fn outside_blocks(rel: &str, text: &str) -> String {
    let spans = if is_node_file(rel) {
        inline_spans(text)
    } else {
        yidam_core::markers::scan_markers(text).regen
    };
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for span in spans {
        out.push_str(&text[cursor..span.body]);
        cursor = span.close;
    }
    out.push_str(&text[cursor..]);
    out
}

const CLOSE: &str = "<!-- /REGEN -->";

/// What a node file's block readers scan: code masked, and the finding records with it.
///
/// A record's `detail` may quote a block the node holds, or a reader's words may hold one
/// (#2360). It is not a block the node wrote: stripping its tags would change the words a
/// record carries, and `regen` would write a value into them. Offsets are the file's.
fn node_prose_mask(text: &str) -> String {
    crate::markdown::mask_code(&crate::findings::mask(text))
}

/// The inline REGEN blocks a node file holds: masked first, so a block shown in a code span is
/// not one, and closed, so an unclosed one is left for `malformed-regen-block`.
///
/// `yidam_core`'s since #2378, which is where [`update_inline_regen`] writes from too.
fn inline_spans(text: &str) -> Vec<yidam_core::markers::RegenSpan> {
    yidam_core::markers::node_regen_spans(text)
}

/// Whether `path`, as a generator was handed it, is a node file — [`is_node_file`] over the
/// part from the last `.yidam/corpus/` on.
fn is_node_path(path: &Path) -> bool {
    let path = path.to_string_lossy();
    path.rmatch_indices(".yidam/corpus/")
        .find(|(at, _)| *at == 0 || path[..*at].ends_with('/'))
        .is_some_and(|(at, _)| is_node_file(&path[at..]))
}

/// [`update_regen`] over the blocks a node file's readers read, and no others.
///
/// `update_regen` scans the raw text and rewrites every block with the command, in any form.
/// In a node file that would reach a block shown in a code span, a block quoted in a finding
/// record, and a line-shaped block whose multi-line body ends the YAML scalar it sits in — the
/// ones that [`block_commands`] and [`strip_markers`] deliberately leave as text. So here:
/// inline blocks only, masked first, and a value of more than one line writes nothing.
///
/// `yidam_core::markers::update_node_regen` since #2378, so an SDK caller writing a node file
/// writes exactly what this tool does.
pub fn update_inline_regen(text: &str, command: &str, new_content: &str) -> String {
    yidam_core::markers::update_node_regen(text, command, new_content)
}

/// Check mode, and what it found.
///
/// A process-global rather than a parameter, and that is a deliberate trade. Every
/// generator is a `fn() -> Result<()>` invoked from one list; threading a mode through ten
/// of them would put an argument on ten public commands so that one of them could be asked
/// a different question. `update_file_regen` is the single write point in this crate, and
/// the flag is read there and nowhere else.
///
/// `None` is the normal mode: write. `Some(_)` is check mode: record and write nothing.
static CHECK: Mutex<Option<Vec<Stale>>> = Mutex::new(None);

/// Enter check mode until the returned guard is ended or dropped.
pub fn begin_check() -> CheckMode {
    CheckMode::enter(&CHECK)
}

/// Check mode, held. [`CheckMode::end`] says what the generators found; dropping it without
/// that — an `Err` propagated, or a panic unwinding — leaves check mode all the same, so the
/// next caller does not inherit a write path that records instead of writes (#1644).
#[must_use = "check mode ends when this is dropped"]
pub struct CheckMode(&'static Mutex<Option<Vec<Stale>>>);

impl CheckMode {
    #[expect(
        clippy::expect_used,
        reason = "the lock is held only to set, take or read an `Option`, so it is poisoned only if a holder already panicked; this returns a guard, not a `Result`"
    )]
    fn enter(cell: &'static Mutex<Option<Vec<Stale>>>) -> Self {
        *cell.lock().expect("regen check lock") = Some(Vec::new());
        Self(cell)
    }

    /// Leave check mode, with what the generators found.
    #[expect(
        clippy::expect_used,
        reason = "the lock is held only to set, take or read an `Option`, so it is poisoned only if a holder already panicked; the callers take `Vec<Stale>` and have no error to report"
    )]
    pub fn end(self) -> Vec<Stale> {
        self.0
            .lock()
            .expect("regen check lock")
            .take()
            .unwrap_or_default()
    }
}

impl Drop for CheckMode {
    fn drop(&mut self) {
        // Not `expect`: this runs while unwinding, where a second panic aborts the process,
        // and a lock poisoned by the first panic still holds a value to clear.
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Whether a generator should print its content.
///
/// In check mode it must not: the generators print their block to stdout, and thirty lines
/// of corpus index in front of a JSON report is not a JSON report.
#[expect(
    clippy::expect_used,
    reason = "the lock is held only to set, take or read an `Option`, so it is poisoned only if a holder already panicked; every generator calls this and none returns a `Result` for it"
)]
pub fn checking() -> bool {
    CHECK.lock().expect("regen check lock").is_some()
}

/// Write mode with nothing said: the generators write their blocks and print neither the
/// content nor the *updated* line.
///
/// For a command that refreshes the blocks on the way to its own report — `phase settle`
/// (#1066) — whose `--format json` has to stay one JSON document. Same trade as [`CHECK`]
/// and for the same reason: the alternative is a parameter on every generator so that one
/// caller can ask them to be quiet.
static QUIET: AtomicBool = AtomicBool::new(false);

/// Run the generators silently until the returned guard is dropped.
pub fn begin_quiet() -> QuietMode {
    QuietMode::enter(&QUIET)
}

/// Quiet mode, held. Dropping it restores the mode it replaced, on every exit (#1644).
#[must_use = "quiet mode ends when this is dropped"]
pub struct QuietMode {
    cell: &'static AtomicBool,
    previous: bool,
}

impl QuietMode {
    fn enter(cell: &'static AtomicBool) -> Self {
        let previous = cell.swap(true, Ordering::SeqCst);
        Self { cell, previous }
    }
}

impl Drop for QuietMode {
    fn drop(&mut self) {
        self.cell.store(self.previous, Ordering::SeqCst);
    }
}

fn quiet() -> bool {
    QUIET.load(Ordering::SeqCst)
}

/// Read mode: a generator run as the command a person typed (#2445).
///
/// `yidam status` is how a person looks at a repository, and looking does not write. Every
/// generator was also its own writer until #2445, so thirteen report commands rewrote a
/// README block wherever they were run. Now each one's own entry point runs it inside this
/// mode: it prints its report as before, [`update_file_regen`] writes nothing, and a block
/// the run would have changed is named once on stderr with the `yidam regen` that refreshes
/// it. `yidam regen` calls the same generators outside this mode, which is what makes it the
/// one writer.
///
/// Entered at the direct entry points rather than made the default, so the direction of a
/// mistake is the visible one: a command that forgets to enter it still writes, which the
/// suite's `report_commands_read` gate catches, where a writer that forgot to *leave* a
/// read-by-default mode would stop writing and say nothing.
///
/// The same shape as [`CHECK`], and kept apart from it because the two differ on stdout:
/// check mode suppresses the report, read mode is the report.
static READ: Mutex<Option<Vec<Stale>>> = Mutex::new(None);

/// Run `f` as a report command: print, write nothing, and name on stderr every block the run
/// found stale.
pub fn reading<T>(f: impl FnOnce() -> T) -> T {
    let read = CheckMode::enter(&READ);
    let out = f();
    for line in read_notes(&read.end()) {
        crate::stderr::log_line!("{line}");
    }
    out
}

/// The stderr lines for the blocks a read found stale, one per block.
///
/// The remedy names the generator's first word: a `count` block's command is
/// `count <query>`, and `yidam regen count` is what refreshes it.
fn read_notes(stale: &[Stale]) -> Vec<String> {
    stale
        .iter()
        .map(|s| {
            let name = s.generator.split_whitespace().next().unwrap_or_default();
            format!(
                "{}'s `{}` block is stale; `yidam regen {name}` refreshes it.",
                s.file, s.generator
            )
        })
        .collect()
}

#[expect(
    clippy::expect_used,
    reason = "the lock is held only to set, take or read an `Option`, so it is poisoned only if a holder already panicked; `update_file_regen` calls this and has no error to report for it"
)]
fn reading_now() -> bool {
    READ.lock().expect("regen read lock").is_some()
}

/// Which commit will carry the blocks being generated (RFC-0054 §2.4).
///
/// Only the practice generator asks. Its population is history, and the commit that holds a
/// block must never be counted in it, or no block could ever be current in its own commit.
/// So the block in a carrier `C` reads `C`'s strict ancestors, and a generator has to know
/// which commit `C` is before it can read them.
///
/// It also decides what a block is held to (#3111). A writer's block is the one it would
/// write. [`Carrier::Checked`] holds the committed block to the commits it names, and does not
/// ask for a newer one: see `cmd/practice.rs`, "What the block reads through".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carrier {
    /// The commit about to be made, whose parent is `HEAD`: plain `regen`, `--commit`,
    /// `phase settle` and the fold `yidam run` makes. The population is `HEAD` and its
    /// ancestors.
    Next,
    /// `HEAD` itself: `regen --fold`, which amends it. The population is `HEAD^@`.
    Head,
    /// What `--check` and `doctor` ask about: `HEAD` when a block's file is unchanged since
    /// `HEAD`, and the next commit when it holds an uncommitted refresh. A refreshed and not
    /// yet committed block is current for the commit that will carry it, not for the one it
    /// replaces.
    Checked,
}

/// The carrier, as a process-global for the reason [`CHECK`] gives. [`Carrier::Next`] when
/// nothing set it.
static CARRIER: AtomicU8 = AtomicU8::new(0);

fn carrier_code(c: Carrier) -> u8 {
    match c {
        Carrier::Next => 0,
        Carrier::Head => 1,
        Carrier::Checked => 2,
    }
}

/// Run `f` with the generators told which commit carries their blocks, then restore the
/// previous carrier — on an error or a panic as well, so the next caller does not inherit it.
pub fn with_carrier<T>(c: Carrier, f: impl FnOnce() -> T) -> T {
    with_carrier_in(&CARRIER, c, f)
}

fn with_carrier_in<T>(cell: &'static AtomicU8, c: Carrier, f: impl FnOnce() -> T) -> T {
    let _restore = RestoreCarrier {
        cell,
        previous: cell.swap(carrier_code(c), Ordering::SeqCst),
    };
    f()
}

/// Puts the carrier back when [`with_carrier`] leaves, by any exit (#1644).
struct RestoreCarrier {
    cell: &'static AtomicU8,
    previous: u8,
}

impl Drop for RestoreCarrier {
    fn drop(&mut self) {
        self.cell.store(self.previous, Ordering::SeqCst);
    }
}

/// The carrier the generators are writing for.
pub fn carrier() -> Carrier {
    match CARRIER.load(Ordering::SeqCst) {
        1 => Carrier::Head,
        2 => Carrier::Checked,
        _ => Carrier::Next,
    }
}

/// Print a generator's rendered block, unless we are only checking — or refreshing quietly.
///
/// Every generator calls this instead of `println!` for exactly one reason: `--check` has to
/// be able to emit a report on the same stream.
pub fn emit(content: &str) {
    if printing() {
        println!("{content}");
    }
}

/// Whether [`emit`] prints, for a generator whose printed line holds what its block does not.
pub(crate) fn printing() -> bool {
    !checking() && !quiet()
}

fn record(cell: &Mutex<Option<Vec<Stale>>>, path: &Path, command: &str) {
    #[expect(
        clippy::expect_used,
        reason = "the lock is held only to set, take or read an `Option`, so it is poisoned only if a holder already panicked; `record` runs inside generators that return `()`"
    )]
    let mut guard = cell.lock().expect("regen check lock");
    let Some(found) = guard.as_mut() else { return };
    let file = repo_relative(path);
    let generator = command
        .strip_prefix("yidam ")
        .unwrap_or(command)
        .to_string();
    let stale = Stale { file, generator };
    if !found.contains(&stale) {
        found.push(stale);
    }
}

/// `path` canonicalized, or its nearest existing ancestor canonicalized with the rest put back.
///
/// A native skill entry is stale before it exists and after its folder is gone, and a path that
/// was not resolved does not sit under a root that was.
pub(crate) fn canonical(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|a| Some((a.canonicalize().ok()?, path.strip_prefix(a).ok()?)))
        .map_or_else(
            || path.to_path_buf(),
            |(base, rest)| base.components().chain(rest.components()).collect(),
        )
}

/// Best-effort repository-relative path, for a report a person reads.
fn repo_relative(path: &Path) -> String {
    let absolute = canonical(path);
    crate::paths::slash(
        &crate::paths::working_root()
            .ok()
            .and_then(|root| absolute.strip_prefix(&root).ok().map(|p| p.to_path_buf()))
            .unwrap_or(absolute),
    )
}

// The one implementation, and it is not here.
//
// This module carried a fourth copy of `update_regen` — the SDKs have three, kept in step by
// the parity fixtures — and it disagreed with them. Given empty content it wrote a blank line
// between the markers; `yidam_core`'s collapses it, which is what
// `parity/fixtures/update_regen/empty-new-content.toml` requires of all three and what
// `graph.dfy`'s `ClearingASectionLeavesNoBlankLine` proves of the model.
//
// Nothing compared them. The parity surface grades the three SDKs against each other, and
// this copy is not an SDK, so it sat outside the comparison whose entire purpose is that
// there are exactly three answers. Its three unit tests never passed an empty string.
//
// The CLI already depends on `yidam-core` for `ontology`, `git` and `corpus`. This removes an
// implementation rather than adding a dependency.
pub use yidam_core::markers::update_regen;

pub fn update_file_regen(path: &Path, command: &str, new_content: &str) -> Result<()> {
    if !path.exists() || crate::staged::leads_out(path) {
        return Ok(());
    }
    let original =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let node = is_node_path(path);
    let updated = crate::conflict::respecting(path, &original, |text| {
        if node {
            update_inline_regen(text, command, new_content)
        } else {
            update_regen(text, command, new_content)
        }
    });
    // A checkout can hold `\r\n` where the commit holds `\n`, by `core.autocrlf` or an `eol`
    // attribute, and a generator writes `\n`. That is no difference, as in `write_generated`: git
    // stores the same content for both (#2919).
    let stored = |text: &str| text.replace("\r\n", "\n");
    if updated == original || stored(&updated) == stored(&original) {
        return Ok(());
    }
    // A node file is YAML before it is prose. A body that would leave a parsed node unparsed is
    // refused at the one write point, so no generator can land one (RFC-0058 §2.3).
    if node
        && yidam_core::yaml::from_str::<yidam_core::yaml::Value>(&original).is_ok()
        && yidam_core::yaml::from_str::<yidam_core::yaml::Value>(&updated).is_err()
    {
        anyhow::bail!(
            "writing `{new_content}` into {} would leave it unreadable as YAML",
            path.display()
        );
    }
    if only_recorded(path, command) {
        return Ok(());
    }
    std::fs::write(path, &updated).with_context(|| format!("writing {}", path.display()))?;
    if !quiet() {
        println!("  updated {}", path.display());
    }
    Ok(())
}

/// Whether this run only says what is stale. Records `path` as stale when so.
///
/// Every write goes past this, which is what makes `--check` a flag rather than a second
/// implementation of the same generators.
fn only_recorded(path: &Path, command: &str) -> bool {
    if checking() {
        record(&CHECK, path, command);
        return true;
    }
    // A report command, run as itself: it says the block is stale and leaves it (#2445).
    if reading_now() {
        record(&READ, path, command);
        return true;
    }
    false
}

/// Make `path` hold exactly `content`, or be absent for `None`, under the same modes as
/// [`update_file_regen`]. For a file a generator owns whole (#2562); the caller has already
/// decided that it does. A folder left empty by a removal goes with the file.
pub fn write_generated(path: &Path, command: &str, content: Option<&str>) -> Result<()> {
    let now = match std::fs::read_to_string(path) {
        Ok(text) => Some(text.replace("\r\n", "\n")),
        Err(_) if !path.exists() => None,
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    if now.as_deref() == content || crate::staged::leads_out(path) || only_recorded(path, command) {
        return Ok(());
    }
    let folder = path.parent().unwrap_or(path);
    if let Some(content) = content {
        std::fs::create_dir_all(folder)
            .with_context(|| format!("creating {}", folder.display()))?;
        std::fs::write(path, content).with_context(|| format!("writing {}", path.display()))?;
    } else {
        std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
        // Refused where the owner keeps something else in it, which is the point.
        let _ = std::fs::remove_dir(folder);
    }
    if !quiet() {
        let did = if content.is_some() {
            "updated"
        } else {
            "removed"
        };
        println!("  {did} {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The guards are tried on statics of the tests' own, not on `CHECK`, `QUIET` and `CARRIER`.
    // Those are read by every generator, and generators run in other tests of this binary on
    // other threads: setting the real ones here, however briefly, could turn a write in one of
    // them into a record (#1644).

    #[test]
    fn a_panic_inside_with_carrier_restores_the_carrier() {
        static CELL: AtomicU8 = AtomicU8::new(0);
        let out = std::panic::catch_unwind(|| {
            with_carrier_in(&CELL, Carrier::Head, || {
                assert_eq!(CELL.load(Ordering::SeqCst), carrier_code(Carrier::Head));
                panic!("a generator panics");
            })
        });
        assert!(out.is_err());
        assert_eq!(CELL.load(Ordering::SeqCst), carrier_code(Carrier::Next));
        assert_eq!(with_carrier_in(&CELL, Carrier::Checked, || 7), 7);
        assert_eq!(CELL.load(Ordering::SeqCst), carrier_code(Carrier::Next));
    }

    #[test]
    fn a_panic_in_check_mode_leaves_check_mode() {
        static CELL: Mutex<Option<Vec<Stale>>> = Mutex::new(None);
        let out = std::panic::catch_unwind(|| {
            let _check = CheckMode::enter(&CELL);
            assert!(CELL.lock().expect("lock").is_some());
            panic!("a generator panics");
        });
        assert!(out.is_err());
        assert!(CELL.lock().expect("lock").is_none());
        let check = CheckMode::enter(&CELL);
        assert_eq!(check.end(), Vec::new());
        assert!(CELL.lock().expect("lock").is_none());
    }

    #[test]
    fn a_poisoned_check_lock_is_still_cleared() {
        static CELL: Mutex<Option<Vec<Stale>>> = Mutex::new(None);
        let out = std::panic::catch_unwind(|| {
            let _check = CheckMode::enter(&CELL);
            let _held = CELL.lock();
            panic!("a panic with the lock held");
        });
        assert!(out.is_err());
        assert!(CELL.is_poisoned());
        let left = CELL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert!(left.is_none());
    }

    #[test]
    fn a_read_note_names_the_regen_that_refreshes_it() {
        let notes = read_notes(&[
            Stale {
                file: "README.md".into(),
                generator: "status".into(),
            },
            Stale {
                file: "docs/x.md".into(),
                generator: "count nodes where kind = question".into(),
            },
        ]);
        assert_eq!(
            notes,
            [
                "README.md's `status` block is stale; `yidam regen status` refreshes it.",
                "docs/x.md's `count nodes where kind = question` block is stale; \
                 `yidam regen count` refreshes it.",
            ]
        );
    }

    #[test]
    fn a_panic_while_quiet_restores_the_previous_mode() {
        static CELL: AtomicBool = AtomicBool::new(false);
        let out = std::panic::catch_unwind(|| {
            let _quiet = QuietMode::enter(&CELL);
            assert!(CELL.load(Ordering::SeqCst));
            panic!("a generator panics");
        });
        assert!(out.is_err());
        assert!(!CELL.load(Ordering::SeqCst));
    }

    #[test]
    fn update_regen_basic() {
        let input = "\
## Status\n\
\n\
<!-- REGEN: yidam status\n\
Fields: node count, open questions.\n\
-->\n\
_Run `yidam status` to populate._\n\
<!-- /REGEN -->\n";
        let expected = "\
## Status\n\
\n\
<!-- REGEN: yidam status\n\
Fields: node count, open questions.\n\
-->\n\
**12 nodes** · 3 open · index fresh\n\
<!-- /REGEN -->\n";
        assert_eq!(
            update_regen(input, "yidam status", "**12 nodes** · 3 open · index fresh"),
            expected
        );
    }

    #[test]
    fn missing_marker_is_noop() {
        let input = "# No REGEN here\n";
        assert_eq!(update_regen(input, "yidam status", "new content"), input);
    }

    /// Clearing a section leaves the two markers on consecutive lines.
    ///
    /// The case that was never covered here, and the reason a fourth implementation could
    /// disagree with the contract for as long as it existed: the three tests above pass an
    /// empty string to nothing.
    ///
    /// Read out of the parity fixture rather than restated. A fourth copy of the expected
    /// output is exactly what this change removes, and writing one here would put it back a
    /// file over.
    #[test]
    fn clearing_a_section_matches_the_parity_fixture() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../sdks/parity/fixtures/update_regen/empty-new-content.toml");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()));
        // `toml::from_str`, not `raw.parse()`. toml 1.1 repointed `FromStr for Value` at
        // its *value* parser (`ValueDeserializer::parse`) — 0.8's went to `from_str`, the
        // document parser — so `.parse()` on a whole fixture now fails at the first key.
        // `FromStr for Table` is still the document parser, which is why the one other
        // `.parse()` in this repository (`task_layer.rs`) was unaffected.
        let fx: toml::Value = toml::from_str(&raw).expect("the fixture parses as TOML");

        let new_content = fx["input"]["new_content"].as_str().expect("new_content");
        assert!(
            new_content.is_empty(),
            "this test is about the empty case; the fixture now passes {new_content:?}"
        );
        assert_eq!(
            update_regen(
                fx["input"]["content"].as_str().expect("content"),
                fx["input"]["command"].as_str().expect("command"),
                new_content,
            ),
            fx["expected"]["content"]
                .as_str()
                .expect("expected.content"),
            "the CLI writes a different document than the three SDKs are held to"
        );
    }

    /// The generator names this crate ships, as the scanner's callers pass them.
    const KNOWN: &[&str] = &["status", "corpus-index", "vault-status"];

    /// The generators whose command carries an argument, as `regen::claimable` splits them.
    ///
    /// `count` is in this list and **not** in [`KNOWN`], which is the partition the caller
    /// makes and the reason `a_parameterised_generator_needs_its_argument` has an arm for the
    /// bare name.
    const PARAMETERISED: &[&str] = &["count"];

    fn block(command: &str) -> String {
        format!("<!-- REGEN: {command}\n-->\n_placeholder_\n<!-- /REGEN -->\n")
    }

    /// A name outside the list is reported; a name inside it is not.
    ///
    /// Both arms, because a scanner that has stopped matching REGEN open tags at all passes
    /// the second one on its own.
    #[test]
    fn a_name_no_generator_carries_is_reported() {
        assert_eq!(
            unclaimed_in(&block("yidam statsu"), KNOWN, PARAMETERISED),
            ["statsu"]
        );
        assert!(unclaimed_in(&block("yidam status"), KNOWN, PARAMETERISED).is_empty());
    }

    /// `update_regen` matches its open tag by **prefix**, so a name that merely extends a
    /// real one is the worse half of this defect: `yidam status-quo` sitting above the real
    /// block is found by `status`'s own write and filled with `status`'s content. Either way
    /// nobody declared it.
    #[test]
    fn a_name_that_extends_a_real_one_is_not_that_generator() {
        assert_eq!(
            unclaimed_in(&block("yidam status-quo"), KNOWN, PARAMETERISED),
            ["status-quo"]
        );
    }

    /// Another program's blocks are not yidam's to judge.
    ///
    /// `ohio-education-funding` writes twelve of these with its own binary. Reporting them
    /// would call a working repository broken, and no remedy yidam could print would be true.
    #[test]
    fn a_block_belonging_to_another_program_is_left_alone() {
        assert!(
            unclaimed_in(&block("edfund-connect claim-totals"), KNOWN, PARAMETERISED).is_empty()
        );
        assert!(unclaimed_in(&block("edfund-connect status"), KNOWN, PARAMETERISED).is_empty());
    }

    /// A block a document *shows* is not a block the repository *has*.
    #[test]
    fn a_shown_block_is_not_a_said_one() {
        let fenced = format!(
            "Like so:\n\n```markdown\n{}```\n",
            block("yidam demo-index")
        );
        assert!(
            unclaimed_in(&fenced, KNOWN, PARAMETERISED).is_empty(),
            "{fenced}"
        );

        let spanned = "The `<!-- REGEN: yidam demo-index -->` marker is filled by nothing.\n";
        assert!(unclaimed_in(spanned, KNOWN, PARAMETERISED).is_empty());
    }

    /// One thing to fix is reported once, and two are reported twice.
    ///
    /// The second half is the one that matters: a dedupe keyed on the file rather than the
    /// name would collapse two different mistakes into one line.
    #[test]
    fn repeats_collapse_and_distinct_names_do_not() {
        let text = block("yidam statsu") + &block("yidam statsu") + &block("yidam corpus-idx");
        assert_eq!(
            unclaimed_in(&text, KNOWN, PARAMETERISED),
            ["statsu", "corpus-idx"]
        );
    }

    /// A malformed block is still a block nothing writes.
    ///
    /// `malformed-regen-block` reports the damage; the name is this scanner's business, and
    /// a block that is both damaged and misnamed must not fall between them.
    #[test]
    fn a_malformed_block_is_still_scanned_for_its_name() {
        let no_close = "<!-- REGEN: yidam statsu\n-->\n_placeholder_\n";
        assert_eq!(unclaimed_in(no_close, KNOWN, PARAMETERISED), ["statsu"]);
    }

    /// A parameterised generator claims its name **with** an argument and not without one.
    ///
    /// Four arms, and each is a different way for the rule to be wrong. Matching the bare
    /// name would silence a block no run can ever write. Not matching the argument form would
    /// report every `count` block in the corpus. Matching without the separator would give
    /// `count` a block that says `counterexamples`. And an argument form whose *name* is not
    /// parameterised is still nobody's.
    #[test]
    fn a_parameterised_generator_needs_its_argument() {
        // No query: a real generator, and no run of it writes this block.
        assert_eq!(
            unclaimed_in(&block("yidam count"), KNOWN, PARAMETERISED),
            ["count"]
        );
        // A query: claimed.
        assert!(unclaimed_in(&block("yidam count district"), KNOWN, PARAMETERISED).is_empty());
        assert!(unclaimed_in(
            &block("yidam count district[party=R] -has-> person"),
            KNOWN,
            PARAMETERISED
        )
        .is_empty());
        // The separator is the rule: no space, no claim.
        assert_eq!(
            unclaimed_in(&block("yidam counterexamples"), KNOWN, PARAMETERISED),
            ["counterexamples"]
        );
        // An argument on a name that takes none is still unclaimed, under its whole command.
        assert_eq!(
            unclaimed_in(&block("yidam status please"), KNOWN, PARAMETERISED),
            ["status please"]
        );
    }

    /// An empty `parameterised` changes nothing.
    ///
    /// The regression arm for every caller that has no parameterised generator — and the one
    /// that fails if the prefix test is ever written so that an empty prefix matches, which
    /// would claim every block in every document.
    #[test]
    fn no_parameterised_generators_is_the_old_behaviour() {
        assert_eq!(unclaimed_in(&block("yidam count"), KNOWN, &[]), ["count"]);
        assert_eq!(
            unclaimed_in(&block("yidam count district"), KNOWN, &[]),
            ["count district"]
        );
        assert!(unclaimed_in(&block("yidam status"), KNOWN, &[]).is_empty());
    }

    #[test]
    fn idempotent() {
        let input = "<!-- REGEN: yidam status\n-->\ncontent\n<!-- /REGEN -->\n";
        let once = update_regen(input, "yidam status", "content");
        let twice = update_regen(&once, "yidam status", "content");
        assert_eq!(once, twice);
    }

    #[test]
    fn line_endings_alone_rewrite_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("README.md");
        let text = "a\r\n<!-- REGEN: yidam status -->\r\none\r\ntwo\r\n<!-- /REGEN -->\r\n";
        std::fs::write(&path, text).unwrap();
        update_file_regen(&path, "yidam status", "one\ntwo").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        update_file_regen(&path, "yidam status", "one\nthree").unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("three"));
    }

    #[test]
    fn strip_markers_keeps_an_inline_body_and_leaves_what_is_not_a_block() {
        let text = "a <!-- REGEN: yidam signal x -->0.75<!-- /REGEN --> b\n";
        assert_eq!(strip_markers(text), "a 0.75 b\n");
        let two = "<!-- REGEN: yidam signal x -->1<!-- /REGEN -->, <!-- REGEN: yidam count c -->2<!-- /REGEN -->\n";
        assert_eq!(strip_markers(two), "1, 2\n");
        let shown = "See `<!-- REGEN: yidam signal x -->1<!-- /REGEN -->`.\n";
        assert_eq!(strip_markers(shown), shown);
        let unclosed = "a <!-- REGEN: yidam signal x -->1 b\n";
        assert_eq!(strip_markers(unclosed), unclosed);
        assert!(matches!(
            strip_markers("plain\n"),
            std::borrow::Cow::Borrowed(_)
        ));
    }

    #[test]
    fn a_node_file_is_a_corpus_instance_and_nothing_else() {
        assert!(is_node_file(".yidam/corpus/gage/x.yml"));
        assert!(!is_node_file(".yidam/corpus/gage.ont.yml"));
        assert!(!is_node_file(".yidam/corpus/universal.yml"));
        assert!(!is_node_file(".yidam/computed/x.yml"));
        assert!(reads_regen("README.md") && reads_regen(".yidam/corpus/gage/x.yml"));
        assert!(!reads_regen("mise.toml"));
        assert!(is_node_path(Path::new("/r/.yidam/corpus/gage/x.yml")));
        assert!(is_node_path(Path::new(".yidam/corpus/gage/x.yml")));
        assert!(!is_node_path(Path::new("/r/.yidam/corpus/gage.ont.yml")));
        assert!(!is_node_path(Path::new("/r/a.yidam/corpus/gage/x.yml")));
        assert!(!is_node_path(Path::new("/r/README.md")));
    }

    /// A node file's write reaches the inline blocks its readers read: not a line-shaped
    /// block, whose body would end the YAML scalar, and not one shown in a code span.
    #[test]
    fn a_node_write_reaches_inline_blocks_only() {
        let text = "description: |\n  \
                    Up to <!-- REGEN: yidam signal a -->1<!-- /REGEN --> s.\n  \
                    Shown `<!-- REGEN: yidam signal a -->1<!-- /REGEN -->`.\n  \
                    <!-- REGEN: yidam signal a -->\n  1\n  <!-- /REGEN -->\n";
        let updated = update_inline_regen(text, "yidam signal a", "2");
        assert_eq!(
            updated,
            text.replacen("-->1<!-- /REGEN --> s.", "-->2<!-- /REGEN --> s.", 1)
        );
        assert_eq!(update_inline_regen(text, "yidam signal a", "x\ny"), text);
        assert_eq!(update_inline_regen(text, "yidam signal b", "2"), text);
    }
}

/// `regen` twice is `regen` once (#2544), over documents and values nobody wrote by hand.
#[cfg(test)]
mod properties {
    use super::*;
    use proptest::prelude::*;

    /// A document built from the pieces a marker scan reads, in any order: whole blocks, halves
    /// of blocks, code spans and fences, and prose.
    fn document() -> impl Strategy<Value = String> {
        let piece = prop_oneof![
            Just("<!-- REGEN: yidam status -->".to_string()),
            Just("<!-- REGEN: yidam other -->".to_string()),
            Just("<!-- REGEN: yidam status".to_string()),
            Just("<!-- /REGEN -->".to_string()),
            Just("-->".to_string()),
            Just("`".to_string()),
            Just("```\n".to_string()),
            Just("\n".to_string()),
            Just("\r\n".to_string()),
            Just("yidam:\n  findings:\n".to_string()),
            "[ a-zé|:#-]{0,8}",
        ];
        proptest::collection::vec(piece, 0..14).prop_map(|p| p.concat())
    }

    /// What a generator writes: text of its own, holding no marker.
    fn value() -> impl Strategy<Value = String> {
        "[ a-zé|:#\n-]{0,20}"
    }

    /// `write` twice leaves what `write` once left, over 2,000 documents and values.
    ///
    /// Through the runner and not `proptest!`: `feature_tests.rs` refuses a `#[test]` inside a
    /// macro, whose attributes it cannot read.
    fn settles(write: impl Fn(&str, &str, &str) -> String) {
        let config = ProptestConfig {
            cases: 2000,
            failure_persistence: None,
            ..Default::default()
        };
        proptest::test_runner::TestRunner::new(config)
            .run(&(document(), value()), |(text, new)| {
                let once = write(&text, "yidam status", &new);
                prop_assert_eq!(&write(&once, "yidam status", &new), &once);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_second_regen_changes_nothing() {
        settles(update_regen);
    }

    #[test]
    fn a_second_regen_of_a_node_file_changes_nothing() {
        settles(update_inline_regen);
    }
}
