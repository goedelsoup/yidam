//! Whether a commit is one `yidam propose` could have drafted, read off the commit alone.
//!
//! A server off loopback drafts proposals and holds no write key; `cluster land --drafts` holds
//! the key and trusts nothing the server says about a draft (RFC-0029 §2.2, #429). This is what
//! it asks of each commit. It lives beside the drafters because it is their mirror: an act
//! added to [`super::draft`] that this does not know is refused by every lander.
//!
//! # What it holds, and what it cannot
//!
//! It holds the *shape* of each act: which verb, one path, and a change that is exactly the
//! one the verb makes. So a draft cannot carry a rewritten claim, a new node or an edit
//! beside the record.
//!
//! It does not run `lint` again, so it cannot say that a finding is true. A server that lies
//! can put words of its choosing in a finding record. They land on `propose/*`, where a person
//! reads them, and nowhere else.

use super::draft::{self, Verb};
use super::{by_hand, ontology, usage};
use crate::config::ProposeConfig;
use crate::findings::{self, READER_DOUBT};

/// One commit of a draft, as the lander read it from git.
pub(crate) struct Commit<'a> {
    pub message: &'a str,
    /// The commit the draft was made at, in full.
    pub base: &'a str,
    /// The one path the commit touches.
    pub path: &'a str,
    pub before: &'a str,
    /// `None` where the commit deletes the path.
    pub after: Option<&'a str>,
}

/// What a draft may write.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Instance,
    Class,
    Entry,
    /// A decision record. A draft there adds one question or removes one, and the rest of the
    /// file is a person's ([`by_hand`], #2963).
    Decision,
}

impl Kind {
    /// The kind of `path`, or `None` where every lander refuses a draft on it. The drafter asks
    /// too, so that it makes no draft a lander would not take.
    pub fn of(path: &str) -> Option<Self> {
        if path.starts_with(".yidam/corpus/") {
            return match path {
                p if p.ends_with(".ont.yml") => Some(Self::Class),
                p if p.ends_with(".yml") => Some(Self::Instance),
                _ => None,
            };
        }
        if let Some(name) = path.strip_prefix(".yidam/decisions/") {
            // What [`crate::walk::walk_decision_files`] reads: the generated log is Markdown.
            return (name.ends_with(".yml") && !name.contains('/')).then_some(Self::Decision);
        }
        (path.starts_with(".yidam/catalog/") && path.ends_with(".md")).then_some(Self::Entry)
    }
}

/// Refuse `commit` unless it is one of the four acts and does what that act does.
///
/// `licences` are the corpus's own thresholds, at the tip of its branch. An act a corpus never
/// licensed is refused, since no `propose` over that corpus drafts it.
pub(crate) fn check(commit: &Commit, licences: &ProposeConfig) -> Result<(), String> {
    let (verb, check) = said(commit)?;
    let path = commit.path;
    let Some(kind) = Kind::of(path) else {
        return Err(format!(
            "`{}:` touches {path:?}, which is not a node, a class, a catalog entry or a decision \
             record",
            verb.as_str()
        ));
    };
    let (instance, class_file) = (kind == Kind::Instance, kind == Kind::Class);
    match (verb, commit.after) {
        (Verb::Withdraw, None) if instance => {
            licensed(licences.withdraw_uncited_after, "withdraw_uncited_after")
        }
        (Verb::Withdraw, _) => Err(format!(
            "a `withdraw:` deletes one node, and this one does something else to {path:?}"
        )),
        (_, None) => Err(format!(
            "`{}:` deletes {path:?}, and only `withdraw:` deletes",
            verb.as_str()
        )),
        (Verb::Open, Some(after)) => {
            if check.starts_with(usage::PREFIX) {
                licensed(licences.open_gap_after, "open_gap_after")?;
            }
            opens(commit, check, after, kind)
        }
        (Verb::Close, Some(after)) => closes(commit, check, after, kind),
        (Verb::Revise, Some(after)) => {
            licensed(licences.revise_class_after, "revise_class_after")?;
            if class_file && ontology::only_declares(check, commit.before, after) {
                Ok(())
            } else {
                Err(format!(
                    "a `revise:` adds the one declaration its `Finding:` names to a class file, \
                     and this one changes {path:?} in some other way"
                ))
            }
        }
    }
}

fn licensed(threshold: Option<usize>, key: &str) -> Result<(), String> {
    match threshold {
        Some(_) => Ok(()),
        None => Err(format!(
            "it is a proposal this corpus never licensed: `[propose] {key}` is not set"
        )),
    }
}

/// The verb and the check a message names, once its shape is [`draft::Proposal::message`]'s.
fn said<'a>(commit: &Commit<'a>) -> Result<(Verb, &'a str), String> {
    let subject = commit.message.lines().next().unwrap_or("");
    // Held to the four words, and not to the epistemic class: a verb outside the vocabulary
    // reads as epistemic, so a class check alone would take a `chore:`.
    let verb = [Verb::Withdraw, Verb::Open, Verb::Close, Verb::Revise]
        .into_iter()
        .find(|v| {
            subject
                .strip_prefix(v.as_str())
                .is_some_and(|r| r.starts_with(": "))
        })
        .ok_or_else(|| {
            "its subject is not an `open:`, `close:`, `withdraw:` or `revise:`, and `propose` \
             drafts nothing else"
                .to_string()
        })?;
    let trailers = commit
        .message
        .trim_end()
        .rsplit("\n\n")
        .next()
        .unwrap_or("");
    let shape = || {
        "its message does not end in the `Finding:` and `Proposed-from:` lines `propose` writes"
            .to_string()
    };
    let mut lines = trailers.lines();
    let (Some(finding), Some(from), None) = (lines.next(), lines.next(), lines.next()) else {
        return Err(shape());
    };
    let (check, node) = finding
        .strip_prefix("Finding: ")
        .and_then(|f| f.split_once(' '))
        .ok_or_else(shape)?;
    let from = from.strip_prefix("Proposed-from: ").ok_or_else(shape)?;
    if from.len() < 4 || !commit.base.starts_with(from) {
        return Err("its `Proposed-from:` names a commit other than its base".to_string());
    }
    if node != commit.path {
        return Err(format!(
            "its `Finding:` names a node other than {:?}, which is what it changes",
            commit.path
        ));
    }
    Ok((verb, check))
}

/// Exactly one record added, in this tool's own bytes, and nothing else.
fn opens(commit: &Commit, check: &str, after: &str, kind: Kind) -> Result<(), String> {
    if check == READER_DOUBT {
        return Err("it records a reader's doubt, which is not drafted off loopback".to_string());
    }
    let not_one = || {
        format!(
            "an `open:` adds one finding record to {:?} and touches nothing else, and this one \
             does not",
            commit.path
        )
    };
    let (held, unread) = findings::parse_reporting(commit.before);
    if unread.is_some() {
        return Err(not_one());
    }
    let mut new = findings::parse(after)
        .into_iter()
        .filter(|f| !held.contains(f));
    let (Some(record), None) = (new.next(), new.next()) else {
        return Err(not_one());
    };
    let added = match kind {
        Kind::Decision => by_hand::add(commit.before, &record),
        _ => findings::add(commit.before, &record),
    };
    if added.as_deref() != Some(after) {
        return Err(not_one());
    }
    let ours = record.check == check
        && record.id_is_ours()
        && record.is_open()
        && record.opened_at.len() >= 4
        && commit.base.starts_with(&record.opened_at);
    if !ours {
        return Err(
            "the record it adds is not the finding its message names, opened at its base"
                .to_string(),
        );
    }
    carries(commit, &record.detail)
}

/// Exactly one record or paragraph this tool wrote removed, and nothing else.
fn closes(commit: &Commit, check: &str, after: &str, kind: Kind) -> Result<(), String> {
    if check == READER_DOUBT {
        return Err(
            "it removes a reader's doubt, which only a person closes (RFC-0088)".to_string(),
        );
    }
    let record = findings::parse(commit.before)
        .into_iter()
        .filter(|f| f.check == check)
        // A class file is a person's by hand, so only a record as this tool wrote it goes.
        .filter(|f| kind != Kind::Class || (f.is_open() && f.id_is_ours()))
        .find(|f| {
            let removed = match kind {
                Kind::Decision => by_hand::remove(commit.before, f),
                _ => findings::remove(commit.before, &f.id),
            };
            removed.as_deref() == Some(after)
        });
    if let Some(record) = record {
        return carries(commit, &record.detail);
    }
    let paragraph = super::paragraphs(kind, commit.before)
        .into_iter()
        .find(|m| m.check == check && draft::strip(commit.before, m) == after);
    match paragraph {
        Some(m) => carries(commit, &m.text),
        None => Err(format!(
            "a `close:` removes one question `propose` opened in {:?} and touches nothing \
             else, and this one does not",
            commit.path
        )),
    }
}

/// [`draft::Proposal::carries`] over a message already wrapped.
fn carries(commit: &Commit, detail: &str) -> Result<(), String> {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let detail = flat(detail);
    if !detail.is_empty() && flat(commit.message).contains(&detail) {
        return Ok(());
    }
    Err("its message does not quote the finding it carries".to_string())
}

#[cfg(test)]
mod tests;
