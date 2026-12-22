//! Class changes drafted from `yidam fit` (#2134, RFC-0096).
//!
//! `fit` says where a class and its instances have parted. Three of the things it can say
//! have a declaration that would answer them, and the declaration's whole content is already
//! in the row: a relationship many nodes author becomes an `edges:` entry, a set the
//! description lists becomes `values:`, and a class whose instances keep coining becomes
//! `edge_policy: characteristic`. Each is one `revise:` commit a person takes or does not.
//!
//! # The licence is a number the corpus wrote
//!
//! `[propose] revise_class_after`, counted in nodes. Absent, nothing here is drafted.
//!
//! # A coinage is never called wrong
//!
//! Nothing here is a finding, nothing gates, and `characteristic` still licenses the word
//! whatever happens to the draft. `exhaustive` is never drafted: that a vocabulary is
//! finished is not something use can show.
//!
//! # A decline is a result
//!
//! A decision record's `declines:` names what was put to a person and refused. The candidate
//! is withheld, and the report names the record. Superseding the record brings it back.
//!
//! # The edit is text, and is checked as data
//!
//! A class file holds comments and wrapping a serializer would lose, so a line is inserted
//! and nothing else moves. The result is then parsed and compared with the change made to the
//! parsed original. Where they differ, nothing is drafted and the report says so.

use std::collections::BTreeSet;

use yidam_core::yaml::{Mapping, Value};

use super::draft::{self, Change, Proposal, Verb};
use super::Skipped;
use crate::cmd::fit::{fit_data, ClassFit};
use crate::cmd::lint::checks::undeclared_links;
use crate::cmd::review::Reviews;
use crate::corpus::{Class, Corpus, DecisionRecord, EdgePolicy};

/// The rows of `fit` a candidate can come from, as a commit's `Finding:` trailer names them.
const UNDECLARED: &str = "fit/undeclared";
const PROSE_SET: &str = "fit/prose_sets";
const POLICY: &str = "fit/edge_policy";

/// A candidate past the threshold that a decision record declined.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Withheld {
    pub check: String,
    pub node: String,
    /// What was declined, as the record names it: `edge: screened-in`.
    pub declined: String,
    /// The decision record that says so, by repo-relative path.
    pub record: String,
}

/// What one run drafted about classes, and what it did not.
#[derive(Default)]
pub(super) struct Candidates {
    pub proposals: Vec<Proposal>,
    pub skipped: Vec<Skipped>,
    pub withheld: Vec<Withheld>,
}

/// One declaration a class could gain.
enum Declaration<'a> {
    Edge {
        relationship: &'a str,
        targets: &'a [String],
        description: String,
    },
    Values {
        property: &'a str,
        values: &'a [String],
    },
    Characteristic,
}

impl Declaration<'_> {
    fn check(&self) -> &'static str {
        match self {
            Self::Edge { .. } => UNDECLARED,
            Self::Values { .. } => PROSE_SET,
            Self::Characteristic => POLICY,
        }
    }

    /// The key and value a `declines:` entry names this by.
    fn key(&self) -> (&'static str, &str) {
        match self {
            Self::Edge { relationship, .. } => ("edge", relationship),
            Self::Values { property, .. } => ("values", property),
            Self::Characteristic => ("edge_policy", "characteristic"),
        }
    }

    fn subject(&self, class: &str) -> String {
        match self {
            Self::Edge { relationship, .. } => format!("{class} declares `{relationship}`"),
            Self::Values { property, .. } => format!("{class} closes the values of `{property}`"),
            Self::Characteristic => format!("{class} states `edge_policy: characteristic`"),
        }
    }
}

/// Draft every class change `after` licenses, in class order.
pub(super) fn candidates(corpus: &Corpus, after: Option<usize>) -> Candidates {
    let mut out = Candidates::default();
    let Some(after) = after.map(|n| n.max(1)) else {
        return out;
    };
    let declines = Declines::read(corpus.decisions(), &mut out.skipped);
    let fit = fit_data(corpus, None, &Default::default(), &Reviews::default());

    for row in &fit.classes {
        let Some(class) = corpus
            .classes()
            .iter()
            .find(|c| c.name == row.class && c.malformed.is_none())
        else {
            continue;
        };
        let mut drafting = Drafting {
            class,
            text: class.text.clone(),
            declines: &declines,
            out: &mut out,
        };
        let declared = drafting.relationships(row, after);
        drafting.sets(row, after);
        if class.edge_policy == EdgePolicy::Unstated {
            let coined: BTreeSet<usize> =
                undeclared_links(corpus.nodes(), corpus.edges(), corpus.classes())
                    .into_iter()
                    .filter(|l| l.class.name == class.name && !declared.contains(l.relationship))
                    .map(|l| l.node)
                    .collect();
            drafting.policy(row, coined.len(), after);
        }
    }
    out
}

/// One class's candidates, each edit made on the text the one before it left.
///
/// The commits stack and each holds the whole file, so a second drafted from the original
/// would take the first back out.
struct Drafting<'a> {
    class: &'a Class,
    text: String,
    declines: &'a Declines,
    out: &'a mut Candidates,
}

impl Drafting<'_> {
    /// Relationships past the threshold. Returns the ones drafted.
    fn relationships<'r>(&mut self, row: &'r ClassFit, after: usize) -> BTreeSet<&'r str> {
        let mut declared = BTreeSet::new();
        for u in row.undeclared.iter().filter(|u| u.nodes >= after) {
            // A link that names no relationship has nothing to declare.
            if u.relationship.trim().is_empty() {
                continue;
            }
            let detail = format!(
                "{} of {} `{}` instances author `{}`, which the class does not declare, on \
                 {} landing on {}.",
                u.nodes,
                row.instances,
                row.class,
                u.relationship,
                links(u.links),
                u.targets
                    .iter()
                    .map(|t| format!("`{t}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            let change = Declaration::Edge {
                relationship: &u.relationship,
                targets: &u.targets,
                description: format!("{detail} Say here what the relationship means."),
            };
            if self.offer(&change, &detail) {
                declared.insert(u.relationship.as_str());
            }
        }
        declared
    }

    fn sets(&mut self, row: &ClassFit, after: usize) {
        for set in row.prose_sets.iter().filter(|s| s.nodes >= after) {
            let detail = format!(
                "The description of `{}` lists {} and {} of {} `{}` instances hold one of them, \
                 but the property declares no `values:`.",
                set.name,
                set.values
                    .iter()
                    .map(|v| format!("`{v}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
                set.nodes,
                row.instances,
                row.class,
            );
            let change = Declaration::Values {
                property: &set.name,
                values: &set.values,
            };
            // Declaring the set would fail the gate on these, and which side is wrong is the
            // question a person has to answer.
            if !set.outside.is_empty() && !self.declined(&change) {
                let outside: Vec<String> = set
                    .outside
                    .iter()
                    .map(|o| format!("`{}`", o.value))
                    .collect();
                self.skip(
                    PROSE_SET,
                    format!(
                        "`{}` lists its values in prose, and instances hold {} outside them; \
                         settle those before `values:` closes the set",
                        set.name,
                        outside.join(", ")
                    ),
                );
                continue;
            }
            self.offer(&change, &detail);
        }
    }

    /// `characteristic`, for a class whose instances coin past what was drafted above.
    ///
    /// Counted without the relationships this run declares. Those are answered by a
    /// declaration, and the two drafts would otherwise make opposite cases from one row.
    fn policy(&mut self, row: &ClassFit, coining: usize, after: usize) {
        if coining < after {
            return;
        }
        let detail = format!(
            "{coining} of {} `{}` instances author a relationship the class does not declare, \
             and the class states no `edge_policy:`.",
            row.instances, row.class,
        );
        self.offer(&Declaration::Characteristic, &detail);
    }

    fn skip(&mut self, check: &str, reason: String) {
        self.out.skipped.push(Skipped {
            check: check.into(),
            node: self.class.rel.clone(),
            reason,
        });
    }

    /// Whether a record declined `change`, noting the first that did.
    fn declined(&mut self, change: &Declaration) -> bool {
        let (key, value) = change.key();
        let Some(record) = self.declines.of(&self.class.name, key, value) else {
            return false;
        };
        let withheld = Withheld {
            check: change.check().into(),
            node: self.class.rel.clone(),
            declined: format!("{key}: {value}"),
            record: record.into(),
        };
        if !self.out.withheld.contains(&withheld) {
            self.out.withheld.push(withheld);
        }
        true
    }

    /// Draft `change` unless it was declined or cannot be written. Whether it was drafted.
    fn offer(&mut self, change: &Declaration, detail: &str) -> bool {
        if self.declined(change) {
            return false;
        }
        let Some(text) = apply(&self.text, change) else {
            self.skip(
                change.check(),
                format!(
                    "{}, but the class file is written in a shape this cannot add to without \
                     changing something else",
                    change.subject(&self.class.name)
                ),
            );
            return false;
        };
        let (key, value) = change.key();
        let class = &self.class.name;
        let proposal = Proposal {
            verb: Verb::Revise,
            subject: change.subject(class),
            body: format!(
                "{detail}\n\nRead from `yidam fit`. This adds the declaration to `{}` and \
                 changes no instance. It is a draft until a person takes it. To decline it on \
                 the record, name it in a decision record's `declines:` as `class: {class}` \
                 and `{key}: {value}`, and it is not drafted again.",
                self.class.rel
            ),
            check: change.check().into(),
            node: self.class.rel.clone(),
            detail: detail.into(),
            changes: vec![Change::Write {
                path: self.class.rel.clone(),
                content: text.clone(),
            }],
        };
        // The rule `plan` holds its own proposals to, asked before the next edit builds on
        // this one.
        if !proposal.carries() {
            return false;
        }
        self.text = text;
        self.out.proposals.push(proposal);
        true
    }
}

fn links(n: usize) -> String {
    format!("{n} link{}", if n == 1 { "" } else { "s" })
}

// ── declines ────────────────────────────────────────────────────────────────

/// Every class change a standing decision record declined.
struct Declines(Vec<Decline>);

struct Decline {
    class: String,
    key: &'static str,
    value: String,
    record: String,
}

impl Declines {
    /// Read `declines:` off every record no other record supersedes.
    ///
    /// An entry that names no candidate is reported as skipped: the person who wrote it
    /// expects it to hold.
    fn read(records: &[DecisionRecord], skipped: &mut Vec<Skipped>) -> Self {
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
                    skipped.push(Skipped {
                        check: "declines".into(),
                        node: r.rel.clone(),
                        reason: "an entry under `declines:` names no `class:` with an `edge:`, \
                                 `values:` or `edge_policy:`, so it holds nothing back"
                            .into(),
                    });
                }
                out.extend(read);
            }
        }
        Self(out)
    }

    fn of(&self, class: &str, key: &str, value: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|d| d.class == class && d.key == key && d.value == value)
            .map(|d| d.record.as_str())
    }
}

fn stem(rel: &str) -> Option<&str> {
    std::path::Path::new(rel).file_stem()?.to_str()
}

fn decline(entry: &Value, record: &str) -> Vec<Decline> {
    let text = |key: &str| Some(entry.get(key)?.as_str()?.trim()).filter(|s| !s.is_empty());
    let Some(class) = text("class") else {
        return Vec::new();
    };
    ["edge", "values", "edge_policy"]
        .into_iter()
        .filter_map(|key| {
            Some(Decline {
                class: class.into(),
                key,
                value: text(key)?.into(),
                record: record.into(),
            })
        })
        .collect()
}

// ── the edit ────────────────────────────────────────────────────────────────

/// `text` with `change` written into it, or `None` where the lines cannot be shown to hold
/// exactly that change.
fn apply(text: &str, change: &Declaration) -> Option<String> {
    let mut want: Mapping = yidam_core::yaml::from_str(text).ok()?;
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    match change {
        Declaration::Edge {
            relationship,
            targets,
            description,
        } => {
            let entries: Vec<[(&str, &str); 4]> = targets
                .iter()
                .map(|target| {
                    [
                        ("relationship", *relationship),
                        ("target", target.as_str()),
                        ("direction", "out"),
                        ("description", description.as_str()),
                    ]
                })
                .collect();
            add_edges(&mut lines, &entries)?;
            let edges = want
                .entry(Value::from("edges"))
                .or_insert_with(|| Value::Sequence(Vec::new()));
            if edges.is_null() {
                *edges = Value::Sequence(Vec::new());
            }
            let Value::Sequence(edges) = edges else {
                return None;
            };
            edges.extend(entries.iter().map(|e| {
                Value::Mapping(
                    e.iter()
                        .map(|(k, v)| (Value::from(*k), Value::from(*v)))
                        .collect(),
                )
            }));
        }
        Declaration::Values { property, values } => {
            add_values(&mut lines, property, values)?;
            let Some(Value::Sequence(properties)) = want.get_mut("properties") else {
                return None;
            };
            let entry = properties
                .iter_mut()
                .find(|p| p.get("name").and_then(Value::as_str) == Some(*property))?;
            let Value::Mapping(entry) = entry else {
                return None;
            };
            let set = values.iter().map(|v| Value::from(v.as_str())).collect();
            entry.insert(Value::from("values"), Value::Sequence(set));
        }
        Declaration::Characteristic => {
            let at = top_key(&lines, "edges").map_or(lines.len(), |i| above_comments(&lines, i));
            lines.insert(at, "edge_policy: characteristic".into());
            want.insert(Value::from("edge_policy"), Value::from("characteristic"));
        }
    }
    let written = format!("{}\n", lines.join("\n"));
    let got: Mapping = yidam_core::yaml::from_str(&written).ok()?;
    (got == want).then_some(written)
}

/// The line a top-level `key:` is on.
fn top_key(lines: &[String], key: &str) -> Option<usize> {
    lines.iter().position(|l| {
        l.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(':'))
    })
}

/// Above the comment block that sits directly on line `at`, which is about that line.
fn above_comments(lines: &[String], mut at: usize) -> usize {
    while at > 0 && lines[at - 1].starts_with('#') {
        at -= 1;
    }
    at
}

/// One past the last line of the block a top-level key on line `at` opens.
fn block_end(lines: &[String], at: usize) -> usize {
    let mut end = at + 1;
    for (i, l) in lines.iter().enumerate().skip(at + 1) {
        if l.trim().is_empty() || l.starts_with('#') {
            continue;
        }
        if !l.starts_with(' ') && !l.starts_with("- ") {
            break;
        }
        end = i + 1;
    }
    end
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// The column a block's list items start at.
fn item_indent(lines: &[String]) -> Option<usize> {
    lines
        .iter()
        .find(|l| l.trim_start().starts_with("- "))
        .map(|l| indent(l))
}

/// `value` as a YAML scalar, quoted where a plain one would read as something else.
fn scalar(value: &str) -> Option<String> {
    Some(
        yidam_core::yaml::to_string(&Value::from(value))
            .ok()?
            .trim_end()
            .to_string(),
    )
}

fn add_edges(lines: &mut Vec<String>, entries: &[[(&str, &str); 4]]) -> Option<()> {
    let at = match top_key(lines, "edges") {
        Some(at) => at,
        None => {
            lines.push("edges:".into());
            lines.len() - 1
        }
    };
    if lines[at].trim_end() == "edges: []" {
        lines[at] = "edges:".into();
    }
    let end = block_end(lines, at);
    let pad = item_indent(&lines[at + 1..end]).unwrap_or(2);
    let mut new = Vec::new();
    for entry in entries {
        for (i, (key, value)) in entry.iter().enumerate() {
            let lead = if i == 0 { "- " } else { "  " };
            let head = format!("{:pad$}{lead}{key}:", "");
            if *key == "description" {
                new.push(format!("{head} >-"));
                new.extend(
                    draft::wrap_at(value, pad + 4, 90)
                        .lines()
                        .map(str::to_string),
                );
            } else {
                new.push(format!("{head} {}", scalar(value)?));
            }
        }
    }
    lines.splice(end..end, new);
    Some(())
}

/// Write `values:` under the `type:` of the property named `name`.
fn add_values(lines: &mut Vec<String>, name: &str, values: &[String]) -> Option<()> {
    let at = top_key(lines, "properties")?;
    let end = block_end(lines, at);
    let pad = item_indent(&lines[at + 1..end])?;
    let is_item = |l: &str| indent(l) == pad && l[pad..].starts_with("- ");
    // The key a line gives this item, whether it opens the item or follows inside it.
    let key = |l: &str| -> Option<(String, String)> {
        let body = if is_item(l) {
            &l[pad + 2..]
        } else if indent(l) == pad + 2 {
            l.trim_start()
        } else {
            return None;
        };
        let (k, v) = body.split_once(':')?;
        Some((k.trim().to_string(), v.trim().to_string()))
    };
    let mut starts: Vec<usize> = (at + 1..end).filter(|&i| is_item(&lines[i])).collect();
    starts.push(end);
    let ty = starts.windows(2).find_map(|w| {
        let item = &lines[w[0]..w[1]];
        let named = item.iter().any(|l| {
            key(l).is_some_and(|(k, v)| {
                k == "name"
                    && yidam_core::yaml::from_str::<Value>(&v)
                        .is_ok_and(|v| v.as_str() == Some(name))
            })
        });
        let ty = item
            .iter()
            .position(|l| key(l).is_some_and(|(k, _)| k == "type"))?;
        named.then_some(w[0] + ty)
    })?;
    let set = values
        .iter()
        .map(|v| scalar(v))
        .collect::<Option<Vec<_>>>()?
        .join(", ");
    lines.insert(ty + 1, format!("{:1$}values: [{set}]", "", pad + 2));
    Some(())
}

#[cfg(test)]
mod tests;
