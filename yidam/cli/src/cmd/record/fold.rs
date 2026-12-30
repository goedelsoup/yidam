//! `yidam record --fold` — the consumption record, said by the history (#1018).
//!
//! `[serve] record` appends to a gitignored file, which was the right hot-path decision and
//! not the end state: *the history is the graph*, and a corpus that can say it was read only
//! from a file every `git clean` removes cannot say it from its history. This folds the file
//! into a tracked one and commits it.
//!
//! # What may author it
//!
//! RFC-0026 settled it before this existed: a run authors **operational** commits directly. A
//! record of what was retrieved is operational — closest to `index:` in the vocabulary's own
//! table — so the commit is `refresh:`, it lands on the current branch, and it is written
//! through [`crate::cmd::operational`], which classifies its own subject and refuses anything
//! epistemic before a byte is written. No new authority concept.
//!
//! # What the commit contains: a tally, not the lines
//!
//! [`COMMITTED`] holds a [`Tally`] — every count the report draws, merged exactly — and not the
//! raw lines. The lines are the evidence and the tally is what anyone reads, and folding the
//! lines would grow the history by one line per tool call forever, which is the cost `.jsonl`
//! was chosen to avoid. A tally grows with distinct things (tools, nodes, commits, empty
//! questions) and not with traffic. It also carries less than the lines do: a returned node
//! keeps a count and loses the call it came back with, so what reaches the history cannot
//! group one caller's answers together (see `tally.rs`).
//!
//! A question is named by a keyed digest, so that nobody can hash a guess and look for it here
//! (`key.rs`). A plain one an older fold left is keyed too.
//!
//! # What happens to the file: nothing
//!
//! It is never truncated or rotated. A fold that read and then truncated would lose any line a
//! concurrent server appended between the two — two servers can be appending to one corpus,
//! and `Record` opens `O_APPEND` precisely so they may. So the fold keeps a **watermark**
//! instead: [`Folded::sources`] maps each file, by its first call, to how many bytes of it are
//! already counted. A fold reads the file once, counts the complete lines past
//! the watermark, and moves the watermark to the end of the last complete line it read. A line
//! appended after that read, or half-written during it, is past the new watermark and is the
//! next fold's. Nothing is lost, and nothing is counted twice.
//!
//! The first call is the file's identity because nothing else about it is stable. A `git
//! clean` and a fresh server start a new file with a new first call, and the old watermark —
//! still in the map — names a file that no longer exists, which is harmless. A path or an
//! inode would name the new file with the old file's offset.
//!
//! The identity is a digest of when that call ran, what commit it answered from, which tool it
//! was and how long it took ([`source_of`]). Until #2552 it was a digest of the whole line, which
//! holds `args_digest`, so a guess at the first question could be checked against it. It is not
//! keyed under the secret, because a secret lost while the file survives would then lose the
//! watermark too, and every call in the file would be counted again. A fold replaces this file's
//! old identity with its new one at the same offset. Another working tree's old identity stays
//! until that tree folds: nothing here holds the line it was made from, and dropping it would
//! count that file twice.
//!
//! # An older binary refuses what this writes
//!
//! cli/v0.33.0 folds too, and would not know the new identity: it would count the whole file a
//! second time. So a new-style entry in `sources` is an object ([`Counted`]) where that binary
//! expects a number, and it reports that it cannot read the file.
//!
//! # A key a later yidam added is not dropped
//!
//! The file states no version, and a key this binary does not know is read past. A fold writes the
//! file whole, so it stops where there is such a key ([`refuse_unknown_keys`]). A fold with nothing
//! to write does not ask.
//!
//! The record still grows on disk. Deleting `calls.jsonl` after a fold loses nothing, and is the
//! operator's act rather than this command's, because only the operator knows no server is
//! writing to it. Deleting the directory also deletes the secret beside it, and every question
//! asked again then gets a new id.
//!
//! # What runs it
//!
//! Nothing schedules anything in this repository; `yidam run` and a cluster's steps are the
//! nearest things, and either can invoke this. It is safe on a clock for the reason every
//! operational writer here is: with nothing new to fold, and no plain digest left to key, it
//! writes nothing and commits nothing.
//!
//! One fold at a time is the caller's to arrange, as one `serve` per working tree is.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use super::key::Key;
use super::tally::{self, Asked, Gap, Retrieved, Tally, ToolTally};
use crate::cmd::operational::{Commit, Writer};
use crate::cmd::serve::record::PATH;
use crate::record_format::UnknownKeys;
use crate::report::Format;

/// The tracked file a fold writes, relative to the corpus root.
///
/// Beside `.yidam/record/` rather than in it, because that directory is gitignored by a rule
/// `serve` refuses to start without, and this file is the one that must be committed.
pub(crate) const COMMITTED: &str = ".yidam/consumption.json";

/// The author of a fold's commit. The tool performed the act; whoever ran it is the committer.
fn who() -> crate::git::Author {
    crate::git::author("record")
}

/// What [`COMMITTED`] holds.
///
/// Every field defaults, so a file written by an older binary reads as far as its keys go —
/// the rule the record's own reader follows, for the same reason: the file outlives the binary.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Folded {
    /// Each record file this corpus has folded, by [`source_of`], and the bytes of it counted.
    /// An older fold's entry is under [`old_source_of`] instead.
    pub sources: BTreeMap<String, Counted>,
    /// Everything counted so far.
    pub tally: Tally,
}

/// The bytes of one record file already counted.
///
/// An object where cli/v0.33.0 wrote a bare number, so that an older binary refuses the file
/// instead of counting a source it does not recognise from the beginning.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum Counted {
    Old(u64),
    Now(Upto),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Upto {
    pub bytes: u64,
}

impl Counted {
    fn bytes(self) -> u64 {
        match self {
            Self::Old(bytes) | Self::Now(Upto { bytes }) => bytes,
        }
    }
}

impl Folded {
    /// How many bytes of `text` are counted, under its identity now or its old one.
    fn counted(&self, text: &str) -> u64 {
        [source_of(text), old_source_of(text)]
            .into_iter()
            .flatten()
            .filter_map(|s| self.sources.get(&s))
            .map(|c| c.bytes())
            .max()
            .unwrap_or(0)
    }

    /// Whether `text` is still known here by the digest of its whole first line.
    fn knows_by_old(&self, text: &str) -> bool {
        source_of(text).is_some()
            && old_source_of(text).is_some_and(|old| self.sources.contains_key(&old))
    }

    /// Know `text` by its first call, `to` bytes of it counted.
    fn count(&mut self, text: &str, to: u64) {
        if let Some(source) = source_of(text) {
            if let Some(old) = old_source_of(text) {
                self.sources.remove(&old);
            }
            self.sources
                .insert(source, Counted::Now(Upto { bytes: to }));
        }
    }

    /// The part of `text` this fold has counted.
    pub fn folded<'a>(&self, text: &'a str) -> &'a str {
        text.get(..self.counted(text) as usize).unwrap_or(text)
    }

    /// What `text` holds past this fold's watermark for it — all of it, for a file this has
    /// never seen. A torn last line is included: the report counts it as unreadable, as it
    /// always has, and the fold does not take it.
    pub fn unfolded<'a>(&self, text: &'a str) -> &'a str {
        text.get(self.counted(text) as usize..).unwrap_or_default()
    }
}

/// Everything counted: the committed tally, and what `text` holds past it.
///
/// Keyed when this working tree has a secret, so that a question the history names by its keyed
/// id and a line not yet folded are one question. Without a secret nothing is keyed: the
/// history's ids are another tree's, and no digest here could be matched to them.
pub(crate) fn total(folded: Option<&Folded>, text: &str, key: Option<&Key>) -> Tally {
    let mut t = folded.map(|f| f.tally.clone()).unwrap_or_default();
    t.merge(&Tally::of_text(folded.map_or(text, |f| f.unfolded(text))));
    if let Some(key) = key {
        t.key(key);
    }
    t
}

/// The identity of a record file: a digest of its first readable call, or `None` before it has
/// one. See the module doc for why not a path, and why not the line.
///
/// Only what says nothing about the question. A field added here is one a guess can be checked
/// against, and one removed makes two files likelier to be taken for one.
pub(crate) fn source_of(text: &str) -> Option<String> {
    let first = text
        .split_inclusive('\n')
        .filter(|l| l.ends_with('\n'))
        .find_map(tally::parse)?;
    let call = serde_json::json!([first.at, first.commit, first.tool, first.ms]).to_string();
    Some(format!("call:{}", crate::deps::sha256_hex(call.as_bytes())))
}

/// The identity cli/v0.33.0 gave a record file: the digest of its first complete line.
fn old_source_of(text: &str) -> Option<String> {
    let end = text.find('\n')?;
    Some(format!(
        "sha256:{}",
        crate::deps::sha256_hex(&text.as_bytes()[..=end])
    ))
}

/// The committed fold, or `None` where there is none.
pub(crate) fn load(root: &Path) -> Result<Option<Folded>> {
    read(root)
}

/// [`COMMITTED`] as `T`, or `None` where there is none.
fn read<T: DeserializeOwned>(root: &Path) -> Result<Option<T>> {
    let path = root.join(COMMITTED);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => bail!("reading {} ({e})", path.display()),
    };
    serde_json::from_str(&text).map(Some).with_context(|| {
        format!(
            "{} is not a fold this binary can read.\n  It is a tracked file, so `git log -p \
             -- {COMMITTED}` shows what wrote it.",
            path.display()
        )
    })
}

/// Refuse to rewrite a file that holds a key this binary does not know (#3300): the write would
/// drop it, and the commit would record the loss as a refresh.
fn refuse_unknown_keys(root: &Path) -> Result<()> {
    let Some(held) = read::<Value>(root)? else {
        return Ok(());
    };
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    unknown_keys(&held)
        .refuse()
        .map_err(|e| crate::newer::explain(e.into(), &pin))
}

/// Each key of `held` that no type here takes, at every level a fold writes.
fn unknown_keys(held: &Value) -> UnknownKeys {
    fn note<T: DeserializeOwned>(unknown: &mut UnknownKeys, under: &str, at: &Value) {
        if let Some(object) = at.as_object() {
            unknown.note::<T>(under, object.keys().map(String::as_str));
        }
    }
    /// The values of a map whose keys are data: a tool, a source, a question.
    fn each(map: &Value) -> impl Iterator<Item = &Value> {
        map.as_object().into_iter().flat_map(|m| m.values())
    }
    let mut unknown = UnknownKeys::new(COMMITTED);
    let tally = &held["tally"];
    note::<Folded>(&mut unknown, "", held);
    for source in each(&held["sources"]) {
        note::<Upto>(&mut unknown, "sources.", source);
    }
    note::<Tally>(&mut unknown, "tally.", tally);
    note::<Retrieved>(&mut unknown, "tally.retrieved.", &tally["retrieved"]);
    for tool in each(&tally["tools"]) {
        note::<ToolTally>(&mut unknown, "tally.tools.", tool);
    }
    for gap in tally["gaps"].as_array().into_iter().flatten() {
        note::<Gap>(&mut unknown, "tally.gaps.", gap);
        for question in each(&gap["questions"]) {
            note::<Asked>(&mut unknown, "tally.gaps.questions.", question);
        }
    }
    unknown
}

/// One fold's worth of new lines.
#[derive(Debug, PartialEq)]
struct Step {
    source: String,
    from: u64,
    to: u64,
    tally: Tally,
}

/// What a fold of `text` over `folded` would add, or `None` when it would add nothing.
///
/// Only complete lines: everything up to the last newline in what was read. The rest is a
/// line a server is writing now, and it is the next fold's.
fn plan(text: &str, folded: &Folded) -> Result<Option<Step>> {
    let Some(source) = source_of(text) else {
        return Ok(None);
    };
    let complete = text.rfind('\n').map_or(0, |i| i + 1);
    let from = folded.counted(text);
    let Some(tail) = text.get(from as usize..complete) else {
        bail!(
            "{PATH} is shorter than the {from} bytes {COMMITTED} says were folded from it.\n  \
             The file was cut or rewritten after a fold, and counting from here would count \
             lines twice or not at all. Move it aside and let the server start a new one."
        );
    };
    let tally = Tally::of_text(tail);
    if tally.calls + tally.unreadable == 0 {
        return Ok(None);
    }
    Ok(Some(Step {
        source,
        from,
        to: complete as u64,
        tally,
    }))
}

/// The report, under one key, as every report is.
#[derive(Debug, Serialize)]
pub struct Report {
    pub fold: Outcome,
}

/// What one fold did.
#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    /// The file folded from, always [`PATH`].
    pub record: &'static str,
    /// The tracked file folded into, always [`COMMITTED`].
    pub path: &'static str,
    /// Calls this fold counted. Zero when there was nothing new.
    pub calls: usize,
    /// Lines this fold counted as unreadable.
    pub unreadable: usize,
    /// The bytes of the file this fold counted, `[from, to)`. Equal when nothing was.
    pub from: u64,
    pub to: u64,
    /// The `refresh:` commit, or null when there was nothing to write. A fold that counted no
    /// call still commits when it replaced plain digests with keyed ones.
    pub commit: Option<Commit>,
    /// Calls counted in the history after this fold, all folds together.
    pub total: usize,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What the body says where plain digests were replaced.
const REKEYED: &str = "Plain SHA-256 digests an earlier fold committed are replaced with ones a \
                       guess at a question cannot be checked against.";

/// The commit message: the subject names the calls, the body says where from. With no step the
/// commit only replaces plain digests, and says that.
fn message(step: Option<&Step>, rekeyed: bool) -> (String, String) {
    let Some(step) = step else {
        return (
            "refresh: key the digests in the consumption record".to_string(),
            format!("{REKEYED}\nNo call was counted into {COMMITTED}."),
        );
    };
    let subject = format!(
        "refresh: fold {} from the consumption record",
        plural(step.tally.calls, "call", "calls")
    );
    let mut body = format!(
        "Bytes {}..{} of {PATH} (source {}), counted into {COMMITTED}.",
        step.from, step.to, step.source
    );
    if step.tally.unreadable > 0 {
        let _ = write!(
            body,
            "\n{} could not be read and {} counted as unreadable.",
            plural(step.tally.unreadable, "line", "lines"),
            if step.tally.unreadable == 1 {
                "is"
            } else {
                "are"
            }
        );
    }
    if rekeyed {
        let _ = write!(body, "\n{REKEYED}");
    }
    (subject, body)
}

/// Fold what the file holds past the watermark into [`COMMITTED`], and commit it.
pub(crate) fn run(root: &Path) -> Result<Outcome> {
    let mut out = Outcome {
        record: PATH,
        path: COMMITTED,
        ..Outcome::default()
    };
    crate::cmd::operational::require_clean(root, &[COMMITTED.to_string()])?;
    let mut folded = load(root)?.unwrap_or_default();
    out.total = folded.tally.calls;

    let text = super::text(root)?.unwrap_or_default();
    let step = plan(&text, &folded)?;
    let at = folded.counted(&text);
    (out.from, out.to) = step.as_ref().map_or((at, at), |s| (s.from, s.to));
    let rekeyed = folded.tally.holds_plain() || folded.knows_by_old(&text);
    if step.is_none() && !rekeyed {
        return Ok(out);
    }
    refuse_unknown_keys(root)?;

    folded.count(&text, out.to);
    if let Some(step) = &step {
        folded.tally.merge(&step.tally);
        out.calls = step.tally.calls;
        out.unreadable = step.tally.unreadable;
    }
    // Only for a question there is: a corpus nobody was refused by needs no secret.
    if folded.tally.holds_plain() {
        folded.tally.key(&Key::load_or_create(root)?);
    }
    let mut json = serde_json::to_string_pretty(&folded)?;
    json.push('\n');
    let (subject, body) = message(step.as_ref(), rekeyed);
    let mut writer = Writer::WorkingTree;
    out.commit = writer.commit(
        root,
        who().pair(),
        &subject,
        &body,
        &[(COMMITTED.to_string(), json)],
    )?;
    out.total = folded.tally.calls;
    Ok(out)
}

pub(crate) fn render(o: &Outcome) -> String {
    match &o.commit {
        Some(c) if o.calls + o.unreadable == 0 => format!(
            "No new call to fold. The plain digests in {} are replaced: {} {}\n",
            o.path, c.sha, c.subject
        ),
        Some(c) => format!(
            "Folded {} from {} into {}: {} {}\n{} counted in the history now.\n",
            plural(o.calls, "call", "calls"),
            o.record,
            o.path,
            c.sha,
            c.subject,
            plural(o.total, "call is", "calls are"),
        ),
        None if o.to == 0 => format!(
            "Nothing to fold: {} is absent or holds no complete line. No commit was written.\n",
            o.record
        ),
        None => format!(
            "Nothing to fold: every complete line in {} is already in {}. No commit was \
             written.\n",
            o.record, o.path
        ),
    }
}

/// `yidam record --fold`.
pub fn fold(root: Option<&Path>, format: Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let report = Report { fold: run(&root)? };
    crate::report::finish(&root, format, report, |r| print!("{}", render(&r.fold)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: u64) -> String {
        format!(
            r#"{{"at":{n},"commit":"abc1234","tool":"retrieve","args_digest":"sha256:{n}","outcome":"ok","results":1,"node_ids":["concept/a"],"degraded":true,"rejected":false,"ms":{n}}}"#
        ) + "\n"
    }

    /// A line half-written while the fold reads is not taken, and the next fold takes it.
    #[test]
    fn a_torn_last_line_is_left_for_the_next_fold() {
        let whole = line(1) + &line(2);
        let torn = &whole[..whole.len() - 10];
        let step = plan(torn, &Folded::default()).unwrap().unwrap();
        assert_eq!(step.tally.calls, 1);
        assert_eq!(step.tally.unreadable, 0, "the torn line is not counted yet");
        assert_eq!(step.to as usize, line(1).len());

        let mut folded = Folded::default();
        folded.count(torn, step.to);
        folded.tally.merge(&step.tally);
        let next = plan(&whole, &folded).unwrap().unwrap();
        assert_eq!(next.tally.calls, 1);
        assert_eq!(next.from, step.to);
    }

    /// The report over a fold and the file is the report over the file alone: the fold moved
    /// where a call is counted, not how often.
    #[test]
    fn folding_does_not_change_the_count() {
        let text = line(1) + &line(2) + &line(3);
        let step = plan(&text[..line(1).len() + 5], &Folded::default())
            .unwrap()
            .unwrap();
        let mut folded = Folded::default();
        folded.count(&text, step.to);
        folded.tally.merge(&step.tally);
        assert_eq!(folded.unfolded(&text), line(2) + &line(3));

        let mut both = folded.tally.clone();
        both.merge(&Tally::of_text(folded.unfolded(&text)));
        assert_eq!(both, Tally::of_text(&text));
        assert_eq!(total(Some(&folded), &text, None), both);
    }

    /// Every object a fold writes, at every level. A key put in one is kept by the write, or it
    /// stops the parse, or it is refused. A type added inside the tally and left out of
    /// [`unknown_keys`] fails here.
    #[test]
    fn a_key_no_type_takes_is_refused_wherever_a_write_would_drop_it() {
        let refused = r#"{"at":3,"commit":"abc1234","tool":"query","args_digest":"sha256:3","outcome":"ok","results":0,"node_ids":[],"why_empty":{"code":"class-unpopulated","class":"note"},"rejected":false,"ms":3}"#;
        let text = line(1) + refused + "\n";
        let mut folded = Folded::default();
        folded.count(&text, text.len() as u64);
        folded.tally = Tally::of_text(&text);
        let written = serde_json::to_value(&folded).unwrap();
        assert_eq!(unknown_keys(&written).refuse(), Ok(()));

        let mut at = vec![String::new()];
        let mut dropped = Vec::new();
        while let Some(pointer) = at.pop() {
            let below: Vec<String> = match written.pointer(&pointer).unwrap() {
                Value::Object(o) => o.keys().map(|k| k.replace('/', "~1")).collect(),
                Value::Array(a) => (0..a.len()).map(|i| i.to_string()).collect(),
                _ => continue,
            };
            at.extend(below.iter().map(|k| format!("{pointer}/{k}")));
            let mut later = written.clone();
            let Some(object) = later.pointer_mut(&pointer).unwrap().as_object_mut() else {
                continue;
            };
            object.insert("9".to_string(), 1.into());
            let Ok(read) = serde_json::from_value::<Folded>(later.clone()) else {
                continue;
            };
            if serde_json::to_value(&read).unwrap() != later {
                let said = unknown_keys(&later).refuse().expect_err(&pointer);
                assert!(said.to_string().contains("9`"), "{pointer}: {said}");
                dropped.push(pointer);
            }
        }
        // The file, a source, the tally, what was retrieved, two tools, a gap and its question.
        assert_eq!(dropped.len(), 8, "{dropped:#?}");
    }

    /// Nothing new is no step, and so no commit.
    #[test]
    fn a_folded_file_has_nothing_to_fold() {
        let text = line(1);
        let step = plan(&text, &Folded::default()).unwrap().unwrap();
        let mut folded = Folded::default();
        folded.count(&text, step.to);
        assert_eq!(plan(&text, &folded).unwrap(), None);
        assert_eq!(plan("", &folded).unwrap(), None);
        assert_eq!(plan("{\"no newline yet", &folded).unwrap(), None);
    }

    /// A new file — a `git clean` and a fresh server — is a new source, counted from zero.
    #[test]
    fn a_new_file_is_a_new_source() {
        let old = line(1) + &line(2);
        let step = plan(&old, &Folded::default()).unwrap().unwrap();
        let mut folded = Folded::default();
        folded.count(&old, step.to);

        let new = line(9);
        let step = plan(&new, &folded).unwrap().unwrap();
        assert_eq!(step.from, 0);
        assert_eq!(step.tally.calls, 1);
    }

    /// A file cut below its watermark is refused rather than counted from a guess.
    #[test]
    fn a_file_shorter_than_its_watermark_is_refused() {
        let text = line(1) + &line(2);
        let mut folded = Folded::default();
        folded.count(&text, (text.len() + 40) as u64);
        let err = plan(&text, &folded).unwrap_err();
        assert!(err.to_string().contains("is shorter than"), "{err}");
    }

    #[test]
    fn the_subject_names_the_calls_and_is_operational() {
        let text = line(1) + &line(2) + "torn\n";
        let step = plan(&text, &Folded::default()).unwrap().unwrap();
        let (subject, body) = message(Some(&step), false);
        assert_eq!(subject, "refresh: fold 2 calls from the consumption record");
        assert!(crate::cmd::operational::is_operational(&subject));
        assert!(body.contains("1 line could not be read"), "{body}");
    }

    /// An older fold's file, missing keys, still reads.
    #[test]
    fn a_fold_missing_keys_still_reads() {
        let f: Folded = serde_json::from_str(r#"{"tally":{"calls":3}}"#).unwrap();
        assert_eq!(f.tally.calls, 3);
        assert!(f.sources.is_empty());
    }

    #[test]
    fn the_prose_says_whether_anything_was_committed() {
        let mut o = Outcome {
            record: PATH,
            path: COMMITTED,
            ..Outcome::default()
        };
        assert!(
            render(&o).contains("holds no complete line"),
            "{}",
            render(&o)
        );
        (o.from, o.to) = (90, 90);
        assert!(render(&o).contains("already in .yidam/consumption.json"));
        o.calls = 1;
        o.total = 4;
        o.commit = Some(Commit {
            sha: "abc1234".into(),
            subject: "refresh: fold 1 call from the consumption record".into(),
        });
        let text = render(&o);
        assert!(
            text.starts_with("Folded 1 call from .yidam/record/calls.jsonl into"),
            "{text}"
        );
        assert!(
            text.contains("4 calls are counted in the history now."),
            "{text}"
        );
    }

    /// What cli/v0.33.0 committed: a bare number under the digest of the whole first line.
    fn folded_before(text: &str, upto: usize) -> Folded {
        let mut f = Folded::default();
        f.sources
            .insert(old_source_of(text).unwrap(), Counted::Old(upto as u64));
        f.tally = Tally::of_text(&text[..upto]);
        f
    }

    /// A file an older fold counted is still counted, and is known by its new identity after.
    #[test]
    fn an_older_folds_watermark_is_kept_and_renamed() {
        let text = line(1) + &line(2);
        let mut folded = folded_before(&text, line(1).len());
        let step = plan(&text, &folded).unwrap().unwrap();
        assert_eq!((step.from as usize, step.tally.calls), (line(1).len(), 1));
        assert!(folded.knows_by_old(&text));
        let theirs = ("sha256:another-tree".to_string(), Counted::Old(7));
        folded.sources.extend([theirs.clone()]);

        folded.count(&text, step.to);
        assert!(!folded.knows_by_old(&text));
        assert_eq!(plan(&text, &folded).unwrap(), None);
        let now = Counted::Now(Upto { bytes: step.to });
        assert_eq!(
            folded.sources,
            BTreeMap::from([(source_of(&text).unwrap(), now), theirs])
        );
    }

    /// A guess at the first question must not be checkable against the file's identity.
    #[test]
    fn a_source_does_not_depend_on_the_question() {
        let asked = line(1);
        let other = asked
            .replace("sha256:1", "sha256:2")
            .replace(r#""results":1"#, r#""results":0,"words":["x"],"class":"c""#)
            .replace("concept/a", "concept/b");
        assert_ne!(asked, other);
        assert_eq!(source_of(&asked), source_of(&other));
        assert_ne!(source_of(&line(1)), source_of(&line(2)));
        // An unreadable first line may be a piece of one that names its question.
        assert_eq!(source_of("torn\n"), None);
        assert_eq!(
            source_of(&("torn\n".to_string() + &asked)),
            source_of(&asked)
        );
    }

    /// cli/v0.33.0 would not know the new identity and would count the file again. Its
    /// `sources` is a map of numbers, so it has to fail to read this instead.
    #[test]
    fn an_older_binary_refuses_a_new_source() {
        let mut folded = Folded::default();
        folded.count(&line(1), 9);
        let json = serde_json::to_value(&folded).unwrap();
        let older = serde_json::from_value::<BTreeMap<String, u64>>(json["sources"].clone());
        assert!(older.is_err(), "{json:#}");
        assert_eq!(serde_json::from_value::<Folded>(json).unwrap(), folded);
    }

    #[test]
    fn a_fold_that_only_replaces_digests_says_so() {
        let (subject, body) = message(None, true);
        assert!(crate::cmd::operational::is_operational(&subject));
        assert!(body.contains("No call was counted"), "{body}");
        let o = Outcome {
            path: COMMITTED,
            commit: Some(Commit {
                sha: "abc1234".into(),
                subject,
            }),
            ..Outcome::default()
        };
        assert!(
            render(&o).starts_with("No new call to fold."),
            "{}",
            render(&o)
        );
    }
}
