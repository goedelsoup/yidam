//! When a node at `head` is the same node as one at `base` (RFC-0085 §3).
//!
//! Two cases, and nothing else. **The same path**: `class/name` at both states is one node,
//! the corpus's own rule. **A declared move**: a node at `q` in `head` continues the node at
//! `p` in `base` when its `moved-from:` resolves to `p` and
//!
//! 1. `p` is a node at `base` (else `not-at-base`);
//! 2. `p` is not a node at `head` (else `still-at-head`: a copy, not a move);
//! 3. `q` is not a node at `base` (the declaration is read only where `q` arrives);
//! 4. no other node at `head` claims `p` (else `claimed-twice`, for every claimant).
//!
//! These are the rules the age fold applies to the same line. Rule 3 is why only a node that
//! entered is read at all: a `moved-from:` left in a file from an older move says where the
//! node came from and nothing about this pair. Git's rename detection, an alias and a token
//! are not read (§3, "What is not read").
//!
//! [`Identity`] is the join the later phases read: verdicts and quantities (#2340), links and
//! values (#2341) are paired across the two states through [`Identity::base_of`] and
//! [`Identity::head_of`], and through nothing else.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use super::super::opened::{node_id, Opened};

/// A node as identity reads it: its `class/name`, and the `class/name` its `moved-from:`
/// line resolves to, when it carries one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declared {
    pub(crate) id: String,
    pub(crate) moved_from: Option<String>,
}

impl Declared {
    /// Every node of `corpus`, read for identity.
    pub(crate) fn of(corpus: &Opened) -> Vec<Self> {
        corpus
            .nodes
            .iter()
            .map(|node| Self {
                id: node_id(node, &corpus.corpus_dir),
                moved_from: node
                    .inst
                    .extra
                    .get("moved-from")
                    .and_then(|v| v.as_str())
                    .map(|from| moved_from_id(&node.rel, from, &corpus.corpus_dir)),
            })
            .collect()
    }
}

/// The `class/name` a `moved-from:` value names, resolved against the file that carries it
/// as a link's `target:` is. A path outside the corpus keeps its resolved spelling, which is
/// no node's id, so it pairs nothing and is listed `not-at-base`.
fn moved_from_id(rel: &str, from: &str, corpus_dir: &str) -> String {
    let resolved = crate::paths::slash(&crate::corpus::resolve_target(Path::new(rel), from));
    let under = resolved
        .strip_prefix(&format!("{corpus_dir}/"))
        .unwrap_or(&resolved);
    super::super::opened::strip_yml(under.to_string())
}

/// Why a declared move was not read as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unresolved {
    /// The path the line names is not a node at `base`. A move made and then moved again
    /// inside the range names the middle path, and lands here (open question 2).
    NotAtBase,
    /// The path the line names is still a node at `head`: a copy, and a second node.
    StillAtHead,
    /// Another node that entered names the same path.
    ClaimedTwice,
}

impl Unresolved {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NotAtBase => "not-at-base",
            Self::StillAtHead => "still-at-head",
            Self::ClaimedTwice => "claimed-twice",
        }
    }
}

/// A `moved-from:` on a node that entered, which pairs nothing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct UnresolvedMove {
    /// The node at `head` that carries the line.
    pub node: String,
    /// The node the line names, as resolved.
    pub moved_from: String,
    pub reason: Unresolved,
}

/// Which node at `head` is which node at `base`, over one corpus.
#[derive(Debug, Default)]
pub(crate) struct Identity {
    /// Head id → base id, for every node at `head` that is a node at `base`.
    at_base: BTreeMap<String, String>,
    /// Base id → head id, the same pairs the other way.
    at_head: BTreeMap<String, String>,
    /// Each declared move that failed a rule, by node.
    unresolved: Vec<UnresolvedMove>,
}

impl Identity {
    /// Read the pairs between `base` and `head`.
    pub(crate) fn read(base: &[Declared], head: &[Declared]) -> Self {
        let at_base: BTreeSet<&str> = base.iter().map(|d| d.id.as_str()).collect();
        let at_head: BTreeSet<&str> = head.iter().map(|d| d.id.as_str()).collect();
        let mut out = Self::default();
        for id in at_base.intersection(&at_head) {
            out.pair(id, id);
        }

        // The claims each entered node makes, after the two rules one node can fail alone.
        let mut claims: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for d in head.iter().filter(|d| !at_base.contains(d.id.as_str())) {
            let Some(from) = d.moved_from.as_deref() else {
                continue;
            };
            let reason = if !at_base.contains(from) {
                Unresolved::NotAtBase
            } else if at_head.contains(from) {
                Unresolved::StillAtHead
            } else {
                claims.entry(from).or_default().push(&d.id);
                continue;
            };
            out.unresolved.push(UnresolvedMove {
                node: d.id.clone(),
                moved_from: from.to_string(),
                reason,
            });
        }
        for (from, claimants) in claims {
            match claimants.as_slice() {
                [to] => out.pair(to, from),
                _ => out
                    .unresolved
                    .extend(claimants.iter().map(|to| UnresolvedMove {
                        node: to.to_string(),
                        moved_from: from.to_string(),
                        reason: Unresolved::ClaimedTwice,
                    })),
            }
        }
        out.unresolved.sort();
        out
    }

    fn pair(&mut self, head: &str, base: &str) {
        self.at_base.insert(head.to_string(), base.to_string());
        self.at_head.insert(base.to_string(), head.to_string());
    }

    /// The node at `base` that `head`, a node at `head`, is; `None` for a node that entered.
    pub(crate) fn base_of(&self, head: &str) -> Option<&str> {
        self.at_base.get(head).map(String::as_str)
    }

    /// The node at `head` that `base`, a node at `base`, is; `None` for a node that left.
    pub(crate) fn head_of(&self, base: &str) -> Option<&str> {
        self.at_head.get(base).map(String::as_str)
    }

    /// Each declared move that failed a rule, ordered by node.
    pub(crate) fn unresolved(&self) -> &[UnresolvedMove] {
        &self.unresolved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(id: &str, from: Option<&str>) -> Declared {
        Declared {
            id: id.to_string(),
            moved_from: from.map(str::to_string),
        }
    }

    fn reasons(i: &Identity) -> Vec<(&str, &str)> {
        i.unresolved()
            .iter()
            .map(|u| (u.node.as_str(), u.reason.as_str()))
            .collect()
    }

    #[test]
    fn the_same_path_is_the_same_node() {
        let i = Identity::read(&[d("a/x", None)], &[d("a/x", None)]);
        assert_eq!(i.base_of("a/x"), Some("a/x"));
        assert_eq!(i.head_of("a/x"), Some("a/x"));
    }

    #[test]
    fn a_declared_move_pairs_the_two_paths() {
        let i = Identity::read(&[d("a/old", None)], &[d("a/new", Some("a/old"))]);
        assert_eq!(i.base_of("a/new"), Some("a/old"));
        assert_eq!(i.head_of("a/old"), Some("a/new"));
        assert!(i.unresolved().is_empty());
    }

    #[test]
    fn a_line_naming_no_node_at_base_is_not_at_base() {
        let i = Identity::read(
            &[d("a/x", None)],
            &[d("a/x", None), d("a/new", Some("a/mid"))],
        );
        assert_eq!(reasons(&i), [("a/new", "not-at-base")]);
        assert_eq!(i.base_of("a/new"), None);
    }

    #[test]
    fn a_copy_is_still_at_head_and_not_a_move() {
        let i = Identity::read(
            &[d("a/old", None)],
            &[d("a/old", None), d("a/new", Some("a/old"))],
        );
        assert_eq!(reasons(&i), [("a/new", "still-at-head")]);
        assert_eq!(i.head_of("a/old"), Some("a/old"));
        assert_eq!(i.base_of("a/new"), None);
    }

    #[test]
    fn two_claimants_are_both_claimed_twice() {
        let i = Identity::read(
            &[d("a/old", None)],
            &[d("a/one", Some("a/old")), d("a/two", Some("a/old"))],
        );
        assert_eq!(
            reasons(&i),
            [("a/one", "claimed-twice"), ("a/two", "claimed-twice")]
        );
        assert_eq!(i.head_of("a/old"), None);
    }

    /// A line left from an older move, on a node at both states, is not read.
    #[test]
    fn a_line_on_a_node_that_did_not_enter_is_not_read() {
        let i = Identity::read(
            &[d("a/x", Some("a/gone")), d("a/gone", None)],
            &[d("a/x", Some("a/gone"))],
        );
        assert!(i.unresolved().is_empty());
        assert_eq!(i.head_of("a/gone"), None);
    }

    #[test]
    fn moved_from_resolves_as_a_target_does() {
        assert_eq!(
            moved_from_id(
                ".yidam/corpus/network/core.yml",
                "../network/main.yml",
                ".yidam/corpus"
            ),
            "network/main"
        );
        assert_eq!(
            moved_from_id("corpus/b/x.yml", "../a/y.yml", "corpus"),
            "a/y"
        );
    }
}
