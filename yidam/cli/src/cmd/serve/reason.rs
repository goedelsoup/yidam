//! Why a recorded answer held nothing, and the declared name that reason is about (#2135).
//!
//! The answer to a `tools/call` already says why it is empty: `absence.code` when the corpus is
//! quiet, `rejected.code` when the call was wrong. Both are frozen vocabularies, so a code is
//! a name this repository chose and carries none of the caller's words. [`of`] reads the code
//! and, beside it, the one class or relationship the failing step was about.
//!
//! # The name is checked against the corpus, never trusted from the call
//!
//! A step's class and relationship are read out of the call's own arguments, which is text a
//! caller typed. They reach [`Reason::class`] and [`Reason::relationship`] only when the served
//! corpus has that name, and by then it is a name the corpus publishes to any caller. A name it
//! does not have goes to [`Reason::words`] instead, with the words `covers` could not place, and
//! the record keeps those only for a corpus that set `[serve] record_words`.
//!
//! An anchor's text, a predicate and its value are read by nothing here. Where a rejection is
//! about a property, the code and the class are kept and the property is not named.

use serde_json::Value;

use super::absence::{resolve_class, ClassArg};
use super::refusal::Refusal;
use super::ServerState;
use crate::cmd::query::lang;

/// What one record line says about why its answer held nothing.
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Reason {
    /// `absence.code` or `rejected.code`, whichever the answer carried.
    pub code: Option<String>,
    /// The declared class the reason is about.
    pub class: Option<String>,
    /// The relationship the reason is about, declared by a class or written on a link.
    pub relationship: Option<String>,
    /// What the call asked for by a name the corpus does not have: `covers`' unmatched words,
    /// or the class or relationship a query named. The caller's text.
    pub words: Vec<String>,
}

/// The reason in one tool's answer, or an empty one where the answer gives none.
pub(super) fn of(
    state: &ServerState,
    tool: &str,
    args: &Value,
    outcome: &Result<Value, Refusal>,
) -> Reason {
    let Ok(body) = outcome else {
        return Reason::default();
    };
    let mut reason = Reason::default();
    if tool == "covers" {
        reason.words = unplaced(body);
    }
    let at = |key: &str| body.get(key).filter(|v| v["code"].is_string());
    let Some(why) = at("rejected").or_else(|| at("absence")) else {
        return reason;
    };
    let code = why["code"].as_str().unwrap_or_default();
    reason.code = Some(code.to_string());

    if let Some(text) = args["query"].as_str().filter(|_| is_path(tool)) {
        if let (Ok(query), Some(step)) = (lang::parse(text), why["step"].as_u64()) {
            about_step(state, &mut reason, &query, step as usize);
        }
    } else if let Some(class) = args["class"].as_str() {
        about_class(state, &mut reason, class);
    }
    reason
}

/// The tools whose `query` argument is a path rather than a question in words.
fn is_path(tool: &str) -> bool {
    matches!(tool, "query" | "pack" | "estimate")
}

/// The class or relationship at the step a diagnosis names.
///
/// A diagnosis about a hop numbers it by the step it lands on, and `unlicensed-hop` by the step
/// it leaves. The class kept beside a relationship is the one the hop left from, except for
/// `edge-lands-elsewhere`, whose subject is the class it was expected to reach.
fn about_step(state: &ServerState, reason: &mut Reason, query: &lang::Query, step: usize) {
    let hop = match reason.code.as_deref() {
        Some("unlicensed-hop") => Some(step),
        Some(
            "relationship-unknown"
            | "relationship-unauthored"
            | "no-edge-from-here"
            | "edge-lands-elsewhere",
        ) => step.checked_sub(1),
        _ => None,
    };
    let class_at = match (hop, reason.code.as_deref()) {
        (Some(_), Some("edge-lands-elsewhere")) | (None, _) => step,
        (Some(hop), _) => hop,
    };
    if let Some(hop) = hop.and_then(|h| query.hops.get(h)) {
        match has_relationship(state, &hop.relationship) {
            true => reason.relationship = Some(hop.relationship.clone()),
            false => reason.words.push(hop.relationship.clone()),
        }
    }
    // `*` names every class and so names none.
    if let Some(s) = query.steps.get(class_at).filter(|s| s.class != "*") {
        about_class(state, reason, &s.class);
    }
}

fn about_class(state: &ServerState, reason: &mut Reason, class: &str) {
    match resolve_class(state, class) {
        ClassArg::Class(resolved) => reason.class = Some(resolved.name),
        // A name two classes claim is a name the corpus has, so it is not missing and is not
        // kept as a word. One claimant beside `unknown-class` is how a reader tells the two.
        ClassArg::Ambiguous(owners) => reason.class = owners.first().cloned(),
        ClassArg::Unknown if reason.code.as_deref() == Some("unknown-class") => {
            reason.words.push(class.to_string());
        }
        // Instances whose `class:` has no class file, `class-undeclared`'s case.
        ClassArg::Unknown => {
            reason.class = state
                .nodes
                .iter()
                .any(|n| n.class == class)
                .then(|| class.to_string());
        }
    }
}

/// Whether a class declares this relationship or an instance writes it on a link.
fn has_relationship(state: &ServerState, name: &str) -> bool {
    state
        .ontology
        .iter()
        .any(|c| c.edges.iter().any(|e| e.relationship == name))
        || state
            .nodes
            .iter()
            .any(|n| n.links.iter().any(|(_, rel)| rel == name))
}

/// The words a `covers` answer marked unmatched.
fn unplaced(body: &Value) -> Vec<String> {
    body["words"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| w["matched"] == false)
        .filter_map(|w| w["word"].as_str().map(str::to_string))
        .collect()
}
