//! How old a catalog record is, and whether the corpus asked to be told.
//!
//! `docs/domain-computer.md` specifies connector behaviour that nothing enforced:
//!
//! > May fail; results cached locally and refreshed on TTL or on demand
//!
//! There was no TTL. A catalog entry recorded where something came from and never recorded
//! that the record had aged, so a corpus resting on a source fetched a year ago read exactly
//! like one fetched today — the same shape as everything else this roadmap found: the state
//! exists, and nothing asks about it.
//!
//! # Days, and this is the one place that counts them
//!
//! Every other clock here counts commits, and `GRAPH.md` argues why: a day count is a
//! function of when you ran the report, so the same corpus answers differently tomorrow and
//! nothing can pin or cache it. That argument is about **corpus state** — how long a node
//! has gone uncited is a fact about the repository, and the repository's clock is `HEAD`.
//!
//! A source's staleness is not a fact about the repository. A statute does not become stale
//! because you committed, and a gauge record does not stay fresh because you did not. So this
//! counts days, it does answer differently tomorrow, and that is the entire point of a TTL
//! rather than a defect in it.
//!
//! # It does not check upstream, and must not
//!
//! `doctor` writes nothing and does no network. Everything here is computed from what is
//! recorded — the entry's own `retrieved:`, or failing that the commit that last touched its
//! file. Whether the source *actually* changed is not knowable from in here, and an expiry
//! does not claim it did. It claims nobody has looked.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use crate::cmd::catalog::superseded::CatalogLog;

/// Where an entry's age came from.
///
/// Reported, never inferred away. The two are different evidence and a reader is owed the
/// difference: one is the author saying when they fetched it, the other is git saying when
/// the file last changed — which counts a typo fix as a refresh and therefore errs in the
/// flattering direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Dated {
    /// The entry's own `retrieved:` field.
    Declared,
    /// The commit that last touched the entry's file.
    Committed,
}

impl Dated {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Declared => "declared",
            Self::Committed => "from git",
        }
    }
}

/// One catalog entry's age and what the corpus asked about it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Age {
    /// Repo-relative path of the entry.
    pub entry: String,
    /// `YYYY-MM-DD`, or `None` when neither the entry nor git could say.
    pub retrieved: Option<String>,
    pub dated: Option<Dated>,
    /// Days since [`Self::retrieved`], or `None` when there is no date to count from.
    pub age_days: Option<i64>,
    /// The TTL that applies: the entry's own, else the corpus default.
    pub ttl_days: Option<u32>,
    /// Why git could not date an entry that declares no date itself (#3138).
    #[serde(skip)]
    pub unread: Option<String>,
}

impl Age {
    /// Days past expiry — positive when expired, `None` when nothing can be said.
    ///
    /// `None` covers the two honest silences: no TTL applies, or no date could be found.
    /// They are different states and the report distinguishes them; both mean this entry is
    /// not a finding.
    pub fn overdue_days(&self) -> Option<i64> {
        let ttl = self.ttl_days? as i64;
        let over = self.age_days? - ttl;
        (over > 0).then_some(over)
    }

    /// Whether a TTL applies and no date could be found to measure it against.
    ///
    /// Its own state rather than an expiry. A corpus that asked to be told when a record
    /// aged, and cannot be told, has a gap in its bookkeeping and not a stale source — and
    /// reporting the second would be asserting something nobody knows.
    pub fn undatable(&self) -> bool {
        self.ttl_days.is_some() && self.age_days.is_none()
    }
}

/// Days between two `YYYY-MM-DD` dates, or `None` if either is unparseable.
fn days_between(from: &str, to: &str) -> Option<i64> {
    Some(crate::dates::days_from_civil_str(to)? - crate::dates::days_from_civil_str(from)?)
}

/// The catalog's commit history, read at most once however many surfaces ask.
///
/// One command can read it from several places. `cycle` dates the catalog in the `due` clock
/// and again in `lint`'s expiry check (#2256), and `due`'s superseded clock reads what each
/// entry held at each commit (#2724). Each used to run its own `git log` over the same
/// directory, which costs more the longer the history: a second of CPU or more at 11,000
/// commits. The owner of a run makes one of these and hands it to each reader; a reader with no
/// owner above it makes its own.
///
/// Not process-wide on purpose: a run that commits between two reads must see the commit, and
/// only the caller knows where that boundary is.
///
/// One handle answers for one directory: a caller asking about two would be handed the first's
/// answer, so every reader of a run passes the same `root` and `dir`.
#[derive(Debug, Default)]
pub struct History {
    /// The log, or why git could not read it, where there was a history to read.
    log: OnceLock<Result<CatalogLog, Option<String>>>,
    dates: OnceLock<Dates>,
}

/// The last commit date of each catalog entry, as `YYYY-MM-DD`.
#[derive(Debug, Default)]
pub struct Dates {
    pub by_path: HashMap<String, String>,
    /// Why git could not date them, where it could not. `by_path` is empty then, and an entry
    /// absent from it has not been shown to be uncommitted (#3138).
    pub unread: Option<String>,
}

impl Dates {
    fn of(log: Result<&CatalogLog, Option<String>>) -> Self {
        match log {
            Ok(log) => Self {
                by_path: log.dates(),
                unread: None,
            },
            Err(unread) => Self {
                by_path: HashMap::new(),
                unread,
            },
        }
    }

    /// The clause a count of undated entries carries where git is why they have no date.
    pub(crate) fn because(&self) -> String {
        match &self.unread {
            Some(why) => format!(" (git could not be asked: {why})"),
            None => String::new(),
        }
    }
}

impl History {
    /// The log of `dir` from `HEAD`, read on the first call and kept. `None` when git cannot
    /// answer.
    pub(crate) fn log(&self, root: &Path, dir: &Path) -> Option<&CatalogLog> {
        self.asked(root, dir).as_ref().ok()
    }

    fn asked(&self, root: &Path, dir: &Path) -> &Result<CatalogLog, Option<String>> {
        self.log.get_or_init(|| read_log(root, dir, &["HEAD"]))
    }

    /// [`committed_dates`] for `dir`, read on the first call and kept.
    ///
    /// Taken from [`Self::log`], except while a merge is open. Then the dates are those of the
    /// commit about to be made, whose second parent `HEAD` does not reach, and they are a read
    /// of their own.
    pub fn dates(&self, root: &Path, dir: &Path) -> &Dates {
        self.dates
            .get_or_init(|| match crate::git::next_parents(root)[..] {
                ["HEAD"] => Dates::of(self.asked(root, dir).as_ref().map_err(Clone::clone)),
                ref heads => dates_from(root, dir, heads),
            })
    }
}

/// `dir` as git is asked for it, from `root`.
fn rel(root: &Path, dir: &Path) -> String {
    crate::paths::slash(dir.strip_prefix(root).unwrap_or(dir))
}

/// The last commit date of every path under `dir`, as `YYYY-MM-DD`.
///
/// One `git log` over the whole directory rather than one per entry: a catalog of thirty
/// sources would otherwise be thirty subprocesses on a path `doctor` runs every time.
pub fn committed_dates(root: &Path, dir: &Path) -> Dates {
    dates_from(root, dir, &crate::git::next_parents(root))
}

fn dates_from(root: &Path, dir: &Path, heads: &[&str]) -> Dates {
    Dates::of(read_log(root, dir, heads).as_ref().map_err(Clone::clone))
}

fn read_log(root: &Path, dir: &Path, heads: &[&str]) -> Result<CatalogLog, Option<String>> {
    CatalogLog::read(root, &rel(root, dir), heads)
        .map_err(|why| super::unread::reason(root, &super::unread::said("log", &why)))
}

/// Resolve every entry's age against `today`.
///
/// `today` is passed in rather than read here so that a report is testable and a golden is
/// stable — the one thing a wall-clock feature must not do is make its own tests depend on
/// the day they run.
pub fn ages(
    sources: &[crate::corpus::Source],
    committed: &Dates,
    default_ttl: Option<u32>,
    today: &str,
) -> Vec<Age> {
    sources
        .iter()
        .map(|s| {
            let (retrieved, dated) = match s.retrieved.as_deref().filter(|d| !d.trim().is_empty()) {
                Some(d) => (Some(d.to_string()), Some(Dated::Declared)),
                None => match committed.by_path.get(&s.rel) {
                    Some(d) => (Some(d.clone()), Some(Dated::Committed)),
                    None => (None, None),
                },
            };
            let age_days = retrieved
                .as_deref()
                .and_then(|from| days_between(from, today))
                // A date in the future is not an age. It is a typo or a clock, and
                // reporting a negative age as freshness would silence the entry forever.
                .filter(|d| *d >= 0);
            Age {
                unread: committed.unread.clone().filter(|_| retrieved.is_none()),
                entry: s.rel.clone(),
                retrieved,
                dated,
                age_days,
                // A pinned read is measured by change (RFC-0051 §4), so an entry whose every
                // location is pinned has no TTL: unchanged code is current however old.
                ttl_days: (!pinned_only(s))
                    .then(|| s.ttl_days.or(default_ttl))
                    .flatten(),
            }
        })
        .collect()
}

/// Whether every location `s` declares is a pinned read, so none of it ages.
pub(crate) fn pinned_only(s: &crate::corpus::Source) -> bool {
    !s.locations.is_empty() && s.locations.iter().all(|l| l.is_pinned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(rel: &str, retrieved: Option<&str>, ttl: Option<u32>) -> crate::corpus::Source {
        crate::corpus::Source {
            rel: rel.to_string(),
            path: std::path::PathBuf::from(rel),
            obtained: true,
            r#type: None,
            used_by: None,
            locations: vec![],
            retrieved: retrieved.map(str::to_string),
            ttl_days: ttl,
            artifacts: Vec::new(),
            columns: None,
            key: None,
            // No bytes: this fixture is about the dates, and nothing in `ttl` reads the text.
            text: String::new(),
            malformed: None,
        }
    }

    #[test]
    fn days_are_counted_across_a_leap_year() {
        assert_eq!(days_between("2024-02-28", "2024-03-01"), Some(2));
        assert_eq!(days_between("2023-02-28", "2023-03-01"), Some(1));
        assert_eq!(days_between("2025-01-01", "2026-01-01"), Some(365));
        assert_eq!(days_between("2026-08-26", "2026-08-26"), Some(0));
    }

    #[test]
    fn an_unparseable_date_counts_nothing_rather_than_zero() {
        assert_eq!(days_between("last spring", "2026-08-26"), None);
        assert_eq!(days_between("2026-13-01", "2026-08-26"), None);
        assert_eq!(days_between("2026-08", "2026-08-26"), None);
    }

    fn dated(day: &str) -> Dates {
        Dates {
            by_path: HashMap::from([("a.md".to_string(), day.to_string())]),
            unread: None,
        }
    }

    /// The declared date wins, and the report says so — the two are different evidence.
    #[test]
    fn a_declared_date_is_preferred_over_the_commit_date() {
        let committed = dated("2020-01-01");
        let a = ages(
            &[source("a.md", Some("2026-01-01"), Some(30))],
            &committed,
            None,
            "2026-08-26",
        );
        assert_eq!(a[0].dated, Some(Dated::Declared));
        assert_eq!(a[0].retrieved.as_deref(), Some("2026-01-01"));
    }

    #[test]
    fn without_a_declared_date_git_answers_and_is_labelled() {
        let committed = dated("2026-01-01");
        let a = ages(
            &[source("a.md", None, Some(30))],
            &committed,
            None,
            "2026-08-26",
        );
        assert_eq!(a[0].dated, Some(Dated::Committed));
        assert!(a[0].overdue_days().unwrap() > 0);
    }

    /// A corpus that declared nothing is told nothing. Absent both TTLs, no entry expires.
    #[test]
    fn with_no_ttl_declared_anywhere_nothing_expires() {
        let committed = dated("1999-01-01");
        let a = ages(
            &[source("a.md", None, None)],
            &committed,
            None,
            "2026-08-26",
        );
        assert_eq!(a[0].overdue_days(), None);
        assert!(!a[0].undatable());
    }

    /// A read of code is measured by change, so no TTL reaches an entry that only pins.
    #[test]
    fn a_pinned_only_entry_has_no_ttl() {
        let committed = dated("1999-01-01");
        let pin = crate::parse::CatalogLocation {
            kind: Some("file".into()),
            value: Some("src/lib.rs".into()),
            commit: Some("86ba7d0".into()),
            ..Default::default()
        };
        let mut s = source("a.md", None, Some(30));
        s.locations = vec![pin];
        let a = ages(std::slice::from_ref(&s), &committed, Some(30), "2026-08-26");
        assert_eq!(a[0].ttl_days, None);
        assert_eq!(a[0].overdue_days(), None);

        // One unpinned location still ages, so the entry keeps its TTL.
        s.locations.push(crate::parse::CatalogLocation {
            kind: Some("url".into()),
            value: Some("https://example.org".into()),
            ..Default::default()
        });
        let a = ages(&[s], &committed, Some(30), "2026-08-26");
        assert_eq!(a[0].ttl_days, Some(30));
    }

    /// The entry's own TTL beats the corpus default: a statute and a gauge record do not age
    /// at the same rate, which is the whole reason the per-entry form is the primary one.
    #[test]
    fn an_entrys_own_ttl_overrides_the_corpus_default() {
        let committed = dated("2026-01-01");
        let a = ages(
            &[source("a.md", None, Some(10_000))],
            &committed,
            Some(30),
            "2026-08-26",
        );
        assert_eq!(a[0].ttl_days, Some(10_000));
        assert_eq!(a[0].overdue_days(), None, "the entry said it ages slowly");
    }

    #[test]
    fn the_corpus_default_applies_where_an_entry_is_silent() {
        let committed = dated("2026-01-01");
        let a = ages(
            &[source("a.md", None, None)],
            &committed,
            Some(30),
            "2026-08-26",
        );
        assert_eq!(a[0].ttl_days, Some(30));
        assert!(a[0].overdue_days().is_some());
    }

    /// A TTL with nothing to measure it against is its own state, not an expiry. Claiming a
    /// source is stale when nobody knows its age asserts something nobody knows.
    #[test]
    fn a_ttl_with_no_date_is_undatable_rather_than_expired() {
        let a = ages(
            &[source("a.md", None, Some(30))],
            &Dates::default(),
            None,
            "2026-08-26",
        );
        assert!(a[0].undatable());
        assert_eq!(a[0].overdue_days(), None);
    }

    /// A date in the future is a typo or a clock, and reading it as freshness would silence
    /// the entry permanently — the one direction a staleness check must not fail in.
    #[test]
    fn a_future_date_is_not_treated_as_fresh() {
        let a = ages(
            &[source("a.md", Some("2099-01-01"), Some(30))],
            &Dates::default(),
            None,
            "2026-08-26",
        );
        assert!(
            a[0].undatable(),
            "a future date leaves the entry unmeasured, not fresh"
        );
    }

    #[test]
    fn an_entry_inside_its_ttl_is_not_overdue() {
        let a = ages(
            &[source("a.md", Some("2026-08-01"), Some(180))],
            &Dates::default(),
            None,
            "2026-08-26",
        );
        assert_eq!(a[0].overdue_days(), None);
        assert_eq!(a[0].age_days, Some(25));
    }
}
