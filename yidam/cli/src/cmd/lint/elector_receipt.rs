//! What a dispatched elector's receipt says ran, against what its seat's row says (#477).
//!
//! `yidam dispatch` commits a receipt beside every position it proposes, at
//! `.yidam/runs/elector/<name>.yml`, recording the model, version and configuration digest the
//! run was declared under. The registry row says the same three things about the seat. The two
//! are written by different hands — the row by whoever registered the seat, the receipt by the
//! run — and a seat whose row and receipt disagree is a seat whose `independence:` reading is
//! about an occupant that is not the one that answered.
//!
//! # Registry first, receipt corroborates
//!
//! **Nothing here feeds [`super::independence::derive`].** The derivation reads the registry
//! row at each seat's tip, and whether that tip carries a dispatch declaration. A receipt can
//! neither settle a question those leave open nor overturn one they answer. What it can do is
//! disagree, and this check is where that disagreement is said out loud. So a receipt that fills
//! a blank column is a finding and not a repair: the registry has not recorded what the run did,
//! and it is the registry that is read.
//!
//! # Where it reads
//!
//! **At a tip, both files from the same one.** A receipt from one revision against a row from
//! another would compare two moments, and a model bump between them would read as a
//! disagreement nobody made. The tips are each seat's current `ma/*` ref and every tip a
//! resolution names, so a settled record's seats are checked as they stood when they were read.
//!
//! A tip with no receipt is silent: a position a person wrote has none, and that is the ordinary
//! case rather than a gap. A receipt field that is absent is silent for the same reason.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;

use super::history::files_at;
use super::model::{Check, CheckSpec, Severity, Violation};
use super::unread;
use crate::cmd::run::receipt::Receipt;
use crate::cmd::sangha::{parse_electors, ElectorRow, Resolution};
use crate::newer::{explain, PinAt};

/// The registry, at whatever revision it is being read from.
const REGISTRY: &str = ".yidam/sangha/electors.md";

/// Where a dispatched elector's receipt lives, by seat name.
pub(crate) fn receipt_path(name: &str) -> String {
    crate::cmd::run::receipt::Receipt::path(&format!("elector/{name}"))
}

/// The three fields of a receipt this check compares. A reader of a format a producer owns, so
/// it takes only what it asks about — [`crate::cmd::run::receipt::Receipt::landed`]'s argument.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub(crate) struct Occupant {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub config: Option<String>,
}

impl Occupant {
    /// `None` where the text is not YAML, which is silence rather than a finding: this check is
    /// about disagreement, and an unreadable receipt states nothing to disagree with.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        yidam_core::yaml::from_str(text).ok()
    }
}

/// Whether a registry `Config` cell names this digest.
///
/// The whole digest, or a prefix of it at least seven characters long — the width git
/// abbreviates a hash to, and the form a person writing a table cell will reach for. Shorter
/// than that is not an abbreviation anyone could check, so it does not match.
///
/// Shared with `yidam dispatch`, which refuses a seat whose row this does not hold for: the
/// dispatcher and the lint must agree on what *the same configuration* means, or a run the
/// dispatcher accepted would be one the lint reports.
pub(crate) fn config_matches(cell: &str, digest: &str) -> bool {
    let cell = cell.trim();
    cell == digest || (cell.len() >= 7 && digest.starts_with(cell))
}

/// One receipt at one tip, and the row the registry at that tip carries for its seat.
pub(crate) struct ReceiptAudit {
    /// `ma/<name>@<hash>`.
    pub at: String,
    /// The seat's branch, `ma/<name>`.
    pub branch: String,
    pub occupant: Occupant,
    pub row: Option<ElectorRow>,
    /// Why git could not be asked for this seat's receipt, where it could not (#3106). Every
    /// other field but the branch then says nothing.
    pub unread: Option<String>,
    /// Why this receipt was not compared, where a later yidam wrote it (#3292). The occupant
    /// then says nothing.
    pub later: Option<String>,
}

/// Every way this receipt and this row disagree, in the registry's column order.
pub(crate) fn disagreements(
    occupant: &Occupant,
    row: Option<&ElectorRow>,
    branch: &str,
) -> Vec<String> {
    let Some(row) = row else {
        return vec![format!(
            "the registry at this tip carries no row for `{branch}`, so nothing says what the \
             seat's occupant is"
        )];
    };
    if row.kind.eq_ignore_ascii_case("human") {
        return vec![format!(
            "the row says `{branch}` is a human seat, and a receipt records a dispatched run"
        )];
    }
    let mut out = Vec::new();
    for (column, cell, recorded) in [
        ("Model", &row.model, &occupant.model),
        ("Version", &row.version, &occupant.version),
        ("Config", &row.config, &occupant.config),
    ] {
        let Some(recorded) = recorded.as_deref() else {
            continue;
        };
        let cell = cell.trim();
        let agrees = if column == "Config" {
            config_matches(cell, recorded)
        } else {
            cell == recorded
        };
        if agrees {
            continue;
        }
        out.push(if cell.is_empty() {
            format!("`{column}` does not record `{recorded}`, which the run did")
        } else {
            format!("`{column}` is `{cell}` and the run recorded `{recorded}`")
        });
    }
    out
}

pub const ELECTOR_RECEIPT_DISAGREES: CheckSpec = CheckSpec {
    id: "elector-receipt-disagrees",
    title: "Elector receipt disagrees with the seat's registry row",
    severity: Severity::Warn,
    rationale:
        "`yidam dispatch` records the model, version and configuration digest an elector ran \
         under in a receipt beside the position, and `electors.md` records the same three about \
         the seat. The registry is what a resolution's `independence:` is derived from; the \
         receipt only corroborates it. A receipt that disagrees with the row at the same tip — \
         or records a value the row leaves blank — means the derivation is describing an \
         occupant that is not the one that answered, and nothing else would say so. Both files \
         are read at the same tip, so a model bump between two revisions is never reported as \
         a disagreement. Warn rather than a gate: the repair is a registry update or a new \
         dispatch, and either is a person's call.",
};

pub(crate) fn elector_receipt_disagrees(audits: &[ReceiptAudit]) -> Check {
    let violations = audits
        .iter()
        .filter_map(|a| {
            if let Some(why) = &a.unread {
                return Some(Violation::new(
                    a.branch.clone(),
                    format!(
                        "git could not be asked for this seat's receipts, so none was compared \
                         with its row — {why}"
                    ),
                ));
            }
            let found = match &a.later {
                Some(why) => vec![format!("the receipt was not compared with its row — {why}")],
                None => disagreements(&a.occupant, a.row.as_ref(), &a.branch),
            };
            (!found.is_empty()).then(|| {
                let name = a.branch.trim_start_matches("ma/");
                Violation::new(
                    format!("{}:{}", a.at, receipt_path(name)),
                    format!("at `{}`, {}", a.at, found.join("; ")),
                )
            })
        })
        .collect();
    Check::new(&ELECTOR_RECEIPT_DISAGREES, violations)
}

// ── reading the repository ────────────────────────────────────────────────────

/// Every receipt at every tip this repository can name, beside the row it is compared with.
///
/// The tips are each seat's current `ma/*` ref and every `ma/<name>@<hash>` a resolution names.
/// Two names for one commit are one tip: refs are resolved to their abbreviated hash first, so
/// a seat whose current tip a resolution also names is reported once.
///
/// A git call that fails makes an audit that was not read, with git's reason: one for the seat
/// whose own tip could not be, and one for every seat where the receipts could not.
pub(crate) fn audit(root: &Path, records: &[Resolution]) -> Vec<ReceiptAudit> {
    let not_read = |branches: Vec<String>, why: &anyhow::Error| -> Vec<ReceiptAudit> {
        let Some(why) = unread::reason(root, why) else {
            return Vec::new();
        };
        branches
            .into_iter()
            .map(|branch| ReceiptAudit {
                at: branch.clone(),
                branch,
                occupant: Occupant::default(),
                row: None,
                unread: Some(why.clone()),
                later: None,
            })
            .collect()
    };
    let refs = match crate::git::read_phase_refs(root) {
        Ok(refs) => refs,
        Err(why) => {
            let why = unread::said("for-each-ref", &why);
            return not_read(unread::seats(root, records), &why);
        }
    };
    let mut audits = Vec::new();
    let mut tips: BTreeSet<(String, String)> = BTreeSet::new();
    for r in refs
        .into_iter()
        .filter(|r| r.kind == crate::git::RefKind::Position)
    {
        // No `--quiet`: git has just listed this ref, so one that names no commit is a failure.
        match crate::git::Git::new(root)
            .args(["rev-parse", "--short", "--verify"])
            .rev(format!("{}^{{commit}}", r.git_ref))
            .run()
        {
            Ok(hash) => {
                tips.insert((r.name, hash));
            }
            Err(why) => audits.extend(not_read(vec![r.name], &unread::said("rev-parse", &why))),
        }
    }
    for tip in records.iter().flat_map(|r| r.tips.iter()) {
        if let Some((branch, hash)) = tip.split_once('@') {
            if branch.starts_with("ma/") && !hash.is_empty() {
                // A resolution may abbreviate differently from this clone; resolve it so the
                // same commit named twice is not audited twice. One that does not resolve is
                // kept as written: a commit this clone lacks holds no file, and a git that
                // failed here fails at the read below, where it is reported.
                let hash = crate::git::Git::new(root)
                    .args(["rev-parse", "--short", "--verify", "--quiet"])
                    .rev(format!("{hash}^{{commit}}"))
                    .try_run()
                    .unwrap_or_else(|| hash.to_string());
                tips.insert((branch.to_string(), hash));
            }
        }
    }

    if !tips.is_empty() {
        audits.extend(at_tips(root, &tips).unwrap_or_else(|why| {
            let branches: BTreeSet<String> = tips.iter().map(|(b, _)| b.clone()).collect();
            not_read(branches.into_iter().collect(), &why)
        }));
    }
    audits
}

/// The receipt and the row at each tip that holds a receipt.
fn at_tips(root: &Path, tips: &BTreeSet<(String, String)>) -> Result<Vec<ReceiptAudit>> {
    let prefix = crate::git::prefix(root);
    let specs: Vec<String> = tips
        .iter()
        .flat_map(|(branch, hash)| {
            let name = branch.trim_start_matches("ma/");
            [
                format!("{hash}:{prefix}{}", receipt_path(name)),
                format!("{hash}:{prefix}{REGISTRY}"),
            ]
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let blobs = files_at(root, &specs)?;
    let registries: BTreeMap<&str, Vec<ElectorRow>> = tips
        .iter()
        .filter_map(|(_, hash)| {
            blobs
                .get(&format!("{hash}:{prefix}{REGISTRY}"))
                .map(|t| (hash.as_str(), parse_electors(t)))
        })
        .collect();

    Ok(tips
        .iter()
        .filter_map(|(branch, hash)| {
            let name = branch.trim_start_matches("ma/");
            let path = receipt_path(name);
            let text = blobs.get(&format!("{hash}:{prefix}{path}"))?;
            // The pin at the same tip, as the receipt and the row are.
            let later = Receipt::newer(&path, text).map(|newer| {
                let pin = PinAt::Commit(root.to_path_buf(), hash.clone());
                format!("{:#}", explain(newer.into(), &pin))
            });
            let occupant = match later {
                Some(_) => Occupant::default(),
                None => Occupant::parse(text)?,
            };
            let row = registries
                .get(hash.as_str())
                .and_then(|rows| rows.iter().find(|row| &row.branch == branch))
                .cloned();
            Some(ReceiptAudit {
                at: format!("{branch}@{hash}"),
                branch: branch.clone(),
                occupant,
                row,
                unread: None,
                later,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{commit, git, git_out, write};

    fn row(model: &str, version: &str, config: &str) -> ElectorRow {
        ElectorRow {
            name: "auditor".into(),
            branch: "ma/auditor".into(),
            role: "Audits.".into(),
            kind: "agent".into(),
            model: model.into(),
            version: version.into(),
            config: config.into(),
            covers: String::new(),
            key: String::new(),
        }
    }

    fn ran(model: &str, version: &str, config: &str) -> Occupant {
        Occupant {
            model: Some(model.into()),
            version: Some(version.into()),
            config: Some(config.into()),
        }
    }

    const DIGEST: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";

    #[test]
    fn a_receipt_that_matches_its_row_is_silent() {
        let found = disagreements(
            &ran("claude-opus-4-8", "1", DIGEST),
            Some(&row("claude-opus-4-8", "1", DIGEST)),
            "ma/auditor",
        );
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_config_cell_may_abbreviate_the_digest_to_seven_and_no_fewer() {
        assert!(config_matches("c0ffee0", DIGEST));
        assert!(config_matches(DIGEST, DIGEST));
        assert!(
            !config_matches("c0ffee", DIGEST),
            "six characters is not a hash anyone checks"
        );
        assert!(!config_matches("decafba", DIGEST));
        assert!(!config_matches("", DIGEST));
    }

    #[test]
    fn a_model_the_row_does_not_name_is_reported_with_both_values() {
        let found = disagreements(
            &ran("claude-opus-5-5", "1", DIGEST),
            Some(&row("claude-opus-4-8", "1", DIGEST)),
            "ma/auditor",
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("`claude-opus-4-8`") && found[0].contains("`claude-opus-5-5`"),
            "{found:?}"
        );
    }

    /// Registry first: a receipt filling a blank column is not a repair of the row, it is a
    /// row that has not recorded what ran.
    #[test]
    fn a_blank_column_the_receipt_fills_is_a_finding_and_not_a_repair() {
        let found = disagreements(
            &ran("claude-opus-4-8", "1", DIGEST),
            Some(&row("claude-opus-4-8", "1", "")),
            "ma/auditor",
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("does not record"), "{found:?}");
    }

    #[test]
    fn a_field_the_receipt_does_not_carry_is_not_compared() {
        let found = disagreements(
            &Occupant {
                model: Some("claude-opus-4-8".into()),
                ..Occupant::default()
            },
            Some(&row("claude-opus-4-8", "2", "anything")),
            "ma/auditor",
        );
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn no_row_and_a_human_row_are_each_their_own_finding() {
        let occupant = ran("m", "1", DIGEST);
        let none = disagreements(&occupant, None, "ma/auditor");
        assert!(none[0].contains("no row"), "{none:?}");
        let mut human = row("", "", "");
        human.kind = "human".into();
        let found = disagreements(&occupant, Some(&human), "ma/auditor");
        assert!(found[0].contains("human seat"), "{found:?}");
    }

    fn repo() -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "t@t.com"]);
        git(root, &["config", "user.name", "T"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        tmp
    }

    fn registry(model: &str) -> String {
        format!(
            "# Electors\n\n\
             | Name | Branch | Role | Kind | Model | Version | Config |\n\
             |------|--------|------|------|-------|---------|--------|\n\
             | `auditor` | `ma/auditor` | Audits. | agent | `{model}` | `1` | `c0ffee0` |\n"
        )
    }

    fn receipt(model: &str) -> String {
        format!(
            "format_version: 2\nstep: elector/auditor\nkind: elector\nmodel: {model}\nversion: \
             '1'\nconfig: {DIGEST}\n"
        )
    }

    /// The issue's fixture: a receipt and a row that differ, at the same tip, read through git.
    #[test]
    fn a_seat_whose_receipt_and_row_differ_at_its_tip_is_reported() {
        let tmp = repo();
        let root = tmp.path();
        write(root, REGISTRY, &registry("claude-opus-4-8"));
        commit(root, "genesis: registry");
        git(root, &["switch", "-q", "-c", "ma/auditor"]);
        write(root, &receipt_path("auditor"), &receipt("claude-opus-5-5"));
        commit(root, "open: auditor on q");
        let tip = git_out(root, &["rev-parse", "--short", "HEAD"]);
        git(root, &["switch", "-q", "main"]);

        let audits = audit(root, &[]);
        assert_eq!(audits.len(), 1);
        let check = elector_receipt_disagrees(&audits);
        assert_eq!(check.violations.len(), 1, "{:?}", check.violations);
        let v = &check.violations[0];
        assert!(v.detail.contains(&format!("ma/auditor@{tip}")), "{v:?}");
        assert!(v.detail.contains("`claude-opus-5-5`"), "{v:?}");
    }

    /// #3292: a later receipt is named as not compared, though its fields read as a match here.
    #[test]
    fn a_later_receipt_is_said_to_be_uncompared() {
        let tmp = repo();
        let root = tmp.path();
        write(root, REGISTRY, &registry("claude-opus-4-8"));
        commit(root, "genesis: registry");
        git(root, &["switch", "-q", "-c", "ma/auditor"]);
        let later = receipt("claude-opus-4-8").replace("format_version: 2", "format_version: 4");
        write(root, &receipt_path("auditor"), &later);
        commit(root, "open: auditor on q");
        git(root, &["switch", "-q", "main"]);

        let check = elector_receipt_disagrees(&audit(root, &[]));
        assert_eq!(check.violations.len(), 1, "{:?}", check.violations);
        let v = &check.violations[0];
        assert!(v.detail.contains("was not compared with its row"), "{v:?}");
        assert!(
            v.detail
                .contains("in format 4, and this yidam reads format 3"),
            "{v:?}"
        );
    }

    #[test]
    fn a_seat_whose_receipt_and_row_agree_at_its_tip_is_silent() {
        let tmp = repo();
        let root = tmp.path();
        write(root, REGISTRY, &registry("claude-opus-4-8"));
        commit(root, "genesis: registry");
        git(root, &["switch", "-q", "-c", "ma/auditor"]);
        write(root, &receipt_path("auditor"), &receipt("claude-opus-4-8"));
        commit(root, "open: auditor on q");
        git(root, &["switch", "-q", "main"]);

        let audits = audit(root, &[]);
        assert_eq!(audits.len(), 1);
        assert!(elector_receipt_disagrees(&audits).violations.is_empty());
    }

    /// Both files from one revision: the row bumped on `main` does not reach a seat whose tip
    /// still carries the old row, and a resolution naming that tip is the same tip, audited once.
    #[test]
    fn the_row_is_read_at_the_receipts_own_tip_and_a_tip_named_twice_is_audited_once() {
        let tmp = repo();
        let root = tmp.path();
        write(root, REGISTRY, &registry("claude-opus-4-8"));
        commit(root, "genesis: registry");
        git(root, &["switch", "-q", "-c", "ma/auditor"]);
        write(root, &receipt_path("auditor"), &receipt("claude-opus-4-8"));
        commit(root, "open: auditor on q");
        let tip = git_out(root, &["rev-parse", "HEAD"]);
        git(root, &["switch", "-q", "main"]);
        write(root, REGISTRY, &registry("claude-opus-5-5"));
        commit(root, "update: auditor moves to 5.5");

        let record = Resolution {
            file: ".yidam/sangha/resolutions/q.md".into(),
            evolution: "e".into(),
            date: "2026-01-01".into(),
            tips: vec![format!("ma/auditor@{}", &tip[..10])],
            synthesized_by: vec![],
            independence: String::new(),
            rounds: String::new(),
            positions: vec![],
            branch_present: true,
        };
        let audits = audit(root, &[record]);
        assert_eq!(
            audits.len(),
            1,
            "one commit, named by a ref and a resolution"
        );
        assert!(elector_receipt_disagrees(&audits).violations.is_empty());
    }
}
