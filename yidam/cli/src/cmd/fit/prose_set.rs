//! A closed set a class wrote into a description, where nothing reads it (RFC-0096).
//!
//! RFC-0044 gave a `string` property `values:`, after measuring classes that wrote the set as
//! prose: `plant | refinery | canal`. A class that still does has said something true about
//! its instances that no check can hold them to. This finds the sentence.
//!
//! # It reads one shape, strictly
//!
//! Words separated by ` | `, each one word or a quoted one, with the run standing alone or
//! after `one of`, a colon, a bracket or a full stop. A list with commas is not read: a comma
//! joins examples as often as it closes a set, and a reading that guessed would put a set in
//! front of a person that nobody wrote. A run that does not end cleanly is not read either.

use std::collections::BTreeMap;

use crate::corpus::ClassProperty;

/// A `string` property whose description lists its values and whose declaration does not.
#[derive(Debug, serde::Serialize)]
pub(crate) struct ProseSet {
    /// The property.
    pub name: String,
    /// The set, in the order the description gives it.
    pub values: Vec<String>,
    /// Instances holding one of those values.
    pub nodes: usize,
    /// Values instances hold that the description does not list, sorted.
    pub outside: Vec<Outside>,
}

/// One value the description does not list, and how many instances hold it.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Outside {
    pub value: String,
    pub nodes: usize,
}

/// The row for `property`, given each instance's value for it.
///
/// `None` when the set is declared, the property is not a `string`, or the description lists
/// none. `values:` is honoured on `string` only, so a set anywhere else has nowhere to go.
pub(crate) fn prose_set<'a>(
    property: &ClassProperty,
    held: impl Iterator<Item = &'a str>,
) -> Option<ProseSet> {
    if property.r#type != "string" || !property.values.is_empty() {
        return None;
    }
    let values = listed(&property.description)?;
    let mut nodes = 0;
    let mut outside: BTreeMap<&str, usize> = BTreeMap::new();
    for value in held.map(str::trim).filter(|v| !v.is_empty()) {
        if values.iter().any(|v| v == value) {
            nodes += 1;
        } else {
            *outside.entry(value).or_default() += 1;
        }
    }
    Some(ProseSet {
        name: property.name.clone(),
        values,
        nodes,
        outside: outside
            .into_iter()
            .map(|(value, nodes)| Outside {
                value: value.to_string(),
                nodes,
            })
            .collect(),
    })
}

/// The set `description` lists, or `None`.
fn listed(description: &str) -> Option<Vec<String>> {
    let flat = description.split_whitespace().collect::<Vec<_>>().join(" ");
    let parts: Vec<&str> = flat.split(" | ").collect();
    let (first, rest) = parts.split_first()?;
    let (last, middle) = rest.split_last()?;

    let mut values = vec![opening(first)?];
    for part in middle {
        values.push(whole(part)?);
    }
    values.push(closing(last)?);

    let mut seen = std::collections::BTreeSet::new();
    values
        .iter()
        .all(|v| seen.insert(v.clone()))
        .then_some(values)
}

const QUOTES: [char; 3] = ['`', '"', '\''];

fn is_word(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}

/// A part that is one value and nothing else.
fn whole(part: &str) -> Option<String> {
    let part = part.trim();
    for q in QUOTES {
        if let Some(inner) = part.strip_prefix(q).and_then(|p| p.strip_suffix(q)) {
            return (!inner.is_empty() && !inner.contains(q)).then(|| inner.to_string());
        }
    }
    is_word(part).then(|| part.to_string())
}

/// The value at the end of the first part, when what precedes it introduces a set.
fn opening(part: &str) -> Option<String> {
    let part = part.trim();
    let quoted = QUOTES
        .into_iter()
        .find_map(|q| part.strip_suffix(q)?.rfind(q));
    let at = quoted.unwrap_or_else(|| part.rfind([' ', '(']).map_or(0, |i| i + 1));
    let value = whole(&part[at..])?;
    let lead = part[..at].trim_end().to_lowercase();
    let introduced = lead.is_empty()
        || lead.ends_with([':', '(', '.', ';', '—'])
        || lead.ends_with("one of")
        || lead.ends_with("either");
    introduced.then_some(value)
}

/// The value at the start of the last part, when the sentence stops there.
fn closing(part: &str) -> Option<String> {
    let part = part.trim();
    let end = match part.chars().next().filter(|c| QUOTES.contains(c)) {
        Some(q) => part[1..].find(q)? + 2,
        None => part
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_')))
            .unwrap_or(part.len()),
    };
    let after = part[end..].trim_start();
    let stops = after.is_empty() || after.starts_with(['.', ')', ';', ',', ':', '—']);
    stops.then(|| whole(&part[..end])).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn property(ty: &str, description: &str, values: &[&str]) -> ClassProperty {
        ClassProperty {
            name: "status".into(),
            r#type: ty.into(),
            description: description.into(),
            values: values.iter().map(|v| (*v).to_string()).collect(),
            ..ClassProperty::default()
        }
    }

    #[test]
    fn a_set_is_read_wherever_a_sentence_introduces_one() {
        for d in [
            "plant | refinery | canal",
            "One of plant | refinery | canal.",
            "What it is: plant | refinery | canal",
            "The kind of site (plant | refinery | canal), as filed.",
            "What it is.\n`plant` | `refinery` |\n`canal` — from the permit.",
        ] {
            assert_eq!(
                listed(d).as_deref(),
                Some(&["plant".to_string(), "refinery".into(), "canal".into()][..]),
                "{d}"
            );
        }
        assert_eq!(
            listed("`in operation` | \"shut in\"").unwrap(),
            ["in operation", "shut in"]
        );
    }

    /// Each of these is prose or half a set. A guess would offer a person a set nobody wrote.
    #[test]
    fn anything_less_than_a_set_is_not_read() {
        for d in [
            "",
            "What the site is.",
            "One of plant, refinery or canal.",
            "in operation | shut in | plugged",
            "The site's plant | refinery",
            "plant | refinery on the river",
            "| plant | refinery |",
            "plant | plant",
        ] {
            assert_eq!(listed(d), None, "{d}");
        }
    }

    #[test]
    fn values_outside_the_set_are_counted_and_named() {
        let p = property("string", "active | plugged", &[]);
        let row = prose_set(&p, ["active", " active ", "", "unknown"].into_iter()).unwrap();
        assert_eq!(row.nodes, 2);
        assert_eq!(row.outside.len(), 1);
        assert_eq!(
            (row.outside[0].value.as_str(), row.outside[0].nodes),
            ("unknown", 1)
        );
    }

    #[test]
    fn a_declared_set_and_a_property_that_cannot_hold_one_are_not_rows() {
        let none = || std::iter::empty();
        assert!(prose_set(&property("string", "a | b", &["a", "b"]), none()).is_none());
        assert!(prose_set(&property("text", "a | b", &[]), none()).is_none());
    }
}
