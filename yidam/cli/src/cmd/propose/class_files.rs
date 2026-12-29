//! A `close:` for a record in a class file whose finding is gone (RFC-0020's amendment).
//!
//! [`super::plan`] closes the ones on nodes and catalog entries. A class file is held to a
//! stricter reading in two ways, because it is a file a person writes by hand.
//!
//! # When the finding is gone
//!
//! A usage gap is gone when the corpus filled it, which [`usage::filled`] asks of the corpus and
//! of nothing else. A lint finding is gone when no check reports it, at any severity: one a
//! baseline forgives is still reported. A check this run did not ask, or does not know, says
//! nothing either way, so its record stands. A reader's doubt is one of those.
//!
//! # What may be removed
//!
//! A record whose id is the digest of its own words, out of a block that is byte for byte what
//! [`findings::write`] makes of its records: what [`by_hand::remove`] takes.

use std::collections::BTreeSet;

use super::draft::{self, Change, Proposal, Verb};
use super::{by_hand, usage, Drafts};
use crate::cmd::lint::model::Check;
use crate::corpus::{Class, Corpus};
use crate::findings::{self, Finding};

/// Draft a `close:` for every record in a class file whose finding is gone.
pub(super) fn closes(corpus: &Corpus, checks: &[Check], drafts: &mut Drafts) {
    let asked: BTreeSet<&str> = checks.iter().map(|c| c.id).collect();
    let reported: BTreeSet<(&str, &str)> = checks
        .iter()
        .flat_map(|c| c.violations.iter().map(move |v| (c.id, v.node.as_str())))
        .collect();
    for class in corpus.classes() {
        for record in findings::parse(&drafts.text(&class.rel)) {
            let check = record.check.as_str();
            let gone = if check.starts_with(usage::PREFIX) {
                usage::filled(corpus, check).unwrap_or(false)
            } else {
                asked.contains(check) && !reported.contains(&(check, class.rel.as_str()))
            };
            // A standing other than `open` is one a person gave it.
            if gone && record.is_open() && !drafts.declined(check, &class.rel) {
                close(class, &record, drafts);
            }
        }
    }
}

fn close(class: &Class, record: &Finding, drafts: &mut Drafts) {
    let (check, node) = (record.check.as_str(), class.rel.as_str());
    let Some(content) = by_hand::remove(&drafts.text(node), record) else {
        return drafts.skip(check, node, by_hand::is_a_persons(&record.id));
    };
    let why = if check.starts_with(usage::PREFIX) {
        "The corpus has filled the gap this question asked about"
    } else {
        "`yidam lint` no longer reports the finding this question carried"
    };
    drafts.push(Proposal {
        verb: Verb::Close,
        subject: format!(
            "{} — {}",
            class.name,
            draft::subject_tail(
                &format!("the [{check}] finding is gone"),
                class.name.chars().count() + 10
            )
        ),
        body: format!(
            "{}\n\n{why}. Removing finding `{}` from `{node}` retires the question `yidam \
             propose` opened. It does not decide that the question was answered. No declaration \
             changed.",
            record.detail, record.id
        ),
        check: check.into(),
        node: node.into(),
        detail: record.detail.clone(),
        changes: vec![Change::Write {
            path: node.into(),
            content,
        }],
    });
}

#[cfg(test)]
mod tests;
