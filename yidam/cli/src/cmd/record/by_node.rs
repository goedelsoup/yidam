//! `yidam record --node <id>` — which recorded calls reached one node (#2303).
//!
//! An operator withdraws a node and asks which answers rested on it. `retrieve` lines list the
//! nodes they returned. Every other line keeps only a digest of its arguments, so this digests
//! the arguments a client would send to ask for the node, and looks for them.
//!
//! # A call this lists either returned the node or asked for it by id
//!
//! `retrieve` says what it returned. `get_node`, `fetch`, `claims` and `neighbors` are matched by
//! what they were asked. An answer that only mentions the node, such as the links of another
//! node, is not listed.
//!
//! # The result is a lower bound, and says by how much
//!
//! A digest says nothing when it is not one of the guesses. So every answered call that could
//! have returned the node, and that nothing here can place, is counted by tool with the reason
//! ([`Unmatched`]). A call is left out of that count only where it is known to be about something
//! else: its tool never returns a node ([`Says::Nothing`]), or its digest is what asking for
//! another node gives.
//!
//! # The guesses come from the contract
//!
//! [`choices`] gives the values tried for each argument, and the arguments are read from the
//! tool's own `inputSchema`. An enum's values come from there too. An argument with no choices
//! fails a test, because every call that carried it would silently stop matching.
//!
//! # The committed fold is not searched
//!
//! It keeps counts. A node keeps how often `retrieve` returned it and no time, commit or call.
//! A digest is kept only for a question whose answer held nothing. So this reads the local file,
//! and reports how many folded calls that file no longer holds ([`FoldedOnly`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::{Map, Value};
use yidam_core::uri::{parse_reference, Kind};

use super::fold::{self, Folded};
use super::plural;
use super::tally::{self, Line, Tally};
use crate::cmd::serve::record::{digest, PATH};
use crate::cmd::serve::tools::contract;
use crate::corpus::CORPUS_DIR;
use crate::report::Format;

/// The report, under one key, as every report is.
#[derive(Debug, Serialize)]
pub struct Report {
    pub node_calls: NodeCalls,
}

/// The recorded calls that reached one node, and how many cannot be placed.
#[derive(Debug, Default, Serialize)]
pub struct NodeCalls {
    /// The one id searched for: `class/name`, or `pkg::class/name` in a dependency.
    pub node: String,
    pub state: State,
    /// The last commit that touched the node's file, where [`State::Removed`].
    pub last_commit: Option<String>,
    /// The file searched, always [`PATH`].
    pub path: &'static str,
    pub declared: bool,
    /// Whether the file exists. Without it nothing was searched.
    pub present: bool,
    /// Calls read from the file.
    pub searched: usize,
    /// Lines that are not a call, and are in no other count.
    pub unreadable: usize,
    /// In the order the file holds them.
    pub calls: Vec<Call>,
    pub unmatched: Unmatched,
    pub folded_only: FoldedOnly,
    /// [`NOTE`], in every report, so that a reader of the JSON is told what the text says.
    pub note: &'static str,
}

/// Whether the id names a node. A mistyped id and a node nobody read look alike in the record.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// In the corpus, or an installed dependency, now.
    Present,
    /// Not in the corpus now, and history has it.
    Removed,
    /// Neither.
    Unknown,
    /// Not in the corpus now, and history could not say.
    #[default]
    Unchecked,
}

/// One call that returned the node or asked for it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Call {
    pub at: Option<u64>,
    pub commit: Option<String>,
    pub tool: String,
    /// `ok`, or `error` for a call that was refused and so returned nothing.
    pub outcome: &'static str,
    /// The rows the whole answer held, as the line has it.
    pub results: Option<u64>,
}

/// Answered calls that may have returned the node, where the line cannot say.
#[derive(Debug, Default, Serialize)]
pub struct Unmatched {
    pub calls: usize,
    /// Most calls first.
    pub tools: Vec<UnmatchedTool>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct UnmatchedTool {
    pub tool: String,
    pub calls: usize,
    pub why: &'static str,
}

/// Calls counted in the committed fold that the local file does not hold, so were not searched.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct FoldedOnly {
    pub calls: usize,
    /// How many times `retrieve` returned the node in them.
    pub returned: usize,
}

pub(crate) const NOTE: &str =
    "This is a lower bound: it lists the recorded calls that can be matched to this id. \
     No match does not mean that nobody read the node.";

/// What a recorded call can say about a node.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Says {
    /// The line lists the nodes the answer returned.
    Ids(&'static str),
    /// The arguments name the one node the answer is about, so a call known to name another
    /// node is ruled out.
    Asked(&'static str),
    /// The arguments name a node and the answer returns others.
    AskedNear(&'static str),
    /// The answer can return a node, and neither the line nor its digest says which.
    Unsaid(&'static str),
    /// The answer returns no node.
    Nothing,
}

const FREE: &str = "the record does not keep the caller's text or what came back";
const WIDE: &str = "it returns many nodes, and the record does not keep which";

/// What `tool`'s lines can say. `None` for a name no contract here carries.
fn says(tool: &str) -> Option<Says> {
    Some(match tool {
        "retrieve" => Says::Ids("an older yidam wrote the line without the nodes it returned"),
        "get_node" | "fetch" => Says::Asked(
            "it named no node the corpus has now, or spelled this id in a way not tried",
        ),
        "claims" => Says::Asked(
            "it was filtered by class or not at all, or named a node with arguments not tried",
        ),
        "neighbors" => Says::AskedNear("another node's neighbours can include this one"),
        "search" | "query" | "pack" | "paths" | "doubt" => Says::Unsaid(FREE),
        "list_nodes" | "open_questions" | "propose" | "cycle" => Says::Unsaid(WIDE),
        // `check_citation` answers whether a citation holds, and nothing of the cited node.
        "covers" | "estimate" | "licensed_edges" | "check_subject" | "check_citation"
        | "claim_tags" | "search_sources" | "resolve_source" => Says::Nothing,
        _ => return None,
    })
}

/// The `inputSchema` of `tool`, canonical or a profile's.
fn input_schema(tool: &str) -> Option<&'static Value> {
    let contract = contract();
    let canonical = contract["tools"]
        .as_array()?
        .iter()
        .find(|t| t["name"] == tool);
    let found = canonical.or_else(|| {
        contract["profiles"]
            .as_object()?
            .values()
            .find_map(|p| p["tools"].get(tool))
    })?;
    found.get("inputSchema")
}

/// A node id as the record and the corpus spell it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Id {
    corpus: Option<String>,
    path: String,
}

impl Id {
    fn parse(text: &str) -> Option<Self> {
        let r = parse_reference(text)?;
        (r.kind == Kind::Node && r.path.contains('/')).then_some(Self {
            corpus: r.corpus,
            path: r.path,
        })
    }

    fn canonical(&self) -> String {
        match &self.corpus {
            Some(pkg) => format!("{pkg}::{}", self.path),
            None => self.path.clone(),
        }
    }

    fn class(&self) -> &str {
        self.path.split('/').next().unwrap_or_default()
    }

    /// The spellings a client is likely to send: what the server returns, and the forms
    /// `parse_reference` reads as the same node.
    fn spellings(&self, given: &str) -> BTreeSet<String> {
        let path = &self.path;
        let mut out = BTreeSet::from([self.canonical(), given.to_string()]);
        match &self.corpus {
            Some(pkg) => {
                out.insert(format!("yidam://{pkg}/node/{path}"));
            }
            None => out.extend([
                format!("{path}.yml"),
                format!("{CORPUS_DIR}/{path}"),
                format!("{CORPUS_DIR}/{path}.yml"),
                format!("yidam://corpus/{path}"),
            ]),
        }
        out
    }
}

/// The limits and depths a client is likely to send. One not here is a missed match.
const KS: &[u64] = &[1, 2, 3, 5, 10, 15, 20, 25, 30, 50, 100, 200, 250, 500, 1000];
const DEPTHS: &[u64] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

/// Whether the argument `name` is the one that names a node. It is in every guess.
fn names_node(name: &str) -> bool {
    matches!(name, "id" | "node")
}

/// The values tried for one argument, or `None` for an argument this does not know.
fn choices(name: &str, schema: &Value, class: &str, spellings: &[String]) -> Option<Vec<Value>> {
    if let Some(values) = schema["enum"].as_array() {
        return Some(values.clone());
    }
    let numbers = |ns: &[u64]| ns.iter().map(|n| Value::from(*n)).collect();
    Some(match name {
        _ if names_node(name) => spellings.iter().cloned().map(Value::from).collect(),
        "class" => vec![Value::from(class)],
        "k" => numbers(KS),
        "depth" => numbers(DEPTHS),
        _ => return None,
    })
}

/// The digest of every call to `tool` a client is likely to make about one node.
///
/// An argument left out is absent, or with `nulls` also sent as `null`, which the server reads
/// the same way and some clients send.
fn guesses(tool: &str, class: &str, spellings: &[String], nulls: bool) -> BTreeSet<String> {
    let Some(properties) = input_schema(tool).and_then(|s| s["properties"].as_object()) else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for null in [false, true].into_iter().take(1 + usize::from(nulls)) {
        let mut calls = vec![Map::new()];
        for (name, schema) in properties {
            let Some(values) = choices(name, schema, class, spellings) else {
                continue;
            };
            let mut next = Vec::with_capacity(calls.len() * (values.len() + 1));
            for call in calls {
                for value in &values {
                    let mut with = call.clone();
                    with.insert(name.clone(), value.clone());
                    next.push(with);
                }
                if !names_node(name) {
                    let mut without = call;
                    if null {
                        without.insert(name.clone(), Value::Null);
                    }
                    next.push(without);
                }
            }
            calls = next;
        }
        out.extend(calls.into_iter().map(|c| digest(&Value::Object(c))));
    }
    out
}

/// What the corpus and its history say about the ids, for [`find`].
#[derive(Debug, Default)]
struct Known {
    /// Every node of this corpus and its installed dependencies now, as `retrieve` spells them.
    ids: Vec<String>,
    state: State,
    last_commit: Option<String>,
}

/// Search the record's `text` for the node `given` names. `None` text is an absent file.
fn find(
    given: &str,
    id: &Id,
    known: Known,
    text: Option<&str>,
    folded: Option<&Folded>,
) -> NodeCalls {
    let mut out = NodeCalls {
        node: id.canonical(),
        state: known.state,
        last_commit: known.last_commit,
        path: PATH,
        present: text.is_some(),
        folded_only: folded_only(folded, text.unwrap_or_default(), id),
        note: NOTE,
        ..NodeCalls::default()
    };
    let spellings: Vec<String> = id.spellings(given).into_iter().collect();
    let mut asked: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // Calls nothing placed: by tool and digest, so one question is looked up once.
    let mut left: BTreeMap<(String, Option<String>), usize> = BTreeMap::new();

    for raw in text.unwrap_or_default().lines() {
        if raw.trim().is_empty() {
            continue;
        }
        let Some(line) = tally::parse(raw) else {
            out.unreadable += 1;
            continue;
        };
        out.searched += 1;
        let placed = match says(&line.tool) {
            Some(Says::Ids(_)) => line.node_ids.as_ref().map(|ids| {
                ids.iter()
                    .any(|found| Id::parse(found).as_ref() == Some(id))
            }),
            Some(Says::Asked(_) | Says::AskedNear(_)) => {
                let guesses = asked
                    .entry(line.tool.clone())
                    .or_insert_with(|| guesses(&line.tool, id.class(), &spellings, true));
                let hit = line.digest.as_ref().is_some_and(|d| guesses.contains(d));
                hit.then_some(true)
            }
            Some(Says::Unsaid(_)) | None => None,
            Some(Says::Nothing) => Some(false),
        };
        match placed {
            Some(true) => out.calls.push(call(&line)),
            Some(false) => {}
            // A refusal returned nothing, so it hides nothing.
            None if line.error => {}
            None => *left.entry((line.tool, line.digest)).or_default() += 1,
        }
    }
    rule_out(&mut left, &known.ids);
    out.unmatched = unmatched(left);
    out
}

fn call(line: &Line) -> Call {
    Call {
        at: line.at,
        commit: line.commit.clone(),
        tool: line.tool.clone(),
        outcome: if line.error { "error" } else { "ok" },
        results: line.results,
    }
}

/// Drop the calls whose digest is what asking for some other node gives.
///
/// Fewer spellings than for the node itself, because this runs over the whole corpus. A call it
/// misses stays counted, which overstates what is not known and never understates it.
fn rule_out(left: &mut BTreeMap<(String, Option<String>), usize>, known: &[String]) {
    let mut tools: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (tool, digest) in left.keys() {
        if let (Some(Says::Asked(_)), Some(digest)) = (says(tool), digest) {
            tools
                .entry(tool.clone())
                .or_default()
                .insert(digest.clone());
        }
    }
    for (tool, mut open) in tools {
        for id in known.iter().filter_map(|id| Id::parse(id)) {
            if open.is_empty() {
                break;
            }
            for digest in guesses(&tool, id.class(), &[id.canonical()], false) {
                if open.remove(&digest) {
                    left.remove(&(tool.clone(), Some(digest)));
                }
            }
        }
    }
}

fn unmatched(left: BTreeMap<(String, Option<String>), usize>) -> Unmatched {
    let mut by_tool: BTreeMap<String, usize> = BTreeMap::new();
    for ((tool, _), calls) in left {
        *by_tool.entry(tool).or_default() += calls;
    }
    let mut tools: Vec<UnmatchedTool> = by_tool
        .into_iter()
        .map(|(tool, calls)| UnmatchedTool {
            why: match says(&tool) {
                Some(
                    Says::Ids(why) | Says::Asked(why) | Says::AskedNear(why) | Says::Unsaid(why),
                ) => why,
                Some(Says::Nothing) | None => "this yidam does not know the tool",
            },
            tool,
            calls,
        })
        .collect();
    tools.sort_by(|a, b| b.calls.cmp(&a.calls));
    Unmatched {
        calls: tools.iter().map(|t| t.calls).sum(),
        tools,
    }
}

/// The committed counts, less the ones for the part of `text` that was folded.
fn folded_only(folded: Option<&Folded>, text: &str, id: &Id) -> FoldedOnly {
    let Some(folded) = folded else {
        return FoldedOnly::default();
    };
    let here = Tally::of_text(folded.folded(text));
    let returned = |t: &Tally| -> usize {
        t.retrieved
            .nodes
            .iter()
            .filter(|(found, _)| Id::parse(found).as_ref() == Some(id))
            .map(|(_, times)| times)
            .sum()
    };
    FoldedOnly {
        calls: folded.tally.calls.saturating_sub(here.calls),
        returned: returned(&folded.tally).saturating_sub(returned(&here)),
    }
}

/// What the corpus has now, and what history says of an id it does not have.
fn known(root: &Path, id: &Id) -> Result<Known> {
    let mut ids = super::corpus_ids(root)?;
    ids.extend(
        crate::model::all_dependency_nodes(root)?
            .iter()
            .map(crate::model::NodeView::qualified_id),
    );
    let mut out = Known {
        state: State::Unchecked,
        last_commit: None,
        ids,
    };
    if out.ids.contains(&id.canonical()) {
        out.state = State::Present;
    } else if id.corpus.is_none() {
        // `--full-history`, or git leaves out a node added and removed on one merged branch.
        let touched = crate::git::Git::new(root)
            .args(["log", "-1", "--full-history", "--format=%h"])
            .paths([format!("{CORPUS_DIR}/{}.yml", id.path)])
            .try_run();
        match touched {
            Some(sha) if !sha.is_empty() => {
                out.state = State::Removed;
                out.last_commit = Some(sha);
            }
            Some(_) if !crate::git::is_shallow(root) => out.state = State::Unknown,
            _ => {}
        }
    }
    Ok(out)
}

/// `YYYY-MM-DDTHH:MM:SSZ`, or a dash for a line with no time.
fn stamp(at: Option<u64>) -> String {
    at.map_or_else(
        || "—".to_string(),
        |at| {
            let s = at % 86_400;
            format!(
                "{}T{:02}:{:02}:{:02}Z",
                super::day(at),
                s / 3600,
                s % 3600 / 60,
                s % 60
            )
        },
    )
}

fn table(rows: &[Vec<String>], out: &mut String) {
    let columns = rows.first().map_or(0, Vec::len);
    let width = |i: usize| rows.iter().map(|r| r[i].chars().count()).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns).map(width).collect();
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, w)| format!("{cell:<w$}"))
            .collect();
        let _ = writeln!(out, "  {}", cells.join("  ").trim_end());
    }
}

pub(crate) fn render(n: &NodeCalls) -> String {
    let mut out = String::new();
    let node = &n.node;
    if n.present {
        let _ = writeln!(
            out,
            "{node}: {} returned it or asked for it, of {} in {}.",
            plural(n.calls.len(), "recorded call", "recorded calls"),
            n.searched,
            n.path
        );
    } else {
        let _ = writeln!(
            out,
            "{node}: nothing was searched. {} is not here{}.",
            n.path,
            if n.declared {
                ""
            } else {
                ", and `[serve] record` is not declared"
            }
        );
    }
    let state = match n.state {
        State::Present => String::new(),
        State::Removed => format!(
            "It is not in the corpus now. Commit {} is the last that touched it.",
            n.last_commit.as_deref().unwrap_or("—")
        ),
        State::Unknown => {
            "It is not in the corpus now, and this branch's history has no such node. Check the \
             spelling."
                .to_string()
        }
        State::Unchecked => {
            "It is not in the corpus now, and whether it ever was could not be checked here."
                .to_string()
        }
    };
    if !state.is_empty() {
        let _ = writeln!(out, "{state}");
    }

    if !n.calls.is_empty() {
        out.push('\n');
        let rows: Vec<Vec<String>> = n
            .calls
            .iter()
            .map(|c| {
                vec![
                    stamp(c.at),
                    c.commit.clone().unwrap_or_else(|| "—".to_string()),
                    c.tool.clone(),
                    match (c.outcome, c.results) {
                        ("ok", Some(rows)) => {
                            format!("ok, {}", plural(rows as usize, "row", "rows"))
                        }
                        (outcome, _) => outcome.to_string(),
                    },
                ]
            })
            .collect();
        table(&rows, &mut out);
    }

    out.push('\n');
    if n.unmatched.calls > 0 {
        let _ = writeln!(
            out,
            "{} may have returned it, and the record cannot say:",
            plural(n.unmatched.calls, "more call", "more calls")
        );
        let rows: Vec<Vec<String>> = n
            .unmatched
            .tools
            .iter()
            .map(|t| vec![t.tool.clone(), t.calls.to_string(), t.why.to_string()])
            .collect();
        table(&rows, &mut out);
        out.push('\n');
    }
    if n.unreadable > 0 {
        let _ = writeln!(
            out,
            "{} could not be read.",
            plural(n.unreadable, "line", "lines")
        );
    }
    if n.folded_only.calls > 0 {
        let _ = writeln!(
            out,
            "{} counted in {} and not in this file, so not searched. `retrieve` returned the \
             node {} in them.",
            plural(n.folded_only.calls, "call is", "calls are"),
            fold::COMMITTED,
            plural(n.folded_only.returned, "time", "times")
        );
    }
    let _ = writeln!(out, "{}", n.note);
    let _ = writeln!(
        out,
        "Only the id {node} was searched for. If the node was renamed, search for each id it had."
    );
    out
}

/// `yidam record --node <id>`. Reads only, and exits 0 whatever it finds.
pub fn node(root: Option<&Path>, given: &str, format: Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let Some(id) = Id::parse(given) else {
        bail!("`{given}` is not a node id. Write it as `class/name`.");
    };
    let text = super::text(&root)?;
    let folded = fold::load(&root)?;
    let known = known(&root, &id)?;
    let mut node_calls = find(given, &id, known, text.as_deref(), folded.as_ref());
    node_calls.declared = crate::config::Config::at(&root).strict()?.serve.record;
    crate::report::finish(&root, format, Report { node_calls }, |r| {
        print!("{}", render(&r.node_calls))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asked(tool: &str, args: &Value) -> String {
        json!({
            "at": 1_758_758_400, "commit": "abc1234", "tool": tool,
            "args_digest": digest(args), "outcome": "ok", "results": 1, "node_ids": null,
        })
        .to_string()
    }

    fn returned(ids: &[&str]) -> String {
        json!({
            "at": 1_758_758_400, "commit": "abc1234", "tool": "retrieve",
            "args_digest": digest(&json!({"query": "x"})), "outcome": "ok",
            "results": ids.len(), "node_ids": ids,
        })
        .to_string()
    }

    fn search(given: &str, lines: &[String], folded: Option<&Folded>) -> NodeCalls {
        let known = Known {
            ids: vec!["concept/a".to_string(), "concept/b".to_string()],
            state: State::Present,
            last_commit: None,
        };
        let id = Id::parse(given).unwrap();
        find(given, &id, known, Some(&lines.join("\n")), folded)
    }

    fn counted(n: &NodeCalls) -> Vec<(&str, usize)> {
        n.unmatched
            .tools
            .iter()
            .map(|t| (t.tool.as_str(), t.calls))
            .collect()
    }

    /// Every tool a line can name, canonical and profile.
    fn every_tool() -> Vec<&'static str> {
        let contract = contract();
        let canonical = contract["tools"].as_array().unwrap().iter();
        let profiles = contract["profiles"].as_object().unwrap().values();
        canonical
            .map(|t| t["name"].as_str().unwrap())
            .chain(
                profiles.flat_map(|p| p["tools"].as_object().unwrap().keys().map(String::as_str)),
            )
            .collect()
    }

    /// A new tool must be placed here by a person: one that is not is reported as unknown to
    /// this yidam, which would be false.
    #[test]
    fn every_contract_tool_is_classified() {
        for tool in every_tool() {
            assert!(says(tool).is_some(), "`says` does not place `{tool}`");
        }
    }

    /// A new argument on a matched tool fails here, rather than dropping every call that
    /// carries it.
    #[test]
    fn every_argument_of_a_matched_tool_has_choices() {
        let mut held = 0;
        for tool in every_tool() {
            if !matches!(says(tool), Some(Says::Asked(_) | Says::AskedNear(_))) {
                continue;
            }
            let properties = input_schema(tool).unwrap()["properties"]
                .as_object()
                .unwrap();
            assert!(properties.keys().any(|p| names_node(p)), "{tool}");
            for (name, schema) in properties {
                let choices = choices(name, schema, "concept", &["concept/a".to_string()]);
                assert!(
                    choices.is_some_and(|c| !c.is_empty()),
                    "`{tool}` takes `{name}`, and `choices` has no value to try for it"
                );
                held += 1;
            }
        }
        // get_node 1, claims 4, neighbors 2, fetch 1.
        assert!(held >= 8, "{held}");
    }

    #[test]
    fn a_call_for_the_node_is_found_however_it_was_put() {
        let lines = [
            returned(&["concept/b", "concept/a"]),
            asked("get_node", &json!({"id": "concept/a"})),
            asked("get_node", &json!({"id": ".yidam/corpus/concept/a.yml"})),
            asked("fetch", &json!({"id": "concept/a"})),
            asked("claims", &json!({"node": "concept/a"})),
            asked(
                "claims",
                &json!({"node": "concept/a", "standing": "verified", "class": "concept", "k": 20}),
            ),
            asked(
                "claims",
                &json!({"node": "concept/a", "standing": null, "class": null, "k": null}),
            ),
            asked("neighbors", &json!({"id": "concept/a", "depth": 2})),
        ];
        let n = search("concept/a", &lines, None);
        assert_eq!(n.calls.len(), lines.len(), "{n:#?}");
        assert_eq!(n.unmatched.calls, 0, "{n:#?}");
        assert_eq!(n.calls[0].commit.as_deref(), Some("abc1234"));
        assert_eq!(n.calls[0].at, Some(1_758_758_400));
    }

    /// The count of what is not known holds what may have returned the node, and not what is
    /// known to be about something else.
    #[test]
    fn only_a_call_that_may_have_returned_the_node_is_counted() {
        let old = returned(&[]).replace("\"node_ids\":[]", "\"node_ids\":null");
        let refused = |line: String| line.replace("\"ok\"", "\"error\"");
        let lines = [
            // Counted.
            asked("claims", &json!({})),
            asked("claims", &json!({"class": "concept"})),
            asked("claims", &json!({"node": "concept/a", "k": 7777})),
            asked("neighbors", &json!({"id": "concept/b"})),
            asked("query", &json!({"query": "concept"})),
            asked("list_nodes", &json!({})),
            asked("get_node", &json!({"id": "concept/gone"})),
            asked("newer_tool", &json!({})),
            old,
            // Not counted.
            returned(&["concept/b"]),
            asked("claims", &json!({"node": "concept/b", "standing": "open"})),
            asked("get_node", &json!({"id": "concept/b"})),
            asked("claim_tags", &json!({})),
            refused(asked("query", &json!({"query": "]"}))),
        ];
        let n = search("concept/a", &lines, None);
        assert!(n.calls.is_empty(), "{n:#?}");
        assert_eq!(
            counted(&n),
            [
                ("claims", 3),
                ("get_node", 1),
                ("list_nodes", 1),
                ("neighbors", 1),
                ("newer_tool", 1),
                ("query", 1),
                ("retrieve", 1),
            ]
        );
        assert_eq!(n.unmatched.calls, 9);
        assert_eq!(n.searched, lines.len());
    }

    #[test]
    fn a_refused_call_for_the_node_is_listed_as_refused() {
        let line = asked("get_node", &json!({"id": "concept/a"})).replace("\"ok\"", "\"error\"");
        let n = search("concept/a", &[line], None);
        assert_eq!(n.calls[0].outcome, "error");
    }

    #[test]
    fn a_dependencys_node_is_not_its_local_namesake() {
        let lines = [
            returned(&["dep::concept/a"]),
            asked("get_node", &json!({"id": "dep::concept/a"})),
            asked("get_node", &json!({"id": "concept/a"})),
        ];
        let dep = search("dep::concept/a", &lines, None);
        assert_eq!(dep.calls.len(), 2, "{dep:#?}");
        assert_eq!(dep.unmatched.calls, 0, "{dep:#?}");
        assert_eq!(search("concept/a", &lines, None).calls.len(), 1);
    }

    /// Folded calls still in the file are searched once. Ones the file lost are counted.
    #[test]
    fn folded_calls_the_file_does_not_hold_are_counted_apart() {
        let kept = returned(&["concept/a"]) + "\n";
        let mut folded = Folded::default();
        folded.tally.merge(&Tally::of_text(&kept));
        folded.sources.insert(
            fold::source_of(&kept).unwrap(),
            fold::Counted::Now(fold::Upto {
                bytes: kept.len() as u64,
            }),
        );
        let id = Id::parse("concept/a").unwrap();
        assert_eq!(
            folded_only(Some(&folded), &kept, &id),
            FoldedOnly::default()
        );

        let lost = [returned(&["concept/a"]), returned(&["concept/b"])].join("\n");
        folded.tally.merge(&Tally::of_text(&lost));
        let n = search("concept/a", &[kept], Some(&folded));
        assert_eq!(n.calls.len(), 1);
        assert_eq!(
            n.folded_only,
            FoldedOnly {
                calls: 2,
                returned: 1
            }
        );
        assert!(render(&n).contains("2 calls are counted in .yidam/consumption.json"));
    }

    /// No state of the record or the id prints without the bound and the id searched.
    #[test]
    fn every_report_says_it_is_a_lower_bound() {
        let id = Id::parse("concept/a").unwrap();
        for state in [
            State::Present,
            State::Removed,
            State::Unknown,
            State::Unchecked,
        ] {
            for text in [None, Some(""), Some("{\"tool\":\"retr")] {
                let known = Known {
                    state,
                    ..Known::default()
                };
                let n = find("concept/a", &id, known, text, None);
                assert_eq!(n.note, NOTE);
                let said = render(&n);
                assert!(said.contains(NOTE), "{said}");
                assert!(said.contains("Only the id concept/a was searched for."));
                assert_eq!(said.contains("nothing was searched"), text.is_none());
            }
        }
    }

    #[test]
    fn an_id_needs_a_class_and_a_name() {
        for not in ["", "a", "decision/0001-x", "skill/x"] {
            assert!(Id::parse(not).is_none(), "{not}");
        }
        assert_eq!(
            Id::parse(".yidam/corpus/concept/a.yml")
                .unwrap()
                .canonical(),
            "concept/a"
        );
    }

    #[test]
    fn a_time_is_to_the_second() {
        assert_eq!(stamp(Some(1_758_758_400 + 3_723)), "2025-09-25T01:02:03Z");
        assert_eq!(stamp(None), "—");
    }
}
