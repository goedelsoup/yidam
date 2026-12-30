//! The tenth clock: how long has the ontology gone without a review? (RFC-0094, #2132)
//!
//! An ontology is written at genesis and seldom opened again, and `yidam fit` can say where
//! its classes and their instances have parted without anything saying when to read it.
//!
//! # The age is a count of corpus commits
//!
//! Since the latest recorded review, or since the first class file where there is none. Not
//! days: an ontology is strained by the instances written against it, and a corpus nobody has
//! committed to has written nothing its classes could have failed to describe.
//!
//! # What discharges it is a record, not an edit
//!
//! A decision record marked `reviews: ontology`, whether or not a class changed. Reading the
//! last class change instead would let a typo fix reset the clock, and would leave a review
//! that found every class sound with no way to say so. The row reports that date and does not
//! count from it.
//!
//! A review is dated by the first commit whose version of the record is marked, so mending the
//! record later is not a second review. [`history::review_landings`] is that reading.
//!
//! # What it does not read
//!
//! - **The review state of a declaration** (RFC-0078). It moves only when a class file does,
//!   which is the case above, and it differs between two clones that trust different keys.
//! - **A truncated history.** A shallow clone would date the ontology from its boundary
//!   commit and report a young one, so there it is unmeasured.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use super::{Actor, Clock, State};
use crate::cmd::fit;
use crate::cmd::lint::history::{self, Landing};
use crate::cmd::lint::unread;
use crate::cmd::review::Reviews;
use crate::corpus::Corpus;

const QUESTION: &str = "How long has the ontology gone without a review?";

/// The classes a due row names. A review reads the whole ontology; this is where it starts.
const READ_FIRST: usize = 5;

/// The age, and the words for what it is counted from and what the count leaves out.
struct Age {
    commits: usize,
    detail: String,
}

/// The day a commit landed, as `YYYY-MM-DD`.
fn day(landing: &Landing) -> String {
    let (y, m, d) = crate::dates::civil_from_days(landing.ts.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// Read the age from history. `Err` is why it cannot be read.
fn age(root: &Path) -> Result<Age, String> {
    // Read as no commits, a history git could not list is an ontology reviewed just now.
    let asked = |why| format!("git could not be asked: {why}");
    if !unread::history_is_whole(root).map_err(asked)? {
        return Err("this clone does not hold the whole history".to_string());
    }
    let landings = unread::asked(root, history::class_landings(root)).map_err(asked)?;
    let Some((first, last)) = landings else {
        return Err("no class file is committed".to_string());
    };

    let records = crate::corpus::load_decisions(root, &crate::paths::yidam_decisions_dir(root));
    let reviews: Vec<_> = records
        .iter()
        .filter(|r| r.decision.reviews_ontology())
        .collect();
    let landed = history::review_landings(root, &reviews).map_err(asked)?;
    let after = |sha: &str| history::corpus_commits_after(root, sha).map_err(asked);

    // The review with the fewest commits after it, not the newest date: what a branch wrote
    // beside a review is unread by it, and a committer's clock says nothing about that.
    let latest = reviews
        .iter()
        .zip(&landed)
        .filter_map(|(r, l)| Some((r, l.as_ref()?)))
        .map(|(r, l)| Ok((after(&l.sha)?, r.id(), l)))
        .collect::<Result<Vec<_>, String>>()?
        .into_iter()
        .min_by_key(|(commits, ..)| *commits);

    let (commits, mut detail) = match latest {
        Some((commits, id, at)) => (
            commits,
            format!(
                "{commits} corpus commit(s) since `{id}` reviewed it ({})",
                day(at)
            ),
        ),
        None => {
            let commits = after(&first.sha)?;
            (
                commits,
                format!(
                    "{commits} corpus commit(s) since the first class file ({}), no review recorded",
                    day(&first)
                ),
            )
        }
    };
    let _ = write!(detail, "; last class change {}", day(&last));

    // Said rather than left to be puzzled over: the record is on disk and the clock ignores it.
    let waiting = landed.iter().filter(|l| l.is_none()).count();
    if waiting > 0 {
        let _ = write!(detail, "; {waiting} review(s) written and not committed");
    }
    Ok(Age { commits, detail })
}

/// `after` is `[due] ontology_after`.
pub(crate) fn clock(root: &Path, after: Option<usize>) -> Clock {
    let read = Corpus::open(root);
    let classes = read.classes().len();
    let age = if classes == 0 {
        Err("this corpus defines no class".to_string())
    } else {
        age(root)
    };

    let Some(after) = after else {
        let measured = match age {
            Ok(a) => format!("{classes} class(es); {}", a.detail),
            Err(why) => format!("{classes} class(es); {why}"),
        };
        return Clock::new(Clock::ONTOLOGY, QUESTION, State::Undeclared, measured)
            .unset("`[due] ontology_after` in .yidam/config.toml");
    };
    let interval = format!("[due] ontology_after = {after}");

    let age = match age {
        Ok(a) => a,
        Err(why) => {
            return Clock::new(Clock::ONTOLOGY, QUESTION, State::Unmeasurable, why).at(interval)
        }
    };
    // At least one: a review just made leaves nothing to read, and `0` would keep the clock
    // due with no act able to discharge it.
    if age.commits < after.max(1) {
        return Clock::new(Clock::ONTOLOGY, QUESTION, State::Ok, age.detail).at(interval);
    }

    let report = fit::fit_data(&read, None, &HashMap::new(), &Reviews::default());
    let ranked = fit::worst_first(&report);
    let first: Vec<String> = ranked
        .iter()
        .take(READ_FIRST)
        .map(|c| c.class.clone())
        .collect();
    // In the detail as well as in `subjects`: `cycle` prints an act and its reason, and the
    // names would otherwise reach only its JSON.
    let detail = if first.is_empty() {
        format!("{}; every class fits its instances", age.detail)
    } else {
        format!(
            "{}; {} of {classes} class(es) part from their instances, read first: {}",
            age.detail,
            ranked.len(),
            first.join(", ")
        )
    };
    let mut clock = Clock::new(Clock::ONTOLOGY, QUESTION, State::Due, detail)
        .at(interval)
        .owing(
            1,
            "yidam fit  (read the classes, then commit a new decision record marked \
             `reviews: ontology`, whether or not one changed)",
            Actor::Person,
        );
    clock.subjects = first;
    clock
}
