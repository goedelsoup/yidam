//! What a person refused, read off the decision records (RFC-0020, RFC-0096).
//!
//! A decision record's `declines:` names what was drafted and turned down. The draft is then
//! withheld and the report names the record. Superseding the record brings the draft back.
//!
//! ```yaml
//! declines:
//!   - node: .yidam/corpus/concept/low-flow.yml   # a finding's draft
//!     finding: orphan-in
//!   - class: well                                # a class change
//!     edge: near
//! ```
//!
//! # A draft is its finding and its node
//!
//! `(check, node)` is the `Finding:` trailer every draft carries, so an entry is copied from the
//! commit it refuses. A node that names a line is read as its file, as a draft is. The commit
//! itself would not do: every `HEAD` drafts new ones. Nor would the finding's words, which
//! count commits and so change on the next one.
//!
//! The verb is left out on purpose. An orphan drafted as a withdrawal and refused would
//! otherwise come back as a question about the same finding.
//!
//! # A usage gap is its finding alone
//!
//! `usage/relationship-unauthored/near` already holds the code and the declared name, and those
//! are the gap (#1909). So the node is not compared for one: a declaration that moves to another
//! class is the same gap, and stays refused. The count is in neither.

use yidam_core::yaml::Value;

use super::Skipped;
use crate::corpus::DecisionRecord;

/// The key a declined finding is held under.
const FINDING: &str = "finding";

/// A draft a decision record declined.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Withheld {
    pub check: String,
    pub node: String,
    /// What was declined, as the record names it: `finding: orphan-in`, `edge: screened-in`.
    pub declined: String,
    /// The decision record that says so, by repo-relative path.
    pub record: String,
}

/// Everything the standing decision records declined.
#[derive(Default)]
pub struct Declines(Vec<Decline>);

struct Decline {
    /// The class a change was to, or the repo-relative path of the node a finding is on.
    about: String,
    key: &'static str,
    value: String,
    record: String,
}

impl Decline {
    /// Whether this refuses `check`'s finding on `node`.
    fn refuses(&self, node: &str, check: &str) -> bool {
        self.key == FINDING
            && self.value == check
            && (self.about == node || check.starts_with(super::usage::PREFIX))
    }
}

impl Declines {
    /// Read `declines:` off every record no other record supersedes.
    ///
    /// An entry that names no candidate is reported as skipped: the person who wrote it
    /// expects it to hold.
    pub(super) fn read(records: &[DecisionRecord], skipped: &mut Vec<Skipped>) -> Self {
        let mut out = Vec::new();
        for r in records {
            let replaced = records.iter().any(|other| {
                other.rel != r.rel
                    && other
                        .decision
                        .superseded()
                        .into_iter()
                        .any(|name| name == r.id() || Some(name) == stem(&r.rel))
            });
            let Some(written) = r.decision.declines.as_ref().filter(|_| !replaced) else {
                continue;
            };
            let entries = match written {
                Value::Sequence(items) => items.iter().collect(),
                Value::Null => Vec::new(),
                one => vec![one],
            };
            for entry in entries {
                let read = decline(entry, &r.rel);
                if read.is_empty() {
                    skipped.push(unheld(
                        &r.rel,
                        "an entry under `declines:` names neither a `node:` with a `finding:` nor \
                         a `class:` with an `edge:`, `values:` or `edge_policy:`, so it holds \
                         nothing back"
                            .into(),
                    ));
                }
                out.extend(read);
            }
        }
        Self(out)
    }

    /// Read each declined finding's `node:` as the file it names, as the drafts do.
    ///
    /// A person may copy it from `lint`, which can name a line, or from a draft made before
    /// #2937, which took that name for a path.
    pub(super) fn locate(&mut self, files: &super::files::Files) {
        for d in self.0.iter_mut().filter(|d| d.key == FINDING) {
            if let Some(file) = files.of(&d.about) {
                d.about = file.to_string();
            }
        }
    }

    /// The record that declined `value` under `key` about a class or a node.
    pub(super) fn of(&self, about: &str, key: &str, value: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|d| d.about == about && d.key == key && d.value == value)
            .map(|d| d.record.as_str())
    }

    /// The record that declined `check`'s finding on `node`.
    pub fn finding(&self, node: &str, check: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|d| d.refuses(node, check))
            .map(|d| d.record.as_str())
    }

    /// `check`'s draft on `node`, withheld, where a record declined it.
    pub(super) fn withhold(&self, node: &str, check: &str) -> Option<Withheld> {
        Some(Withheld {
            check: check.into(),
            node: node.into(),
            declined: format!("{FINDING}: {check}"),
            record: self.finding(node, check)?.into(),
        })
    }

    /// The declined findings that held nothing back this run, one row each.
    ///
    /// A mistyped path reads this way, and so does a decline whose finding has since gone.
    /// Only a person can tell which, so both are said.
    pub(super) fn unmatched(&self, withheld: &[Withheld]) -> Vec<Skipped> {
        self.0
            .iter()
            .filter(|d| d.key == FINDING)
            .filter(|d| !withheld.iter().any(|w| d.refuses(&w.node, &w.check)))
            .map(|d| {
                unheld(
                    &d.record,
                    format!(
                        "it declines `{}` on `{}`, and this run would draft nothing for that \
                         finding there, so it holds nothing back",
                        d.value, d.about
                    ),
                )
            })
            .collect()
    }
}

fn unheld(record: &str, reason: String) -> Skipped {
    Skipped {
        check: "declines".into(),
        node: record.into(),
        reason,
    }
}

fn stem(rel: &str) -> Option<&str> {
    std::path::Path::new(rel).file_stem()?.to_str()
}

fn decline(entry: &Value, record: &str) -> Vec<Decline> {
    let text = |key: &str| Some(entry.get(key)?.as_str()?.trim()).filter(|s| !s.is_empty());
    [
        ("node", FINDING),
        ("class", "edge"),
        ("class", "values"),
        ("class", "edge_policy"),
    ]
    .into_iter()
    .filter_map(|(about, key)| {
        Some(Decline {
            about: text(about)?.into(),
            key,
            value: text(key)?.into(),
            record: record.into(),
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(name: &str, yaml: &str) -> DecisionRecord {
        let rel = format!(".yidam/decisions/{name}.yml");
        DecisionRecord {
            path: rel.clone().into(),
            rel,
            decision: yidam_core::yaml::from_str(yaml).unwrap(),
            text: yaml.to_string(),
            malformed: None,
        }
    }

    #[test]
    fn a_decline_is_read_alone_or_in_a_list_and_holds_until_superseded() {
        let mut skipped = Vec::new();
        let one = record("one", "id: first\ndeclines: {class: well, edge: near}\n");
        let many = record(
            "many",
            "declines:\n  - {class: well, values: status}\n  \
             - {class: site, edge_policy: characteristic}\n  \
             - {node: a.yml, finding: orphan-in}\n",
        );
        let read = Declines::read(&[one, many], &mut skipped);
        assert_eq!(
            read.of("well", "edge", "near"),
            Some(".yidam/decisions/one.yml")
        );
        assert!(read.of("well", "values", "status").is_some());
        assert!(read.of("site", "edge_policy", "characteristic").is_some());
        assert_eq!(read.of("site", "edge", "near"), None);
        assert_eq!(
            read.finding("a.yml", "orphan-in"),
            Some(".yidam/decisions/many.yml")
        );
        assert_eq!(read.finding("a.yml", "dangling-link"), None);
        assert_eq!(read.finding("b.yml", "orphan-in"), None);
        assert!(skipped.is_empty());

        for by in ["first", "one"] {
            let one = record("one", "id: first\ndeclines: {class: well, edge: near}\n");
            let later = record("later", &format!("supersedes: {by}\n"));
            let read = Declines::read(&[one, later], &mut skipped);
            assert_eq!(read.of("well", "edge", "near"), None, "{by}");
        }
    }

    #[test]
    fn an_entry_that_names_no_candidate_is_reported() {
        let mut skipped = Vec::new();
        for yaml in [
            "declines: near\n",
            "declines: [{class: well}]\n",
            "declines: [{edge: near}]\n",
            "declines: [{node: a.yml}]\n",
            "declines: [{class: well, finding: orphan-in}]\n",
        ] {
            Declines::read(&[record("r", yaml)], &mut skipped);
        }
        assert_eq!(skipped.len(), 5);
        Declines::read(&[record("r", "declines:\n")], &mut skipped);
        assert_eq!(skipped.len(), 5);
    }

    #[test]
    fn a_declined_finding_that_held_nothing_back_is_reported_and_a_class_change_is_not() {
        let mut skipped = Vec::new();
        let read = Declines::read(
            &[record(
                "r",
                "declines:\n  - {node: a.yml, finding: orphan-in}\n  \
                 - {node: gone.yml, finding: orphan-in}\n  - {class: well, edge: near}\n",
            )],
            &mut skipped,
        );
        let held = read.withhold("a.yml", "orphan-in").unwrap();
        assert_eq!(held.declined, "finding: orphan-in");
        let rows = read.unmatched(&[held]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].node, ".yidam/decisions/r.yml");
        assert!(rows[0].reason.contains("gone.yml"), "{}", rows[0].reason);
    }
}
