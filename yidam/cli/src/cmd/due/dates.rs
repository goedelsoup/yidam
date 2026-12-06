//! The ninth clock: does a node carry a date that falls inside a declared window? (RFC-0090,
//! #2297)
//!
//! Every other clock reads an age the repository keeps about itself — a source's, a question's,
//! a phase's, a pin's. A renewal or a filing date is not one of those. It is a property a node
//! carries about the world, and nothing compared it with today: `query` takes a literal date,
//! so asking what renews in the next ninety days meant computing the date by hand, every day.
//!
//! # The declaration is the window
//!
//! `[[due.dates]]` names a class, a `date` property on it and `within`, a count of days. The
//! clock computes one date from them, `today + within`, and from there on it asks what `query`
//! asks: a node is owed when [`compare_dates`] puts its value on or before that date. So the
//! row is exactly the answer to `class[property<=HORIZON]`, and a date written to the year or
//! the month is compared at the precision the two share (RFC-0018), as `query` compares it.
//! There is one rule for ordering dates in this binary and this clock adds no second.
//!
//! # A lapsed date is still owed
//!
//! A date already past is inside every window. Leaving it out would make the worklist shrink
//! on the day a renewal was missed, which is the day it matters most.
//!
//! So nothing here discharges a subject by waiting. Three things do, and each is a commit: the
//! date moves past the window, the property is removed, or the instance ends. The third reads
//! the class's own `interval:` declaration — an instance whose `end` date has passed no longer
//! holds, and owes nothing on a date it carried while it did. Two limits keep that from going
//! quiet too early:
//!
//! - **An end this coarse has not passed.** `ended: 2026` read on 1 March 2026 compares equal
//!   at the shared precision, and says only that the instance ends some time this year.
//! - **The watched date is never its own end.** Where `property` is the interval's `end`, the
//!   date and the ending are one fact, and a date that discharged itself by passing would be
//!   the shrinking worklist again.
//!
//! # What it does not read
//!
//! This repository's nodes only. A dependency's obligations are its own, and its own `due`
//! reads them. And no node is read as owing where the table is one the corpus cannot back: a
//! class it does not define, or a property not declared `type: date`, is reported on the row
//! as unmeasured rather than read as zero owed.

use std::cmp::Ordering;
use std::fmt::Write as _;
use std::path::Path;

use super::{Actor, Clock, State};
use crate::config::DatesConfig;
use crate::corpus::value::{compare_dates, iso_date_parts};
use crate::corpus::{Corpus, Node};
use crate::universal::Universal;

/// One owed node: the value it is owed on, where it is, and the line a reader is shown.
struct Subject {
    value: String,
    at: String,
    line: String,
}

/// What one `[[due.dates]]` table came to.
enum Reading {
    /// The corpus cannot back the table, and why.
    Unread(String),
    Measured {
        /// Instances of the class carrying at least one date under the property.
        dated: usize,
        /// Those owed, earliest first.
        owed: Vec<Subject>,
        /// Instances carrying a value there that is not a date.
        not_dates: usize,
        /// Instances left out because their declared interval has ended.
        ended: usize,
    },
}

/// A day count as `YYYY-MM-DD`.
fn iso(days: i64) -> String {
    let (y, m, d) = crate::dates::civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Whether `value` is on or before `limit` at the precision the two share.
fn on_or_before(value: &str, limit: &str) -> bool {
    matches!(
        compare_dates(value, limit),
        Some(Ordering::Less | Ordering::Equal)
    )
}

/// Whether the instance's declared interval has ended by `today`.
///
/// Strictly before today at any precision, or on it at day precision: `end` is exclusive, so
/// an instance ending today no longer holds today. A coarser end that today falls inside has
/// not been shown to have passed — see the module header.
fn has_ended(node: &Node, end: &str, today: &str) -> bool {
    crate::cmd::query::exec::node_scalars(node, end)
        .iter()
        .any(|v| match compare_dates(v, today) {
            Some(Ordering::Less) => true,
            Some(Ordering::Equal) => iso_date_parts(v.trim()).is_some_and(|p| p.len() == 3),
            _ => false,
        })
}

/// How far `value` is from `today`, in the words a subject line ends with. `None` for a date
/// coarser than a day, or one the calendar does not hold: there is no count to give.
fn distance(value: &str, today: i64) -> Option<String> {
    let days = crate::dates::days_from_civil_str(value)? - today;
    Some(match days {
        0 => "today".to_string(),
        d if d > 0 => format!("in {d} day(s)"),
        d => format!("lapsed {} day(s) ago", -d),
    })
}

/// Read one table against the corpus.
fn read(decl: &DatesConfig, corpus: &Corpus, universal: &Universal, today: i64) -> Reading {
    let (class, property) = (decl.class.trim(), decl.property.trim());
    let Some(defined) = corpus.classes().iter().find(|c| c.name == class) else {
        return Reading::Unread(format!("this corpus defines no class `{class}`"));
    };
    match universal.declared_type_for(Some(defined), property) {
        Some("date") => {}
        Some(other) => {
            return Reading::Unread(format!("`{property}` is declared `{other}`, not `date`"));
        }
        None => {
            return Reading::Unread(format!(
                "neither `{class}` nor universal.yml declares `{property}`"
            ));
        }
    }

    let horizon = iso(today + i64::from(decl.within));
    let now = iso(today);
    // The watched date is never its own end: see the module header.
    let end = defined
        .interval
        .as_ref()
        .map(|i| i.end.as_str())
        .filter(|end| *end != property);

    let (mut dated, mut not_dates, mut ended) = (0usize, 0usize, 0usize);
    let mut owed = Vec::new();
    for node in corpus
        .nodes()
        .iter()
        .filter(|n| crate::paths::class_of_path(&n.path) == class)
    {
        let values = crate::cmd::query::exec::node_scalars(node, property);
        let dates: Vec<&str> = values
            .iter()
            .map(|v| v.trim())
            .filter(|v| iso_date_parts(v).is_some())
            .collect();
        if dates.len() < values.len() {
            not_dates += 1;
        }
        if dates.is_empty() {
            continue;
        }
        dated += 1;
        // One subject per node, on the earliest date it is owed on: a list of three renewals
        // is one node to open.
        let Some(value) = dates
            .iter()
            .filter(|v| on_or_before(v, &horizon))
            .min()
            .copied()
        else {
            continue;
        };
        if end.is_some_and(|end| has_ended(node, end, &now)) {
            ended += 1;
            continue;
        }
        let at = crate::paths::slash_str(&node.rel);
        let at = at.strip_prefix(".yidam/corpus/").unwrap_or(&at).to_string();
        let mut line = format!("{at} — `{property}` {value}");
        if let Some(distance) = distance(value, today) {
            let _ = write!(line, ", {distance}");
        }
        owed.push(Subject {
            value: value.to_string(),
            at,
            line,
        });
    }
    owed.sort_by(|a, b| (&a.value, &a.at).cmp(&(&b.value, &b.at)));
    Reading::Measured {
        dated,
        owed,
        not_dates,
        ended,
    }
}

/// Read every `[[due.dates]]` table, and fold them into the one clock.
pub(crate) fn clock(root: &Path, decls: &[DatesConfig], today: i64) -> Clock {
    const Q: &str = "Does a node carry a date that falls inside a declared window?";
    // Before the corpus is opened: a repository that declared no date pays for no read.
    if decls.is_empty() {
        return Clock::new(Clock::DATES, Q, State::Undeclared, "no date declared").unset(
            "`[[due.dates]]` in .yidam/config.toml — a class, a `date` property on it, and \
             how many days ahead to look",
        );
    }
    let interval = match decls.len() {
        1 => "[[due.dates]]".to_string(),
        n => format!("[[due.dates]] × {n}"),
    };

    let corpus = Corpus::open(root);
    let universal = Universal::load(root);
    let mut parts = Vec::new();
    let mut subjects = Vec::new();
    let mut unmeasured = 0usize;
    for decl in decls {
        let label = format!("{}.{}", decl.class.trim(), decl.property.trim());
        match read(decl, &corpus, &universal, today) {
            Reading::Unread(why) => {
                unmeasured += 1;
                parts.push(format!("{label}: {why}"));
            }
            Reading::Measured {
                dated,
                owed,
                not_dates,
                ended,
            } => {
                let mut p = format!(
                    "{label}: {} of {dated} within {} day(s), by {}",
                    owed.len(),
                    decl.within,
                    iso(today + i64::from(decl.within))
                );
                if ended > 0 {
                    let _ = write!(p, ", {ended} ended");
                }
                if not_dates > 0 {
                    // A value nobody could order is not a value shown to be outside the window.
                    unmeasured += 1;
                    let _ = write!(p, ", {not_dates} not a date");
                }
                parts.push(p);
                subjects.extend(owed.into_iter().map(|s| s.line));
            }
        }
    }
    let detail = parts.join("; ");

    if !subjects.is_empty() {
        let mut clock = Clock::new(Clock::DATES, Q, State::Due, detail)
            .at(interval)
            // Not `propose`. What a date is moved to is the outcome of the act it names — a
            // renewal made, a filing sent — and a drafted commit bumping it would discharge
            // the clock with nothing done.
            .owing(
                subjects.len(),
                "see to each node below, and commit the date it moves to — a date stays owed \
                 until a commit moves it past the window or removes it",
                Actor::Person,
            );
        clock.subjects = subjects;
        return clock;
    }
    let state = match unmeasured {
        0 => State::Ok,
        _ => State::Unmeasurable,
    };
    Clock::new(Clock::DATES, Q, state, detail).at(interval)
}
