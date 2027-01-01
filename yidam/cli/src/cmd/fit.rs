//! `yidam fit` — where a class's declarations and its instances have parted (RFC-0080).
//!
//! Every gate reads in one direction: an instance is checked against its class. This report
//! reads the other way. For each class it lists the relationships its instances author that
//! it does not declare, the edges it declares that no link exercises, the properties it
//! declares that no instance carries, and whether it has stated an `edge_policy` at all.
//!
//! # It is a report and not a gate
//!
//! It exits zero whatever it finds. `unlicensed-edge` is silent under
//! `edge_policy: characteristic` by design, because a gate must not refuse what a class
//! licensed. That is a rule about what may be refused and not about what may be counted, so
//! the same predicate is read here with its two exemptions lifted
//! ([`crate::cmd::lint::checks::undeclared_links`]). Nothing here calls a coinage wrong.
//!
//! # What was asked for
//!
//! The readings above need only the corpus. [`asked`] needs the corpus to have recorded how it
//! was used, and reports what was asked for more than once and has no declaration (#2135).
//!
//! # What is dated, and what is not
//!
//! An undeclared relationship carries `since`: how many corpus-touching commits it has stood
//! undeclared. A count of links is a level, and a level has no clock. The other two readings
//! carry the `review` RFC-0078 derives for the declaration, whose writer commit is the only
//! clock they get.
//!
//! A third thing is read off the class alone: a closed set its prose lists and `values:` does
//! not declare ([`prose_set`], RFC-0096).

mod asked;
pub(crate) use asked::{authored, populated};
mod prose_set;

use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::cmd::lint::checks::{class_of, undeclared_links};
use crate::cmd::lint::history;
use crate::cmd::review::{Review, ReviewState, Reviews};
use crate::corpus::{Class, Corpus, EdgePolicy};

/// How long a relationship has stood undeclared: [`history::Age`], as this report prints it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(crate) struct Since {
    /// The commit at which the condition began to hold without interruption up to `HEAD`.
    pub commit: String,
    /// That commit's day.
    pub date: String,
    /// Corpus-touching commits it has held for, counting the one at `HEAD`.
    pub commits: usize,
}

/// One relationship a class's instances author that the class does not declare.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Undeclared {
    /// The relationship as written. Empty when the links name none.
    pub relationship: String,
    /// How many links bear it.
    pub links: usize,
    /// How many nodes author it.
    pub nodes: usize,
    /// The classes those links land on, sorted.
    pub targets: Vec<String>,
    /// Absent, never null, where history cannot say (RFC-0080 §3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<Since>,
}

/// One `edges:` entry no link exercises, by the key RFC-0078 gives a declaration.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Unauthored {
    pub relationship: String,
    /// Absent when the entry names no target class.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub target: String,
    /// Absent when the entry does not say which end authors the link.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

/// One `properties:` entry no instance of the class carries.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Uncarried {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

/// One class read against its instances.
#[derive(Debug, serde::Serialize)]
pub(crate) struct ClassFit {
    pub class: String,
    /// `exhaustive`, `characteristic` or `unstated`: the words `yidam schema` uses.
    pub edge_policy: String,
    /// `false` when `edges:` is empty. The `undeclared` list is then the class's whole
    /// vocabulary rather than its overflow.
    pub declares_edges: bool,
    pub instances: usize,
    /// The links instances of this class author that land on another instance.
    pub links: usize,
    pub undeclared: Vec<Undeclared>,
    pub unauthored: Vec<Unauthored>,
    pub uncarried: Vec<Uncarried>,
    /// Sets a description lists and `values:` does not declare (RFC-0096).
    ///
    /// Not read by [`Self::fits`]: the instances and the declaration may agree entirely. What
    /// is missing is a declaration a check could read.
    pub prose_sets: Vec<prose_set::ProseSet>,
}

impl ClassFit {
    fn fits(&self) -> bool {
        self.undeclared.is_empty() && self.unauthored.is_empty() && self.uncarried.is_empty()
    }
}

/// The classes that part from their instances, the worst first (RFC-0094 §5).
///
/// The report itself is in name order and ranks nothing. This is for a reader with time for
/// some of it: most undeclared links, since each is an instance that needed a word the class
/// lacked; then most declarations nothing uses, which may only be early; then the name.
pub(crate) fn worst_first(report: &FitReport) -> Vec<&ClassFit> {
    let undeclared = |c: &ClassFit| c.undeclared.iter().map(|u| u.links).sum::<usize>();
    let unused = |c: &ClassFit| c.unauthored.len() + c.uncarried.len();
    let mut ranked: Vec<&ClassFit> = report.classes.iter().filter(|c| !c.fits()).collect();
    ranked.sort_by(|a, b| {
        (undeclared(b), unused(b))
            .cmp(&(undeclared(a), unused(a)))
            .then_with(|| a.class.cmp(&b.class))
    });
    ranked
}

/// The report's sums, over the classes it lists.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(crate) struct FitTotals {
    pub classes: usize,
    pub instances: usize,
    pub links: usize,
    /// (class, relationship) pairs: one relationship undeclared by two classes is two.
    pub undeclared_relationships: usize,
    pub undeclared_links: usize,
    /// Entries, not relationships: one declared at both ends is two declarations.
    pub unauthored_edges: usize,
    pub uncarried_properties: usize,
    pub policy_unstated: usize,
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct FitReport {
    /// Repository-relative corpus root, as `graph` reports it.
    pub corpus_dir: String,
    pub totals: FitTotals,
    pub classes: Vec<ClassFit>,
    /// What was asked for and is not modeled. Absent under `--class`: a word nothing declares
    /// belongs to no class.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked: Option<asked::Asked>,
}

/// The word a policy is reported as, spelled as `yidam schema` spells it.
fn policy_word(policy: &EdgePolicy) -> &'static str {
    match policy {
        EdgePolicy::Exhaustive => "exhaustive",
        EdgePolicy::Characteristic => "characteristic",
        EdgePolicy::Unstated => "unstated",
    }
}

/// How long each (class, relationship) pair has stood undeclared, up to `HEAD`.
///
/// One fold over [`history::replay`]. The condition is read per frame against the class
/// file **as it stood at that commit**, never today's. Reading today's `edges:` over the
/// whole walk would date a relationship declared last month as never undeclared.
///
/// A pair's entry is dropped in any frame where the condition does not hold, so a
/// relationship that was authored, dropped and authored again dates from the second
/// authoring. A pair that holds only in uncommitted edits has no entry.
///
/// Empty where history cannot say: see [`crate::git::history_is_whole`]. An error where git
/// could not read it.
pub(crate) fn undeclared_since(root: &Path) -> Result<HashMap<(String, String), history::Age>> {
    if !crate::cmd::lint::unread::history_is_whole(root)? {
        return Ok(HashMap::new());
    }
    // Value is (sha, ts, index of the frame the condition began at); the index becomes a
    // count once the walk is over, as in `history::age_while`.
    let mut since: HashMap<(String, String), (String, i64, usize)> = HashMap::new();
    let mut frames = 0usize;
    history::replay(root, |f| {
        let mut holding: HashSet<(String, String)> = HashSet::new();
        for (node, links) in f.links {
            let name = history::class_of(node);
            let Some(class) = f.classes.get(&name) else {
                continue;
            };
            for (relationship, target) in links {
                // A link counts when it lands on another instance: `Edges::instance_links`.
                if !f.links.contains_key(target) {
                    continue;
                }
                if class.edges.iter().any(|e| e.relationship == *relationship) {
                    continue;
                }
                // Or the class it lands on does, from the receiving end: `undeclared_links`.
                let received = f.classes.get(&history::class_of(target)).is_some_and(|c| {
                    c.edges
                        .iter()
                        .any(|e| e.relationship == *relationship && e.receives_from(&name))
                });
                if received {
                    continue;
                }
                holding.insert((name.clone(), relationship.clone()));
            }
        }
        since.retain(|pair, _| holding.contains(pair));
        for pair in holding {
            since
                .entry(pair)
                .or_insert_with(|| (f.sha.to_string(), f.ts, frames));
        }
        frames += 1;
    })?;
    Ok(since
        .into_iter()
        .map(|(pair, (sha, ts, first))| {
            (
                pair,
                history::Age {
                    sha,
                    ts,
                    // `HEAD` inclusive, as every other age here is.
                    commits: frames - first,
                },
            )
        })
        .collect())
}

fn since_of(age: &history::Age) -> Since {
    let iso = crate::cmd::export::unix_to_iso(age.ts.max(0) as u64);
    Since {
        commit: age.sha.clone(),
        date: iso.split('T').next().unwrap_or(&iso).to_string(),
        commits: age.commits,
    }
}

/// The report over `read`, for every class the corpus owns or the one named.
///
/// `ages` and `reviews` are what history says, taken as arguments so the readings of the
/// working tree can be tested without a repository.
pub(crate) fn fit_data(
    read: &Corpus,
    only: Option<&str>,
    ages: &HashMap<(String, String), history::Age>,
    reviews: &Reviews,
) -> FitReport {
    let (nodes, edges, classes) = (read.nodes(), read.edges(), read.classes());
    let class_names: Vec<String> = nodes.iter().map(class_of).collect();

    // Every link between instances, as (authoring class, relationship, class landed on).
    // What `unauthored` asks of: an entry is exercised when one of these joins the two
    // classes the way the entry says.
    let mut joins: HashSet<(&str, &str, &str)> = HashSet::new();
    let mut links_by_class: HashMap<&str, usize> = HashMap::new();
    let mut instances_by_class: HashMap<&str, usize> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        *instances_by_class.entry(&class_names[i]).or_default() += 1;
        for (edge, target) in edges.instance_links(i) {
            let relationship = edge
                .written_as(n)
                .relationship
                .as_deref()
                .unwrap_or_default();
            joins.insert((&class_names[i], relationship, &class_names[target]));
            *links_by_class.entry(&class_names[i]).or_default() += 1;
        }
    }

    // class → relationship → (links, authoring nodes, classes landed on).
    type Row<'a> = (usize, BTreeSet<usize>, BTreeSet<&'a str>);
    let mut undeclared: HashMap<&str, BTreeMap<&str, Row<'_>>> = HashMap::new();
    for link in undeclared_links(nodes, edges, classes) {
        let row = undeclared
            .entry(link.class.name.as_str())
            .or_default()
            .entry(link.relationship)
            .or_default();
        row.0 += 1;
        row.1.insert(link.node);
        row.2.insert(&class_names[link.target]);
    }

    let mut carried: HashMap<&str, HashSet<&str>> = HashMap::new();
    // class → (property, value) per instance, for the values a string can hold.
    let mut held: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        let pairs = || n.inst.properties.iter().flatten();
        carried
            .entry(&class_names[i])
            .or_default()
            .extend(pairs().filter_map(|(k, _)| k.as_str()));
        held.entry(&class_names[i])
            .or_default()
            .extend(pairs().filter_map(|(k, v)| Some((k.as_str()?, v.as_str()?))));
    }

    let mut ordered: Vec<&Class> = classes
        .iter()
        .filter(|c| only.is_none_or(|name| c.name == name))
        .collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));

    let mut out = Vec::new();
    for class in ordered {
        let name = class.name.as_str();
        let review = reviews.of(name);

        let mut rows: Vec<Undeclared> = undeclared
            .remove(name)
            .unwrap_or_default()
            .into_iter()
            .map(|(relationship, (links, authors, targets))| Undeclared {
                relationship: relationship.to_string(),
                links,
                nodes: authors.len(),
                targets: targets.into_iter().map(str::to_string).collect(),
                since: ages
                    .get(&(name.to_string(), relationship.to_string()))
                    .map(since_of),
            })
            .collect();
        // Most links first, then by relationship, which the map already ordered.
        rows.sort_by(|a, b| b.links.cmp(&a.links));

        let unauthored = class
            .edges
            .iter()
            .filter(|e| !exercised(&joins, name, e))
            .map(|e| Unauthored {
                relationship: e.relationship.clone(),
                target: e.target.clone(),
                direction: e.direction.clone(),
                review: review
                    .and_then(|r| r.edge(&e.relationship, &e.target, e.direction.as_deref()))
                    .cloned(),
            })
            .collect();

        let keys = carried.get(name);
        let uncarried = class
            .properties
            .iter()
            .filter(|p| !keys.is_some_and(|k| k.contains(p.name.as_str())))
            .map(|p| Uncarried {
                name: p.name.clone(),
                review: review.and_then(|r| r.property(&p.name)).cloned(),
            })
            .collect();

        let prose_sets = class
            .properties
            .iter()
            .filter_map(|p| {
                let held = held.get(name).into_iter().flatten();
                prose_set::prose_set(p, held.filter(|(k, _)| *k == p.name).map(|(_, v)| *v))
            })
            .collect();

        out.push(ClassFit {
            class: name.to_string(),
            edge_policy: policy_word(&class.edge_policy).to_string(),
            declares_edges: !class.edges.is_empty(),
            instances: instances_by_class.get(name).copied().unwrap_or(0),
            links: links_by_class.get(name).copied().unwrap_or(0),
            undeclared: rows,
            unauthored,
            uncarried,
            prose_sets,
        });
    }

    let mut totals = FitTotals {
        classes: out.len(),
        ..FitTotals::default()
    };
    for c in &out {
        totals.instances += c.instances;
        totals.links += c.links;
        totals.undeclared_relationships += c.undeclared.len();
        totals.undeclared_links += c.undeclared.iter().map(|u| u.links).sum::<usize>();
        totals.unauthored_edges += c.unauthored.len();
        totals.uncarried_properties += c.uncarried.len();
        totals.policy_unstated += usize::from(c.edge_policy == "unstated");
    }

    FitReport {
        corpus_dir: crate::paths::slash(read.dir().strip_prefix(read.root()).unwrap_or(read.dir())),
        totals,
        classes: out,
        asked: None,
    }
}

/// Does any link join the two classes the way `entry`, declared on `class`, says?
///
/// The three arms are [`crate::corpus::authored_relationships`]'s: `out` is authored by this
/// class onto the target, `in` by the target onto this class, and an entry with no direction
/// is exercised from either end. An entry with no `target` is exercised by a link onto any
/// class, as `edge-target-class` reads it.
fn exercised(
    joins: &HashSet<(&str, &str, &str)>,
    class: &str,
    entry: &crate::corpus::ClassEdge,
) -> bool {
    let rel = entry.relationship.as_str();
    let other = entry.target.as_str();
    let out = || {
        joins
            .iter()
            .any(|(a, r, t)| *a == class && *r == rel && (other.is_empty() || *t == other))
    };
    let inward = || {
        joins
            .iter()
            .any(|(a, r, t)| *t == class && *r == rel && (other.is_empty() || *a == other))
    };
    match entry.direction.as_deref() {
        Some("out") => out(),
        Some("in") => inward(),
        _ => out() || inward(),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn review_text(review: Option<&Review>) -> String {
    let Some(r) = review else {
        return String::new();
    };
    let state = match r.state {
        ReviewState::Drafted => "drafted",
        ReviewState::Attested => "attested",
        ReviewState::Unattested => "unattested",
    };
    // Eight characters, cut here rather than asked of git: an abbreviation git chooses
    // varies in length by clone. The JSON carries the full name.
    let mut text = format!("{state} {}", r.commit.get(..8).unwrap_or(&r.commit));
    // A co-author line is text from whoever wrote the commit, so a control character in it is
    // shown as its escape.
    if !r.agents.is_empty() {
        let agents = crate::yaml_text::one_line(&r.agents.join(", "));
        let _ = write!(text, ", with {agents}");
    }
    text
}

/// Left and right halves of each row, the right aligned in one column per block.
fn rows(out: &mut String, title: &str, rows: &[(String, String)]) {
    if rows.is_empty() {
        return;
    }
    let _ = writeln!(out, "  {title}");
    let width = rows
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0);
    for (left, right) in rows {
        if right.is_empty() {
            let _ = writeln!(out, "    {left}");
        } else {
            let _ = writeln!(out, "    {left:<width$}   {right}");
        }
    }
}

pub(crate) fn render_fit(r: &FitReport) -> String {
    let mut out = render_classes(r);
    if let Some(a) = &r.asked {
        let _ = write!(out, "\n\n{}", asked::render(a));
    }
    out
}

fn render_classes(r: &FitReport) -> String {
    let t = &r.totals;
    if t.classes == 0 {
        return format!("fit: no class definitions under {}", r.corpus_dir);
    }
    let mut out = format!(
        "fit: {}, {}, {} between instances\n     {} over {} · {} nothing authors\n     {} nothing carries · {} with edge_policy unstated\n",
        count(t.classes, "class", "classes"),
        count(t.instances, "instance", "instances"),
        count(t.links, "link", "links"),
        count(
            t.undeclared_relationships,
            "undeclared relationship",
            "undeclared relationships"
        ),
        count(t.undeclared_links, "link", "links"),
        count(t.unauthored_edges, "edge", "edges"),
        count(t.uncarried_properties, "property", "properties"),
        count(t.policy_unstated, "class", "classes"),
    );
    for c in &r.classes {
        let _ = writeln!(
            out,
            "\n{}  ({}, {} · {}, {})",
            c.class,
            c.edge_policy,
            if c.declares_edges {
                "declares edges"
            } else {
                "declares no edges"
            },
            count(c.instances, "instance", "instances"),
            count(c.links, "link", "links"),
        );
        if c.edge_policy == "unstated" {
            let _ = writeln!(out, "  edge_policy is unstated");
        }
        if c.fits() {
            let _ = writeln!(out, "  fits what it declares");
        }
        let name_width = c
            .undeclared
            .iter()
            .map(|u| u.relationship.chars().count().max("(none)".len()))
            .max()
            .unwrap_or(0);
        let undeclared: Vec<(String, String)> = c
            .undeclared
            .iter()
            .map(|u| {
                let name = if u.relationship.is_empty() {
                    "(none)"
                } else {
                    &u.relationship
                };
                (
                    format!(
                        "{name:<name_width$}  {} from {}, onto {}",
                        count(u.links, "link", "links"),
                        count(u.nodes, "node", "nodes"),
                        u.targets.join(", "),
                    ),
                    u.since
                        .as_ref()
                        .map(|s| format!("since {}, {} commit(s)", s.date, s.commits))
                        .unwrap_or_default(),
                )
            })
            .collect();
        rows(&mut out, "undeclared relationships", &undeclared);
        let unauthored: Vec<(String, String)> = c
            .unauthored
            .iter()
            .map(|e| {
                let target = if e.target.is_empty() {
                    "(any)"
                } else {
                    &e.target
                };
                let left = match e.direction.as_deref() {
                    Some("in") => format!("in {} <- {target}", e.relationship),
                    Some(d) => format!("{d} {} -> {target}", e.relationship),
                    None => format!("{} -> {target}", e.relationship),
                };
                (left, review_text(e.review.as_ref()))
            })
            .collect();
        rows(&mut out, "declared edges nothing authors", &unauthored);
        let uncarried: Vec<(String, String)> = c
            .uncarried
            .iter()
            .map(|p| (p.name.clone(), review_text(p.review.as_ref())))
            .collect();
        rows(&mut out, "declared properties nothing carries", &uncarried);
        let prose_sets: Vec<(String, String)> = c
            .prose_sets
            .iter()
            .map(|p| {
                let mut right = format!("held by {}", count(p.nodes, "node", "nodes"));
                if !p.outside.is_empty() {
                    let _ = write!(
                        right,
                        ", and outside it: {}",
                        p.outside
                            .iter()
                            .map(|o| format!("{} ({})", o.value, o.nodes))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                (format!("{}: {}", p.name, p.values.join(" | ")), right)
            })
            .collect();
        rows(
            &mut out,
            "sets a description lists and `values:` does not",
            &prose_sets,
        );
    }
    out.trim_end().to_string()
}

/// Report how far each class has parted from what it declares.
pub(crate) fn fit(
    root: Option<&Path>,
    class: Option<&str>,
    format: crate::report::Format,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let read = Corpus::open(&root);
    if let Some(name) = class {
        if !read.classes().iter().any(|c| c.name == name) {
            let mut known: Vec<&str> = read.classes().iter().map(|c| c.name.as_str()).collect();
            known.sort_unstable();
            anyhow::bail!(
                "`{name}` is not a class this corpus owns — it has {}",
                if known.is_empty() {
                    "none".to_string()
                } else {
                    known.join(", ")
                }
            );
        }
    }
    // Both history readings are skipped where they could say nothing new: `since` when no
    // class has an undeclared relationship, which is what the replay would date.
    let none = HashMap::new();
    let bare = fit_data(&read, class, &none, &Reviews::default());
    let mut data = if bare.classes.iter().all(ClassFit::fits) {
        bare
    } else {
        let ages = if bare.totals.undeclared_relationships > 0 {
            // Left out as in a thin clone, and said: every other reading is of the working tree.
            undeclared_since(&root).unwrap_or_else(|why| {
                crate::stderr::log_line!(
                    "warning: git could not be asked how long each relationship has been \
                     undeclared: {why}"
                );
                none
            })
        } else {
            none
        };
        let reviews = crate::cmd::review::reviews(read.root(), read.classes()).warned();
        fit_data(&read, class, &ages, &reviews)
    };
    if class.is_none() {
        data.asked = Some(asked::asked(&root, &read)?);
    }
    crate::report::finish(&root, format, data, |r| println!("{}", render_fit(r)))
}

/// `yidam fit`'s arguments.
#[derive(clap::Args, Debug)]
pub struct FitArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
    /// Report one class instead of every class the corpus owns.
    #[arg(long, value_name = "NAME")]
    class: Option<String>,
}

impl FitArgs {
    /// Run `yidam fit` as these arguments ask.
    pub fn run(self) -> Result<()> {
        fit(
            self.root.as_deref(),
            self.class.as_deref(),
            self.format.value,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{git, write};

    const GAGE: &str = ".yidam/corpus/gage.ont.yml";

    fn class_file(name: &str, body: &str) -> String {
        format!("class: {name}\nlabel: {name}\ndescription: A {name}.\n{body}")
    }

    /// An instance of `class` named `name`, with `links` as `(relationship, target)` and
    /// `properties` as keys. A target is written relative to the corpus directory.
    fn node(root: &Path, class: &str, name: &str, links: &[(&str, &str)], properties: &[&str]) {
        let mut body = format!("class: {class}\nlabel: {name}\ndescription: One.\n");
        if !properties.is_empty() {
            body.push_str("properties:\n");
            for p in properties {
                let _ = writeln!(body, "  {p}: x");
            }
        }
        body.push_str("links:\n");
        let _ = writeln!(
            body,
            "  - target: ../{class}.ont.yml\n    relationship: instance-of"
        );
        for (relationship, target) in links {
            let _ = writeln!(body, "  - target: ../{target}");
            if !relationship.is_empty() {
                let _ = writeln!(body, "    relationship: {relationship}");
            }
        }
        write(root, &format!(".yidam/corpus/{class}/{name}.yml"), &body);
    }

    fn report(root: &Path, only: Option<&str>) -> FitReport {
        fit_data(
            &Corpus::open(root),
            only,
            &HashMap::new(),
            &Reviews::default(),
        )
    }

    fn class<'a>(r: &'a FitReport, name: &str) -> &'a ClassFit {
        r.classes
            .iter()
            .find(|c| c.class == name)
            .unwrap_or_else(|| panic!("no class `{name}` in {r:?}"))
    }

    fn repo() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "person@example.com"]);
        git(root, &["config", "user.name", "Person"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        tmp
    }

    fn commit(root: &Path, msg: &str) -> String {
        git(root, &["add", "-A"]);
        git(root, &["commit", "-q", "-m", msg]);
        crate::git::fixture::git_out(root, &["rev-parse", "HEAD"])
    }

    // ── undeclared ────────────────────────────────────────────────────────────

    /// The first lifted exemption: `characteristic` licenses a coinage, and it is counted.
    #[test]
    fn a_coinage_under_characteristic_is_counted() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            root,
            GAGE,
            &class_file(
                "gage",
                "edge_policy: characteristic\nedges:\n  - relationship: measures\n    target: reach\n    direction: out\n",
            ),
        );
        write(
            root,
            ".yidam/corpus/reach.ont.yml",
            &class_file("reach", ""),
        );
        node(root, "reach", "upper", &[], &[]);
        node(
            root,
            "gage",
            "a",
            &[
                ("measures", "reach/upper.yml"),
                ("related-to", "reach/upper.yml"),
                ("related-to", "gage/b.yml"),
            ],
            &[],
        );
        node(root, "gage", "b", &[("related-to", "reach/upper.yml")], &[]);

        let r = report(root, None);
        let gage = class(&r, "gage");
        assert_eq!(gage.edge_policy, "characteristic");
        assert!(gage.declares_edges);
        assert_eq!((gage.instances, gage.links), (2, 4));
        assert_eq!(gage.undeclared.len(), 1, "{:?}", gage.undeclared);
        let row = &gage.undeclared[0];
        assert_eq!(row.relationship, "related-to");
        assert_eq!((row.links, row.nodes), (3, 2));
        assert_eq!(row.targets, ["gage", "reach"]);
        assert!(
            row.since.is_none(),
            "outside a repository `since` is absent"
        );
        assert!(gage.unauthored.is_empty(), "`measures` is exercised");
    }

    /// The second lifted exemption: an empty `edges:` does not skip the class. Its links are
    /// its whole vocabulary, and `declares_edges: false` says so.
    #[test]
    fn a_class_declaring_no_edges_lists_every_relationship() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[("", "gage/a.yml")], &[]);

        let r = report(root, None);
        let gage = class(&r, "gage");
        assert_eq!(gage.edge_policy, "unstated");
        assert!(!gage.declares_edges);
        let names: Vec<&str> = gage
            .undeclared
            .iter()
            .map(|u| u.relationship.as_str())
            .collect();
        assert_eq!(names, ["", "feeds"], "equal counts order by relationship");
        assert_eq!(r.totals.policy_unstated, 1);
        assert_eq!(r.totals.undeclared_relationships, 2);
        assert_eq!(r.totals.undeclared_links, 2);
    }

    /// A link to the class file, into the catalog, or at nothing is not a relationship here.
    #[test]
    fn only_links_landing_on_an_instance_are_read() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(
            root,
            "gage",
            "a",
            &[("cites", "../catalog/x.md"), ("feeds", "gage/missing.yml")],
            &[],
        );
        let r = report(root, None);
        assert_eq!(class(&r, "gage").links, 0);
        assert!(class(&r, "gage").undeclared.is_empty());
    }

    #[test]
    fn rows_are_ordered_by_links_then_relationship() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(
            root,
            "gage",
            "a",
            &[
                ("b-rare", "gage/b.yml"),
                ("z-common", "gage/b.yml"),
                ("a-rare", "gage/b.yml"),
            ],
            &[],
        );
        node(root, "gage", "b", &[("z-common", "gage/a.yml")], &[]);
        let r = report(root, None);
        let names: Vec<&str> = class(&r, "gage")
            .undeclared
            .iter()
            .map(|u| u.relationship.as_str())
            .collect();
        assert_eq!(names, ["z-common", "a-rare", "b-rare"]);
    }

    /// What keeps the shared predicate shared: under `exhaustive` the links listed here are
    /// exactly the links `unlicensed-edge` reports.
    #[test]
    fn under_exhaustive_the_undeclared_links_are_the_lints_findings() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            root,
            GAGE,
            &class_file(
                "gage",
                "edge_policy: exhaustive\nedges:\n  - relationship: feeds\n    target: gage\n",
            ),
        );
        node(
            root,
            "gage",
            "a",
            &[
                ("feeds", "gage/b.yml"),
                ("related-to", "gage/b.yml"),
                ("near", "gage/b.yml"),
            ],
            &[],
        );
        node(root, "gage", "b", &[("related-to", "gage/a.yml")], &[]);

        let read = Corpus::open(root);
        let check =
            crate::cmd::lint::checks::unlicensed_edge(read.nodes(), read.edges(), read.classes());
        let r = report(root, None);
        assert_eq!(r.totals.undeclared_links, 3);
        assert_eq!(check.violations.len(), r.totals.undeclared_links);
    }

    // ── unauthored ────────────────────────────────────────────────────────────

    /// Each row of the direction table, exercised and not.
    #[test]
    fn an_entry_is_exercised_the_way_its_direction_says() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            root,
            GAGE,
            &class_file(
                "gage",
                "edges:\n  - relationship: out-used\n    target: reach\n    direction: out\n  \
                 - relationship: out-wrong-end\n    target: reach\n    direction: out\n  \
                 - relationship: in-used\n    target: reach\n    direction: in\n  \
                 - relationship: in-wrong-end\n    target: reach\n    direction: in\n  \
                 - relationship: either-out\n    target: reach\n  \
                 - relationship: either-in\n    target: reach\n  \
                 - relationship: wrong-class\n    target: reach\n    direction: out\n  \
                 - relationship: any-target\n    direction: out\n  \
                 - relationship: never\n    target: reach\n",
            ),
        );
        write(
            root,
            ".yidam/corpus/reach.ont.yml",
            &class_file("reach", ""),
        );
        node(
            root,
            "gage",
            "a",
            &[
                ("out-used", "reach/r.yml"),
                ("in-wrong-end", "reach/r.yml"),
                ("either-out", "reach/r.yml"),
                ("wrong-class", "gage/b.yml"),
                ("any-target", "gage/b.yml"),
            ],
            &[],
        );
        node(root, "gage", "b", &[], &[]);
        node(
            root,
            "reach",
            "r",
            &[
                ("out-wrong-end", "gage/a.yml"),
                ("in-used", "gage/a.yml"),
                ("either-in", "gage/a.yml"),
            ],
            &[],
        );

        let r = report(root, None);
        let names: Vec<&str> = class(&r, "gage")
            .unauthored
            .iter()
            .map(|e| e.relationship.as_str())
            .collect();
        assert_eq!(
            names,
            ["out-wrong-end", "in-wrong-end", "wrong-class", "never"],
            "in the order the class file declares them"
        );
        assert_eq!(r.totals.unauthored_edges, 4);
    }

    // ── uncarried ─────────────────────────────────────────────────────────────

    #[test]
    fn a_property_is_carried_when_any_instance_holds_the_key() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            root,
            GAGE,
            &class_file(
                "gage",
                "properties:\n  - name: datum\n    type: string\n  - name: river\n    type: string\n",
            ),
        );
        node(root, "gage", "a", &[], &["river"]);
        node(root, "gage", "b", &[], &[]);
        let r = report(root, None);
        let names: Vec<&str> = class(&r, "gage")
            .uncarried
            .iter()
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(names, ["datum"]);
    }

    /// A class with no instances lists every declaration, and `instances: 0` says why.
    #[test]
    fn a_class_with_no_instances_lists_everything_it_declares() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(
            root,
            GAGE,
            &class_file(
                "gage",
                "properties:\n  - name: datum\n    type: string\nedges:\n  - relationship: feeds\n    target: gage\n",
            ),
        );
        let r = report(root, None);
        let gage = class(&r, "gage");
        assert_eq!((gage.instances, gage.links), (0, 0));
        assert_eq!(gage.uncarried.len(), 1);
        assert_eq!(gage.unauthored.len(), 1);
        assert!(gage.undeclared.is_empty());
    }

    // ── the report ────────────────────────────────────────────────────────────

    #[test]
    fn one_class_is_reported_with_totals_of_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        write(
            root,
            ".yidam/corpus/reach.ont.yml",
            &class_file("reach", ""),
        );
        node(root, "gage", "a", &[("feeds", "reach/r.yml")], &[]);
        node(root, "reach", "r", &[("fed-by", "gage/a.yml")], &[]);
        let r = report(root, Some("reach"));
        assert_eq!(r.classes.len(), 1);
        assert_eq!(r.totals.classes, 1);
        assert_eq!(r.totals.undeclared_relationships, 1);
        assert_eq!(report(root, None).totals.undeclared_relationships, 2);
    }

    #[test]
    fn a_class_with_nothing_to_report_still_prints() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", "edge_policy: exhaustive\n"));
        let text = render_fit(&report(root, None));
        assert!(
            text.contains("gage  (exhaustive, declares no edges · 0 instances, 0 links)\n  fits what it declares"),
            "{text}"
        );
        assert!(text.starts_with("fit: 1 class, 0 instances, 0 links between instances\n"));
    }

    #[test]
    fn the_text_never_calls_a_coinage_wrong() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        let text = render_fit(&report(root, None));
        assert!(
            text.contains("    feeds   1 link from 1 node, onto gage"),
            "{text}"
        );
        for word in ["wrong", "error", "violation", "unlicensed"] {
            assert!(!text.contains(word), "`{word}` in {text}");
        }
    }

    // ── since ─────────────────────────────────────────────────────────────────

    fn pair(class: &str, relationship: &str) -> (String, String) {
        (class.to_string(), relationship.to_string())
    }

    const DECLARES_FEEDS: &str = "edges:\n  - relationship: feeds\n    target: gage\n";

    /// A relationship declared and later undeclared dates from the commit that removed the
    /// declaration, not from its first use.
    #[test]
    fn a_relationship_dates_from_the_commit_that_undeclared_it() {
        let tmp = repo();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", DECLARES_FEEDS));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        commit(root, "declared and authored");
        assert!(undeclared_since(root).unwrap().is_empty());

        write(root, GAGE, &class_file("gage", ""));
        let removed = commit(root, "the declaration goes");
        node(root, "gage", "c", &[], &[]);
        commit(root, "an unrelated node");

        let ages = undeclared_since(root).unwrap();
        let age = &ages[&pair("gage", "feeds")];
        assert_eq!(age.sha, removed);
        assert_eq!(age.commits, 2, "the removing commit and the one at HEAD");
    }

    /// Authored, dropped, authored again: it dates from the second authoring.
    #[test]
    fn a_relationship_dropped_and_authored_again_dates_from_the_second() {
        let tmp = repo();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        commit(root, "first authoring");
        node(root, "gage", "a", &[], &[]);
        commit(root, "dropped");
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        let second = commit(root, "second authoring");

        let ages = undeclared_since(root).unwrap();
        let age = &ages[&pair("gage", "feeds")];
        assert_eq!(age.sha, second);
        assert_eq!(age.commits, 1);
    }

    /// A commit outside `.yidam/corpus` is not on the clock.
    #[test]
    fn only_corpus_touching_commits_are_counted() {
        let tmp = repo();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        let first = commit(root, "authored");
        write(root, "README.md", "x\n");
        commit(root, "elsewhere");

        let ages = undeclared_since(root).unwrap();
        let age = &ages[&pair("gage", "feeds")];
        assert_eq!((age.sha.as_str(), age.commits), (first.as_str(), 1));
    }

    /// A pair that exists only in uncommitted edits has no `since`; its committed
    /// neighbour keeps its own.
    #[test]
    fn an_uncommitted_relationship_has_no_since() {
        let tmp = repo();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        commit(root, "authored");
        node(root, "gage", "b", &[("near", "gage/a.yml")], &[]);

        let ages = undeclared_since(root).unwrap();
        let r = fit_data(&Corpus::open(root), None, &ages, &Reviews::default());
        let gage = class(&r, "gage");
        let since = |name: &str| {
            gage.undeclared
                .iter()
                .find(|u| u.relationship == name)
                .unwrap()
                .since
                .clone()
        };
        assert_eq!(since("feeds").map(|s| s.commits), Some(1));
        assert_eq!(since("near"), None);
        let json = serde_json::to_string(&r).unwrap();
        assert!(!json.contains("null"), "absent, never null: {json}");
    }

    #[test]
    fn outside_a_repository_nothing_is_dated() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        assert!(undeclared_since(root).unwrap().is_empty());
    }

    /// A boundary commit looks like a root, and would date everything to itself.
    #[test]
    fn a_shallow_clone_dates_nothing() {
        let tmp = repo();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        commit(root, "authored");
        node(root, "gage", "c", &[], &[]);
        commit(root, "more");
        assert_eq!(undeclared_since(root).unwrap().len(), 1);

        let clones = tempfile::tempdir().unwrap();
        git(
            clones.path(),
            &[
                "clone",
                "-q",
                "--depth",
                "1",
                &format!("file://{}", root.display()),
                "shallow",
            ],
        );
        assert!(undeclared_since(&clones.path().join("shallow"))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn a_partial_clone_dates_nothing() {
        let tmp = repo();
        let root = tmp.path();
        write(root, GAGE, &class_file("gage", ""));
        node(root, "gage", "a", &[("feeds", "gage/b.yml")], &[]);
        node(root, "gage", "b", &[], &[]);
        commit(root, "authored");
        git(root, &["config", "uploadpack.allowFilter", "true"]);

        let clones = tempfile::tempdir().unwrap();
        git(
            clones.path(),
            &[
                "clone",
                "-q",
                "--filter=blob:none",
                &format!("file://{}", root.display()),
                "partial",
            ],
        );
        assert!(undeclared_since(&clones.path().join("partial"))
            .unwrap()
            .is_empty());
    }

    // ── review ────────────────────────────────────────────────────────────────

    /// The join RFC-0080 §4 is for: a declaration nothing uses, beside who wrote it.
    #[test]
    fn an_unused_declaration_carries_its_review() {
        let tmp = repo();
        let root = tmp.path();
        write(
            root,
            GAGE,
            &class_file(
                "gage",
                "properties:\n  - name: datum\n    type: string\nedges:\n  - relationship: feeds\n    target: gage\n    direction: out\n",
            ),
        );
        let wrote = commit(root, "the class");
        let read = Corpus::open(root);
        let reviews = crate::cmd::review::reviews(read.root(), read.classes());
        let r = fit_data(&read, None, &HashMap::new(), &reviews);
        let gage = class(&r, "gage");
        let edge = gage.unauthored[0].review.as_ref().expect("an edge review");
        assert_eq!(edge.commit, wrote);
        assert_eq!(edge.state, ReviewState::Unattested);
        assert_eq!(gage.uncarried[0].review.as_ref().unwrap().commit, wrote);
        let text = render_fit(&r);
        assert!(
            text.contains(&format!("unattested {}", &wrote[..8])),
            "{text}"
        );
    }
}
