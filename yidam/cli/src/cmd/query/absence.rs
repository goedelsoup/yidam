//! Why an answer is empty, derived rather than guessed (#283, E6).
//!
//! # An empty result is where an agent invents
//!
//! A query that typechecks and matches nothing returns zero rows, and zero rows is
//! indistinguishable from a bad embedding, a class nobody has written into yet, or a corpus
//! that genuinely has no view. An agent that cannot tell those apart fills the gap from its
//! own weights — confidently, and under a claim that will be attributed to having worked in
//! the corpus.
//!
//! `retrieve` already has the right instinct one door over: when the index is missing it
//! falls back to keyword search and says `degraded: true` rather than quietly answering
//! worse. This is the same principle applied to **coverage** rather than to method.
//!
//! # Derived, and therefore refusable
//!
//! Every code below is read off something the corpus states — a class the ontology declares,
//! a relationship a class licenses, the edge set the gate resolves. None of it is inferred
//! from the query's shape, which is why the diagnosis can be trusted at the moment it matters
//! most: the moment an agent is deciding whether the silence is the corpus's or its own.
//!
//! The rejections in [`super::check`] answer *the query is wrong*. These answer *the query is
//! right and the corpus is quiet, and here is which kind of quiet*. Neither is the other, and
//! a surface that collapsed them would tell an agent its typo was a true negative.
//!
//! # Diagnosed against the local corpus, always
//!
//! Even on `--across`. `instances` counts this repository's nodes and the declaration read is
//! this repository's ontology, because a foreign corpus's silence is that corpus's claim and
//! folding it in would produce a count over classes that share a name and not a meaning — the
//! reason `--across` runs one execution per corpus in the first place. What the dependency set
//! contributes is [`Absence::elsewhere`], which is a pointer and not an answer.

use std::collections::{BTreeMap, BTreeSet};

use super::check::Checked;
use super::exec::Outcome;
use super::lang::{Dir, Query};
use super::{Context, Graph};
use crate::cmd::lint::checks::class_of;
use crate::corpus::{Meant, NamedBy};

/// The empty answer, explained.
///
/// Present exactly when the query ran and matched nothing. A query that matched something is
/// not absent, and a rejected one never ran.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Absence {
    /// Where the answer became empty. `0` is the entry step.
    pub step: usize,
    /// From a closed set, so a client branches without matching prose.
    pub code: &'static str,
    pub message: String,
    /// The denominator the message is about: instances of the step's class(es) for an entry
    /// step, nodes that reached the previous step for a hop.
    ///
    /// It is what makes `predicate-unsatisfied` a statement rather than a shrug — *none of
    /// three* and *none of nine hundred* are different facts about a corpus.
    pub instances: usize,
    /// Installed packages that hold what this corpus does not, and could answer with
    /// `--across`.
    ///
    /// Always present, empty when none do, so a client never has to distinguish "no
    /// dependency has it" from "nothing looked".
    pub elsewhere: Vec<String>,
}

/// Every code [`Absence::code`] can carry.
///
/// Stated once so a reader outside this module can check a code it was handed — `bench`
/// refuses a negative goal naming a code no query could return (#1907). A list beside the
/// literals rather than an enum, because the wire shape is the string and eight call sites
/// already write it; `every_code_an_absence_carries_is_listed` holds the two together.
pub(crate) const CODES: &[&str] = &[
    "anchor-empty",
    "class-unpopulated",
    "predicate-unsatisfied",
    "no-match",
    "relationship-unknown",
    "relationship-unauthored",
    "no-edge-from-here",
    "edge-lands-elsewhere",
];

/// Diagnose an empty answer.
///
/// Called only when `matched` is zero — the dependency walk below is a directory read per
/// installed package, and an answer that came back with rows has no question to ask.
pub(crate) fn diagnose(
    ctx: &Context,
    parsed: &Query,
    checked: &Checked,
    authored: &BTreeMap<String, BTreeSet<String>>,
    outcome: &Outcome,
    anchor: Option<&super::anchor::Anchor>,
) -> Absence {
    // The first zero. A later step is empty *because* an earlier one was, and reporting the
    // last step would name the place the emptiness arrived rather than the place it began.
    let step = outcome
        .reached
        .iter()
        .position(|n| *n == 0)
        .unwrap_or(outcome.reached.len().saturating_sub(1));

    match step {
        0 => entry(ctx, parsed, checked, anchor),
        _ => hop(ctx, parsed, checked, authored, outcome, step),
    }
}

/// The entry step matched nothing.
fn entry(
    ctx: &Context,
    parsed: &Query,
    checked: &Checked,
    anchor: Option<&super::anchor::Anchor>,
) -> Absence {
    let graph = ctx.graph;
    let empty = Vec::new();
    let classes = checked.narrowed.first().unwrap_or(&empty);
    let instances = graph
        .nodes
        .iter()
        .filter(|n| classes.contains(&class_of(n)))
        .count();
    let held = holders(ctx, classes);
    let elsewhere = packages(&held);

    // An anchor that landed nowhere is its own answer, and it is not a statement about the
    // corpus. Reporting `class-unpopulated` here would blame a populated class for a
    // retrieval that returned no entry node — and on the keyword path, which is where most
    // readers of this repository are, that happens whenever the query's words are not the
    // corpus's words.
    //
    // This corpus's entries, not the anchor's: a spanning anchor names a dependency's entries
    // beside these (#2348), and this diagnosis is about the local corpus alone.
    if let Some(a) = anchor {
        if a.entries.iter().all(|e| e.origin.is_some()) {
            return Absence {
                step: 0,
                code: "anchor-empty",
                message: format!(
                    "the similarity anchor resolved to no entry node, so nothing was walked \
                     from. {} — this is a statement about the retrieval, not about the {}{} \
                     instance(s) the corpus holds.",
                    match a.degraded_reason {
                        Some(reason) => format!(
                            "It ran as keyword search rather than similarity ({reason}){}",
                            a.repair.map(|r| format!("; {r}")).unwrap_or_default()
                        ),
                        None => "It ran as semantic search".to_string(),
                    },
                    instances,
                    match classes.len() {
                        1 => format!(" `{}`", classes[0]),
                        _ => String::new(),
                    }
                ),
                instances,
                elsewhere,
            };
        }
    }

    if instances == 0 {
        return Absence {
            step: 0,
            code: "class-unpopulated",
            message: format!(
                "{} {} declared and holds no instances in this corpus. The ontology names it; \
                 nothing has been written into it yet.{}",
                names(classes),
                is_are(classes),
                offer(&held)
            ),
            instances,
            elsewhere,
        };
    }

    let predicates: Vec<String> = parsed.steps[0]
        .filter
        .iter()
        .map(super::lang::Pred::spelled)
        .collect();
    if !predicates.is_empty() {
        return Absence {
            step: 0,
            code: "predicate-unsatisfied",
            message: format!(
                "{} holds {instances} instance(s) and none satisfies `{}`.{} This is a real \
                 empty result: the corpus has the nodes and does not have the value.",
                names(classes),
                predicates.join("`, `"),
                values_seen(graph, classes, &parsed.steps[0]),
            ),
            instances,
            elsewhere,
        };
    }

    // Every remaining shape is one the arms above should have caught — a class with instances
    // and no predicate matches all of them. Reported rather than asserted away, because an
    // `unreachable!` here would turn a wrong diagnosis into a crashed query.
    Absence {
        step: 0,
        code: "no-match",
        message: format!(
            "{} holds {instances} instance(s) and none satisfied the entry step.",
            names(classes)
        ),
        instances,
        elsewhere,
    }
}

/// A hop landed nowhere.
fn hop(
    ctx: &Context,
    parsed: &Query,
    checked: &Checked,
    authored: &BTreeMap<String, BTreeSet<String>>,
    outcome: &Outcome,
    step: usize,
) -> Absence {
    let graph = ctx.graph;
    let hop = &parsed.hops[step - 1];
    let rel = &hop.relationship;
    let from = outcome.reached[step - 1];
    let empty = Vec::new();
    let source = checked.narrowed.get(step - 1).unwrap_or(&empty);
    let landing = checked.narrowed.get(step).unwrap_or(&empty);
    let elsewhere = elsewhere(ctx, landing);

    // **The row this whole module is most worth having.** A relationship a class licenses and
    // no instance has ever authored is either an ontology that overreached or a corpus with a
    // gap, and it is invisible from every other angle: the class file says the relationship
    // exists, the gate has nothing to complain about, and a traversal by it comes back empty
    // exactly like a traversal by a name that was mistyped. Surfacing it produces the kind of
    // open question the corpus wants.
    if !authored.contains_key(rel) {
        let declared: Vec<&str> = graph
            .classes
            .iter()
            .filter(|c| source.contains(&c.name) && c.edges.iter().any(|e| &e.relationship == rel))
            .map(|c| c.name.as_str())
            .collect();
        // **Declared-and-unused and never-heard-of are two findings, not one.** They come
        // back from a traversal identically and their repairs are opposite: the first is a
        // corpus that has not written a relationship its ontology promises, and the second is
        // almost always a name that was mistyped — which the check has already said, in the
        // near-miss diagnostic beside this. One code covering both would hand a caller a
        // sentence about the ontology when the answer is a typo.
        if declared.is_empty() {
            return Absence {
                step,
                code: "relationship-unknown",
                message: format!(
                    "no class declares `{rel}` and no instance authors it, so this hop could \
                     not have gone anywhere. Check the name against the step's diagnostics \
                     before reading this as a gap in the corpus."
                ),
                instances: from,
                elsewhere,
            };
        }
        return Absence {
            step,
            code: "relationship-unauthored",
            message: format!(
                "`{}` declares `{rel}` and no instance in this corpus authors it. The \
                 relationship exists in the ontology and not in the graph — either the \
                 ontology reached past the corpus, or this is a gap worth an `open:` commit.",
                declared.join("`, `")
            ),
            instances: from,
            elsewhere,
        };
    }

    // The links are here and the hop's own filter turned every one of them away. The code is
    // the one a hop with no link to follow gets, because that is what the filter left; the
    // message says which it was (RFC-0097).
    let away = outcome.turned_away[step];
    if outcome.followed[step] == 0 && away > 0 {
        return Absence {
            step,
            code: "no-edge-from-here",
            message: format!(
                "{away} `{rel}` edge(s) join the {from} node(s) that reached the previous step, \
                 and none satisfies `{}`. The edges are there; no edge with that qualifier is.",
                hop.spelled_filter(),
            ),
            instances: from,
            elsewhere,
        };
    }

    if outcome.followed[step] == 0 {
        return Absence {
            step,
            code: "no-edge-from-here",
            message: format!(
                "`{rel}` is authored in this corpus, by {}, and none of the {from} node(s) \
                 that reached the previous step has one {}. The relationship is in use; it is \
                 not in use here.",
                names(&authored[rel].iter().cloned().collect::<Vec<_>>()),
                match hop.direction {
                    Dir::Out => "leaving it",
                    Dir::In => "pointing at it",
                }
            ),
            instances: from,
            elsewhere,
        };
    }

    Absence {
        step,
        code: "edge-lands-elsewhere",
        message: format!(
            "{} `{rel}` edge(s) were followed from the {from} node(s) that reached the \
             previous step, and nothing they landed on satisfied {}. The edges are there and \
             they go somewhere else.",
            outcome.followed[step],
            names(landing)
        ),
        instances: from,
        elsewhere,
    }
}

/// One or many class names, backticked — a noun phrase, so the sentence supplies its own verb.
fn names(classes: &[String]) -> String {
    match classes.is_empty() {
        true => "no class".to_string(),
        false => format!("`{}`", classes.join("`, `")),
    }
}

/// `is` or `are`, agreeing with how many classes [`names`] just listed.
fn is_are(classes: &[String]) -> &'static str {
    match classes.len() {
        1 => "is",
        _ => "are",
    }
}

/// The values the corpus actually holds for a predicate's property.
///
/// The half of "say which" that turns a refusal into a next action: an agent told only that
/// nothing satisfies `regulated=yes` cannot tell a misspelled value from a corpus that has
/// never recorded one. Capped, because the point is to show the shape of what is there and a
/// corpus with nine hundred distinct values has answered the question by the third.
fn values_seen(graph: &Graph, classes: &[String], step: &super::lang::Step) -> String {
    const SHOW: usize = 3;
    // A degree predicate names a relationship, which no instance writes as a property.
    let Some(pred) = step.filter.iter().find(|p| p.degree.is_none()) else {
        return String::new();
    };
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for node in graph
        .nodes
        .iter()
        .filter(|n| classes.contains(&class_of(n)))
    {
        let Some(props) = node.inst.properties.as_ref() else {
            continue;
        };
        let Some(value) = props.get(yidam_core::yaml::Value::String(pred.prop.clone())) else {
            continue;
        };
        if let Some(text) = value.as_str() {
            seen.insert(text.to_string());
        }
    }
    if seen.is_empty() {
        return format!(" No instance writes `{}` at all.", pred.prop);
    }
    let shown: Vec<String> = seen.iter().take(SHOW).map(|v| format!("`{v}`")).collect();
    format!(
        " The value(s) present are {}{}.",
        shown.join(", "),
        match seen.len() > SHOW {
            true => format!(" and {} more", seen.len() - SHOW),
            false => String::new(),
        }
    )
}

/// A dependency that holds what this corpus does not: which one, and what the query's word
/// means there.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Holder {
    package: String,
    /// The word the query wrote.
    word: String,
    /// The dependency's class or classes by that word. Never [`Meant::Nothing`].
    meant: Meant,
}

/// Installed packages holding instances of any of these classes: [`holders`], by name.
fn elsewhere(ctx: &Context, classes: &[String]) -> Vec<String> {
    packages(&holders(ctx, classes))
}

/// The packages `holders` names, once each, in the order they were read.
fn packages(holders: &[Holder]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for holder in holders {
        if !out.contains(&holder.package) {
            out.push(holder.package.clone());
        }
    }
    out
}

/// Each installed package that names one of these classes and holds an instance of it
/// (RFC-0100 §3.2).
///
/// **Asked by name, not by directory.** A dependency names a class by its slug, by its label,
/// or by another name it declares (RFC-0076), and [`crate::corpus::class_meant`] is the one
/// reading of that: `query --across` runs by it, so what this finds is what that run asks
/// (#3097). A dependency with no class file at all is asked for a directory of the name.
/// Either way an instance has to be there. A dependency that declares the class and holds
/// nothing in it is as quiet as this corpus is.
///
/// A class file read per package and a directory read per match. Run only on an empty answer.
/// The packages are the context's [`installed`](Context::installed), read with the corpus, so
/// this reads no `tonpa.lock`.
///
/// **Silent in two situations, and both are the same argument.** A query about a past commit
/// gets no offer: a dependency set has no history — what this repository has is whatever
/// `tonpa.lock` names *now* — so pointing at today's packages to explain a past corpus's
/// silence would be an anachronism dressed as a lead. That is the reason `--across` and
/// `--at` are refused together, one field further in. And a run that already spanned the
/// dependency set gets none either: it looked, and "re-run with `--across`" to a caller who
/// did is advice to repeat the query that just came back empty.
fn holders(ctx: &Context, classes: &[String]) -> Vec<Holder> {
    let graph = ctx.graph;
    if classes.is_empty() || ctx.at().is_some() || !graph.across.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for dep in &ctx.installed {
        let declared = crate::corpus::read_classes(&dep.corpus_dir);
        for word in classes {
            let meant = match declared.is_empty() {
                true => Meant::One(word.clone(), NamedBy::Slug),
                false => crate::corpus::class_meant(&declared, word),
            };
            let holds = |slug: &String| has_instance(&dep.corpus_dir.join(slug));
            let held = match &meant {
                Meant::Nothing => false,
                Meant::One(slug, _) => holds(slug),
                Meant::Several(slugs, _) => slugs.iter().any(holds),
            };
            if held {
                out.push(Holder {
                    package: dep.name.clone(),
                    word: word.clone(),
                    meant,
                });
            }
        }
    }
    out
}

/// Whether a class directory holds an instance file.
fn has_instance(dir: &std::path::Path) -> bool {
    std::fs::read_dir(dir)
        .map(|mut entries| {
            entries.any(|e| {
                e.map(|e| e.path().extension().is_some_and(|x| x == "yml"))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// The offer to look next door, when there is one.
///
/// `--across` reaches a dependency that files the class under the query's own word, and one
/// that files it under another slug and declares the word as a name for it. The second is told
/// what that corpus calls it, because the rows come back under that class. A dependency where
/// the word means several classes is not offered a spanning run: that run chooses none of them.
fn offer(holders: &[Holder]) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut spanned: Vec<Holder> = Vec::new();
    for holder in holders {
        match &holder.meant {
            Meant::Nothing => {}
            Meant::One(_, NamedBy::Slug) => spanned.push(holder.clone()),
            Meant::One(slug, by) => {
                let _ = write!(
                    out,
                    " `{}` calls it `{slug}`, matched by {}.",
                    holder.package,
                    by.phrase()
                );
                spanned.push(holder.clone());
            }
            Meant::Several(slugs, by) => {
                let _ = write!(
                    out,
                    " In `{}`, `{}` is {} of {} classes, `{}`, and `--across` chooses none of \
                     them, so query that corpus for one, and read the result as its claim rather \
                     than this one's.",
                    holder.package,
                    holder.word,
                    by.noun(),
                    slugs.len(),
                    slugs.join("`, `")
                );
            }
        }
    }
    if !spanned.is_empty() {
        let _ = write!(
            out,
            " `{}` holds instances of it — re-run with `--across` to query the dependency \
             set, and read the result as that corpus's claim rather than this one's.",
            packages(&spanned).join("`, `")
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::query::{run, run_across, Options};

    /// [`CODES`] is a second copy of what the literals above say, and a copy drifts. A code
    /// added to a diagnosis and not to the list would be one `bench` refuses to let a goal
    /// expect; one left in the list after its diagnosis went would be a goal that can never
    /// pass.
    #[test]
    fn every_code_an_absence_carries_is_listed() {
        let source = include_str!("absence.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        let marker = format!("code: {}", '"');
        let written: BTreeSet<&str> = production
            .split(marker.as_str())
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        let listed: BTreeSet<&str> = CODES.iter().copied().collect();
        assert_eq!(written, listed);
        assert_eq!(listed.len(), CODES.len(), "a code is listed twice");
    }

    /// A corpus shaped so each absence code has exactly one way to be reached.
    ///
    /// `note` is declared and empty; `never-used` is declared and authored by nobody;
    /// `sources-from` is authored by `gage` and by no `reach`; and `gage` writes a `units`
    /// value no reasonable query would guess. Every one of those is invisible from the
    /// outside — which is the point, since each produces the same zero rows.
    fn write(dir: &std::path::Path, rel: &str, body: &str) {
        let path = dir.join(".yidam/corpus").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "reach.ont.yml",
            "class: reach\nedges:\n  - relationship: measured-by\n    target: gage\n    \
             direction: out\n  - relationship: never-used\n    target: gage\n    \
             direction: out\n",
        );
        write(
            dir.path(),
            "gage.ont.yml",
            "class: gage\nproperties:\n  - name: units\n    type: string\nedges:\n  \
             - relationship: sources-from\n    target: concept\n    direction: out\n",
        );
        write(dir.path(), "concept.ont.yml", "class: concept\n");
        // Declared, and holding nothing. The whole point of the class. It declares a
        // property so the `--across` test below has a predicate to fail on — without one,
        // every spanning query it could ask would either match or be rejected.
        write(
            dir.path(),
            "note.ont.yml",
            "class: note\nproperties:\n  - name: kind\n    type: string\n",
        );
        write(
            dir.path(),
            "reach/tailwater.yml",
            "class: reach\nlabel: Tailwater\nlinks:\n  - target: ../gage/canyon.yml\n    \
             relationship: measured-by\n",
        );
        write(
            dir.path(),
            "gage/canyon.yml",
            "class: gage\nlabel: Canyon\nproperties:\n  units: cubic feet per second\n\
             links:\n  - target: ../concept/flow.yml\n    relationship: sources-from\n",
        );
        write(
            dir.path(),
            "concept/flow.yml",
            "class: concept\nlabel: Flow\n",
        );
        dir
    }

    fn absent(dir: &tempfile::TempDir, query: &str) -> Absence {
        let report = run(dir.path(), query, &Options::default()).unwrap();
        assert!(report.rejected.is_none(), "{:?}", report.rejected);
        assert_eq!(
            report.matched, 0,
            "this query was supposed to match nothing"
        );
        report.absence.expect("an empty answer carries an absence")
    }

    /// Row one: the ontology declares it; the walk finds none.
    #[test]
    fn a_declared_class_with_no_instances_says_so() {
        let a = absent(&fixture(), "note");
        assert_eq!((a.code, a.step, a.instances), ("class-unpopulated", 0, 0));
        assert!(a.message.contains("`note`"), "{}", a.message);
        assert!(a.message.contains("nothing has been written into it yet"));
    }

    /// Row two: it has instances and none satisfies the predicate — **and say which**. The
    /// values present are the half that turns a dead end into a next action: without them an
    /// agent cannot tell a misspelled value from a corpus that never recorded one.
    #[test]
    fn a_predicate_nothing_satisfies_names_the_values_that_are_there() {
        let a = absent(&fixture(), "gage[units=cfs]");
        assert_eq!((a.code, a.instances), ("predicate-unsatisfied", 1));
        assert!(a.message.contains("units=cfs"), "{}", a.message);
        assert!(
            a.message.contains("`cubic feet per second`"),
            "the values present are the point of this arm:\n{}",
            a.message
        );
    }

    /// Row three, and the one worth more than it looks. A relationship a class licenses and
    /// no instance uses is either an ontology that overreached or a corpus with a gap, and it
    /// is invisible from every other angle: the class file says it exists, the gate has
    /// nothing to complain about, and the traversal comes back exactly like a typo would.
    #[test]
    fn a_relationship_the_ontology_declares_and_nobody_authors_is_named_as_such() {
        let a = absent(&fixture(), "reach -never-used-> gage");
        assert_eq!((a.code, a.step), ("relationship-unauthored", 1));
        assert!(
            a.message.contains("`reach` declares `never-used`"),
            "{}",
            a.message
        );
        assert!(
            a.message.contains("reached past the corpus") || a.message.contains("open:"),
            "{}",
            a.message
        );
    }

    /// The other half of that split. A name nothing declares and nothing authors is almost
    /// always a typo — the check has already said so in the near-miss diagnostic beside this
    /// — and answering it with a sentence about the ontology having overreached would send a
    /// reader to audit a class file over a misspelling.
    #[test]
    fn a_relationship_nothing_declares_is_not_reported_as_an_ontology_gap() {
        let a = absent(&fixture(), "reach -measurd-by-> gage");
        assert_eq!((a.code, a.step), ("relationship-unknown", 1));
        assert!(
            a.message.contains("no class declares `measurd-by`"),
            "{}",
            a.message
        );
    }

    /// The relationship is in use, and not here. Distinct from the row above because the
    /// repairs are opposite: one is a corpus that has not written a relationship, the other
    /// is a query pointed at the wrong end of one that is written.
    #[test]
    fn a_relationship_used_elsewhere_but_not_here_is_a_different_answer() {
        let a = absent(&fixture(), "reach -sources-from-> concept");
        assert_eq!((a.code, a.step), ("no-edge-from-here", 1));
        assert!(
            a.message.contains("authored in this corpus, by `gage`"),
            "{}",
            a.message
        );
    }

    /// Edges were followed and nothing they landed on qualified. The count is what separates
    /// this from `no-edge-from-here`, and reporting either as the other would send a reader
    /// to look for a relationship that is right there.
    #[test]
    fn edges_that_go_somewhere_the_step_rejects_say_how_many_were_followed() {
        let a = absent(&fixture(), "reach -measured-by-> gage[units=cfs]");
        assert_eq!(
            (a.code, a.step, a.instances),
            ("edge-lands-elsewhere", 1, 1)
        );
        assert!(
            a.message.contains("1 `measured-by` edge(s) were followed"),
            "{}",
            a.message
        );
    }

    /// An anchor that lands nowhere is a statement about the retrieval, not about the corpus.
    /// Reporting `class-unpopulated` here would blame a populated class for a search whose
    /// words were not the corpus's words — which on the keyword path is most of the time.
    #[test]
    fn an_anchor_that_resolves_to_nothing_does_not_blame_the_class() {
        let a = absent(&fixture(), r#"reach~"zzzz qqqq wwww" -measured-by-> gage"#);
        assert_eq!((a.code, a.step), ("anchor-empty", 0));
        assert!(
            a.instances > 0,
            "the class is populated and the message says so"
        );
        assert!(a.message.contains("not about the"), "{}", a.message);
    }

    /// An answer is not absent. The field is null rather than a code meaning "fine", because
    /// the one thing it must never be is ambiguous.
    #[test]
    fn an_answer_carries_no_absence_and_neither_does_a_rejection() {
        let dir = fixture();
        assert!(run(dir.path(), "reach", &Options::default())
            .unwrap()
            .absence
            .is_none());
        let rejected = run(dir.path(), "raech", &Options::default()).unwrap();
        assert!(rejected.rejected.is_some());
        assert!(
            rejected.absence.is_none(),
            "a rejected query never ran, so there is nothing to diagnose"
        );
    }

    // ── row four: reachable only through a dependency ─────────────────────────

    /// The same corpus, plus an installed package that has written into the class this one
    /// declares and left empty.
    fn with_dependency() -> tempfile::TempDir {
        let dir = fixture();
        let write_dep = |rel: &str, body: &str| {
            let path = dir.path().join(".yidam/tonpa/upstream").join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        write_dep("manifest.yml", "commit: \"abc1234\"\n");
        write_dep(
            "corpus/note.ont.yml",
            "class: note\nproperties:\n  - name: kind\n    type: string\n",
        );
        write_dep(
            "corpus/note/upstream-note.yml",
            "class: note\nlabel: Upstream note\nproperties:\n  kind: upstream\n",
        );
        crate::deps::test_lock::lock(dir.path(), &["upstream"]);
        dir
    }

    #[test]
    fn a_class_this_corpus_left_empty_and_a_dependency_filled_says_where_to_look() {
        let a = absent(&with_dependency(), "note");
        assert_eq!(a.code, "class-unpopulated");
        assert_eq!(a.elsewhere, vec!["upstream".to_string()]);
        assert!(a.message.contains("--across"), "{}", a.message);
        assert!(
            a.message
                .contains("that corpus's claim rather than this one's"),
            "the offer must not read as though the answer would be this repository's:\n{}",
            a.message
        );
    }

    /// A caller who already spanned the dependency set is not told to span it. The offer is
    /// advice, and advice to repeat the query that just came back empty is noise.
    #[test]
    fn a_run_that_already_spanned_the_dependency_set_is_offered_nothing() {
        let dir = with_dependency();
        // The dependency *does* hold `note` instances — the previous test is the proof —
        // and this predicate is one none of them satisfies. So the offer would fire if the
        // spanning run did not suppress it.
        let report = run_across(dir.path(), "note[kind=absent]", &Options::default()).unwrap();
        assert!(report.rejected.is_none(), "{:?}", report.rejected);
        assert_eq!(report.matched, 0);
        let a = report.absence.expect("still empty, still diagnosed");
        assert!(
            a.elsewhere.is_empty(),
            "it looked next door already: {:?}",
            a.elsewhere
        );
        assert!(!a.message.contains("--across"), "{}", a.message);
    }

    // ── the hint reads names (RFC-0100 §3.2) ──────────────────────────────────

    /// The fixture, plus a package that files what this corpus calls `note` under another
    /// slug. `how` is the rest of its class file: a label, or a declared other name.
    fn with_dependency_calling_it(slug: &str, how: &str, instance: bool) -> tempfile::TempDir {
        let dir = fixture();
        let write_dep = |rel: &str, body: &str| {
            let path = dir.path().join(".yidam/tonpa/upstream").join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        write_dep("manifest.yml", "commit: \"abc1234\"\n");
        write_dep(
            &format!("corpus/{slug}.ont.yml"),
            &format!("class: {slug}\n{how}"),
        );
        if instance {
            write_dep(
                &format!("corpus/{slug}/first.yml"),
                &format!("class: {slug}\nlabel: First\n"),
            );
        }
        crate::deps::test_lock::lock(dir.path(), &["upstream"]);
        dir
    }

    /// The dependency has no `note/` directory. It has `memo/`, and `memo` declares `note` as
    /// another name. The directory read this replaced found nothing here.
    #[test]
    fn a_dependency_that_declares_the_class_as_another_name_is_found() {
        let dir = with_dependency_calling_it("memo", "aliases:\n  - Note\n", true);
        let a = absent(&dir, "note");
        assert_eq!(a.code, "class-unpopulated");
        assert_eq!(a.elsewhere, vec!["upstream".to_string()]);
        assert!(
            a.message
                .contains("`upstream` calls it `memo`, matched by a declared other name"),
            "{}",
            a.message
        );
        assert!(
            a.message.contains("re-run with `--across`"),
            "{}",
            a.message
        );
        // What the hint offers is what the run does, and the row is that corpus's own class.
        let spanned = run_across(dir.path(), "note", &Options::default()).unwrap();
        assert_eq!(spanned.matched, 1, "{:?}", spanned.diagnostics);
        assert_eq!(spanned.results[0]["node"], "upstream::memo/first.yml");
        assert_eq!(spanned.results[0]["class"], "memo");
        assert_eq!(spanned.results[0]["origin"], "upstream");
        assert_eq!(spanned.diagnostics.len(), 1);
        assert_eq!(spanned.diagnostics[0].level, "info");
        assert_eq!(spanned.diagnostics[0].code, "class-resolved");
        assert_eq!(
            spanned.diagnostics[0].message,
            "`upstream` calls `note` `memo`, matched by a declared other name, and was asked \
             for `memo`"
        );
    }

    /// Two of the dependency's classes share the name, so neither the run nor the hint picks
    /// one, and both say which they are.
    #[test]
    fn a_name_two_classes_of_a_dependency_share_is_chosen_by_neither() {
        let dir = with_dependency_calling_it("memo", "aliases:\n  - Note\n", true);
        std::fs::write(
            dir.path()
                .join(".yidam/tonpa/upstream/corpus/minute.ont.yml"),
            "class: minute\naliases:\n  - note\n",
        )
        .unwrap();
        let a = absent(&dir, "note");
        assert_eq!(a.elsewhere, vec!["upstream".to_string()]);
        assert!(
            a.message.contains(
                "`note` is a declared other name of 2 classes, `memo`, `minute`, and \
                 `--across` chooses none of them"
            ),
            "{}",
            a.message
        );
        assert!(!a.message.contains("re-run with"), "{}", a.message);

        let spanned = run_across(dir.path(), "note", &Options::default()).unwrap();
        assert_eq!(spanned.matched, 0);
        assert_eq!(spanned.diagnostics.len(), 1);
        assert_eq!(spanned.diagnostics[0].code, "corpus-excluded");
        assert_eq!(
            spanned.diagnostics[0].message,
            "`upstream` was not queried: `note` is a declared other name of 2 of its classes, \
             `memo`, `minute`, and none is chosen"
        );
    }

    /// A class of the dependency filed as the query wrote it wins over one that only declares
    /// the word, so what `--across` returned before is what it returns.
    #[test]
    fn the_dependencys_own_slug_wins_over_a_declared_name() {
        let dir = with_dependency_calling_it("memo", "aliases:\n  - note\n", true);
        let corpus = dir.path().join(".yidam/tonpa/upstream/corpus");
        std::fs::write(corpus.join("note.ont.yml"), "class: note\n").unwrap();
        std::fs::create_dir_all(corpus.join("note")).unwrap();
        std::fs::write(corpus.join("note/own.yml"), "class: note\nlabel: Own\n").unwrap();
        let spanned = run_across(dir.path(), "note", &Options::default()).unwrap();
        assert_eq!(spanned.matched, 1, "{:?}", spanned.results);
        assert_eq!(spanned.results[0]["node"], "upstream::note/own.yml");
        assert!(spanned.diagnostics.is_empty(), "{:?}", spanned.diagnostics);
    }

    /// The far end of a hop is renamed as the entry is, and a predicate is judged against the
    /// class the dependency files it under.
    #[test]
    fn every_step_of_a_path_is_asked_in_the_dependencys_words() {
        let dir = with_dependency_calling_it(
            "memo",
            "aliases:\n  - note\nproperties:\n  - name: kind\n    type: string\n",
            false,
        );
        let corpus = dir.path().join(".yidam/tonpa/upstream/corpus");
        std::fs::write(
            corpus.join("station.ont.yml"),
            "class: station\nlabel: Gage\nedges:\n  - relationship: described-in\n    \
             target: memo\n    direction: out\n",
        )
        .unwrap();
        std::fs::create_dir_all(corpus.join("station")).unwrap();
        std::fs::create_dir_all(corpus.join("memo")).unwrap();
        std::fs::write(
            corpus.join("station/a.yml"),
            "class: station\nlabel: A\nlinks:\n  - target: ../memo/first.yml\n    \
             relationship: described-in\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("memo/first.yml"),
            "class: memo\nlabel: First\nproperties:\n  kind: field\n",
        )
        .unwrap();
        let spanned = run_across(
            dir.path(),
            "gage -described-in-> note[kind=field]",
            &Options::default(),
        )
        .unwrap();
        assert!(spanned.rejected.is_none(), "{:?}", spanned.rejected);
        assert_eq!(spanned.matched, 1, "{:?}", spanned.diagnostics);
        assert_eq!(spanned.results[0]["node"], "upstream::memo/first.yml");
        let resolved: Vec<usize> = spanned
            .diagnostics
            .iter()
            .filter(|d| d.code == "class-resolved")
            .map(|d| d.step)
            .collect();
        assert_eq!(resolved, [0, 1]);
    }

    #[test]
    fn a_dependency_that_labels_the_class_with_the_name_is_found() {
        let a = absent(
            &with_dependency_calling_it("memo", "label: Note\n", true),
            "note",
        );
        assert_eq!(a.elsewhere, vec!["upstream".to_string()]);
        assert!(a.message.contains("matched by its label"), "{}", a.message);
    }

    /// Naming the class is not holding it. A dependency whose `memo` is as empty as this
    /// corpus's `note` is offered for nothing.
    #[test]
    fn a_dependency_that_names_the_class_and_holds_nothing_is_not_offered() {
        let a = absent(
            &with_dependency_calling_it("memo", "aliases:\n  - note\n", false),
            "note",
        );
        assert!(a.elsewhere.is_empty(), "{:?}", a.elsewhere);
        assert!(!a.message.contains("upstream"), "{}", a.message);
    }

    /// A dependency that calls something else entirely by an unrelated name is not a lead.
    #[test]
    fn a_dependency_that_does_not_name_the_class_is_not_offered() {
        let a = absent(
            &with_dependency_calling_it("memo", "aliases:\n  - minute\n", true),
            "note",
        );
        assert!(a.elsewhere.is_empty(), "{:?}", a.elsewhere);
    }

    /// A dependency with no class file at all still answers for a directory of the name, as
    /// it did when the directory was all that was read.
    #[test]
    fn a_dependency_that_declares_nothing_is_still_found_by_its_directory() {
        let dir = fixture();
        let path = dir.path().join(".yidam/tonpa/upstream");
        std::fs::create_dir_all(path.join("corpus/note")).unwrap();
        std::fs::write(path.join("manifest.yml"), "commit: \"abc1234\"\n").unwrap();
        std::fs::write(
            path.join("corpus/note/first.yml"),
            "class: note\nlabel: First\n",
        )
        .unwrap();
        crate::deps::test_lock::lock(dir.path(), &["upstream"]);
        let a = absent(&dir, "note");
        assert_eq!(a.elsewhere, vec!["upstream".to_string()]);
        assert!(
            a.message.contains("re-run with `--across`"),
            "{}",
            a.message
        );
    }
}
