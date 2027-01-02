//! The benchmark's half of a rename. `.yidam/bench/questions.yml` cites nodes by id, and a goal in
//! `.yidam/bench/goals.yml` expects them by id, so a command that changes an id changes it in both
//! (#2670, #2718).
//!
//! Without this, every question citing a renamed node became false, and `yidam lint` reported
//! each as `question-cite-unresolved` for the author to correct by hand. A goal was worse: `bench`
//! scored it against a node no arm could return, and said nothing. `rename` and every `migrate`
//! step that moves a node call [`respell`] with what changed, once for each of [`SETS`].
//!
//! # Edited as text
//!
//! A set is written by hand and most of its lines are comments, so it is never re-emitted.
//! [`Set::citations`] finds where each id is written, and only those bytes change. As in
//! [`super::rename::respell`], the scan is held to the parse: the edited text has to read as the set
//! with exactly those ids changed. One that does not is refused before anything is written, because
//! the alternative is a citation left behind.
//!
//! # A goal's query
//!
//! A goal also names classes, in its `anchored:` query. A class rename leaves that query naming a
//! class the corpus does not have, and `bench` rejects it, so those names change with the ids.
//! After a split or a merge, which class a step meant is the author's to say, so the goal is named.
//!
//! A query filters on properties and values too. [`refilter`] rewrites those a migration renames,
//! where [`super::rename_filters`] can say what the query means, and names each other goal the
//! migration affects (#2887). It never stops a migration: a goal it cannot rewrite is a goal to name.
//!
//! # A set that cannot be read
//!
//! It is left alone, and named. It was already an error `lint` reports, nothing can be said
//! about what its text cites, and it is no reason to stop the author renaming a node.

use std::path::Path;

use yidam_core::yaml::Value;

use super::bench::questions::{question_line, read_questions};
use super::migrate_blocks::key_token;
use super::rename::{
    ends_plain_key, flow_scalar, join_lines, split_lines, Edit, Left, Spot, Unhandled, What,
};
use super::rename_filters::{Change as FilterChange, Reading};
use crate::corpus::id::{NodeId, CORPUS_DIR};
use crate::yaml_text::{needs_escape, one_line, quoted};

/// A file under `.yidam/bench/` that names nodes.
#[derive(Debug)]
pub(crate) struct Set {
    /// Repository-relative.
    pub file: &'static str,
    /// What a report calls it.
    name: &'static str,
    /// The key of its list, and what one entry of that list is called.
    list: &'static str,
    entry: &'static str,
    /// The keys of an entry whose scalars are ids.
    ids: &'static [&'static str],
    /// The key of an entry whose scalar is a query.
    query: Option<&'static str>,
    /// What a report counts an edit to it as.
    what: What,
}

pub(crate) const QUESTIONS: Set = Set {
    file: ".yidam/bench/questions.yml",
    name: "question set",
    list: "questions",
    entry: "question",
    ids: &["cites", "also"],
    query: None,
    what: What::Question,
};

pub(crate) const GOALS: Set = Set {
    file: ".yidam/bench/goals.yml",
    name: "goal set",
    list: "goals",
    entry: "goal",
    ids: &["expect"],
    query: Some("anchored"),
    what: What::Goal,
};

pub(crate) const SETS: [&Set; 2] = [&QUESTIONS, &GOALS];

/// Every scalar written under one of `keys` in `text`, found as [`Set::citations`] finds an id.
///
/// For a list of a node's that names other nodes, as `cites:` does (#3253).
pub(crate) fn scalars(text: &str, keys: &'static [&'static str]) -> Vec<Citation> {
    Set {
        ids: keys,
        query: None,
        ..QUESTIONS
    }
    .citations(text)
}

/// The set `file` is, where it is one.
pub(crate) fn set_at(file: &str) -> Option<&'static Set> {
    SETS.into_iter().find(|s| s.file == file)
}

/// One id, or one query, as it is written in a set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Citation {
    /// 1-based.
    pub line: usize,
    /// Its byte range on that line, inside any quotes.
    pub start: usize,
    pub end: usize,
    pub id: String,
    /// Whether it is a query, which names classes, and not an id.
    query: bool,
}

impl Citation {
    /// The quote it is written in, or nothing.
    fn quote<'a>(&self, text: &'a str) -> &'a str {
        let line = text.lines().nth(self.line - 1).unwrap_or_default();
        let before = self
            .start
            .checked_sub(1)
            .and_then(|at| line.get(at..self.start));
        before.filter(|q| matches!(*q, "\"" | "'")).unwrap_or("")
    }
}

/// What a command changes: ids, and in a class rename the class they are in.
pub(crate) struct Change<'a> {
    /// The new id of a node that moves, both without `.yml`.
    pub ids: &'a dyn Fn(&str) -> Option<String>,
    /// The class's old name and its new one.
    pub class: Option<(&'a str, &'a str)>,
}

impl Change<'_> {
    /// What `written` becomes, or none where nothing in it changes.
    ///
    /// `bench` reads an `expect` entry in any form a person types an id in, so an entry keeps the
    /// one it has: `.yml` or not, and whatever path is before the id. A question's id has one form.
    fn of(&self, set: &Set, query: bool, written: &str) -> Option<String> {
        if query {
            let (old, new) = self.class?;
            return super::query::lang::rename_class(written, old, new);
        }
        if set.query.is_none() {
            return (self.ids)(written);
        }
        let id = NodeId::typed(written, CORPUS_DIR);
        let new = (self.ids)(id.as_str())?;
        let at = written.rfind(id.as_str())?;
        let after = &written[at + id.as_str().len()..];
        Some(format!("{}{new}{after}", &written[..at]))
    }
}

/// What a change does to a set.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// There is no set, or it names nothing that changed.
    Untouched,
    /// It cannot be read, so it stays as it is and the caller says so.
    Unreadable(Unhandled),
    /// The edits, and the file before and after them.
    Edited {
        edits: Vec<Edit>,
        was: String,
        now: String,
    },
    /// It reads, and something in it cannot be changed. Nothing may be written.
    Refused(Vec<String>),
}

/// `set` under `root` with everything `change` answers for changed to its answer.
pub(crate) fn respell(root: &Path, set: &Set, change: &Change) -> Outcome {
    let path = root.join(set.file);
    let unreadable = |line: Option<usize>, why: &str| {
        Outcome::Unreadable(Unhandled {
            why: Left::Set,
            file: set.file.to_string(),
            line: line.unwrap_or(1),
            text: why.to_string(),
        })
    };
    let was = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::Untouched,
        Err(_) => return unreadable(None, "cannot be read as UTF-8 text"),
    };
    if let Err((line, reason)) = set.read(&was) {
        return unreadable(line, &reason);
    }
    let Ok(parsed) = yidam_core::yaml::from_str::<Value>(&was) else {
        return unreadable(None, "does not parse as YAML");
    };
    let mut want = parsed.clone();
    let entries = set.rewrite(&mut want, change);
    if want == parsed {
        return Outcome::Untouched;
    }

    let edits: Vec<Edit> = set
        .citations(&was)
        .into_iter()
        .filter_map(|c| {
            let to = change.of(set, c.query, &c.id)?;
            Some(Edit {
                place: Spot {
                    at: Some((c.start, c.end)),
                    what: set.what,
                },
                file: set.file.to_string(),
                line: c.line,
                to,
                from: c.id,
            })
        })
        .collect();
    let (now, _) = apply(set, &was, &edits.iter().collect::<Vec<_>>());
    let refused = set.left_behind(&was, &now, &want, &entries);
    if !refused.is_empty() {
        return Outcome::Refused(refused);
    }
    // An id the set already named, for a node that did not exist until now: it was stale, and the
    // two are now one node written twice.
    if let Err((line, reason)) = set.read(&now).and_then(|()| set.twice(&parsed, &want)) {
        let at = line.map_or_else(|| set.file.to_string(), |n| format!("{}:{n}", set.file));
        return Outcome::Refused(vec![format!(
            "{at}: with the new id, {reason} — correct the {} first",
            set.entry
        )]);
    }
    Outcome::Edited { edits, was, now }
}

/// What a migration did to the filters of the goal set's queries.
#[derive(Debug, Default)]
pub(crate) struct Refiltered {
    pub edits: Vec<Edit>,
    /// Each goal the migration affects and did not rewrite, with the reason.
    pub left: Vec<Unhandled>,
    /// The set, where it cannot be read.
    pub unread: Option<Unhandled>,
}

/// The goal set under `root` with every query's filters following `changes`.
///
/// A query is read by each, and what the first one it is affected by says of it is what happens to
/// it. Only a migration that rewrites no query gives more than one.
pub(crate) fn refilter(root: &Path, changes: &[FilterChange]) -> Refiltered {
    let mut out = Refiltered::default();
    let unread = |line: Option<usize>, text: String| {
        Some(Unhandled {
            why: Left::Set,
            file: GOALS.file.to_string(),
            line: line.unwrap_or(1),
            text,
        })
    };
    let was = match std::fs::read_to_string(root.join(GOALS.file)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(_) => {
            out.unread = unread(None, "cannot be read as UTF-8 text".to_string());
            return out;
        }
    };
    if let Err((line, reason)) = GOALS.read(&was) {
        out.unread = unread(line, reason);
        return out;
    }
    let goals = queries(&was);
    let read = |query: &str| {
        let mut each = changes.iter().map(|c| c.reads(query));
        each.find(|r| *r != Reading::Same).unwrap_or(Reading::Same)
    };
    let reads: Vec<Reading> = goals.iter().map(|(_, q)| read(q)).collect();
    let rewritten = |query: &str| {
        let i = goals.iter().position(|(_, q)| q == query)?;
        match &reads[i] {
            Reading::Rewritten(to) => Some(to.as_str()),
            _ => None,
        }
    };
    for c in GOALS.citations(&was).into_iter().filter(|c| c.query) {
        let quote = c.quote(&was);
        let to = decoded(quote, &c.id).and_then(|q| encoded(quote, rewritten(&q)?));
        if let Some(to) = to {
            out.edits.push(Edit {
                place: Spot::default(),
                file: GOALS.file.to_string(),
                line: c.line,
                from: c.id,
                to,
            });
        }
    }
    // Held to the parse, as `respell` is: every query is what it was or what it was to become, and
    // nothing else moved. An edit that fails that alone is dropped, and its goal is named instead:
    // the first line of a query over two lines can read as the whole query of another goal.
    let parsed = yidam_core::yaml::from_str::<Value>(&was).unwrap_or(Value::Null);
    let held = |edits: &[Edit]| {
        let (now, _) = apply(&GOALS, &was, &edits.iter().collect::<Vec<_>>());
        placed(&parsed, &now, &reads)
    };
    let mut at = held(&out.edits);
    if at.is_none() {
        let mut kept = vec![];
        let mut most = 0;
        for edit in std::mem::take(&mut out.edits) {
            kept.push(edit);
            let now = held(&kept).filter(|p| p.iter().filter(|x| **x).count() > most);
            match now {
                Some(p) => {
                    most = p.iter().filter(|x| **x).count();
                    at = Some(p);
                }
                None => {
                    kept.pop();
                }
            }
        }
        out.edits = kept;
    }
    let placed = at.unwrap_or_else(|| vec![false; goals.len()]);
    for ((id, _), (read, placed)) in goals.iter().zip(reads.iter().zip(placed)) {
        let why = match read {
            Reading::Left(why) => why.as_str(),
            Reading::Rewritten(_) if !placed => {
                "its query is written in a form this cannot rewrite in place"
            }
            _ => continue,
        };
        out.left.push(Unhandled {
            why: Left::Set,
            file: GOALS.file.to_string(),
            line: question_line(&was, id).unwrap_or(1),
            text: format!("goal `{id}`: {why}"),
        });
    }
    out
}

/// Which queries `now` holds rewritten as `reads` says, in the order of [`queries`]. None where
/// anything else in it is not as `was` has it.
fn placed(was: &Value, now: &str, reads: &[Reading]) -> Option<Vec<bool>> {
    let got = yidam_core::yaml::from_str::<Value>(now).ok()?;
    let got_queries = queries(now);
    let mut want = was.clone();
    let mut placed = vec![false; reads.len()];
    let list = want.get_mut(GOALS.list).and_then(Value::as_sequence_mut);
    let goals = list.into_iter().flatten().filter(|g| anchored(g).is_some());
    for (i, (goal, read)) in goals.zip(reads).enumerate() {
        let Reading::Rewritten(to) = read else {
            continue;
        };
        placed[i] = got_queries.get(i).is_some_and(|(_, q)| q == to);
        if let Some(q) = goal.get_mut("anchored").filter(|_| placed[i]) {
            *q = Value::String(to.clone());
        }
    }
    (want == got).then_some(placed)
}

fn anchored(goal: &Value) -> Option<&str> {
    goal.get("anchored").and_then(Value::as_str)
}

/// The id and the query of each goal that has one.
fn queries(text: &str) -> Vec<(String, String)> {
    let parsed = yidam_core::yaml::from_str::<Value>(text).unwrap_or(Value::Null);
    let goals = parsed.get(GOALS.list).and_then(Value::as_sequence);
    let read = |goal: &Value| {
        let id = goal.get("id").and_then(Value::as_str).unwrap_or_default();
        Some((id.to_string(), anchored(goal)?.to_string()))
    };
    goals.into_iter().flatten().filter_map(read).collect()
}

/// What a scalar's text reads as, inside the quote it was written in.
///
/// A plain one has to read as its own bytes. An anchor, a tag or a comment after a tab is on the
/// line with the scalar and is not in what it reads as, so an edit would delete it.
pub(super) fn decoded(quote: &str, written: &str) -> Option<String> {
    match yidam_core::yaml::from_str::<Value>(&format!("{quote}{written}{quote}")) {
        Ok(Value::String(text)) if !quote.is_empty() || text == written => Some(text),
        _ => None,
    }
}

/// `text` as it is written inside `quote`, or none where that quote cannot hold it. A plain scalar
/// that cannot stay plain gets quotes of its own.
pub(super) fn encoded(quote: &str, text: &str) -> Option<String> {
    let inside = match quote {
        "\"" => {
            let all = quoted(text);
            all[1..all.len() - 1].to_string()
        }
        "'" if text.contains(needs_escape) => return None,
        "'" => text.replace('\'', "''"),
        _ if decoded("", text).as_deref() == Some(text) => text.to_string(),
        _ => quoted(text),
    };
    Some(inside)
}

/// `edits` made to a set's `text`, and the edits that could not be placed.
///
/// Each takes a citation of its own on its line, found again in this text and not from a
/// recorded span, as [`super::rename::apply_edits`] does for a node.
pub(crate) fn apply<'a>(set: &Set, text: &str, edits: &[&'a Edit]) -> (String, Vec<&'a Edit>) {
    let mut free = set.citations(text);
    let mut placed = vec![];
    let mut skipped = vec![];
    for &e in edits {
        match free.iter().position(|c| c.line == e.line && c.id == e.from) {
            Some(i) => placed.push((free.remove(i), e)),
            None => skipped.push(e),
        }
    }
    // From the end of each line back, so that no edit moves the span of another.
    placed.sort_by_key(|(c, _)| std::cmp::Reverse((c.line, c.start)));
    let mut lines = split_lines(text);
    for (c, e) in placed {
        lines[c.line - 1].0.replace_range(c.start..c.end, &e.to);
    }
    (join_lines(&lines), skipped)
}

/// Where the scan is between two lines.
struct Scan<'s> {
    set: &'s Set,
    /// The column of the block key whose value this is, and what it holds, while it lasts.
    under: Option<(usize, Holds)>,
    /// The column of a key whose value is a block scalar. What is indented past it is prose.
    prose: Option<usize>,
    /// One entry per open flow collection: whether it is a mapping, and whether a scalar in it
    /// now would be a citation.
    flow: Vec<(bool, Option<Holds>)>,
    found: Vec<Citation>,
}

/// What the scalars under a key are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    Ids,
    Query,
}

impl Set {
    /// Every id written under one of [`Self::ids`] and every query under [`Self::query`], in block
    /// style, in flow style, or in a flow collection that runs over several lines.
    ///
    /// Each is reported as written, so an id with an escape in it does not read as its value, and
    /// one reached by an alias is reported where it is written. [`respell`] compares against the
    /// parse and refuses what this got wrong.
    pub(crate) fn citations(&self, text: &str) -> Vec<Citation> {
        let mut scan = Scan {
            set: self,
            under: None,
            prose: None,
            flow: vec![],
            found: vec![],
        };
        for (i, line) in text.lines().enumerate() {
            scan.line(i + 1, line);
        }
        scan.found
    }

    /// [`Self::citations`] without the queries, in the order of the file.
    pub(crate) fn cited_ids(&self, text: &str) -> impl Iterator<Item = Citation> {
        self.citations(text).into_iter().filter(|c| !c.query)
    }

    fn holds(&self, key: &str) -> Option<Holds> {
        let key = key.trim_matches(['"', '\'']);
        if self.ids.contains(&key) {
            return Some(Holds::Ids);
        }
        (self.query == Some(key)).then_some(Holds::Query)
    }

    /// Whether `text` reads as this set, and if not, the line and the reason.
    fn read(&self, text: &str) -> Result<(), (Option<usize>, String)> {
        if self.query.is_some() {
            let read = super::bench::read_goals(text);
            return read.map(drop).map_err(|e| (None, e.to_string()));
        }
        let read = read_questions(text);
        read.map(drop).map_err(|why| (why.line, why.reason))
    }

    /// `parsed` with `change` made, and the entries of its list that holds.
    fn rewrite(&self, parsed: &mut Value, change: &Change) -> Vec<Value> {
        let Some(entries) = parsed.get_mut(self.list).and_then(Value::as_sequence_mut) else {
            return vec![];
        };
        for entry in entries.iter_mut() {
            for key in self.ids.iter().copied().chain(self.query) {
                if let Some(value) = entry.get_mut(key) {
                    let query = self.query == Some(key);
                    rewrite(value, &|written| change.of(self, query, written));
                }
            }
        }
        entries.clone()
    }

    /// Refused where `want` names one node twice in a goal that `was` did not: the reader of a
    /// question set refuses that itself, and the reader of a goal set does not.
    fn twice(&self, was: &Value, want: &Value) -> Result<(), (Option<usize>, String)> {
        if self.query.is_none() {
            return Ok(());
        }
        let expected = |of: &Value| -> Vec<(String, Vec<String>)> {
            let entries = of.get(self.list).and_then(Value::as_sequence);
            entries
                .into_iter()
                .flatten()
                .map(|goal| {
                    let ids = goal.get("expect").and_then(Value::as_sequence);
                    let typed = |v: &Value| Some(NodeId::typed(v.as_str()?, CORPUS_DIR));
                    let id = goal.get("id").and_then(Value::as_str).unwrap_or_default();
                    let ids = ids.into_iter().flatten().filter_map(typed);
                    (id.to_string(), ids.map(NodeId::into_string).collect())
                })
                .collect()
        };
        let repeated = |ids: &[String]| {
            let again = |(i, id): (usize, &String)| ids[..i].contains(id).then(|| id.clone());
            ids.iter().enumerate().find_map(again)
        };
        for ((_, before), (goal, after)) in expected(was).iter().zip(expected(want)) {
            if repeated(before).is_none() {
                if let Some(id) = repeated(&after) {
                    return Err((None, format!("goal `{goal}` expects `{id}` twice")));
                }
            }
        }
        Ok(())
    }

    /// A refusal for each entry of `now` that is not the one in `entries`, or one for the file
    /// where something else in it changed from `want`.
    fn left_behind(&self, was: &str, now: &str, want: &Value, entries: &[Value]) -> Vec<String> {
        let Ok(got) = yidam_core::yaml::from_str::<Value>(now) else {
            return vec![self.unplaced(self.file)];
        };
        let listed = got.get(self.list).and_then(Value::as_sequence);
        let mut refused = vec![];
        for (i, entry) in entries.iter().enumerate() {
            if listed.and_then(|g| g.get(i)) != Some(entry) {
                let id = entry.get("id").and_then(Value::as_str).unwrap_or_default();
                let at = question_line(was, id)
                    .map_or_else(|| self.file.to_string(), |n| format!("{}:{n}", self.file));
                refused.push(self.unplaced(&at));
            }
        }
        if refused.is_empty() && *want != got {
            refused.push(self.unplaced(self.file));
        }
        refused
    }

    fn unplaced(&self, at: &str) -> String {
        match self.query {
            None => format!(
                "{at}: this question cites a node that is moving, in a form this cannot rewrite — \
                 write each id under `cites:` and `also:` whole and unescaped on one line, and run \
                 this again"
            ),
            Some(_) => format!(
                "{at}: this goal names a node or a class that is changing, in a form this cannot \
                 rewrite — write each id under `expect:`, and the `anchored:` query, whole and \
                 unescaped on one line, and run this again"
            ),
        }
    }
}

impl Scan<'_> {
    fn line(&mut self, n: usize, line: &str) {
        if !self.flow.is_empty() {
            self.flow(n, line, 0);
            return;
        }
        let body = line.trim_start();
        let column = line.len() - body.len();
        if body.is_empty() || self.prose.is_some_and(|key| column > key) {
            return;
        }
        self.prose = None;
        if body.starts_with('#') {
            return;
        }
        // Past each list dash: `- id: a`, and `- - class/name` under an `also:`.
        let mut entry = body;
        while let Some(rest) = entry.strip_prefix("- ") {
            entry = rest.trim_start();
        }
        let at = line.len() - entry.len();
        if let Some((key, holds)) = self.under {
            // A list may sit in its key's own column.
            if column > key || (column == key && body.starts_with('-')) {
                self.value(n, line, at, Some(holds));
                return;
            }
            self.under = None;
        }
        if entry.starts_with(['{', '[']) {
            self.value(n, line, at, None);
            return;
        }
        let Some(key) = key_token(entry) else {
            return;
        };
        let after = entry[key.len()..].trim_start();
        let value = after.strip_prefix(':').unwrap_or(after).trim_start();
        let holds = self.set.holds(key);
        if value.is_empty() || value.starts_with('#') {
            self.under = holds.map(|h| (at, h));
        } else if value.starts_with(['|', '>']) {
            self.prose = Some(at);
        } else if holds.is_some() || value.starts_with(['{', '[']) {
            self.value(n, line, line.len() - value.len(), holds);
        }
    }

    /// The value that starts at `at`: a flow collection, or one scalar.
    fn value(&mut self, n: usize, line: &str, at: usize, holds: Option<Holds>) {
        if line[at..].starts_with(['{', '[']) {
            self.flow.clear();
            self.open(line, at, holds);
            self.flow(n, line, at + 1);
        } else if let Some(holds) = holds {
            // Outside a flow collection a plain scalar runs on past `[` and `,`, which a query
            // may hold, to the end of the line or a comment.
            let quoted = line[at..].starts_with(['"', '\'']);
            let span = match holds == Holds::Query && !quoted {
                true => {
                    let rest = &line[at..];
                    let rest = rest.find(" #").map_or(rest, |c| &rest[..c]);
                    Some((at, at + rest.trim_end().len()))
                }
                false => flow_scalar(line, at).map(|(start, end, _)| (start, end)),
            };
            if let Some((start, end)) = span {
                self.found(n, line, start, end, holds);
            }
        }
    }

    fn open(&mut self, line: &str, at: usize, holds: Option<Holds>) {
        let mapping = line[at..].starts_with('{');
        self.flow.push((mapping, holds.filter(|_| !mapping)));
    }

    fn found(&mut self, n: usize, line: &str, start: usize, end: usize, holds: Holds) {
        self.found.push(Citation {
            line: n,
            start,
            end,
            id: line[start..end].to_string(),
            query: holds == Holds::Query,
        });
    }

    /// The rest of this line, from `at`, inside the open flow collections.
    fn flow(&mut self, n: usize, line: &str, mut at: usize) {
        while let Some(&(mapping, holds)) = self.flow.last() {
            at = line.len() - line[at..].trim_start().len();
            match line[at..].chars().next() {
                None => return,
                Some('{' | '[') => {
                    self.open(line, at, holds);
                    at += 1;
                }
                Some('}' | ']') => {
                    self.flow.pop();
                    at += 1;
                }
                Some(',') => {
                    if let Some(top) = self.flow.last_mut().filter(|_| mapping) {
                        top.1 = None;
                    }
                    at += 1;
                }
                Some(_) => {
                    let Some((start, end, next)) = flow_scalar(line, at) else {
                        return;
                    };
                    let rest = line[next..].trim_start();
                    let key = rest
                        .strip_prefix(':')
                        .filter(|v| mapping && (start > at || ends_plain_key(v)));
                    if let Some(value) = key {
                        let holds = self.set.holds(&line[start..end]);
                        if let Some(top) = self.flow.last_mut() {
                            top.1 = holds;
                        }
                        at = line.len() - value.len();
                    } else {
                        if let Some(holds) = holds {
                            self.found(n, line, start, end, holds);
                        }
                        at = next;
                    }
                }
            }
        }
    }
}

fn rewrite(value: &mut Value, rule: &dyn Fn(&str) -> Option<String>) {
    match value {
        Value::String(id) => {
            if let Some(to) = rule(id) {
                *id = to;
            }
        }
        Value::Sequence(items) => items.iter_mut().for_each(|v| rewrite(v, rule)),
        _ => {}
    }
}

/// `unhandled` as the two lists a report prints: the sets that were left alone, which are named
/// apart because they are not prose, and everything else.
pub(crate) fn apart(unhandled: &[Unhandled]) -> (Vec<&Unhandled>, Vec<&Unhandled>) {
    unhandled.iter().partition(|u| u.why == Left::Set)
}

/// What a report prints for the goals [`refilter`] named, or nothing.
pub(crate) fn render_left(left: &[&Unhandled]) -> String {
    if left.is_empty() {
        return String::new();
    }
    use std::fmt::Write as _;
    let mut out = format!(
        "\n{} goal(s) this affects, whose query was NOT rewritten — check each `anchored:` by hand:\n",
        left.len()
    );
    for u in left {
        let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, one_line(&u.text));
    }
    out
}

/// What a report prints for the sets that were left alone, or nothing: each once, with why and then
/// the lines of it that may now be wrong. `what` is what they hold: their ids, or their queries.
pub(crate) fn render_unread(left: &[&Unhandled], what: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let mut before = "";
    for u in left {
        if u.file != before {
            let (name, what) = match set_at(&u.file) {
                Some(set) => (set.name, what),
                None if u.file == super::rename_baseline::FILE => ("lint baseline", "entries"),
                None => ("set", what),
            };
            let _ = writeln!(
                out,
                "\nThe {name} cannot be read, so its {what} were NOT rewritten — repair it and \
                 check them by hand:"
            );
        }
        let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, u.text);
        before = &u.file;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(text: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(QUESTIONS.file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        tmp
    }

    /// `old/x` becomes `new/x`, whatever `x` is.
    fn moved(id: &str) -> Option<String> {
        id.strip_prefix("old/").map(|n| format!("new/{n}"))
    }

    fn respell_questions(root: &Path) -> Outcome {
        respell(
            root,
            &QUESTIONS,
            &Change {
                ids: &moved,
                class: None,
            },
        )
    }

    fn edited(text: &str) -> (Vec<Edit>, String) {
        match respell_questions(repo(text).path()) {
            Outcome::Edited { edits, was, now } => {
                assert_eq!(was, text);
                (edits, now)
            }
            other => panic!("{other:?}\n{text}"),
        }
    }

    /// Every way the format allows a citation, and every other place the same characters can
    /// be: a comment, a question, a `why` in block and in flow, an id that only starts alike.
    const EVERY_FORM: &str = "\
# old/a is the first node.
version: 1
corpus: x

questions:
  - id: block   # cites old/a
    question: Is old/a settled?
    kind: multi-hop
    cites:
      # old/a before the other
      - old/a   # old/a again
      - \"old/b\"
    also:
      - - old/a
        - 'old/c'
      - [old/b, old/c]
    why: >
      It rests on this:
      cites: [old/a]
      - old/a

  - {id: flow, question: 'What of old/a, then?', kind: lookup, cites: [old/a], also: [[old/b], [old/c]], why: old/a}
  - {id: wrapped, question: q, kind: multi-hop,
     cites: [old/a, # old/a
             older/a],
     also: [[old/a, old/c]], why: old/b}
  - id: own-column
    question: q
    kind: lookup
    cites:
    - old/a
    why: old/a
  - id: flow-below
    question: q
    kind: lookup
    cites:
      [old/a]
  - id: none
    question: Where is old/a?
    kind: unanswerable
";

    #[test]
    fn every_citation_changes_and_no_other_byte_does() {
        let (edits, now) = edited(EVERY_FORM);
        let want = EVERY_FORM
            .replace("- old/a   #", "- new/a   #")
            .replace("- \"old/b\"", "- \"new/b\"")
            .replace("- - old/a", "- - new/a")
            .replace("- 'old/c'", "- 'new/c'")
            .replace("- [old/b, old/c]", "- [new/b, new/c]")
            .replace(
                "cites: [old/a], also: [[old/b], [old/c]]",
                "cites: [new/a], also: [[new/b], [new/c]]",
            )
            .replace("cites: [old/a, #", "cites: [new/a, #")
            .replace("also: [[old/a, old/c]]", "also: [[new/a, new/c]]")
            .replace("    cites:\n    - old/a", "    cites:\n    - new/a")
            .replace("      [old/a]\n", "      [new/a]\n");
        assert_eq!(now, want);
        assert_eq!(edits.len(), 14);
        let (again, missed) = apply(&QUESTIONS, EVERY_FORM, &edits.iter().collect::<Vec<_>>());
        assert_eq!((again, missed.len()), (want, 0));
    }

    #[test]
    fn line_endings_and_a_missing_last_one_are_kept() {
        let text = "version: 1\r\nquestions:\r\n  - id: a\r\n    question: q\r\n    \
                    kind: lookup\r\n    cites:\r\n      - old/a";
        let (_, now) = edited(text);
        assert_eq!(now, text.replace("old/a", "new/a"));
    }

    /// Two edits on one line for one id take one citation each, and one whose text is gone is
    /// handed back.
    #[test]
    fn an_edit_is_placed_once_or_handed_back() {
        let line = "questions: [{id: a, cites: [old/a, old/b], also: [[old/a, old/c]]}]\n";
        let edit = |from: &str, to: &str| Edit {
            place: Spot::default(),
            file: QUESTIONS.file.into(),
            line: 1,
            from: from.into(),
            to: to.into(),
        };
        let (x, y, z) = (
            edit("old/a", "n/1"),
            edit("old/a", "n/22"),
            edit("old/a", "n/3"),
        );
        let (now, missed) = apply(&QUESTIONS, line, &[&x, &y, &z]);
        assert_eq!(
            now,
            "questions: [{id: a, cites: [n/1, old/b], also: [[n/22, old/c]]}]\n"
        );
        assert_eq!(missed.len(), 1);
        assert_eq!(missed[0].to, "n/3");
    }

    fn one(row: &str) -> String {
        format!("version: 1\nquestions:\n  - {{id: a, question: q, kind: lookup, {row}}}\n")
    }

    #[test]
    fn no_set_and_no_citation_of_it_is_nothing_to_do() {
        let none = tempfile::tempdir().unwrap();
        assert!(matches!(respell_questions(none.path()), Outcome::Untouched));
        let other = repo(&one("cites: [other/a], why: old/a"));
        assert!(matches!(
            respell_questions(other.path()),
            Outcome::Untouched
        ));
    }

    #[test]
    fn a_set_that_does_not_read_is_left_and_named() {
        for (text, line, says) in [
            (
                one("cites: [old/a"),
                None,
                "does not read as a question set",
            ),
            (
                one("cites: [old/a], value: ['3']"),
                Some(3),
                "has a `value`",
            ),
            ("version: 2\nquestions: []\n".into(), Some(1), "version 2"),
        ] {
            let tmp = repo(&text);
            let Outcome::Unreadable(u) = respell_questions(tmp.path()) else {
                panic!("{text}");
            };
            assert_eq!(u.file, QUESTIONS.file);
            assert!(line.is_none_or(|n| n == u.line), "{u:?}");
            assert!(u.text.contains(says), "{u:?}");
        }
        let tmp = repo("");
        std::fs::write(tmp.path().join(QUESTIONS.file), [0xff, 0xfe]).unwrap();
        assert!(matches!(
            respell_questions(tmp.path()),
            Outcome::Unreadable(_)
        ));
    }

    /// Each of these reads as a citation of `old/a` and is not written as one.
    #[test]
    fn a_citation_the_scan_cannot_place_is_refused_by_line() {
        for row in [r#"cites: ["old\/a"]"#, "\"\\x63ites\": [old/a]"] {
            let Outcome::Refused(why) = respell_questions(repo(&one(row)).path()) else {
                panic!("{row}");
            };
            assert_eq!(why.len(), 1, "{why:?}");
            assert!(
                why[0].starts_with(&format!("{}:3: ", QUESTIONS.file)),
                "{why:?}"
            );
        }
    }

    #[test]
    fn a_new_id_the_question_already_cites_is_refused() {
        let Outcome::Refused(why) = respell_questions(repo(&one("cites: [old/a, new/a]")).path())
        else {
            panic!("the set would cite one node twice");
        };
        assert!(why[0].contains("cites `new/a` twice"), "{why:?}");
    }

    fn goals(text: &str) -> Outcome {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(GOALS.file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        let class = Some(("old", "new"));
        respell(tmp.path(), &GOALS, &Change { ids: &moved, class })
    }

    fn refiltered(text: &str) -> (Refiltered, String) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(GOALS.file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        let change = FilterChange::Value {
            class: "gage",
            property: "at",
            from: "old",
            to: "it's \"a: b\"",
            set: vec!["old".into()],
            declared: "string".into(),
        };
        let out = refilter(tmp.path(), &[change]);
        let (now, missed) = apply(&GOALS, text, &out.edits.iter().collect::<Vec<_>>());
        assert!(missed.is_empty(), "{missed:?}");
        (out, now)
    }

    /// #2887: whatever a query is quoted in, it reads back as the query meant, and one the scan
    /// cannot place is named rather than refused.
    #[test]
    fn a_filter_is_rewritten_inside_any_quote_and_named_where_it_cannot_be() {
        let text = "\
version: 1
goals:
  - {id: single, anchored: 'gage[at=old]', flat: q, expect: [a/b]}   # gage[at=old]
  - id: double
    anchored: \"gage[at=\\\"old\\\"]\"   # kept
    flat: gage[at=old]
    expect: [a/b]
  - id: plain
    anchored: gage[at=old]   # kept
    flat: q
    expect: [a/b]
  - id: folded
    anchored: >-
      gage[at=old]
    flat: q
    expect: [a/b]
  - {id: none, anchored: null, anchored_omitted_because: x, flat: q, expect: [a/b]}
  - {id: any, anchored: '*[at=old]', flat: q, expect: [a/b]}
  - {id: other, anchored: 'reach[at=old]', flat: q, expect: [a/b]}
";
        let (out, now) = refiltered(text);
        let new = r#"gage[at="it's \"a: b\""]"#;
        let read: Vec<_> = queries(&now).into_iter().map(|(_, q)| q).collect();
        let folded = "gage[at=old]";
        assert_eq!(
            read,
            [new, new, new, folded, "*[at=old]", "reach[at=old]"],
            "{now}"
        );
        assert_eq!(now.matches("# kept").count(), 2, "{now}");
        let named: Vec<_> = out.left.iter().map(|u| (u.line, u.text.as_str())).collect();
        assert_eq!(named.len(), 2, "{named:?}");
        assert!(
            named[0].0 == 12
                && named[0]
                    .1
                    .starts_with("goal `folded`: its query is written")
        );
        assert!(named[1].0 == 18 && named[1].1.starts_with("goal `any`: `*[at=old]` is at any"));

        let (out, now) = refiltered("version: 9\ngoals: []\n");
        assert!(out.unread.is_some_and(|u| u.text.contains("version 9")));
        assert_eq!(now, "version: 9\ngoals: []\n");
    }

    /// #2936: a query over two lines whose first line is another goal's whole query.
    #[test]
    fn a_query_over_two_lines_does_not_stop_the_rewrite_of_another() {
        let goal = |id: &str, query: &str| {
            format!("  - id: {id}\n    anchored: {query}\n    flat: q\n    expect: [a/b]\n")
        };
        let two = "gage[at=old]\n      <-r- *[at=old]";
        let same = "gage[at=old]\n      <-r- gage[at=old]";
        for second in [two, same] {
            for first in [true, false] {
                let mut goals = vec![goal("a", "gage[at=old]"), goal("c", "gage[at=old, x=1]")];
                goals.insert(if first { 0 } else { 2 }, goal("b", second));
                let text = format!("version: 1\ngoals:\n{}", goals.concat());
                let (out, now) = refiltered(&text);
                let read = |id: &str| {
                    let all = queries(&now);
                    all.into_iter().find(|(i, _)| i == id).unwrap().1
                };
                let new = r#"at="it's \"a: b\"""#;
                assert_eq!(read("a"), format!("gage[{new}]"), "{now}");
                assert_eq!(read("c"), format!("gage[{new}, x=1]"), "{now}");
                assert_eq!(read("b"), second.replace("\n      ", " "), "{now}");
                assert_eq!(out.edits.len(), 2, "{:?}", out.edits);
                assert_eq!(out.left.len(), 1, "{:?}", out.left);
                assert!(out.left[0].text.starts_with("goal `b`: "));
            }
        }
    }

    /// An anchor, a tag or a comment after a tab would be deleted with the query, and the parse
    /// reads the same without it, so the goal is named instead.
    #[test]
    fn a_query_written_with_more_than_its_text_is_named_and_left() {
        for written in [
            "gage[at=old]\t# note",
            "&q gage[at=old]",
            "&q 'gage[at=old]'",
            "!!str gage[at=old]",
        ] {
            let text = format!(
                "version: 1\ngoals:\n  - id: a\n    anchored: {written}\n    flat: q\n    \
                 expect: [a/b]\n"
            );
            let (out, now) = refiltered(&text);
            assert_eq!(now, text);
            assert_eq!(out.left.len(), 1, "{written}: {out:?}");
        }
    }

    /// Every way a goal can name a node or a class, and the same characters where neither is.
    const EVERY_GOAL: &str = "\
# old/a is the first node.
version: 1
goals:
  - id: block   # expects old/a
    question: Which old is it?
    anchored: 'old~\"old -old-> old\" <-old-  old[old=old] -r-> *'   # old
    flat: which old
    expect:
      - old/a.yml   # old/a.yml
      - old/b
      - \"./old/c.yml\"
      - .yidam/corpus/old/d.yml
      - older/a.yml
    why: >
      expect: [old/a]
  - id: plain
    anchored: old[x=1, y=2] -r-> old # old
    flat: old
    expect: [old/a, 'old/b.yml']
  - {id: flow, anchored: old -r-> older, flat: old/a, expect: [old/a.yml], why: old/a}
";

    #[test]
    fn a_goal_changes_where_it_names_a_node_or_a_class_and_keeps_its_spelling() {
        let Outcome::Edited { edits, now, .. } = goals(EVERY_GOAL) else {
            panic!("{:?}", goals(EVERY_GOAL));
        };
        let want = EVERY_GOAL
            .replace(
                "'old~\"old -old-> old\" <-old-  old[old=old]",
                "'new~\"old -old-> old\" <-old-  new[old=old]",
            )
            .replace("- old/a.yml   #", "- new/a.yml   #")
            .replace("- old/b\n", "- new/b\n")
            .replace("./old/c.yml", "./new/c.yml")
            .replace("corpus/old/d.yml", "corpus/new/d.yml")
            .replace("old[x=1, y=2] -r-> old #", "new[x=1, y=2] -r-> new #")
            .replace(
                "expect: [old/a, 'old/b.yml']",
                "expect: [new/a, 'new/b.yml']",
            )
            .replace("anchored: old -r-> older", "anchored: new -r-> older")
            .replace("expect: [old/a.yml], why", "expect: [new/a.yml], why");
        assert_eq!(now, want);
        assert_eq!(edits.len(), 10);
    }

    #[test]
    fn a_goal_is_refused_where_it_cannot_be_rewritten_or_would_expect_a_node_twice() {
        let goal = |row: &str| format!("version: 1\ngoals:\n  - {{id: a, flat: q, {row}}}\n");
        for (row, says) in [
            (r#"anchored: x, expect: ["old\/a"]"#, ":3: this goal names"),
            (
                r#"anchored: "old~\"q\" -r-> old", expect: [x/a]"#,
                ":3: this goal names",
            ),
            (
                "anchored: x, expect: [old/a, new/a.yml]",
                "goal `a` expects `new/a` twice",
            ),
        ] {
            let Outcome::Refused(why) = goals(&goal(row)) else {
                panic!("{row}: {:?}", goals(&goal(row)));
            };
            assert!(why.len() == 1 && why[0].contains(says), "{why:?}");
        }
        // Already written twice, so the change is not what repeats it.
        let twice = goal("anchored: x, expect: [old/a, old/a.yml]");
        assert!(matches!(goals(&twice), Outcome::Edited { .. }));
        let Outcome::Unreadable(u) = goals("version: 9\ngoals: []\n") else {
            panic!("a version this does not read");
        };
        assert!(
            u.file == GOALS.file && u.text.contains("version 9"),
            "{u:?}"
        );
    }
}
