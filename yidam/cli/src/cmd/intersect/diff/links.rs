//! A layer's bound links and values, at the two states, joined on identity (RFC-0085 §5).
//!
//! Only what the binding binds is read. A link is a link the reduct keeps: over a bound
//! relationship, between two bound nodes, written in the role's relationship name and the
//! role's direction. A value is a bound property, under the role's term. A link over an
//! unbound relationship, a property with no entry and a node of an unbound class are in no
//! set here, so none of them can appear in a listing.
//!
//! Two links are the same link when their relationship and both ends are the same under
//! [`Identity`], so a link whose only change is a renamed end is not a change. The reduct's
//! own functions build each side, so this reads what a rule would be handed.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::Value as Json;

use super::super::binding::{role_and_layer, Layer};
use super::super::decl::{LayerDecl, RoleFile};
use super::super::opened::{node_id, Opened};
use super::super::reduct;
use super::state::State;
use super::Identity;

/// One layer, read at one state.
pub(crate) struct Read {
    /// Every bound node's `class/name`.
    nodes: BTreeSet<String>,
    /// `(role relationship, authoring node, target node)`, in the subject's names.
    links: BTreeSet<(String, String, String)>,
    /// The role relationships the binding binds.
    relationships: BTreeSet<String>,
    /// Each bound node's properties, by `role class.role property`.
    values: BTreeMap<String, BTreeMap<String, Json>>,
}

impl Read {
    /// `layer` of `state`, over the subject `subject`.
    pub(crate) fn of(state: &State, layer: &str, subject: &Opened) -> Result<Self> {
        let decl: &LayerDecl = state
            .binding
            .decl
            .layers
            .iter()
            .find(|l| l.name.as_deref().unwrap_or(&l.corpus) == layer)
            .ok_or_else(|| anyhow!("the layer `{layer}` is not in the binding"))?;
        let rules = state
            .corpora
            .get(&decl.corpus)
            .ok_or_else(|| anyhow!("the layer corpus `{}` was not read", decl.corpus))?;
        // A binding that no longer checks at this commit (it unbinds the class a bound
        // relationship needs, say) is a binding that binds nothing here: a diff reports that
        // as links and values that left or entered, not as a refusal to read the commit.
        let Ok((role, layer)) = role_and_layer(&state.binding.file, decl.clone(), subject, rules)
        else {
            return Ok(Self::empty());
        };
        Self::from_layer(&layer, &role.file, subject).map_err(|e| anyhow!(e))
    }

    fn empty() -> Self {
        Self {
            nodes: BTreeSet::new(),
            links: BTreeSet::new(),
            relationships: BTreeSet::new(),
            values: BTreeMap::new(),
        }
    }

    fn from_layer(
        layer: &Layer,
        role: &RoleFile,
        subject: &Opened,
    ) -> std::result::Result<Self, String> {
        let view = reduct::View {
            nodes: &subject.nodes,
            edges: &subject.edges,
            corpus_dir: &subject.corpus_dir,
        };
        let role_class = reduct::role_classes(view, layer);
        let id = |i: usize| node_id(&subject.nodes[i], &subject.corpus_dir);

        let mut nodes = BTreeSet::new();
        let mut values = BTreeMap::new();
        for (i, node) in subject.nodes.iter().enumerate() {
            let Some(rc) = role_class[i] else { continue };
            nodes.insert(id(i));
            let terms = reduct::properties(node, rc, layer, role, &subject.corpus_dir)?
                .into_iter()
                .map(|(prop, value)| (format!("{rc}.{prop}"), value))
                .collect();
            values.insert(id(i), terms);
        }
        let links = reduct::links(view, layer, role, &role_class)
            .into_iter()
            .map(|(from, rel, to)| (rel, id(from), id(to)))
            .collect();
        Ok(Self {
            nodes,
            links,
            relationships: layer.maps.relationships.keys().cloned().collect(),
            values,
        })
    }
}

/// A layer's bound links between the two states.
#[derive(Debug, Default, Serialize)]
pub struct LinkChange {
    /// Bound at `base`, and not at `head`. Named as `base` names them.
    pub lost: Vec<LinkRow>,
    /// Bound at `head`, and not at `base`. Named as `head` names them.
    pub gained: Vec<LinkRow>,
}

/// One bound link, in the role's relationship name and the role's direction.
#[derive(Debug, Serialize)]
pub struct LinkRow {
    pub relationship: String,
    /// The authoring end, in the role's direction.
    pub from: String,
    pub to: String,
    /// `lost`: `endpoint-left`, `link-removed` or `relationship-unbound`. `gained`:
    /// `endpoint-entered`, `link-added` or `relationship-bound`.
    pub reason: &'static str,
}

/// One bound property of a carried node that differs.
#[derive(Debug, Serialize)]
pub struct ValueChange {
    /// The node's name at `head`.
    pub node: String,
    /// The node's name at `base`, when it moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// The role's term: `<role class>.<role property>`.
    pub term: String,
    /// Null when the node carried no value for the term at that state.
    pub before: Json,
    pub after: Json,
}

/// The bound links and values of one layer, joined on `identity`.
pub(crate) fn change(
    identity: &Identity,
    base: &Read,
    head: &Read,
) -> (LinkChange, Vec<ValueChange>) {
    let mut links = LinkChange::default();

    for (rel, from, to) in &base.links {
        let (to_head, from_head) = (identity.head_of(to), identity.head_of(from));
        let kept = match (from_head, to_head) {
            (Some(f), Some(t)) => head
                .links
                .contains(&(rel.clone(), f.to_string(), t.to_string())),
            _ => false,
        };
        if kept {
            continue;
        }
        let carried = |end: Option<&str>| end.is_some_and(|e| head.nodes.contains(e));
        let reason = if !carried(from_head) || !carried(to_head) {
            "endpoint-left"
        } else if !head.relationships.contains(rel) {
            "relationship-unbound"
        } else {
            "link-removed"
        };
        links.lost.push(LinkRow {
            relationship: rel.clone(),
            from: from.clone(),
            to: to.clone(),
            reason,
        });
    }

    for (rel, from, to) in &head.links {
        let (to_base, from_base) = (identity.base_of(to), identity.base_of(from));
        let kept = match (from_base, to_base) {
            (Some(f), Some(t)) => base
                .links
                .contains(&(rel.clone(), f.to_string(), t.to_string())),
            _ => false,
        };
        if kept {
            continue;
        }
        let carried = |end: Option<&str>| end.is_some_and(|e| base.nodes.contains(e));
        let reason = if !carried(from_base) || !carried(to_base) {
            "endpoint-entered"
        } else if !base.relationships.contains(rel) {
            "relationship-bound"
        } else {
            "link-added"
        };
        links.gained.push(LinkRow {
            relationship: rel.clone(),
            from: from.clone(),
            to: to.clone(),
            reason,
        });
    }

    let mut values = Vec::new();
    for (node, after) in &head.values {
        let Some(was) = identity.base_of(node) else {
            continue;
        };
        let Some(before) = base.values.get(was) else {
            continue;
        };
        let terms: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
        for term in terms {
            let (b, a) = (before.get(term), after.get(term));
            if a != b {
                values.push(ValueChange {
                    node: node.clone(),
                    was: (was != node).then(|| was.to_string()),
                    term: term.clone(),
                    before: b.cloned().unwrap_or(Json::Null),
                    after: a.cloned().unwrap_or(Json::Null),
                });
            }
        }
    }
    (links, values)
}
