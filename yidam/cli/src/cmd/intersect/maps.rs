//! A role read through another corpus's names: the three maps, and the one translator over
//! them (RFC-0086 §2 and §9, #2351).
//!
//! A binding's layer holds them (RFC-0079 §3), and a gather's peer is read into them
//! ([`crate::cmd::gather::Correspondence::maps`]). On the left of each map is the vocabulary a
//! query is written in: a role's, or the gathering corpus's own. On the right is the corpus
//! the query is put to: a subject, or a peer. The maps say nothing about which of the two
//! commands is asking, and [`translate`] is the only place a query crosses from one side to
//! the other.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::cmd::query::lang;

/// Role class → the subject classes under it.
pub(crate) type ClassMap = BTreeMap<String, Vec<String>>;

/// Role class → subject class → role property → subject property.
pub(crate) type PropertyMap = BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>>;

/// Role relationship → the subject relationship, and which way it is written.
pub(crate) type RelationshipMap = BTreeMap<String, RelBinding>;

/// The three maps a role is read through. Nothing here is checked against either corpus:
/// a binding checks them when it loads, and a gather asks the peer's own schema.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Maps {
    pub(crate) classes: ClassMap,
    pub(crate) properties: PropertyMap,
    pub(crate) relationships: RelationshipMap,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct RelBinding {
    pub(crate) relationship: String,
    pub(crate) direction: Direction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "lowercase")]
pub(crate) enum Direction {
    Same,
    Reversed,
}

impl Direction {
    /// A hop or a count over the role's relationship, as the subject's is walked.
    fn apply(self, d: lang::Dir) -> lang::Dir {
        match (self, d) {
            (Self::Same, d) => d,
            (Self::Reversed, lang::Dir::Out) => lang::Dir::In,
            (Self::Reversed, lang::Dir::In) => lang::Dir::Out,
        }
    }
}

impl Maps {
    pub(crate) fn subject_classes(&self, role_class: &str) -> &[String] {
        self.classes
            .get(role_class)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(crate) fn property(
        &self,
        role_class: &str,
        subject_class: &str,
        role_prop: &str,
    ) -> Option<&str> {
        self.properties
            .get(role_class)?
            .get(subject_class)?
            .get(role_prop)
            .map(String::as_str)
    }

    /// The role class a subject class sits under, if any.
    pub(crate) fn role_class_of(&self, subject_class: &str) -> Option<&str> {
        self.classes
            .iter()
            .find(|(_, v)| v.iter().any(|s| s == subject_class))
            .map(|(k, _)| k.as_str())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Translation {
    /// The role terms with no binding at all. Nothing is evaluated.
    Unaligned(Vec<String>),
    Translated {
        queries: Vec<lang::Query>,
        /// Subject classes a predicate could not be put to.
        unasked: BTreeSet<String>,
    },
}

/// `query`, in the subject's names: one query per combination of subject classes.
pub(crate) fn translate(query: &lang::Query, maps: &Maps) -> Translation {
    let mut unbound: Vec<String> = Vec::new();
    for step in &query.steps {
        if maps.subject_classes(&step.class).is_empty() && !unbound.contains(&step.class) {
            unbound.push(step.class.clone());
        }
    }
    for hop in &query.hops {
        if !maps.relationships.contains_key(&hop.relationship)
            && !unbound.contains(&hop.relationship)
        {
            unbound.push(hop.relationship.clone());
        }
        // The maps bind classes, properties and relationships, and no link qualifier
        // (RFC-0097). Asked without its filter the hop would be a wider question than the one
        // written, so the filter is a term with no binding.
        if !hop.filter.is_empty() {
            unbound.push(hop.spelled_filter());
        }
    }
    if !unbound.is_empty() {
        return Translation::Unaligned(unbound);
    }

    let mut combinations: Vec<Vec<&String>> = vec![Vec::new()];
    for step in &query.steps {
        combinations = combinations
            .into_iter()
            .flat_map(|c| {
                maps.subject_classes(&step.class).iter().map(move |s| {
                    let mut c = c.clone();
                    c.push(s);
                    c
                })
            })
            .collect();
    }

    let hops: Vec<lang::Hop> = query
        .hops
        .iter()
        .filter_map(|h| {
            let b = maps.relationships.get(&h.relationship)?;
            Some(lang::Hop {
                relationship: b.relationship.clone(),
                direction: b.direction.apply(h.direction),
                filter: h.filter.clone(),
            })
        })
        .collect();

    let mut queries = Vec::new();
    let mut unasked = BTreeSet::new();
    'combination: for combination in combinations {
        let mut steps = Vec::new();
        for (step, subject_class) in query.steps.iter().zip(&combination) {
            let mut filter = Vec::new();
            for pred in &step.filter {
                // A degree predicate names a relationship, so it is bound the way a hop is:
                // through the maps' relationships, direction and all (#2298).
                if let Some(direction) = pred.degree {
                    let Some(b) = maps.relationships.get(&pred.prop) else {
                        unasked.insert((*subject_class).clone());
                        continue 'combination;
                    };
                    filter.push(lang::Pred {
                        prop: b.relationship.clone(),
                        degree: Some(b.direction.apply(direction)),
                        ..pred.clone()
                    });
                    continue;
                }
                match maps.property(&step.class, subject_class, &pred.prop) {
                    Some(prop) => filter.push(lang::Pred {
                        prop: prop.to_string(),
                        ..pred.clone()
                    }),
                    None => {
                        unasked.insert((*subject_class).clone());
                        continue 'combination;
                    }
                }
            }
            steps.push(lang::Step {
                class: (*subject_class).clone(),
                anchor: None,
                filter,
            });
        }
        queries.push(lang::Query {
            steps,
            hops: hops.clone(),
        });
    }
    Translation::Translated { queries, unasked }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::gather::Correspondence;
    use crate::cmd::intersect::decl::LayerDecl;

    #[test]
    fn a_flat_peer_table_and_a_layer_that_say_the_same_thing_translate_a_query_alike() {
        let peer: Correspondence = toml::from_str(
            r#"
            classes = { gage = "station" }
            properties = { peak_cfs = "max_flow", state = "st" }
            "#,
        )
        .expect("the peer table parses");
        let layer: LayerDecl = toml::from_str(
            r#"
            corpus = "usgs"
            role = "flow"
            classes = { gage = ["station"] }
            [properties.gage.station]
            peak_cfs = "max_flow"
            state = "st"
            "#,
        )
        .expect("the layer parses");
        assert_eq!(peer.maps(), layer.maps());

        let query = lang::parse(r#"gage[peak_cfs>100,state="OH"]"#).expect("the query parses");
        let from_peer = translate(&query, &peer.maps());
        assert_eq!(from_peer, translate(&query, &layer.maps()));
        let expected = lang::parse(r#"station[max_flow>100,st="OH"]"#).expect("it parses");
        assert_eq!(
            from_peer,
            Translation::Translated {
                queries: vec![expected],
                unasked: BTreeSet::new(),
            }
        );
    }

    /// No map binds a link qualifier (RFC-0097). The filtered hop is unaligned and names the
    /// filter: translated without it, the peer would answer about every permit.
    #[test]
    fn a_filter_on_a_hop_is_a_term_with_no_binding() {
        let peer: Correspondence = toml::from_str(
            r#"
            classes = { agency = "authority", site = "place" }
            relationships = { permits = { relationship = "licenses", direction = "same" } }
            "#,
        )
        .expect("the peer table parses");
        let ask = |text: &str| translate(&lang::parse(text).expect("it parses"), &peer.maps());
        assert!(matches!(
            ask("agency -permits-> site"),
            Translation::Translated { .. }
        ));
        assert_eq!(
            ask("agency -permits[status=pending]-> site"),
            Translation::Unaligned(vec!["status=pending".to_string()])
        );
    }

    #[test]
    fn a_flat_property_is_read_for_every_pair_of_classes() {
        let peer: Correspondence = toml::from_str(
            r#"
            classes = { gage = "station", basin = "watershed" }
            properties = { name = "title" }
            "#,
        )
        .expect("the peer table parses");
        let maps = peer.maps();
        assert_eq!(maps.property("gage", "station", "name"), Some("title"));
        assert_eq!(maps.property("basin", "watershed", "name"), Some("title"));
        assert_eq!(maps.property("gage", "watershed", "name"), None);
        assert!(maps.relationships.is_empty());
    }
}
