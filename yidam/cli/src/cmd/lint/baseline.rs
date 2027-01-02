//! The lint ratchet — which error-severity violations are already known.
//!
//! Checks report; this module decides what is acceptable. It exists because the two
//! obvious alternatives both fail, and fail quietly.
//!
//! A gate that fails on every error wedges a repository shut the moment it inherits debt
//! it cannot pay down today — so people reach for `--warn-only`, which switches off every
//! check at once and stays switched off. A gate run under `continue-on-error` reports
//! success whatever the exit code, so it goes green on every commit and the count it
//! prints is read by nobody.
//!
//! A baseline separates the two questions that single exit code was conflating. *Is the
//! corpus clean?* — no, and it says so, in a file anyone can read. *Did this commit make
//! it less clean?* — that can be gated, because inherited debt is enumerable and new debt
//! is not inherited.
//!
//! # What identifies a violation
//!
//! The pair `(check id, node)`, compared as a multiset so a node tripping the same check
//! twice is not silently reduced to once. [`Entry::detail`] is carried so the file reads
//! as a record rather than a list of identifiers, but it is deliberately **not** compared:
//! detail is prose, and rewording a sentence is not a corpus change.
//!
//! Where a node trips one check more than once, detail does choose *which* entry a finding is
//! paired with, and so whose `since` and `note` are its own. See [`pair`]. It never decides
//! whether a finding is accepted: a reworded one still takes an entry of its node.
//!
//! # Why a stale baseline fails
//!
//! A baselined violation that no longer occurs fails the gate exactly as an introduced one
//! does. Blocking on good news looks perverse for about as long as it takes to notice that
//! a baseline permitted to be wrong drifts, and a baseline that over-lists silently permits
//! re-introduction of whatever it over-lists. The fix is one command, and the failure
//! message names it.
//!
//! # A check nobody asked is carried, not resolved
//!
//! Some checks run only when asked for — `unrecognized-verb` under `--commits`, and the two
//! typed calculator checks only in a build with a typechecker (#1099). A run that did not
//! ask one has no news about its entries, good or bad, so [`diff`] takes the ids the roster
//! holds but this invocation left out and **carries** their entries: neither compared nor
//! reported stale. The same list keeps [`Baseline::blessed`] from dropping them on a
//! blessing, so a baseline written by one build survives being read, and re-written, by
//! the other (#1114).
//!
//! That is distinct from an id the roster no longer has at all. Such an entry describes a
//! question no build asks any more, its entries really are stale, and they still gate.
//! The caller draws the line by passing only ids it knows and did not ask; `diff` never
//! guesses which of the two an unfamiliar id is.
//!
//! # Nor is a finding this machine could not decide
//!
//! `quotation-span-drift` runs everywhere and can decide a quotation only where the document's
//! bytes are in the vault cache. A check says which subjects it left undecided
//! ([`Check::undecided`]), and an entry about one of them is **kept**, by the gate and by a
//! blessing alike (#3354). By the entry and not by the check: beside it, on the same node, a
//! finding that was fixed is still stale and a new one still fails. That takes the entry's words,
//! since a node can hold a quotation that was checked and one that was not. An entry whose words
//! are about neither is stale.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::model::{Check, Subject, Undecided, Violation};

const HEADER: &str = "\
# Known error-severity lint violations — this corpus's inherited debt.
#
# GENERATED. Rewritten by `yidam lint --bless`. A person writes four things here, and each
# is kept: `expire_after`, `expire_record`, each entry's `note`, and the argument block
# below this header's last line. Everything else is generated.
#
# `yidam lint` fails on any error-severity violation NOT listed here, and also when
# something listed here no longer occurs — an exact baseline is the only kind that keeps
# its meaning. Neither failure means the corpus got worse on its own; both mean this file
# and the corpus disagree.
#
# Listing a violation here is not absolution. It records that the corpus was already in
# this state when the ratchet was installed, so that the next one is attributable to the
# commit that introduced it.
#
# `since` is the corpus commit at which an entry was first recorded, and it is CARRIED
# FORWARD by later blessings rather than restamped — otherwise re-blessing would forgive
# the debt again and the clock below would never run out. An entry with no `since`, or with
# one that names a commit this history no longer holds, has no clock: a blessing starts one.
#
# `expire_after` is how many corpus-touching commits an entry may survive before it stops
# forgiving and the violation gates again. Absent means never, which is where a repository
# starts. `expire_record` names the decision record that argues the number, and the record
# states the same `expire_after`: a raise changes the record too, so the argument lands in
# a file somebody reviews rather than in a commit message. A number with no record fails.
#
# `detail` is informational. Violations are identified by check id and node, so rewording
# a message does not make the baseline stale. Where a node has several entries under one
# check, a finding takes the one whose `detail` quotes it, and else the oldest. `note` is a
# person's. It stays with its entry and is never compared.
#
# ── this repository's argument: kept by --bless, written by people ──
";

/// The last line of [`HEADER`]. Every comment line after it and before the first key is the
/// repository's argument, kept verbatim by a bless (RFC-0066 §5.1).
const ARGUMENT_LINE: &str =
    "# ── this repository's argument: kept by --bless, written by people ──";

/// Every [`HEADER`] an earlier release shipped, newest first.
///
/// The first has [`ARGUMENT_LINE`], so a file it wrote is split on that. It is here for a file
/// whose line somebody deleted, or its words would be kept as this repository's. The others are
/// from before the line existed, and the argument is whatever follows the match.
const PREVIOUS_HEADERS: &[&str] = &[
    "\
# Known error-severity lint violations — this corpus's inherited debt.
#
# GENERATED. Rewritten by `yidam lint --bless`. A person writes four things here, and each
# is kept: `expire_after`, `expire_record`, each entry's `note`, and the argument block
# below this header's last line. Everything else is generated.
#
# `yidam lint` fails on any error-severity violation NOT listed here, and also when
# something listed here no longer occurs — an exact baseline is the only kind that keeps
# its meaning. Neither failure means the corpus got worse on its own; both mean this file
# and the corpus disagree.
#
# Listing a violation here is not absolution. It records that the corpus was already in
# this state when the ratchet was installed, so that the next one is attributable to the
# commit that introduced it.
#
# `since` is the corpus commit at which an entry was first recorded, and it is CARRIED
# FORWARD by later blessings rather than restamped — otherwise re-blessing would forgive
# the debt again and the clock below would never run out.
#
# `expire_after` is how many corpus-touching commits an entry may survive before it stops
# forgiving and the violation gates again. Absent means never, which is where a repository
# starts. `expire_record` names the decision record that argues the number, and the record
# states the same `expire_after`: a raise changes the record too, so the argument lands in
# a file somebody reviews rather than in a commit message.
#
# `detail` is informational. Violations are identified by check id and node, so rewording
# a message does not make the baseline stale. `note` is a person's, matched to its entry by
# check and node, and never compared.
#
# ── this repository's argument: kept by --bless, written by people ──
",
    "\
# Known error-severity lint violations — this corpus's inherited debt.
#
# GENERATED. Rewritten by `yidam lint --bless`; do not hand-edit, except for
# `expire_after`, which is this repository's own argument and is preserved.
#
# `yidam lint` fails on any error-severity violation NOT listed here, and also when
# something listed here no longer occurs — an exact baseline is the only kind that keeps
# its meaning. Neither failure means the corpus got worse on its own; both mean this file
# and the corpus disagree.
#
# Listing a violation here is not absolution. It records that the corpus was already in
# this state when the ratchet was installed, so that the next one is attributable to the
# commit that introduced it.
#
# `since` is the corpus commit at which an entry was first recorded, and it is CARRIED
# FORWARD by later blessings rather than restamped — otherwise re-blessing would forgive
# the debt again and the clock below would never run out.
#
# `expire_after` is how many corpus-touching commits an entry may survive before it stops
# forgiving and the violation gates again. Absent means never, which is where a repository
# starts. Raising it is the supported way to argue for more time — and the argument is then
# in the repository, in a diff somebody reviews, rather than in a build nobody can see.
#
# `detail` is informational. Violations are identified by check id and node, so rewording
# a message does not make the baseline stale.
",
    "\
# Known error-severity lint violations — this corpus's inherited debt.
#
# GENERATED. Rewritten wholesale by `yidam lint --bless`; do not hand-edit.
#
# `yidam lint` fails on any error-severity violation NOT listed here, and also when
# something listed here no longer occurs — an exact baseline is the only kind that keeps
# its meaning. Neither failure means the corpus got worse on its own; both mean this file
# and the corpus disagree.
#
# Listing a violation here is not absolution. It records that the corpus was already in
# this state when the ratchet was installed, so that the next one is attributable to the
# commit that introduced it.
#
# `detail` is informational. Violations are identified by check id and node, so rewording
# a message does not make the baseline stale.
",
];

/// One accepted violation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub node: String,
    /// The message the check emitted when this baseline was written. Carried so the file
    /// explains itself. Never part of an entry's identity; [`pair`] says what it does choose.
    #[serde(default)]
    pub detail: String,
    /// The corpus commit at which this entry was **first** recorded.
    ///
    /// Carried forward by every later blessing rather than restamped, which is the whole
    /// of what makes the clock mean anything: if `--bless` reset it, the expiry below
    /// would be cleared by the same command that is supposed to be constrained by it, and
    /// the baseline would be a permanent exemption wearing a deadline.
    ///
    /// Absent on an entry written before this field existed, and on a hand-written one. Such an
    /// entry has no clock and does not expire, and nor does one whose commit is gone from the
    /// history ([`lost_clocks`]). The next blessing starts its clock. That forgives nothing a
    /// clock was holding it to, and an entry left without one would never be owed (#2891, #3270).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// A person's words about this entry. They stay with it, and [`pair`] says which finding
    /// takes it at the next blessing. Nothing compares them (RFC-0066 §5.1).
    ///
    /// A field rather than a YAML comment because a comment inside the mapping does not
    /// survive a parse and a re-serialize, and a bless is exactly that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The committed set of violations the gate accepts, keyed by check id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Baseline {
    /// Corpus-touching commits an entry may survive before it stops forgiving.
    ///
    /// **Declared here rather than in the binary**, and for the same reason the residence
    /// threshold is declared in `.yidam/config.toml`: how long is too long is a judgement
    /// about this corpus, and a number compiled in would be one repository's answer
    /// arriving as a build failure in every other. It sits in *this* file rather than in
    /// the config because what it governs is this file — how long its entries stand.
    ///
    /// `None` — the default, and the state of every baseline until somebody argues about
    /// a number — means entries never expire. That is the ratchet as it has always
    /// behaved, and adopting the clock is opt-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire_after: Option<usize>,
    /// The decision record that argues [`Self::expire_after`], by id (RFC-0066 §5.2).
    ///
    /// The record states the same number, so a raise made in this file alone disagrees
    /// with the record and fails: the argument has to land in a file somebody reviews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire_record: Option<String>,
    #[serde(default)]
    pub violations: BTreeMap<String, Vec<Entry>>,
    /// The comment lines below the generated header and above the first key, verbatim.
    ///
    /// This repository's argument about its debt. Not a YAML value, so it is split off the
    /// text on [`Self::load`] and written back between the header and the body.
    #[serde(skip)]
    pub argument: String,
    /// The lines of [`Self::argument`] kept from a leading block that matched no header any
    /// release wrote. A bless lists them once, so a person can check that what it kept is
    /// theirs; after that the file carries [`ARGUMENT_LINE`] and nothing is unmatched.
    #[serde(skip)]
    pub kept_unmatched: Vec<String>,
    /// How many entries that already stood were given a clock by [`Self::blessed`], for having
    /// none this history can read.
    #[serde(skip)]
    pub clocks_started: usize,
}

/// The leading comment block of a baseline, split into the repository's argument and the
/// lines of it that no known header accounted for.
///
/// Three cases, in order (RFC-0066 §5.1):
///
/// - the block holds [`ARGUMENT_LINE`]: the argument is everything after it;
/// - the block starts with a header a release wrote ([`PREVIOUS_HEADERS`]): the argument is
///   everything after that prefix;
/// - neither: every leading comment line is kept, less any line that matches a line of a
///   known header, so a bless never deletes a person's words and never carries a lightly
///   edited old header forward as one. A blank or bare `#` line between two kept lines is
///   kept too, one per run, so the argument's paragraphs stay paragraphs.
fn split_argument(text: &str) -> (String, Vec<String>) {
    let lead_len: usize = text
        .split_inclusive('\n')
        .take_while(|l| {
            let t = l.trim();
            t.is_empty() || t.starts_with('#')
        })
        .map(str::len)
        .sum();
    let lead = &text[..lead_len];
    if let Some(at) = lead.find(ARGUMENT_LINE) {
        let rest = &lead[at + ARGUMENT_LINE.len()..];
        let rest = rest.strip_prefix('\n').unwrap_or(rest);
        return (terminated(rest), Vec::new());
    }
    if let Some(h) = PREVIOUS_HEADERS.iter().find(|h| lead.starts_with(**h)) {
        return (terminated(&lead[h.len()..]), Vec::new());
    }
    let known: HashSet<&str> = std::iter::once(HEADER)
        .chain(PREVIOUS_HEADERS.iter().copied())
        .flat_map(str::lines)
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && *l != "#")
        .collect();
    let separator = |l: &str| l.trim().is_empty() || l == "#";
    let mut kept: Vec<String> = vec![];
    let mut argument = String::new();
    // A separator seen since the last kept line, written only once another line is kept.
    let mut pending: Option<&str> = None;
    for l in lead.lines().map(str::trim_end) {
        if separator(l) {
            pending = pending.or(Some(l));
        } else if !known.contains(l) {
            if let (Some(sep), false) = (pending, kept.is_empty()) {
                argument.push_str(sep);
                argument.push('\n');
            }
            pending = None;
            argument.push_str(l);
            argument.push('\n');
            kept.push(l.to_string());
        }
    }
    (argument, kept)
}

/// `text` ending in a newline, unless it is empty, so the body never starts mid-line.
fn terminated(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

/// [`path`] relative to the root it is joined to, as a report names it.
pub const RELATIVE: &str = ".yidam/lint-baseline.yml";

pub fn path(root: &Path) -> PathBuf {
    root.join(".yidam").join("lint-baseline.yml")
}

/// The format of the baseline this binary reads and writes. No baseline states it, and one that
/// states none is in it: `record_format.rs` says why (#3287).
pub(super) const BASELINE_FORMAT: u32 = 1;

/// Refuse a baseline in a later format, under the release to install where the pin names one.
/// Asked before [`Baseline::parse`], which a later format need not pass.
pub(super) fn refuse_later(root: &Path, text: &str) -> Result<()> {
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    crate::record_format::later_yaml(RELATIVE, text, BASELINE_FORMAT)
        .map_err(|e| crate::newer::explain(e.into(), &pin))
}

/// Refuse to rewrite a baseline whose text holds a key this binary does not know (#3282): the
/// write would drop it. Reading one goes on.
pub(super) fn refuse_unknown_keys(root: &Path, text: &str) -> Result<()> {
    use yidam_core::yaml::Value;
    let held: Value = yidam_core::yaml::from_str(text)?;
    let names = |v: &Value| -> Vec<String> {
        let keys = v.as_mapping().into_iter().flat_map(|m| m.keys());
        keys.filter_map(|k| k.as_str().map(String::from)).collect()
    };
    let mut unknown = crate::record_format::UnknownKeys::new(RELATIVE);
    let mut top = names(&held);
    top.retain(|name| {
        let value = held.get(name.as_str());
        !crate::record_format::says_format(name, &value, BASELINE_FORMAT)
    });
    unknown.note::<Baseline>("", top.iter().map(String::as_str));
    let checks = held.get("violations").and_then(Value::as_mapping);
    for entry in checks
        .into_iter()
        .flat_map(|m| m.values())
        .filter_map(Value::as_sequence)
        .flatten()
    {
        unknown.note::<Entry>("violations.*.", names(entry).iter().map(String::as_str));
    }
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    unknown
        .refuse()
        .map_err(|e| crate::newer::explain(e.into(), &pin))
}

impl Baseline {
    /// Read the baseline, or an empty one if the file is absent.
    ///
    /// Absent is not an error: a repository that has never blessed anything has no
    /// inherited debt, and every error-severity violation is therefore new.
    pub fn load(root: &Path) -> Result<Self> {
        let p = path(root);
        if !p.exists() {
            return Ok(Self::default());
        }
        let text =
            std::fs::read_to_string(&p).with_context(|| format!("reading {}", p.display()))?;
        Self::read(root, &text)
    }

    /// The baseline `text` is, or why it cannot be read.
    pub(crate) fn read(root: &Path, text: &str) -> Result<Self> {
        // Asked before the parse, whose own words for a marker say nothing of the way out. No
        // context is added: the JSON report shows the innermost error and no other.
        if crate::conflict::hunks(text) != Ok(Vec::new()) {
            anyhow::bail!(
                "{RELATIVE} holds merge conflict markers. Run `yidam lint --resolve`, which \
                 merges both sides' entries. Taking one side and blessing again restarts the \
                 other side's `since` and drops its notes."
            );
        }
        refuse_later(root, text)?;
        Self::parse(text).with_context(|| format!("parsing {}", path(root).display()))
    }

    /// A baseline from its text.
    pub(super) fn parse(text: &str) -> Result<Self> {
        let mut b: Self = yidam_core::yaml::from_str(text)?;
        (b.argument, b.kept_unmatched) = split_argument(text);
        Ok(b)
    }

    /// Write the file whole, or refuse with [`refuse_later`] or [`refuse_unknown_keys`] and leave
    /// the one there.
    pub fn write(&self, root: &Path) -> Result<()> {
        let p = path(root);
        match std::fs::read_to_string(&p) {
            Ok(held) => {
                refuse_later(root, &held)?;
                refuse_unknown_keys(root, &held)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("reading {}", p.display())),
        }
        crate::whole_file::write_whole(&p, &self.text()?)
            .with_context(|| format!("writing {}", p.display()))
    }

    /// The whole file: the header, the argument, then the YAML.
    pub(super) fn text(&self) -> Result<String> {
        let body = yidam_core::yaml::to_string(self).context("serializing baseline")?;
        Ok(format!("{HEADER}{}{body}", self.argument))
    }

    /// Build a baseline from the violations of a run that gate.
    ///
    /// `previous` is the baseline being replaced. `corpus_commits` is the corpus's history,
    /// oldest first, and its last is the `head` this run stands at. An entry that already
    /// existed keeps the `since` it already had, and a new one is stamped with `head`. That
    /// asymmetry is the mechanism: a blessing records new debt without forgiving old debt a
    /// second time, so the clock on an entry runs from the first time anyone accepted it and not
    /// from the last.
    ///
    /// An entry whose clock nobody can read is stamped as a new one is: it has no `since`, or one
    /// that is in `lost`, which is [`lost_clocks`]. That holds for every entry the blessing
    /// leaves in the file, one it did not compare included. A commit that is gone is gone
    /// whichever checks ran, and [`Diff::lost`] names all of them.
    ///
    /// No commits — a repository that has none, or a git call that failed — stamps nothing. An
    /// entry with no clock never expires, which fails toward the ratchet's existing behaviour
    /// rather than toward a deadline nobody set.
    ///
    /// `unasked` is every check id the roster holds that this run did not ask (#1114).
    /// Entries `previous` carries under one of those ids are copied forward, a clock that can be
    /// read included: a blessing from a light build has no view of the typed calculator
    /// checks, and one without `--commits` none of the log, and neither is grounds to
    /// forget what a fuller run recorded. An id in neither `checks` nor `unasked` is one
    /// the roster no longer has, and its entries are dropped as they always were.
    ///
    /// Findings are paired with `previous`'s entries by [`pair`], as the gate pairs them, so a
    /// blessing cannot move a clock or a note between two findings on a node, nor keep a newer
    /// entry in place of one that ran out (#2846). A node's entries stay in the order the file
    /// had them, and a new one goes after them. One about something a check left undecided stays
    /// as it stands, for the reason an unasked check's does (#3354).
    pub fn blessed(
        checks: &[Check],
        previous: &Self,
        corpus_commits: &[String],
        lost: &BTreeSet<String>,
        unasked: &[&str],
    ) -> Self {
        let head = corpus_commits.last();
        let mut clocks_started = 0;
        let mut stand = |mut e: Entry| {
            let unread = e.since.as_ref().is_none_or(|since| lost.contains(since));
            if let (true, Some(head)) = (unread, head) {
                e.since = Some(head.clone());
                clocks_started += 1;
            }
            e
        };
        let mut violations: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
        for (id, entries) in &previous.violations {
            if unasked.contains(&id.as_str()) {
                let entries = entries.iter().cloned().map(&mut stand).collect();
                violations.insert(id.clone(), entries);
            }
        }
        for check in checks {
            // Per violation, not per check: residence time can escalate one finding of an
            // Info check without escalating its siblings, and the baseline records what
            // gates. Reading `check.severity` here would have quietly recorded none of
            // them — or, for a check whose base severity is Error, all of them.
            //
            let held = previous.entries(check.id);
            let pairs = pair(check, held, corpus_commits);
            let mut entries: Vec<(usize, Entry)> = pairs
                .found
                .into_iter()
                .filter(|(v, _)| check.gates(v))
                .map(|(v, carried)| match carried {
                    Some((at, e)) => {
                        let detail = v.detail.clone();
                        (
                            at,
                            stand(Entry {
                                detail,
                                ..e.clone()
                            }),
                        )
                    }
                    None => {
                        let entry = Entry {
                            node: v.node.clone(),
                            detail: v.detail.clone(),
                            since: head.cloned(),
                            note: None,
                        };
                        (usize::MAX, entry)
                    }
                })
                .collect();
            entries.extend(pairs.kept.into_iter().map(|(at, e)| (at, stand(e.clone()))));
            if entries.is_empty() {
                continue;
            }
            // Sorted so the file is stable across runs — a baseline that reorders itself
            // produces a diff on every bless and teaches people to ignore the diff.
            entries.sort_by(|(i, a), (j, b)| (&a.node, i).cmp(&(&b.node, j)));
            let entries = entries.into_iter().map(|(_, e)| e).collect();
            violations.insert(check.id.to_string(), entries);
        }
        Self {
            // The corpus's own argument about how long is long enough. Preserved across
            // blessings: it is the one thing in this generated file a human wrote.
            expire_after: previous.expire_after,
            // The rest a person wrote, kept for the same reason (RFC-0066 §5.1).
            expire_record: previous.expire_record.clone(),
            violations,
            argument: previous.argument.clone(),
            kept_unmatched: previous.kept_unmatched.clone(),
            clocks_started,
        }
    }

    /// The entries held under one check, in the file's order.
    pub fn entries(&self, check: &str) -> &[Entry] {
        self.violations.get(check).map_or(&[], Vec::as_slice)
    }

    /// How many corpus-touching commits `entry` has stood for, where that is as many as
    /// [`Self::expire_after`] allows and so it forgives nothing.
    pub fn out_of_time(&self, entry: &Entry, corpus_commits: &[String]) -> Option<usize> {
        let limit = self.expire_after?;
        age(entry, corpus_commits).filter(|age| *age >= limit)
    }

    /// [`Self::blessed`] for tests that name a head and no history.
    #[cfg(test)]
    pub fn from_checks(checks: &[Check], previous: &Self, head: &str, unasked: &[&str]) -> Self {
        let commits: Vec<String> = Some(head.to_string())
            .filter(|h| !h.is_empty())
            .into_iter()
            .collect();
        Self::blessed(checks, previous, &commits, &BTreeSet::new(), unasked)
    }
}

/// What became of one check's baseline entries, each by its place in the file.
#[derive(Debug)]
pub struct Pairs<'a> {
    /// Each of the check's findings, and the entry it is paired with. One that does not gate has
    /// none.
    pub found: Vec<(&'a Violation, Option<(usize, &'a Entry)>)>,
    /// The entries about something the check could not decide on this machine.
    pub kept: Vec<(usize, &'a Entry)>,
}

/// The entries no finding has taken yet, by node and oldest first.
type Left<'a> = BTreeMap<&'a str, Vec<(usize, &'a Entry)>>;

/// Take the first entry of `node` that `is` holds of.
fn take<'a>(
    left: &mut Left<'a>,
    node: &str,
    is: impl Fn(&Entry) -> bool,
) -> Option<(usize, &'a Entry)> {
    let entries = left.get_mut(node)?;
    let at = entries.iter().position(|(_, e)| is(e))?;
    Some(entries.remove(at))
}

/// Pair `check`'s findings with the entries of `held`.
///
/// The one rule for which entry is a finding's own, read by the gate, a blessing and the
/// reports. Per node:
///
/// 1. A finding takes an entry that quotes its message.
/// 2. A finding still without one takes an entry that is about it, and ends another way
///    ([`Subject`]): where the cited passage is now, or where a missing node went.
/// 3. Something the check could not decide keeps an entry that is about it. One each, as a
///    finding takes one.
/// 4. A finding still without one takes the oldest entry left, whatever it quotes.
///
/// The first two keep two findings on a node apart, so repairing the one whose entry ran out
/// leaves the other its own clock. An entry holds no more than a message, so the second reads the
/// finding's subject in those words. It is what keeps a new finding from taking the entry of one
/// whose end a merge changed (#3468).
/// The third comes before the fourth, or a new finding would be
/// forgiven by the entry of one nobody could look at (#3354). An entry with no words can be about
/// anything on its node, so what is undecided keeps it only once no finding is left to take it.
/// The fourth is what makes a reworded message no change, and it takes the oldest so that a newer
/// entry cannot hide that an older one ran out (#2846).
/// Where a check decided everything, how many findings are paired depends on the counts alone
/// and never on the messages.
pub fn pair<'a>(check: &'a Check, held: &'a [Entry], corpus_commits: &[String]) -> Pairs<'a> {
    let mut left = Left::new();
    for (at, e) in held.iter().enumerate() {
        left.entry(&e.node).or_default().push((at, e));
    }
    for entries in left.values_mut() {
        oldest_first(entries, |(_, e)| age(e, corpus_commits));
    }
    let mut found: Vec<_> = check.violations.iter().map(|v| (v, None)).collect();
    let mut kept = Vec::new();
    let mut undecided: Vec<&Undecided> = check.undecided.iter().collect();
    let mut keep = |left: &mut Left<'a>, is: &dyn Fn(&Undecided, &Entry) -> bool| {
        undecided.retain(|u| {
            let taken = take(left, &u.node, |e| is(u, e));
            kept.extend(taken);
            taken.is_none()
        });
    };
    let gating = |(v, _): &&mut (&Violation, _)| check.gates(v);
    for (v, taken) in found.iter_mut().filter(gating) {
        *taken = take(&mut left, &v.node, |e| e.detail == v.detail);
    }
    for (v, taken) in found.iter_mut().filter(gating) {
        if taken.is_none() {
            let subject = v.subject();
            *taken = take(&mut left, &v.node, |e| subject.is_of(&e.detail));
        }
    }
    for phrase in 0..Undecided::PHRASES {
        keep(&mut left, &|u, e| u.is_about(&e.detail, phrase));
    }
    for (v, taken) in found.iter_mut().filter(gating) {
        if taken.is_none() {
            *taken = take(&mut left, &v.node, |_| true);
        }
    }
    keep(&mut left, &|_, e| e.detail.trim().is_empty());
    Pairs { found, kept }
}

/// Put `entries` in the order a finding takes them in. `lint --resolve` orders both sides'
/// entries by this too, so it keeps the one the gate would have taken (#2891).
///
/// One with no `age` goes last, as the newest: it never expires, so taking it first would let it
/// stand in for one that has. Two of one age stay in the order they were in.
pub(super) fn oldest_first<T>(entries: &mut [T], age: impl Fn(&T) -> Option<usize>) {
    entries.sort_by_cached_key(|e| Reverse(age(e)));
}

/// How many corpus-touching commits `entry` has stood for. `None` where its `since` is not one
/// of them.
pub(super) fn age(entry: &Entry, corpus_commits: &[String]) -> Option<usize> {
    super::history::commits_since(corpus_commits, entry.since.as_deref()?)
}

/// Each `since` in `held` that names no commit of this history, after a squash or a rebase.
///
/// The history is what the next commit will have, so while a merge is open it is both sides'.
///
/// A `since` that is not in `corpus_commits` need not be gone. git leaves out of that list a
/// commit whose corpus came to nothing in a merge, and one outside the corpus. A hand-written one
/// can be abbreviated, or a tag. git can still read each of those, so none of them is here.
///
/// Nothing is gone where git could not say. In a shallow clone every older commit looks gone, and
/// a blessing that took that for an answer would restart every clock in the file.
pub(super) fn lost_clocks<'a>(
    root: &Path,
    held: impl IntoIterator<Item = &'a Baseline>,
    corpus_commits: &[String],
) -> BTreeSet<String> {
    let listed: HashSet<&str> = corpus_commits.iter().map(String::as_str).collect();
    let mut asked: BTreeSet<String> = held
        .into_iter()
        .flat_map(|b| b.violations.values().flatten())
        .filter_map(|e| e.since.clone())
        .filter(|since| !listed.contains(since.as_str()))
        .collect();
    if listed.is_empty() || asked.is_empty() || crate::git::is_shallow(root) {
        return BTreeSet::new();
    }
    let walked = crate::git::Git::new(root)
        .arg("rev-list")
        .revs(crate::git::next_parents(root))
        .run();
    let Ok(walked) = walked else {
        return BTreeSet::new();
    };
    let history: HashSet<&str> = walked.lines().collect();
    asked.retain(|since| !history.contains(since.as_str()) && !reads(root, since, &history));
    asked
}

/// Whether `since`, which is not a whole hash of `history` as written, is another name for a
/// commit there. `true` also where git fails to say, such as for a prefix two commits share.
fn reads(root: &Path, since: &str, history: &HashSet<&str>) -> bool {
    let whole = matches!(since.len(), 40 | 64) && since.bytes().all(|b| b.is_ascii_hexdigit());
    if whole {
        return history.contains(since.to_ascii_lowercase().as_str());
    }
    let named = crate::git::Git::new(root)
        .args(["rev-parse", "--verify", "--quiet"])
        .rev(format!("{since}^{{commit}}"))
        .output();
    match named {
        // `--quiet` exits 1 where there is no such commit, and that is the one answer it is.
        Ok(out) if out.status.code() == Some(1) => false,
        Ok(out) if out.status.success() => {
            history.contains(String::from_utf8_lossy(&out.stdout).trim())
        }
        _ => true,
    }
}

/// One baseline entry that has outlived the expiry the corpus declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expired {
    pub check: String,
    pub node: String,
    /// Corpus-touching commits it has stood for.
    pub commits: usize,
    /// The words of the finding it stopped forgiving, which a node can have two of.
    pub detail: String,
    /// How to know that finding where something recorded it in other words.
    pub subject: Subject,
}

/// One finding that fails the gate and that no baseline entry holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Introduced {
    pub check: String,
    pub node: String,
    /// The finding's words, which tell it from one on the node that the baseline forgives.
    pub detail: String,
    /// How to know it where something recorded it in other words.
    pub subject: Subject,
}

/// One baseline entry whose `since` names no commit of this history (#3270).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lost {
    pub check: String,
    pub node: String,
    pub since: String,
}

/// What a run and the committed baseline disagree about.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Diff {
    /// Error-severity violations present in the run and absent from the baseline.
    pub introduced: Vec<Introduced>,
    /// Baseline entries with no corresponding violation in the run.
    pub resolved: Vec<(String, String)>,
    /// Baseline entries under a check this run did not ask, left as they stand.
    ///
    /// Not a disagreement and not a verdict: the run has no news about them either way.
    /// Listed so a report can say which entries it did not compare, and which check would
    /// have to be asked to compare them (#1114).
    pub carried: Vec<(String, String)>,
    /// Baseline entries about something a check ran and could not decide here, left as they
    /// stand for the same reason (#3354).
    pub undecided: Vec<(String, String)>,
    /// Entries that have outlived the declared expiry and no longer forgive.
    ///
    /// Reported separately from [`Self::introduced`] rather than folded into it, though
    /// both fail the gate. They are different events and the fix for each is different: an
    /// introduced violation is something this change did, and an expired one is something
    /// the repository agreed to deal with and has not. Telling somebody they introduced a
    /// finding that has been sitting in their baseline for two hundred commits would be a
    /// lie, and a confusing one.
    pub expired: Vec<Expired>,
    /// Entries still in force whose clock is gone, so that [`Self::expired`] can never hold them.
    ///
    /// Not a disagreement: a rewritten history is not something the corpus did, so it fails
    /// nothing. A stale entry is not here, because a blessing takes that out.
    pub lost: Vec<Lost>,
    /// What `expire_record` says about `expire_after`, read by [`gate`].
    pub argument: Argument,
    /// Why git could not say how long the entries have stood, where the baseline declares an
    /// `expire_after` and it could not (#3106). [`Self::expired`] is then empty and says
    /// nothing.
    pub unaged: Option<String>,
}

impl Diff {
    /// One line saying that no entry was aged, or nothing.
    ///
    /// It does not fail the gate: no entry is shown to be past its time. An entry that is would
    /// have failed it, so the run says that it did not look.
    pub fn unaged_line(&self) -> Option<String> {
        let why = self.unaged.as_ref()?;
        Some(format!(
            "lint: warning: git could not be asked how long the baseline's entries have stood, \
             so none was held to expire_after — {why}"
        ))
    }

    /// Each entry whose clock is gone, under a line that says what to do about them, or nothing.
    ///
    /// Said whether or not the baseline sets an `expire_after`: one it sets later would not hold
    /// them either.
    pub fn lost_lines(&self) -> Vec<String> {
        if self.lost.is_empty() {
            return Vec::new();
        }
        let said = format!(
            "lint: warning: {} baseline entry(ies) have a `since` that names no commit in this \
             history, so they never expire. `yidam lint --bless` starts their clock again:",
            self.lost.len()
        );
        let entries = self.lost.iter();
        let entries = entries.map(|l| format!("  [{}] {} — since {}", l.check, l.node, l.since));
        std::iter::once(said).chain(entries).collect()
    }

    pub fn is_clean(&self) -> bool {
        self.introduced.is_empty()
            && self.resolved.is_empty()
            && self.expired.is_empty()
            && !self.argument.fails()
    }
}

/// Whether the baseline's `expire_after` is argued by the record it names (RFC-0066 §5.2).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Argument {
    /// No `expire_after`: entries never expire, and there is nothing to argue.
    #[default]
    Unset,
    /// The named record states the same number. Honoured.
    Argued { record: String, expire_after: usize },
    /// A number and no record. Fails since `cli/v0.40.0` (#3356). It was a warning from
    /// `cli/v0.27.0`, which RFC-0066 meant to last one minor release.
    Unargued { expire_after: usize },
    /// The record states another number, or none. Fails.
    Disagrees {
        record: String,
        expire_after: usize,
        states: Option<usize>,
    },
    /// The record is not held. Fails, as any baseline that disagrees with the repository
    /// does. `expire_after` is the baseline's, when it declares one.
    NotHeld {
        record: String,
        expire_after: Option<usize>,
    },
}

impl Argument {
    pub fn fails(&self) -> bool {
        !matches!(self, Self::Unset | Self::Argued { .. })
    }

    /// The line the ratchet prints about it, or none when there is nothing to say.
    pub fn line(&self) -> Option<String> {
        Some(match self {
            Self::Unset => return None,
            Self::Argued {
                record,
                expire_after,
            } => format!("lint: expire_after {expire_after} is argued in {record}"),
            Self::Unargued { expire_after } => format!(
                "lint: no decision record argues the baseline's expire_after {expire_after} — \
                 write one in .yidam/decisions/ that states `expire_after: {expire_after}`, and \
                 name it in the baseline's `expire_record`"
            ),
            Self::Disagrees {
                record,
                expire_after,
                states,
            } => format!(
                "lint: the baseline's expire_after is {expire_after} and {record} states {} — \
                 a raise changes the record too",
                states.map_or_else(|| "no expire_after".to_string(), |n| n.to_string())
            ),
            Self::NotHeld { record, .. } => {
                format!("lint: expire_record names {record}, and no decision record has that id")
            }
        })
    }
}

/// Read the record the baseline's `expire_record` names and compare its `expire_after`.
///
/// The record's key is read as an untyped value: the record is shared with every other
/// reader of decision records, and one without the key must not fail to parse.
fn argument(root: &Path, baseline: &Baseline) -> Argument {
    let decisions = root.join(".yidam").join("decisions");
    let held = |id: &str| crate::cmd::decisions::find_decision(&decisions, id);
    match (baseline.expire_after, baseline.expire_record.as_deref()) {
        (expire_after, Some(record)) if held(record).is_none() => Argument::NotHeld {
            record: record.to_string(),
            expire_after,
        },
        (None, _) => Argument::Unset,
        (Some(expire_after), None) => Argument::Unargued { expire_after },
        (Some(expire_after), Some(record)) => {
            let states = held(record)
                .and_then(|rel| std::fs::read_to_string(root.join(rel)).ok())
                .and_then(|text| stated_expiry(&text));
            if states == Some(expire_after) {
                Argument::Argued {
                    record: record.to_string(),
                    expire_after,
                }
            } else {
                Argument::Disagrees {
                    record: record.to_string(),
                    expire_after,
                    states,
                }
            }
        }
    }
}

/// The top-level `expire_after` a record states, from a YAML record or the frontmatter of a
/// Markdown one. The frontmatter is found as the parser finds it, so a CRLF checkout reads the
/// same. A header that never closes is read whole: YAML takes the opening `---` as the start
/// of the document.
fn stated_expiry(text: &str) -> Option<usize> {
    let yaml = match crate::parse::split_frontmatter(text) {
        Ok(Some(split)) => split.yaml,
        Ok(None) | Err(_) => text,
    };
    let value: yidam_core::yaml::Value = yidam_core::yaml::from_str(yaml).ok()?;
    value
        .get("expire_after")?
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
}

/// A run read through the ratchet: the committed baseline, and what the run and it disagree
/// about.
#[derive(Debug)]
pub struct Gated {
    pub baseline: Baseline,
    pub diff: Diff,
}

/// The ratchet's verdict on a run, as `yidam lint` gates on it (#1613).
///
/// It loads the committed baseline, compares the
/// run against it on the corpus's own clock, and reads what `expire_record` says about
/// `expire_after`. `lint`, `cycle`, `propose` and the language server's report each did
/// some of that themselves, and two of them skipped the last step. `cycle` then reported
/// nothing blocked on a baseline `lint` failed.
///
/// A baseline that does not parse is an error, never an empty baseline. An empty one
/// forgives nothing and fails nothing, so reading it silently gives a verdict on a file
/// nobody wrote.
pub fn gate(root: &Path, checks: &[Check]) -> Result<Gated> {
    let baseline = Baseline::load(root)?;
    Ok(judge(root, checks, baseline))
}

/// [`gate`] for a run that reports and does not gate: `lint --warn --format json` (#1651).
///
/// A baseline that cannot be read, for any reason, is judged as an empty one, and the reason
/// comes back beside the verdict so the report can say so. That is the one place an empty
/// baseline may stand in for an unreadable one, because the caller does not gate on the
/// result and is obliged to carry the reason onto the wire; every route that gates goes
/// through [`gate`] and fails instead.
///
/// The reason is [`reason`]'s. The outer context names the file by its absolute path, and the
/// report names it by its repository-relative one.
pub fn gate_or_empty(root: &Path, checks: &[Check]) -> (Gated, Option<String>) {
    match Baseline::load(root) {
        Ok(baseline) => (judge(root, checks, baseline), None),
        Err(e) => (judge(root, checks, Baseline::default()), Some(reason(&e))),
    }
}

/// Why [`Baseline::load`] failed, in one line: the innermost error, the parser's or the
/// filesystem's own words, after the release to install where that is the way out (#3287).
pub(crate) fn reason(error: &anyhow::Error) -> String {
    let newer = error.downcast_ref::<crate::newer::NewerCorpus>().cloned();
    crate::newer::explain_text(error.root_cause().to_string(), newer)
}

/// [`gate`] against a baseline other than the committed one.
///
/// `propose accept` asks it what would fail under the baseline that stood before its drafts.
pub fn judge(root: &Path, checks: &[Check], baseline: Baseline) -> Gated {
    let (corpus_commits, unaged) = match super::history::read_corpus_commits(root) {
        Ok(commits) => (commits, None),
        Err(why) => (Vec::new(), super::unread::reason(root, &why)),
    };
    let lost = lost_clocks(root, [&baseline], &corpus_commits);
    let unasked = super::unasked(checks);
    let mut diff = compare(checks, &baseline, &corpus_commits, &lost, &unasked);
    diff.argument = argument(root, &baseline);
    diff.unaged = unaged.filter(|_| baseline.expire_after.is_some());
    Gated { baseline, diff }
}

/// [`compare`] for tests that judge an in-memory baseline. The argument is left
/// [`Argument::Unset`].
#[cfg(test)]
pub(super) fn diff(
    checks: &[Check],
    baseline: &Baseline,
    corpus_commits: &[String],
    unasked: &[&str],
) -> Diff {
    compare(checks, baseline, corpus_commits, &BTreeSet::new(), unasked)
}

/// Compare a run against the baseline as a multiset of `(check id, node)`.
///
/// `corpus_commits` is every commit that touched the corpus, oldest first — the clock an
/// entry's `since` is read against. Empty disables expiry entirely, which is what happens
/// outside a git repository and in a corpus with no history: an entry whose age cannot be
/// established has not been shown to be old.
///
/// `unasked` is every check id the roster holds that this run did not ask. Its entries are
/// [`Diff::carried`] rather than [`Diff::resolved`]: absent from `checks` because nobody put
/// the question, not because the answer changed (#1114). Pass only ids the roster knows —
/// an id it no longer has is not on the list, and its entries resolve as stale.
///
/// An entry about something a check that ran could not decide is [`Diff::undecided`], and is not
/// aged: nothing here says that its finding still occurs.
///
/// `lost` is [`lost_clocks`]. An entry with one of those is [`Diff::lost`] beside whatever else
/// it is, unless it is stale.
///
/// The argument is left [`Argument::Unset`]: reading it needs the repository, which
/// [`gate`] has.
fn compare(
    checks: &[Check],
    baseline: &Baseline,
    corpus_commits: &[String],
    lost: &BTreeSet<String>,
    unasked: &[&str],
) -> Diff {
    let mut out = Diff::default();
    let clock = |gone: &mut Vec<Lost>, check: &str, entry: &Entry| {
        gone.extend(
            entry
                .since
                .as_ref()
                .filter(|s| lost.contains(*s))
                .map(|s| Lost {
                    check: check.to_string(),
                    node: entry.node.clone(),
                    since: s.clone(),
                }),
        );
    };

    // Multiset accounting: each finding consumes one entry of its node. Whatever is left on
    // either side is a disagreement. A plain set would hide a node that starts tripping the
    // same check twice, which is precisely the regression the ratchet is for.
    let mut remaining: BTreeMap<&str, Vec<Option<&Entry>>> = baseline
        .violations
        .iter()
        .map(|(id, entries)| (id.as_str(), entries.iter().map(Some).collect()))
        .collect();

    for check in checks {
        let pairs = pair(check, baseline.entries(check.id), corpus_commits);
        for (at, entry) in pairs.kept {
            out.undecided
                .push((check.id.to_string(), entry.node.clone()));
            clock(&mut out.lost, check.id, entry);
            if let Some(entries) = remaining.get_mut(check.id) {
                entries[at] = None;
            }
        }
        for (v, taken) in pairs.found.into_iter().filter(|(v, _)| check.gates(v)) {
            let Some((at, entry)) = taken else {
                out.introduced.push(Introduced {
                    check: check.id.to_string(),
                    node: v.node.clone(),
                    detail: v.detail.clone(),
                    subject: v.subject(),
                });
                continue;
            };
            // Consumed whether or not it expired: the entry describes this violation, and
            // leaving it would report it as stale on top of expired.
            if let Some(entries) = remaining.get_mut(check.id) {
                entries[at] = None;
            }
            clock(&mut out.lost, check.id, entry);
            // On this entry's own clock, and no other entry's on the node.
            let Some(commits) = baseline.out_of_time(entry, corpus_commits) else {
                continue;
            };
            out.expired.push(Expired {
                check: check.id.to_string(),
                node: v.node.clone(),
                commits,
                detail: v.detail.clone(),
                subject: v.subject(),
            });
        }
    }

    for (id, leftover) in &remaining {
        // A check that ran consumes its entries above, so an unasked id's are all still here,
        // and they are here because nothing looked, not because nothing matched.
        let carried = unasked.contains(id);
        for entry in leftover.iter().flatten() {
            let row = (id.to_string(), entry.node.clone());
            if carried {
                out.carried.push(row);
                clock(&mut out.lost, id, entry);
            } else {
                out.resolved.push(row);
            }
        }
    }

    // Stable, so two on one node stay in the order the check reported them.
    out.introduced
        .sort_by(|a, b| (&a.check, &a.node).cmp(&(&b.check, &b.node)));
    out.resolved.sort();
    out.carried.sort();
    out.undecided.sort();
    out.lost
        .sort_by(|a, b| (&a.check, &a.node).cmp(&(&b.check, &b.node)));
    out.expired
        .sort_by(|a, b| (&a.check, &a.node).cmp(&(&b.check, &b.node)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::lint::model::Severity;

    fn err_check(id: &'static str, nodes: &[&str]) -> Check {
        Check::unregistered(
            id,
            "t",
            Severity::Error,
            "r",
            nodes.iter().map(|n| Violation::new(*n, "d")).collect(),
        )
    }

    fn baseline_of(pairs: &[(&str, &str)]) -> Baseline {
        let mut violations: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
        for (id, node) in pairs {
            violations.entry(id.to_string()).or_default().push(Entry {
                node: node.to_string(),
                detail: String::new(),
                since: None,
                note: None,
            });
        }
        Baseline {
            expire_after: None,
            violations,
            ..Default::default()
        }
    }

    /// The check and node of each introduced finding.
    fn introduced(d: &Diff) -> Vec<(&str, &str)> {
        let rows = d.introduced.iter();
        rows.map(|i| (i.check.as_str(), i.node.as_str())).collect()
    }

    #[test]
    fn a_baselined_violation_does_not_gate() {
        let checks = vec![err_check("dangling-edge", &["a.yml"])];
        let d = diff(
            &checks,
            &baseline_of(&[("dangling-edge", "a.yml")]),
            &[],
            &[],
        );
        assert!(d.is_clean(), "{d:?}");
    }

    #[test]
    fn a_new_violation_is_introduced() {
        let checks = vec![err_check("dangling-edge", &["a.yml", "b.yml"])];
        let d = diff(
            &checks,
            &baseline_of(&[("dangling-edge", "a.yml")]),
            &[],
            &[],
        );
        assert_eq!(introduced(&d), [("dangling-edge", "b.yml")]);
        assert!(d.resolved.is_empty());
    }

    #[test]
    fn a_fixed_violation_is_resolved_and_still_fails() {
        let checks = vec![err_check("dangling-edge", &[])];
        let d = diff(
            &checks,
            &baseline_of(&[("dangling-edge", "a.yml")]),
            &[],
            &[],
        );
        assert_eq!(d.resolved, vec![("dangling-edge".into(), "a.yml".into())]);
        assert!(!d.is_clean(), "a stale baseline must not pass");
    }

    fn undecided(node: &str, of: &str, span: &str) -> Undecided {
        Undecided {
            node: node.into(),
            says: [
                format!("quoting `{of}`: \"{span}\" is not in"),
                format!("\"{span}\" is not in"),
            ],
        }
    }

    fn quoted(of: &str, span: &str) -> String {
        format!("`anchors` quoting `{of}`: \"{span}\" is not in artifact 0604f8c42fed…")
    }

    fn worded(details: &[&str]) -> Baseline {
        let entry = |d: &&str| Entry {
            node: "n".into(),
            detail: d.to_string(),
            ..Entry::default()
        };
        Baseline {
            violations: BTreeMap::from([("c".into(), details.iter().map(entry).collect())]),
            ..Baseline::default()
        }
    }

    /// `(introduced, resolved, undecided)` by count, and the words a blessing leaves.
    fn outcome(check: Check, held: &Baseline) -> ((usize, usize, usize), Vec<String>) {
        let checks = [check];
        let d = diff(&checks, held, &[], &[]);
        let b = Baseline::from_checks(&checks, held, "", &[]);
        let left = b.entries("c").iter().map(|e| e.detail.clone()).collect();
        let counts = (d.introduced.len(), d.resolved.len(), d.undecided.len());
        (counts, left)
    }

    /// An entry is kept by what it is about, whatever measured part of its words has moved on:
    /// the digest it names, or the name its catalog entry had (#3354).
    #[test]
    fn an_undecided_subject_keeps_the_entry_that_is_about_it() {
        let check = || err_check("c", &[]).leaving(vec![undecided("n", "memo", "x")]);
        for (words, kept) in [
            (quoted("memo", "x"), true),
            (quoted("renamed", "x"), true),
            (quoted("memo", "y"), false),
            // Written by hand, with nothing to say which finding it is.
            (String::new(), true),
        ] {
            let (counts, left) = outcome(check(), &worded(&[&words]));
            assert_eq!(
                counts,
                (0, usize::from(!kept), usize::from(kept)),
                "{words}"
            );
            assert_eq!(left.len(), usize::from(kept), "{words}");
        }
        let elsewhere = err_check("c", &[]).leaving(vec![undecided("m", "memo", "x")]);
        let held = worded(&[&quoted("memo", "x")]);
        assert_eq!(outcome(elsewhere, &held).0, (0, 1, 0), "another node");
    }

    /// One each, as a finding takes one. The entry naming the same document goes first.
    #[test]
    fn an_undecided_subject_keeps_one_entry() {
        let (a, b) = (quoted("other", "x"), quoted("memo", "x"));
        let check = err_check("c", &[]).leaving(vec![undecided("n", "memo", "x")]);
        assert_eq!(outcome(check, &worded(&[&a, &b])), ((0, 1, 1), vec![b]));
    }

    /// A finding takes the entry with its words, then what is undecided keeps its own, and only
    /// then does a finding in new words take what is left.
    #[test]
    fn a_finding_does_not_take_the_entry_of_an_undecided_subject() {
        let found = |words: &str| {
            let v = vec![Violation::new("n", words)];
            Check::unregistered("c", "t", Severity::Error, "r", v)
                .leaving(vec![undecided("n", "memo", "x")])
        };
        let own = quoted("memo", "x");
        let (counts, left) = outcome(found("new"), &worded(&[&own]));
        assert_eq!(counts, (1, 0, 1));
        assert_eq!(left, [own.clone(), "new".into()]);

        let (counts, left) = outcome(found("new"), &worded(&["reworded", &own]));
        assert_eq!(counts, (0, 0, 1));
        assert_eq!(left, ["new".to_string(), own]);

        // One entry with no words, and a finding that is there to be about.
        assert_eq!(outcome(found("new"), &worded(&[""])).0, (0, 0, 0));
    }

    /// Past its time, and nothing here says that its finding still occurs.
    #[test]
    fn an_undecided_entry_is_not_aged() {
        let mut held = worded(&[&quoted("memo", "x")]);
        held.expire_after = Some(1);
        held.violations.get_mut("c").unwrap()[0].since = Some("c1".into());
        let commits: Vec<String> = ["c1", "c2", "c3"].map(String::from).to_vec();
        let check = err_check("c", &[]).leaving(vec![undecided("n", "memo", "x")]);
        let d = diff(&[check], &held, &commits, &[]);
        assert!(d.is_clean(), "{d:?}");
        assert_eq!(d.undecided.len(), 1);
    }

    /// A check nobody asked has no news about its entries. They are carried — listed, so the
    /// report can say what it did not compare — and neither stale nor a failure (#1114).
    ///
    /// Before this, `remaining` was seeded from every entry the file carried whichever checks
    /// ran, so a corpus that baselined a `--commits` finding failed as a *stale baseline* under
    /// every invocation without the flag.
    #[test]
    fn an_unasked_check_carries_its_entries() {
        let d = diff(
            &[],
            &baseline_of(&[("unrecognized-verb", "a.yml")]),
            &[],
            &["unrecognized-verb"],
        );
        assert_eq!(
            d.carried,
            vec![("unrecognized-verb".into(), "a.yml".into())]
        );
        assert!(d.resolved.is_empty(), "{d:?}");
        assert!(d.is_clean(), "carried is not a disagreement: {d:?}");
    }

    /// The case `resolved` exists for, kept distinct: an id the roster no longer has is not
    /// on the unasked list, and its entries are stale exactly as before.
    #[test]
    fn an_id_the_roster_no_longer_has_still_resolves() {
        let d = diff(
            &[],
            &baseline_of(&[("retired-check", "a.yml")]),
            &[],
            &["unrecognized-verb"],
        );
        assert_eq!(d.resolved, vec![("retired-check".into(), "a.yml".into())]);
        assert!(d.carried.is_empty(), "{d:?}");
        assert!(!d.is_clean());
    }

    /// A baseline written by one build and read by another — the supported pair, since
    /// `install.sh` downloads a light binary and CI runs a full one.
    ///
    /// Blessed where both checks ran; linted where one could not; blessed again there, which
    /// must not forget the entry the light run could not see; linted again where both run.
    #[test]
    fn a_baseline_written_by_one_build_survives_the_other() {
        let full = [
            err_check("dangling-edge", &["a.yml"]),
            err_check("calculator-type", &["c.yml"]),
        ];
        let light = [err_check("dangling-edge", &["a.yml"])];
        let unasked = ["calculator-type"];

        let blessed = Baseline::from_checks(&full, &Baseline::default(), "c1", &[]);
        assert!(diff(&light, &blessed, &[], &unasked).is_clean());

        let reblessed = Baseline::from_checks(&light, &blessed, "c2", &unasked);
        assert_eq!(
            reblessed.violations["calculator-type"], blessed.violations["calculator-type"],
            "a blessing from the light build carries the entry, clock and all"
        );
        assert!(diff(&full, &reblessed, &[], &[]).is_clean());

        // Without the list, a blessing drops what it did not see, and the full build
        // reports the entry as introduced — the failure the list exists to prevent.
        let forgetful = Baseline::from_checks(&light, &blessed, "c2", &[]);
        assert_eq!(
            introduced(&diff(&full, &forgetful, &[], &[])),
            [("calculator-type", "c.yml")]
        );
    }

    #[test]
    fn the_same_node_tripping_twice_is_not_collapsed() {
        // Multiset, not set: one baselined occurrence must not excuse two.
        let checks = vec![err_check("dangling-edge", &["a.yml", "a.yml"])];
        let d = diff(
            &checks,
            &baseline_of(&[("dangling-edge", "a.yml")]),
            &[],
            &[],
        );
        assert_eq!(
            introduced(&d),
            [("dangling-edge", "a.yml")],
            "the second occurrence is new"
        );
    }

    #[test]
    fn detail_is_not_part_of_identity() {
        let checks = vec![Check::unregistered(
            "dangling-edge",
            "t",
            Severity::Error,
            "r",
            vec![Violation::new("a.yml", "completely rewritten wording")],
        )];
        let d = diff(
            &checks,
            &baseline_of(&[("dangling-edge", "a.yml")]),
            &[],
            &[],
        );
        assert!(d.is_clean(), "rewording is not a corpus change");
    }

    #[test]
    fn warn_severity_never_reaches_the_baseline() {
        let checks = vec![Check::unregistered(
            "orphan-in",
            "t",
            Severity::Warn,
            "r",
            vec![Violation::new("a.yml", "d")],
        )];
        assert!(
            Baseline::from_checks(&checks, &Baseline::default(), "", &[])
                .violations
                .is_empty()
        );
        assert!(diff(&checks, &Baseline::default(), &[], &[]).is_clean());
    }

    #[test]
    fn blessing_a_run_makes_it_clean() {
        let checks = vec![err_check("dangling-edge", &["b.yml", "a.yml"])];
        let blessed = Baseline::from_checks(&checks, &Baseline::default(), "", &[]);
        assert!(diff(&checks, &blessed, &[], &[]).is_clean());
        // Stable ordering, so a re-bless produces no diff.
        assert_eq!(blessed.violations["dangling-edge"][0].node, "a.yml");
    }

    #[test]
    fn round_trips_through_yaml() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let checks = vec![err_check("dangling-edge", &["a.yml"])];
        Baseline::from_checks(&checks, &Baseline::default(), "", &[])
            .write(root)
            .unwrap();
        let loaded = Baseline::load(root).unwrap();
        assert!(diff(&checks, &loaded, &[], &[]).is_clean());
    }

    #[test]
    fn an_absent_baseline_loads_empty() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert_eq!(Baseline::load(tmp.path()).unwrap(), Baseline::default());
    }

    // ── the clock on an entry ─────────────────────────────────────────────────

    /// Six corpus commits, oldest first, as `history::corpus_commits` returns them.
    fn commits() -> Vec<String> {
        (1..=6).map(|i| format!("c{i}")).collect()
    }

    fn aged_baseline(expire_after: Option<usize>, since: &str) -> Baseline {
        let mut violations: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
        violations.insert(
            "dangling-edge".into(),
            vec![Entry {
                node: "a.yml".into(),
                detail: String::new(),
                since: Some(since.into()),
                note: None,
            }],
        );
        Baseline {
            expire_after,
            violations,
            ..Default::default()
        }
    }

    /// The default. A baseline with no declared expiry is the ratchet as it has always
    /// behaved, however old its entries are.
    #[test]
    fn an_entry_never_expires_when_the_corpus_declared_no_number() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        let d = diff(&checks, &aged_baseline(None, "c1"), &commits(), &[]);
        assert!(d.is_clean(), "{d:?}");
    }

    #[test]
    fn an_entry_that_outlived_the_declared_expiry_stops_forgiving() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        // Recorded at the first of six corpus commits: it has stood for six.
        let d = diff(&checks, &aged_baseline(Some(6), "c1"), &commits(), &[]);
        assert_eq!(d.expired.len(), 1, "{d:?}");
        assert_eq!(d.expired[0].commits, 6);
        assert!(!d.is_clean());
        // …and is not *also* reported as introduced or stale. It is one event.
        assert!(d.introduced.is_empty(), "{d:?}");
        assert!(d.resolved.is_empty(), "{d:?}");
    }

    #[test]
    fn an_entry_inside_the_declared_expiry_still_forgives() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        let d = diff(&checks, &aged_baseline(Some(7), "c1"), &commits(), &[]);
        assert!(d.is_clean(), "six commits is inside seven: {d:?}");
    }

    /// A sha the corpus history does not contain — a baseline written before a rebase, or
    /// hand-edited. Unreadable is not expired: failing a build over a rewritten history
    /// would be failing over something the corpus never did.
    #[test]
    fn an_entry_whose_commit_is_gone_does_not_expire() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        let d = diff(
            &checks,
            &aged_baseline(Some(1), "rebased-away"),
            &commits(),
            &[],
        );
        assert!(d.is_clean(), "{d:?}");
    }

    /// An entry written before `since` existed, until a blessing starts its clock.
    #[test]
    fn an_entry_with_no_clock_does_not_expire() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        let mut b = baseline_of(&[("dangling-edge", "a.yml")]);
        b.expire_after = Some(1);
        assert!(diff(&checks, &b, &commits(), &[]).is_clean());
    }

    /// A baseline whose entries all list `a.yml` under `dangling-edge`, one per clock.
    fn clocks(expire_after: Option<usize>, since: &[Option<&str>]) -> Baseline {
        let mut b = baseline_of(&vec![("dangling-edge", "a.yml"); since.len()]);
        b.expire_after = expire_after;
        for (e, s) in b
            .violations
            .get_mut("dangling-edge")
            .unwrap()
            .iter_mut()
            .zip(since)
        {
            e.since = s.map(str::to_string);
        }
        b
    }

    fn ages(d: &Diff) -> Vec<usize> {
        d.expired.iter().map(|e| e.commits).collect()
    }

    /// Each entry has its own clock, so one that ran out does not take a newer one on the same
    /// node with it (#2846).
    #[test]
    fn an_expired_entry_leaves_a_newer_one_on_its_node_standing() {
        let checks = [err_check("dangling-edge", &["a.yml", "a.yml"])];
        for file_order in [[Some("c1"), Some("c5")], [Some("c5"), Some("c1")]] {
            let d = diff(&checks, &clocks(Some(6), &file_order), &commits(), &[]);
            assert_eq!(ages(&d), [6], "{file_order:?}: {d:?}");
            assert!(d.introduced.is_empty() && d.resolved.is_empty(), "{d:?}");
        }
    }

    /// Fewer findings than entries: the oldest entries are the ones still owed, whatever order
    /// the file lists them in. An entry with no readable clock is taken last, so it cannot
    /// stand in for one that ran out.
    #[test]
    fn the_oldest_entries_on_a_node_are_consumed_first() {
        let run = |findings: usize, since: &[Option<&str>]| {
            let checks = [err_check("dangling-edge", &vec!["a.yml"; findings])];
            diff(&checks, &clocks(Some(4), since), &commits(), &[])
        };
        for file_order in [
            [Some("c1"), Some("c3"), Some("c6")],
            [Some("c6"), Some("c3"), Some("c1")],
            [Some("c3"), Some("c6"), Some("c1")],
        ] {
            let d = run(2, &file_order);
            assert_eq!(ages(&d), [6, 4], "{file_order:?}");
            assert_eq!(d.resolved.len(), 1, "{file_order:?}: {d:?}");
        }
        for unread in [None, Some("rebased-away")] {
            let d = run(1, &[unread, Some("c1")]);
            assert_eq!(ages(&d), [6], "{unread:?}: {d:?}");
        }
    }

    /// Findings on `a.yml` with these messages.
    fn saying(details: &[&str]) -> [Check; 1] {
        let found = details.iter().map(|d| Violation::new("a.yml", *d));
        [Check::unregistered(
            "dangling-edge",
            "t",
            Severity::Error,
            "r",
            found.collect(),
        )]
    }

    /// Entries on `a.yml`, each its message, `since` and note, in the file's order.
    fn holding(expire_after: usize, entries: &[(&str, &str, Option<&str>)]) -> Baseline {
        let since: Vec<_> = entries.iter().map(|(_, s, _)| Some(*s)).collect();
        let mut b = clocks(Some(expire_after), &since);
        let held = b.violations.get_mut("dangling-edge").unwrap();
        for (e, (detail, _, note)) in held.iter_mut().zip(entries) {
            e.detail = detail.to_string();
            e.note = note.map(str::to_string);
        }
        b
    }

    /// Repairing the finding whose entry ran out clears the expiry, and repairing the other
    /// does not. A reworded one still takes the oldest entry left.
    #[test]
    fn a_finding_is_paired_with_the_entry_that_quotes_it() {
        let (old, new) = (("old", "c1", None), ("new", "c5", None));
        for held in [[old, new], [new, old]] {
            let b = holding(6, &held);
            let run = |found: &[&str]| {
                let d = diff(&saying(found), &b, &commits(), &[]);
                let expired: Vec<_> = d.expired.iter().map(|e| e.detail.clone()).collect();
                (expired, d.introduced.len(), d.resolved.len())
            };
            let expired = |said: &str| vec![said.to_string()];
            assert_eq!(run(&["new", "old"]), (expired("old"), 0, 0));
            assert_eq!(run(&["new"]), (vec![], 0, 1), "the old one is repaired");
            assert_eq!(run(&["old"]), (expired("old"), 0, 1));
            assert_eq!(run(&["reworded", "new"]), (expired("reworded"), 0, 0));
            assert_eq!(run(&["reworded"]), (expired("reworded"), 0, 1));
            assert_eq!(run(&["third", "new", "old"]), (expired("old"), 1, 0));
        }
    }

    /// An entry goes to the finding it is about when only the end of the words changed, either way
    /// round, and never in place of one that quotes it (#3468).
    #[test]
    fn a_finding_is_paired_with_the_entry_about_it() {
        let moved = |at: &str| format!("no x{}{at}`", super::super::moves::NOW_AT);
        for (was, now) in [
            ("no x".to_string(), moved("y")),
            (moved("y"), "no x".to_string()),
            (moved("y"), moved("z")),
        ] {
            let b = holding(6, &[(&was, "c1", None), ("other", "c5", None)]);
            let mut checks = saying(&["no xy", &now]);
            checks[0].violations[1].about = Some("no x".into());
            let d = diff(&checks, &b, &commits(), &[]);
            let expired: Vec<_> = d.expired.iter().map(|e| e.detail.as_str()).collect();
            assert_eq!(expired, [&now], "{was}: {d:?}");
            assert_eq!((d.introduced.len(), d.resolved.len()), (0, 0), "{was}");
        }
    }

    /// Which finding is new, and not only that one on the node is, whatever order they come in.
    #[test]
    fn an_introduced_finding_is_named_by_its_words() {
        let b = holding(6, &[("held", "c5", None)]);
        for found in [["held", "new"], ["new", "held"]] {
            let d = diff(&saying(&found), &b, &commits(), &[]);
            let said: Vec<_> = d.introduced.iter().map(|i| i.detail.as_str()).collect();
            assert_eq!(said, ["new"], "{found:?}");
        }
        let d = diff(&saying(&["z", "held", "a"]), &b, &commits(), &[]);
        let said: Vec<_> = d.introduced.iter().map(|i| i.detail.as_str()).collect();
        assert_eq!(said, ["z", "a"], "in the order the check reported them");
    }

    /// A blessing pairs as the gate does. With nothing changed it changes nothing; with one
    /// finding gone, what is left keeps its own clock and note, and an entry that ran out is
    /// not dropped for a newer one.
    #[test]
    fn a_bless_moves_no_clock_or_note_between_findings() {
        let (a, b, c) = (
            ("a", "c6", None),
            ("b", "c1", Some("why b")),
            ("c", "rebased-away", Some("why c")),
        );
        for held in [[a, b, c], [c, b, a], [b, c, a], [a, c, b]] {
            let previous = holding(6, &held);
            let bless = |found: &[&str]| {
                Baseline::blessed(&saying(found), &previous, &commits(), &BTreeSet::new(), &[])
            };
            assert_eq!(bless(&["a", "b", "c"]), previous);
            assert_eq!(bless(&["c", "b", "a"]), previous);
            assert_eq!(bless(&["b"]), holding(6, &[b]));
            assert_eq!(bless(&["a"]), holding(6, &[a]));
            assert_eq!(
                bless(&["reworded"]),
                holding(6, &[("reworded", "c1", Some("why b"))])
            );
        }
    }

    /// `check` with findings under these messages on `n`, and what it left undecided there.
    fn mixed(found: &[&str]) -> Check {
        let found = found.iter().map(|d| Violation::new("n", *d)).collect();
        Check::unregistered("c", "t", Severity::Error, "r", found)
            .leaving(vec![undecided("n", "memo", "x")])
    }

    /// Entries on `n` for a finding, for one nobody could decide and for one that is fixed, and
    /// one under a check that was not asked, all with `since`.
    fn each_kind(since: Option<&str>) -> Baseline {
        let entry = |node: &str, detail: &str| Entry {
            node: node.into(),
            detail: detail.into(),
            since: since.map(str::to_string),
            note: Some("why".into()),
        };
        let asked = vec![
            entry("n", "found"),
            entry("n", &quoted("memo", "x")),
            entry("n", "fixed"),
        ];
        Baseline {
            expire_after: Some(1),
            violations: BTreeMap::from([
                ("c".into(), asked),
                ("unasked".into(), vec![entry("m", "")]),
            ]),
            ..Baseline::default()
        }
    }

    /// The `since` of each entry, in the file's order.
    fn stamps(b: &Baseline) -> Vec<Option<&str>> {
        let entries = b.violations.values().flatten();
        entries.map(|e| e.since.as_deref()).collect()
    }

    /// A blessing with nothing changed starts the clock of each entry it leaves in the file that
    /// has none, one it did not compare included, and moves no other (#2891, #3270).
    #[test]
    fn a_bless_starts_the_clock_of_an_entry_that_has_none() {
        let lost = BTreeSet::from(["gone".to_string()]);
        let bless = |held: &Baseline| {
            Baseline::blessed(&[mixed(&["found"])], held, &commits(), &lost, &["unasked"])
        };
        for (since, after, started) in [
            (None, "c6", 3),
            (Some("gone"), "c6", 3),
            (Some("c1"), "c1", 0),
            // git can read it, and it is not one of the corpus's own commits.
            (Some("elsewhere"), "elsewhere", 0),
        ] {
            let b = bless(&each_kind(since));
            assert_eq!(stamps(&b), [Some(after); 3], "{since:?}");
            assert_eq!(b.clocks_started, started, "{since:?}");
            let notes = b.violations.values().flatten();
            assert!(notes.clone().all(|e| e.note.as_deref() == Some("why")));
            // A second one finds every clock running.
            let again = bless(&b);
            assert_eq!(again.violations, b.violations);
            assert_eq!(again.clocks_started, 0);
        }
        // A new finding is stamped and is not one whose clock was started.
        let b = Baseline::blessed(
            &[mixed(&["found"])],
            &Baseline::default(),
            &commits(),
            &lost,
            &[],
        );
        assert_eq!((stamps(&b), b.clocks_started), (vec![Some("c6")], 0));
    }

    /// With no commit to stamp it with, an entry keeps what it has.
    #[test]
    fn a_bless_with_no_commits_takes_no_since_away() {
        let lost = BTreeSet::from(["gone".to_string()]);
        let held = each_kind(Some("gone"));
        let b = Baseline::blessed(&[mixed(&["found"])], &held, &[], &lost, &["unasked"]);
        assert_eq!(stamps(&b), [Some("gone"); 3]);
        assert_eq!(b.clocks_started, 0);
    }

    /// Each entry a blessing would leave in the file is named, and none of them fails the gate.
    /// The one that is fixed is stale, and a blessing takes it out.
    #[test]
    fn a_clock_that_is_gone_is_named_and_fails_nothing() {
        let checks = [mixed(&["found"])];
        let held = each_kind(Some("gone"));
        let lost = BTreeSet::from(["gone".to_string()]);
        let d = compare(&checks, &held, &commits(), &lost, &["unasked"]);
        let named: Vec<_> = d.lost.iter().map(|l| (&*l.check, &*l.node)).collect();
        assert_eq!(named, [("c", "n"), ("c", "n"), ("unasked", "m")]);
        assert_eq!(d.resolved.len(), 1);
        assert!(d.expired.is_empty() && d.introduced.is_empty(), "{d:?}");
        let said = d.lost_lines();
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(said[0].contains("3 baseline entry(ies)") && said[0].contains("--bless"));
        assert_eq!(said[3], "  [unasked] m — since gone");

        let d = Diff {
            lost: d.lost,
            ..Diff::default()
        };
        assert!(d.is_clean());
        let none = compare(&checks, &held, &commits(), &BTreeSet::new(), &["unasked"]);
        assert!(none.lost_lines().is_empty());
    }

    /// What a `since` can be, asked of a real history whose corpus sits at `at`.
    ///
    /// Gone is only what names no commit there: not one the corpus's own list leaves out, and not
    /// one written another way.
    #[test]
    fn only_a_since_that_names_no_commit_here_is_gone() {
        use crate::git::fixture::{commit_at, git, git_out, init, write};
        for at in ["", "below/"] {
            let tmp = tempfile::tempdir().unwrap();
            let top = tmp.path();
            let node = |name: &str| format!("{at}.yidam/corpus/concept/{name}.yml");
            let day = std::cell::Cell::new(1);
            let commit = |subject: &str| {
                day.set(day.get() + 1);
                let date = format!("2026-01-{:02}T00:00:00Z", day.get());
                git(top, &["add", "-A"]);
                commit_at(top, subject, &date);
                git_out(top, &["rev-parse", "HEAD"]).trim().to_string()
            };
            init(top);
            write(top, &node("a"), "class: concept\n");
            let first = commit("genesis: a");
            // Both branches make one change, so the merge takes the corpus whole from `main`, and
            // git follows only that parent.
            git(top, &["switch", "-q", "-c", "side"]);
            write(top, &node("b"), "class: concept\n");
            let side = commit("establish: b, there");
            git(top, &["switch", "-q", "main"]);
            write(top, &node("b"), "class: concept\n");
            commit("establish: b, here");
            git(top, &["merge", "-q", "--no-edit", "side"]);
            let merge = git_out(top, &["rev-parse", "HEAD"]).trim().to_string();
            write(top, "notes.md", "outside\n");
            let outside = commit("revise: notes");
            git(top, &["tag", "-a", "-m", "t", "marked", &first]);
            // Made here and left behind, as a rebase leaves one.
            git(top, &["switch", "-q", "--detach", &first]);
            write(top, &node("c"), "class: concept\n");
            let behind = commit("establish: c");
            git(top, &["switch", "-q", "main"]);

            let root = top.join(at);
            let listed = super::super::history::read_corpus_commits(&root).unwrap();
            for left_out in [&side, &merge, &outside] {
                assert!(!listed.contains(left_out), "{at}: {left_out}");
            }
            let held = |since: &[&str]| Baseline {
                violations: BTreeMap::from([(
                    "c".to_string(),
                    since
                        .iter()
                        .map(|s| Entry {
                            since: Some(s.to_string()),
                            ..Entry::default()
                        })
                        .collect(),
                )]),
                ..Baseline::default()
            };
            let absent = "0123456789012345678901234567890123456789";
            let lost = |root: &Path, since: &[&str]| -> Vec<String> {
                let listed = super::super::history::read_corpus_commits(root).unwrap();
                let lost = lost_clocks(root, [&held(since)], &listed);
                lost.into_iter().collect()
            };
            let upper = first.to_ascii_uppercase();
            let readable = [
                &*first,
                &side,
                &merge,
                &outside,
                &first[..9],
                &side[..9],
                "marked",
                &upper,
            ];
            assert_eq!(lost(&root, &readable), Vec::<String>::new(), "{at}");
            for gone in [
                absent,
                &absent[..9],
                &behind,
                &behind[..9],
                "by hand",
                "",
                "-n",
            ] {
                assert_eq!(lost(&root, &[gone, &first]), [gone], "{at}");
            }

            // While the branch it is on is being merged, it will be in the history.
            git(top, &["merge", "-q", "--no-commit", "--no-ff", &behind]);
            assert!(lost(&root, &[&behind, &behind[..9]]).is_empty(), "{at}");
            assert_eq!(lost(&root, &[absent]), [absent], "{at}");
            // And it has an age there, so its entry can expire and is paired by it.
            let listed = super::super::history::read_corpus_commits(&root).unwrap();
            assert!(listed.contains(&behind), "{at}");
            git(top, &["merge", "--abort"]);

            // A shallow clone holds none of them, and cannot say that any is gone.
            let shallow = tmp.path().join("shallow");
            let from = format!("file://{}", top.display());
            let to = shallow.display().to_string();
            git(top, &["clone", "-q", "--depth", "1", &from, &to]);
            assert!(crate::git::is_shallow(&shallow));
            assert!(
                lost(&shallow.join(at), &[absent, &first]).is_empty(),
                "{at}"
            );

            // Nor can a repository whose history git fails to walk.
            crate::git::fixture::lose(top, &first);
            assert!(lost_clocks(&root, [&held(&[absent])], &listed).is_empty());
        }
    }

    // ── what a blessing preserves ─────────────────────────────────────────────

    /// The mechanism. If `--bless` restamped `since`, the expiry would be cleared by the
    /// same command it is meant to constrain, and the baseline would be a permanent
    /// exemption wearing a deadline.
    #[test]
    fn blessing_again_carries_the_original_clock_forward() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        let first = Baseline::from_checks(&checks, &Baseline::default(), "c1", &[]);
        assert_eq!(
            first.violations["dangling-edge"][0].since.as_deref(),
            Some("c1")
        );

        let second = Baseline::from_checks(&checks, &first, "c6", &[]);
        assert_eq!(
            second.violations["dangling-edge"][0].since.as_deref(),
            Some("c1"),
            "re-blessing must not forgive the debt a second time"
        );
    }

    /// New debt is stamped with today even when it lands beside old debt. Otherwise a
    /// corpus could never accrue an entry with an honest start date.
    #[test]
    fn a_newly_blessed_entry_is_stamped_at_head() {
        let old = [err_check("dangling-edge", &["a.yml"])];
        let first = Baseline::from_checks(&old, &Baseline::default(), "c1", &[]);

        let both = [err_check("dangling-edge", &["a.yml", "b.yml"])];
        let second = Baseline::from_checks(&both, &first, "c6", &[]);
        let entries = &second.violations["dangling-edge"];
        assert_eq!(entries[0].since.as_deref(), Some("c1"), "a.yml is old debt");
        assert_eq!(entries[1].since.as_deref(), Some("c6"), "b.yml is new");
    }

    /// A node tripping one check twice takes two distinct stamps rather than both taking
    /// the first one's — the same multiset care the diff takes.
    #[test]
    fn a_node_tripping_one_check_twice_keeps_one_clock_per_occurrence() {
        let once = [err_check("dangling-edge", &["a.yml"])];
        let first = Baseline::from_checks(&once, &Baseline::default(), "c1", &[]);
        let twice = [err_check("dangling-edge", &["a.yml", "a.yml"])];
        let second = Baseline::from_checks(&twice, &first, "c6", &[]);
        let stamps: Vec<Option<&str>> = second.violations["dangling-edge"]
            .iter()
            .map(|e| e.since.as_deref())
            .collect();
        assert_eq!(stamps, vec![Some("c1"), Some("c6")]);
    }

    /// The one thing in this generated file a human wrote.
    #[test]
    fn blessing_preserves_the_corpus_own_argument_about_time() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        let previous = Baseline {
            expire_after: Some(200),
            ..Default::default()
        };
        let blessed = Baseline::from_checks(&checks, &previous, "c1", &[]);
        assert_eq!(blessed.expire_after, Some(200));
    }

    /// A repository with no history stamps nothing rather than inventing a clock.
    #[test]
    fn a_repository_with_no_commits_stamps_no_clock() {
        let checks = [err_check("dangling-edge", &["a.yml"])];
        let b = Baseline::from_checks(&checks, &Baseline::default(), "", &[]);
        assert_eq!(b.violations["dangling-edge"][0].since, None);
    }

    /// The file must round-trip: `expire_after` is read back, and an absent one stays
    /// absent rather than serializing as null.
    #[test]
    fn the_declared_expiry_survives_a_round_trip() {
        let mut b = aged_baseline(Some(150), "c1");
        let text = yidam_core::yaml::to_string(&b).unwrap();
        assert!(text.contains("expire_after: 150"), "{text}");
        assert_eq!(yidam_core::yaml::from_str::<Baseline>(&text).unwrap(), b);

        b.expire_after = None;
        let text = yidam_core::yaml::to_string(&b).unwrap();
        assert!(
            !text.contains("expire_after"),
            "absent stays absent: {text}"
        );
    }

    fn written(b: &Baseline) -> (tempfile::TempDir, String) {
        let tmp = tempfile::TempDir::new().unwrap();
        b.write(tmp.path()).unwrap();
        let text = std::fs::read_to_string(path(tmp.path())).unwrap();
        (tmp, text)
    }

    /// #3282: replaced whole, so a second name for the old file still holds all of it.
    #[test]
    fn a_baseline_is_replaced_and_not_written_over() {
        let (tmp, before) = written(&Baseline::default());
        let old = tmp.path().join("old");
        std::fs::hard_link(path(tmp.path()), &old).unwrap();
        let b = Baseline {
            expire_after: Some(3),
            ..Baseline::default()
        };
        b.write(tmp.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&old).unwrap(), before);
        assert_eq!(Baseline::load(tmp.path()).unwrap().expire_after, Some(3));
    }

    fn rewrite(root: &Path, text: &str) {
        std::fs::write(path(root), text).unwrap();
    }

    const ARGUMENT: &str = "# We inherited 40 dangling edges from the 2024 import.\n#\n#   Indented, and kept as written.\n";

    /// RFC-0066 §5.1: a bless keeps every line of the argument block, byte for byte.
    #[test]
    fn a_bless_keeps_the_argument_block_verbatim() {
        let (tmp, text) = written(&Baseline::default());
        rewrite(
            tmp.path(),
            &text.replacen(
                &format!("{ARGUMENT_LINE}\n"),
                &format!("{ARGUMENT_LINE}\n{ARGUMENT}"),
                1,
            ),
        );
        let loaded = Baseline::load(tmp.path()).unwrap();
        assert_eq!(loaded.argument, ARGUMENT);
        assert!(loaded.kept_unmatched.is_empty());

        let checks = [err_check("dangling-edge", &["a.yml"])];
        Baseline::from_checks(&checks, &loaded, "c1", &[])
            .write(tmp.path())
            .unwrap();
        let again = std::fs::read_to_string(path(tmp.path())).unwrap();
        assert!(
            again.starts_with(&format!("{HEADER}{ARGUMENT}")),
            "header, then the argument, then the body: {again}"
        );
        assert_eq!(Baseline::load(tmp.path()).unwrap().argument, ARGUMENT);
    }

    /// A file a previous release wrote has no argument line; its header is matched whole and
    /// dropped, and what follows it is the argument.
    #[test]
    fn a_header_a_release_wrote_is_matched_and_dropped() {
        for old in PREVIOUS_HEADERS {
            let tmp = tempfile::TempDir::new().unwrap();
            std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
            rewrite(tmp.path(), &format!("{old}{ARGUMENT}violations: {{}}\n"));
            let loaded = Baseline::load(tmp.path()).unwrap();
            assert_eq!(loaded.argument, ARGUMENT, "after {old}");
            assert!(loaded.kept_unmatched.is_empty());

            loaded.write(tmp.path()).unwrap();
            let text = std::fs::read_to_string(path(tmp.path())).unwrap();
            assert_eq!(text.matches("GENERATED").count(), 1, "one header: {text}");
        }
    }

    /// The header before this one has the argument line, and somebody deleted it. Its words are
    /// still a release's and not this repository's.
    #[test]
    fn a_header_that_lost_its_argument_line_is_still_a_releases() {
        let old = PREVIOUS_HEADERS[0];
        assert!(old.ends_with(&format!("{ARGUMENT_LINE}\n")) && old != HEADER);
        let without = old.replace(&format!("{ARGUMENT_LINE}\n"), "");
        let ours = ARGUMENT.lines().filter(|l| !matches!(*l, "" | "#"));
        for first in ["# Known", "# Formerly"] {
            let text = without.replacen("# Known", first, 1);
            let (argument, mut kept) =
                split_argument(&format!("{text}{ARGUMENT}violations: {{}}\n"));
            assert!(argument.ends_with(ARGUMENT), "{argument}");
            kept.retain(|l| !l.starts_with("# Formerly"));
            assert_eq!(kept, ours.clone().collect::<Vec<_>>());
        }
    }

    /// A header no release wrote keeps every comment line that is not a known header line,
    /// and lists them — so a lightly edited old header is not carried forward as argument.
    #[test]
    fn an_unmatched_header_keeps_its_lines_and_lists_them() {
        let edited = PREVIOUS_HEADERS[1].replacen("# Known", "# Formerly known", 1);
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
        rewrite(
            tmp.path(),
            &format!("{edited}# Ours: the import is being re-run.\nviolations: {{}}\n"),
        );
        let loaded = Baseline::load(tmp.path()).unwrap();
        assert_eq!(
            loaded.kept_unmatched,
            vec![
                "# Formerly known error-severity lint violations — this corpus's inherited debt."
                    .to_string(),
                "# Ours: the import is being re-run.".to_string(),
            ]
        );
        assert_eq!(
            loaded.argument,
            "# Formerly known error-severity lint violations — this corpus's inherited debt.\n\
             #\n\
             # Ours: the import is being re-run.\n"
        );
        // Written once, the file has the argument line and nothing is unmatched again.
        loaded.write(tmp.path()).unwrap();
        let reread = Baseline::load(tmp.path()).unwrap();
        assert!(reread.kept_unmatched.is_empty());
        assert_eq!(reread.argument, loaded.argument);
    }

    /// An unmatched block keeps a person's paragraph breaks, one separator per run, and none
    /// before the first kept line or after the last.
    #[test]
    fn an_unmatched_block_keeps_its_paragraphs() {
        let (argument, kept) = split_argument(
            "#\n# First paragraph.\n#\n#\n# Second paragraph.\n\n# Third.\n#\nviolations: {}\n",
        );
        assert_eq!(
            argument,
            "# First paragraph.\n#\n# Second paragraph.\n\n# Third.\n"
        );
        assert_eq!(kept.len(), 3);
    }

    /// A bless carries each entry's note by check and node, and drops the note with its entry.
    #[test]
    fn a_bless_carries_each_note() {
        let mut previous = baseline_of(&[("dangling-edge", "a.yml"), ("dangling-edge", "b.yml")]);
        previous.violations.get_mut("dangling-edge").unwrap()[0].note =
            Some("Waiting on the 2024 import.".into());
        previous.violations.get_mut("dangling-edge").unwrap()[1].note = Some("Fixed.".into());
        let checks = [err_check("dangling-edge", &["a.yml", "c.yml"])];
        let b = Baseline::from_checks(&checks, &previous, "c1", &[]);
        let notes: Vec<_> = b.violations["dangling-edge"]
            .iter()
            .map(|e| (e.node.as_str(), e.note.as_deref()))
            .collect();
        assert_eq!(
            notes,
            [
                ("a.yml", Some("Waiting on the 2024 import.")),
                ("c.yml", None)
            ]
        );
        let text = yidam_core::yaml::to_string(&b).unwrap();
        assert_eq!(
            text.matches("note:").count(),
            1,
            "absent stays absent: {text}"
        );
    }

    fn with_record(record: Option<&str>) -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join(".yidam/decisions");
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(body) = record {
            std::fs::write(
                dir.join("baseline-expiry.yml"),
                format!("summary: Eighty commits.\nrationale: The import.\n{body}"),
            )
            .unwrap();
        }
        tmp
    }

    fn expiring(after: Option<usize>, record: Option<&str>) -> Baseline {
        Baseline {
            expire_after: after,
            expire_record: record.map(str::to_string),
            ..Default::default()
        }
    }

    /// RFC-0066 §5.2, one test per row of the table.
    #[test]
    fn the_expiry_argument_reads_each_state() {
        let held = with_record(Some("expire_after: 80\n"));
        let root = held.path();
        assert_eq!(argument(root, &expiring(None, None)), Argument::Unset);
        assert_eq!(
            argument(root, &expiring(Some(80), Some("baseline-expiry"))),
            Argument::Argued {
                record: "baseline-expiry".into(),
                expire_after: 80
            }
        );
        assert_eq!(
            argument(root, &expiring(Some(120), Some("baseline-expiry"))),
            Argument::Disagrees {
                record: "baseline-expiry".into(),
                expire_after: 120,
                states: Some(80)
            }
        );
        assert_eq!(
            argument(root, &expiring(Some(80), None)),
            Argument::Unargued { expire_after: 80 }
        );
        assert_eq!(
            argument(root, &expiring(Some(80), Some("gone"))),
            Argument::NotHeld {
                record: "gone".into(),
                expire_after: Some(80)
            }
        );

        let silent = with_record(Some(""));
        assert_eq!(
            argument(silent.path(), &expiring(Some(80), Some("baseline-expiry"))),
            Argument::Disagrees {
                record: "baseline-expiry".into(),
                expire_after: 80,
                states: None
            },
            "a record that states no number does not argue one"
        );
    }

    /// Only a number its record states, or no number at all, passes the ratchet. One with no
    /// record was a warning before `cli/v0.40.0` (#3356).
    #[test]
    fn only_an_argued_expiry_passes_the_ratchet() {
        let clean = |argument| {
            Diff {
                argument,
                ..Default::default()
            }
            .is_clean()
        };
        assert!(clean(Argument::Unset));
        assert!(clean(Argument::Argued {
            record: "r".into(),
            expire_after: 80
        }));
        assert!(!clean(Argument::Unargued { expire_after: 80 }));
        assert!(!clean(Argument::NotHeld {
            record: "r".into(),
            expire_after: None
        }));
        assert!(!clean(Argument::Disagrees {
            record: "r".into(),
            expire_after: 80,
            states: None
        }));
        let said = Argument::Unargued { expire_after: 80 }.line().unwrap();
        for words in [
            "no decision record argues",
            ".yidam/decisions/",
            "`expire_after: 80`",
            "`expire_record`",
        ] {
            assert!(said.contains(words), "{words}: {said}");
        }
        assert!(!said.contains("warning"), "{said}");
    }

    /// A Markdown record states the number in its frontmatter.
    #[test]
    fn a_markdown_record_states_its_number_in_frontmatter() {
        assert_eq!(
            stated_expiry("---\nid: x\nexpire_after: 80\n---\n\n# Why\n"),
            Some(80)
        );
        assert_eq!(stated_expiry("summary: s\nexpire_after: 40\n"), Some(40));
        assert_eq!(stated_expiry("summary: s\n"), None);
        assert_eq!(
            stated_expiry("---\r\nid: x\r\nexpire_after: 80\r\n---\r\n\r\n# Why\r\n"),
            Some(80),
            "a CRLF checkout states the same number"
        );
        assert_eq!(
            stated_expiry("---\nid: x\nexpire_after: 80\n"),
            Some(80),
            "a header that never closes is read whole, as it was"
        );
        assert_eq!(
            stated_expiry("---\nid: x\n----: y\nexpire_after: 80\n---\n"),
            Some(80),
            "a line that only starts with three dashes does not close the header (#1618)"
        );
    }
}
