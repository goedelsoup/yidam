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
//! What a decision record's `declines:` names is withheld ([`super::decline`]).
//!
//! # The edit is text, and is checked as data
//!
//! A class file holds comments and wrapping a serializer would lose, so a line is inserted
//! and nothing else moves. The result is then parsed and compared with the change made to the
//! parsed original. Where they differ, nothing is drafted and the report says so.

use std::collections::BTreeSet;

use yidam_core::yaml::{Mapping, Value};

use super::decline::Withheld;
use super::draft::{self, Change, Proposal, Verb};
use super::Drafts;
use crate::cmd::fit::{fit_data, ClassFit};
use crate::cmd::lint::checks::undeclared_links;
use crate::cmd::review::Reviews;
use crate::corpus::{Class, Corpus, EdgePolicy};

/// The rows of `fit` a candidate can come from, as a commit's `Finding:` trailer names them.
const UNDECLARED: &str = "fit/undeclared";
const PROSE_SET: &str = "fit/prose_sets";
const POLICY: &str = "fit/edge_policy";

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

/// Draft every class change `after` licenses into `drafts`, in class order.
pub(super) fn candidates(corpus: &Corpus, after: Option<usize>, drafts: &mut Drafts) {
    let Some(after) = after.map(|n| n.max(1)) else {
        return;
    };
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
            drafts: &mut *drafts,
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
}

/// One class's candidates.
struct Drafting<'a, 'r> {
    class: &'a Class,
    drafts: &'a mut Drafts<'r>,
}

impl Drafting<'_, '_> {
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
        self.drafts.skip(check, &self.class.rel, reason);
    }

    /// Whether a record declined `change`, noting the first that did.
    fn declined(&mut self, change: &Declaration) -> bool {
        let (key, value) = change.key();
        let Some(record) = self.drafts.declines.of(&self.class.name, key, value) else {
            return false;
        };
        let withheld = Withheld {
            check: change.check().into(),
            node: self.class.rel.clone(),
            declined: format!("{key}: {value}"),
            record: record.into(),
        };
        self.drafts.withhold(withheld);
        true
    }

    /// Draft `change` unless it was declined or cannot be written. Whether it was drafted.
    fn offer(&mut self, change: &Declaration, detail: &str) -> bool {
        if self.declined(change) {
            return false;
        }
        let Some(text) = apply(&self.drafts.text(&self.class.rel), change) else {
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
                content: text,
            }],
        };
        self.drafts.push(proposal)
    }
}

fn links(n: usize) -> String {
    format!("{n} link{}", if n == 1 { "" } else { "s" })
}

// ── the edit ────────────────────────────────────────────────────────────────

/// `text` with `change` written into it, or `None` where the lines cannot be shown to hold
/// exactly that change.
fn apply(text: &str, change: &Declaration) -> Option<String> {
    let mut want: Mapping = yidam_core::yaml::from_str(text).ok()?;
    // Each line keeps its own ending and a new one takes the file's, so a CRLF class is not
    // rewritten around the lines added to it.
    let cr = match text.split_once('\n') {
        Some((first, _)) if first.ends_with('\r') => "\r",
        _ => "",
    };
    let mut lines: Vec<String> = match text.strip_suffix('\n') {
        Some(body) => body.to_string(),
        None => format!("{text}{cr}"),
    }
    .split('\n')
    .map(str::to_string)
    .collect();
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
            add_edges(&mut lines, &entries, cr)?;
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
            add_values(&mut lines, property, values, cr)?;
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
            lines.insert(at, format!("edge_policy: characteristic{cr}"));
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

fn add_edges(lines: &mut Vec<String>, entries: &[[(&str, &str); 4]], cr: &str) -> Option<()> {
    let at = match top_key(lines, "edges") {
        Some(at) => at,
        None => {
            lines.push(format!("edges:{cr}"));
            lines.len() - 1
        }
    };
    if lines[at].trim_end() == "edges: []" {
        lines[at] = format!("edges:{cr}");
    }
    let end = block_end(lines, at);
    let pad = item_indent(&lines[at + 1..end]).unwrap_or(2);
    let mut new = Vec::new();
    for entry in entries {
        for (i, (key, value)) in entry.iter().enumerate() {
            let lead = if i == 0 { "- " } else { "  " };
            let head = format!("{:pad$}{lead}{key}:", "");
            if *key == "description" {
                new.push(format!("{head} >-{cr}"));
                new.extend(
                    draft::wrap_at(value, pad + 4, 90)
                        .lines()
                        .map(|l| format!("{l}{cr}")),
                );
            } else {
                new.push(format!("{head} {}{cr}", scalar(value)?));
            }
        }
    }
    lines.splice(end..end, new);
    Some(())
}

/// Write `values:` under the `type:` of the property named `name`.
fn add_values(lines: &mut Vec<String>, name: &str, values: &[String], cr: &str) -> Option<()> {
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
    lines.insert(ty + 1, format!("{:1$}values: [{set}]{cr}", "", pad + 2));
    Some(())
}

// ── the edit, read back ─────────────────────────────────────────────────────

/// Whether `after` is `before` with the one declaration `check` names added, and nothing else.
///
/// [`apply`]'s promise asked of a commit somebody else built (#429). The lines are asked too,
/// because a comment or a reflowed description is no change to the data, and a class file
/// holds both.
pub(super) fn only_declares(check: &str, before: &str, after: &str) -> bool {
    let read = |text: &str| yidam_core::yaml::from_str::<Mapping>(text).ok();
    let (Some(mut was), Some(mut is)) = (read(before), read(after)) else {
        return false;
    };
    if !only_adds_lines(before, after) {
        return false;
    }
    let declared = match check {
        UNDECLARED => {
            let edges = |m: &mut Mapping| match m.remove("edges") {
                None | Some(Value::Null) => Some(Vec::new()),
                Some(Value::Sequence(s)) => Some(s),
                Some(_) => None,
            };
            let (Some(had), Some(has)) = (edges(&mut was), edges(&mut is)) else {
                return false;
            };
            has.strip_prefix(had.as_slice()).is_some_and(one_edge)
        }
        PROSE_SET => {
            let properties = |m: &mut Mapping| match m.remove("properties") {
                Some(Value::Sequence(s)) => s,
                _ => Vec::new(),
            };
            one_set(&properties(&mut was), &properties(&mut is))
        }
        POLICY => {
            // Where `was` held a policy already, taking this one away leaves the two unequal.
            is.remove("edge_policy").as_ref().and_then(Value::as_str) == Some("characteristic")
        }
        _ => false,
    };
    declared && was == is
}

/// One relationship, declared for each class it lands on, in the four keys [`apply`] writes.
fn one_edge(added: &[Value]) -> bool {
    let field = |e: &Value, k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
    let relationship = added.first().and_then(|e| field(e, "relationship"));
    relationship.is_some()
        && added.iter().all(|e| {
            e.as_mapping().is_some_and(|m| m.len() == 4)
                && field(e, "relationship") == relationship
                && field(e, "target").is_some()
                && field(e, "direction").as_deref() == Some("out")
                && field(e, "description").is_some()
        })
}

/// `values:` gained by exactly one property that had none.
fn one_set(was: &[Value], is: &[Value]) -> bool {
    if was.len() != is.len() {
        return false;
    }
    let mut changed = was.iter().zip(is).filter(|(a, b)| a != b);
    let (Some((a, b)), None) = (changed.next(), changed.next()) else {
        return false;
    };
    let (Some(a), Some(mut b)) = (a.as_mapping(), b.as_mapping().cloned()) else {
        return false;
    };
    // Equal without `b`'s set, so `a` had none.
    matches!(b.remove("values"), Some(Value::Sequence(v)) if !v.is_empty()) && *a == b
}

/// Every line of `before`, in order, among the lines of `after`. `edges: []` may become the
/// open key [`add_edges`] writes for it.
fn only_adds_lines(before: &str, after: &str) -> bool {
    let mut lines = after.lines();
    before.lines().all(|want| {
        lines.any(|l| l == want || (want.trim_end() == "edges: []" && l.trim_end() == "edges:"))
    })
}

#[cfg(test)]
mod tests;
