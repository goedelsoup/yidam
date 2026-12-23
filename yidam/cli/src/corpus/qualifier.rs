//! Link qualifiers: a closed value a class lets one of its relationships carry (RFC-0097).
//!
//! An `edges:` entry may hold `qualifiers:`, a list of `{name, values}`. A link of that
//! relationship may then carry `<name>: <value>` beside `target` and `relationship`. This is
//! the one place the declarations are read and matched to a link. `lint` and `query` both ask
//! [`Qualifiers`], so the gate and a hop's filter cannot disagree about what a link may carry.
//!
//! "Qualifier" alone names a claim's scope elsewhere (RFC-0031); this one is a *link*
//! qualifier wherever the two could be confused.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use yidam_core::yaml::Value;

use super::{Class, ClassEdge, Direction, Node};

/// The keys every link may carry, whatever its class declares: the closed set
/// `corpus_node_schema` allows, and the names a link qualifier may not take.
pub const EDGE_KEYS: [&str; 5] = ["target", "relationship", "note", "claim_tag", "source"];

/// One link qualifier as an `edges:` entry declares it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Qualifier<'a> {
    pub name: &'a str,
    /// The values it may hold, in declaration order and each once. Empty when the declaration
    /// gives none that can be read: the name is declared, and nothing says what it may hold.
    pub values: Vec<&'a str>,
}

/// What a YAML value is, for a message that has to say it is the wrong kind.
pub fn value_kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "empty",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Sequence(_) => "a list",
        Value::Mapping(_) | Value::Tagged(_) => "a mapping",
    }
}

impl ClassEdge {
    /// The link qualifiers this entry declares, and what is wrong with the ones it does not.
    ///
    /// A fault costs only what it is about: one bad entry leaves the others declared, and one
    /// bad value leaves the rest of its set. An entry whose name can be read is declared even
    /// when its values cannot, so one mistake in a class is one finding there and not another
    /// on every link that carries the key.
    pub fn qualifier_verdict(&self) -> (Vec<Qualifier<'_>>, Vec<String>) {
        let mut declared: Vec<Qualifier<'_>> = Vec::new();
        let mut faults = Vec::new();
        let entries = match &self.qualifiers {
            None | Some(Value::Null) => return (declared, faults),
            Some(Value::Sequence(entries)) => entries,
            Some(other) => {
                faults.push(format!(
                    "`qualifiers` is {}, not a list of `{{name, values}}`",
                    value_kind(other)
                ));
                return (declared, faults);
            }
        };
        for (i, entry) in entries.iter().enumerate() {
            let at = i + 1;
            let Value::Mapping(entry) = entry else {
                faults.push(format!(
                    "qualifier {at} is {}, not a `{{name, values}}`",
                    value_kind(entry)
                ));
                continue;
            };
            let name = match entry.get("name") {
                Some(Value::String(s)) if !s.trim().is_empty() => s.as_str(),
                None | Some(Value::Null | Value::String(_)) => {
                    faults.push(format!("qualifier {at} has no `name`"));
                    continue;
                }
                Some(other) => {
                    faults.push(format!(
                        "qualifier {at} has a `name` that is {}, not a string",
                        value_kind(other)
                    ));
                    continue;
                }
            };
            for key in entry.keys() {
                match key.as_str() {
                    Some("name" | "values") => {}
                    Some(key) => faults.push(format!(
                        "qualifier `{name}` carries `{key}`, and one holds `name` and `values` \
                         only"
                    )),
                    None => faults.push(format!("qualifier `{name}` carries a key not a string")),
                }
            }
            if EDGE_KEYS.contains(&name) {
                faults.push(format!(
                    "qualifier `{name}` takes the name of a key every link has"
                ));
                continue;
            }
            if declared.iter().any(|q| q.name == name) {
                faults.push(format!("qualifier `{name}` is declared twice"));
                continue;
            }
            let values = values(name, entry.get("values"), &mut faults);
            declared.push(Qualifier { name, values });
        }
        (declared, faults)
    }
}

/// The readable members of one `values:`, with a fault for each that is not.
fn values<'a>(name: &str, written: Option<&'a Value>, faults: &mut Vec<String>) -> Vec<&'a str> {
    let items = match written {
        None | Some(Value::Null) => {
            faults.push(format!("qualifier `{name}` declares no `values`"));
            return Vec::new();
        }
        Some(Value::Sequence(items)) if items.is_empty() => {
            faults.push(format!("qualifier `{name}` has an empty `values`"));
            return Vec::new();
        }
        Some(Value::Sequence(items)) => items,
        Some(other) => {
            faults.push(format!(
                "qualifier `{name}` has `values` that is {}, not a list",
                value_kind(other)
            ));
            return Vec::new();
        }
    };
    let mut out: Vec<&str> = Vec::new();
    for item in items {
        match item {
            Value::String(s) if s.trim().is_empty() => {
                faults.push(format!("qualifier `{name}` lists a blank value"));
            }
            Value::String(s) if out.contains(&s.as_str()) => {
                faults.push(format!("qualifier `{name}` lists `{s}` twice"));
            }
            Value::String(s) => out.push(s),
            other => faults.push(format!(
                "qualifier `{name}` lists a value that is {}, not a string — quote it",
                value_kind(other)
            )),
        }
    }
    out
}

/// One declaration, placed on the links it is about.
struct Declared<'a> {
    /// The class file it was read from.
    rel: &'a str,
    /// The class whose instances write the link, or `None` for any.
    author: Option<&'a str>,
    /// The class the link lands on, or `None` for any.
    landing: Option<&'a str>,
    qualifier: Qualifier<'a>,
}

/// What every declaration that covers one link says one name may hold.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Allowed<'a> {
    pub values: BTreeSet<&'a str>,
    /// Whether a covering declaration's values could not be read. No value is judged then.
    pub unreadable: bool,
}

impl<'a> Declared<'a> {
    /// Add what this declaration allows to what the others said.
    fn widen(&self, out: &mut BTreeMap<&'a str, Allowed<'a>>) {
        let allowed = out.entry(self.qualifier.name).or_default();
        allowed.values.extend(&self.qualifier.values);
        allowed.unreadable |= self.qualifier.values.is_empty();
    }
}

/// Two declarations that cover the same links and give one name different values.
#[derive(Debug)]
pub struct Disagreement<'a> {
    pub relationship: &'a str,
    pub name: &'a str,
    /// Each class file, and the values it lists.
    pub ends: [(&'a str, Vec<&'a str>); 2],
}

/// Every link qualifier an ontology declares, matched to a link by both of its ends.
///
/// **Either end may declare one.** An `out` entry on a class covers the links its instances
/// write to `target`; an `in` entry covers the links `target`'s instances write to it. An entry
/// with no direction is read as `out`, as [`Direction::of`] reads it for a bound and for a
/// loop. A link is covered by every declaration that fits it, so it may carry a name from
/// either end, and a name both ends declare may hold any value either lists. Two ends that list
/// different values are a contradiction in the ontology: [`Self::disagreements`] reports it
/// once, on the classes, and the union keeps it from being reported again on every link.
#[derive(Default)]
pub struct Qualifiers<'a> {
    by_relationship: HashMap<&'a str, Vec<Declared<'a>>>,
    unreadable: HashSet<&'a str>,
}

/// Whether two ends can be one class, where `None` is any class.
fn meets(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

impl<'a> Qualifiers<'a> {
    pub fn of(classes: &'a [Class]) -> Self {
        let mut out = Self::default();
        for c in classes {
            if c.malformed.is_some() {
                out.unreadable.insert(&c.name);
            }
            for e in &c.edges {
                if e.relationship.is_empty() {
                    continue;
                }
                let here = Some(c.name.as_str());
                let there = Some(e.target.as_str()).filter(|t| !t.is_empty());
                let (author, landing) = match Direction::of(e) {
                    Direction::Out => (here, there),
                    Direction::In => (there, here),
                };
                for qualifier in e.qualifier_verdict().0 {
                    out.by_relationship
                        .entry(&e.relationship)
                        .or_default()
                        .push(Declared {
                            rel: &c.rel,
                            author,
                            landing,
                            qualifier,
                        });
                }
            }
        }
        out
    }

    /// Whether no class declares one, which is when no node's links need reading for theirs.
    pub fn is_empty(&self) -> bool {
        self.by_relationship.is_empty()
    }

    /// Whether a class's file did not parse, so what it declares is not known.
    pub fn unreadable(&self, class: &str) -> bool {
        self.unreadable.contains(class)
    }

    /// Whether any declaration could cover a link an instance of `author` writes.
    pub fn reach(&self, author: &str) -> bool {
        self.by_relationship
            .values()
            .flatten()
            .any(|d| meets(d.author, Some(author)))
    }

    /// Every name declared anywhere, with every value any declaration gives it.
    pub fn names(&self) -> BTreeMap<&'a str, Allowed<'a>> {
        let mut out = BTreeMap::new();
        for d in self.by_relationship.values().flatten() {
            d.widen(&mut out);
        }
        out
    }

    /// What a link of `relationship` from `author` to `landing` may carry, by name. `None` at
    /// either end is any class: a `*` step, or a link whose target is not a node.
    pub fn covering(
        &self,
        relationship: &str,
        author: Option<&str>,
        landing: Option<&str>,
    ) -> BTreeMap<&'a str, Allowed<'a>> {
        let mut out = BTreeMap::new();
        for d in self
            .by_relationship
            .get(relationship)
            .into_iter()
            .flatten()
            .filter(|d| meets(d.author, author) && meets(d.landing, landing))
        {
            d.widen(&mut out);
        }
        out
    }

    /// Every pair of declarations that cover the same links and list different values.
    /// The order the values are listed in is not a difference.
    pub fn disagreements(&self) -> Vec<Disagreement<'a>> {
        let mut out = Vec::new();
        for (relationship, declared) in &self.by_relationship {
            for (i, a) in declared.iter().enumerate() {
                for b in &declared[i + 1..] {
                    let (qa, qb) = (&a.qualifier, &b.qualifier);
                    if qa.name != qb.name
                        || qa.values.is_empty()
                        || qb.values.is_empty()
                        || !meets(a.author, b.author)
                        || !meets(a.landing, b.landing)
                        || BTreeSet::from_iter(&qa.values) == BTreeSet::from_iter(&qb.values)
                    {
                        continue;
                    }
                    out.push(Disagreement {
                        relationship,
                        name: qa.name,
                        ends: [(a.rel, qa.values.clone()), (b.rel, qb.values.clone())],
                    });
                }
            }
        }
        out.sort_by(|a, b| {
            (a.ends[0].0, a.relationship, a.name).cmp(&(b.ends[0].0, b.relationship, b.name))
        });
        out
    }
}

/// A node's `links:` as written, each entry at the index [`super::Edge::index`] gives it.
///
/// Read from the text because [`crate::parse::CorpusLink`] names five keys and drops the rest,
/// and it is a public type in three SDKs. A second parse of the file, so a caller asks only
/// when something declares a qualifier or a query names one. Empty for a file that did not
/// parse.
pub fn written_links(node: &Node) -> Vec<Value> {
    if node.malformed.is_some() {
        return Vec::new();
    }
    match yidam_core::yaml::from_str::<Value>(node.prose()) {
        Ok(Value::Mapping(mut doc)) => match doc.remove("links") {
            Some(Value::Sequence(links)) => links,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn class(name: &str, yaml: &str) -> Class {
        let c = Class::parse(format!(".yidam/corpus/{name}.ont.yml"), yaml);
        assert!(c.malformed.is_none(), "{:?}", c.malformed);
        c
    }

    fn permits(target: &str, direction: &str, qualifiers: &str) -> String {
        format!(
            "edges:\n  - relationship: permits\n    target: {target}\n{direction}    \
             qualifiers: {qualifiers}\n"
        )
    }

    const OUT: &str = "    direction: out\n";
    const IN: &str = "    direction: in\n";

    fn verdict(qualifiers: &str) -> (Vec<(String, Vec<String>)>, Vec<String>) {
        let c = class("agency", &permits("site", OUT, qualifiers));
        let (declared, faults) = c.edges[0].qualifier_verdict();
        let declared = declared
            .into_iter()
            .map(|q| {
                (
                    q.name.to_string(),
                    q.values.into_iter().map(String::from).collect(),
                )
            })
            .collect();
        (declared, faults)
    }

    #[test]
    fn a_declaration_is_read_in_order() {
        let (declared, faults) = verdict("[{name: status, values: [pending, issued]}]");
        assert_eq!(
            declared,
            vec![(
                "status".to_string(),
                vec!["pending".to_string(), "issued".to_string()]
            )]
        );
        assert!(faults.is_empty(), "{faults:?}");
        for silent in ["", "[]", "null"] {
            assert_eq!(verdict(silent), (vec![], vec![]), "{silent:?}");
        }
    }

    /// Each malformed shape is one fault, and says which.
    #[test]
    fn each_malformed_declaration_is_its_own_fault() {
        for (written, says) in [
            ("pending", "is a string, not a list"),
            ("[pending]", "qualifier 1 is a string"),
            ("[{values: [a]}]", "qualifier 1 has no `name`"),
            ("[{name: '', values: [a]}]", "qualifier 1 has no `name`"),
            ("[{name: 3, values: [a]}]", "`name` that is a number"),
            ("[{name: s}]", "declares no `values`"),
            ("[{name: s, values: []}]", "an empty `values`"),
            ("[{name: s, values: a}]", "`values` that is a string"),
            ("[{name: s, values: [a, b, a]}]", "lists `a` twice"),
            ("[{name: s, values: [a, '']}]", "lists a blank value"),
            ("[{name: s, values: [a, 1]}]", "a value that is a number"),
            (
                "[{name: s, values: [a, true]}]",
                "a value that is a boolean",
            ),
            (
                "[{name: s, values: [a]}, {name: s, values: [b]}]",
                "`s` is declared twice",
            ),
            (
                "[{name: s, values: [a], required: true}]",
                "carries `required`",
            ),
        ] {
            let (_, faults) = verdict(written);
            assert_eq!(faults.len(), 1, "{written}: {faults:?}");
            assert!(faults[0].contains(says), "{written}: {faults:?}");
        }
        for key in EDGE_KEYS {
            let (declared, faults) = verdict(&format!("[{{name: {key}, values: [a]}}]"));
            assert!(declared.is_empty(), "{key}");
            assert_eq!(faults.len(), 1, "{key}: {faults:?}");
            assert!(faults[0].contains("every link has"), "{faults:?}");
        }
    }

    /// A malformed declaration does not take the class with it, or its neighbours.
    #[test]
    fn a_fault_costs_only_what_it_is_about() {
        let (declared, faults) = verdict(
            "[{name: a, values: [x, 1]}, 7, {name: b, values: oops}, {name: c, values: [y]}]",
        );
        let names: Vec<&str> = declared.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
        assert_eq!(declared[0].1, ["x"]);
        assert!(declared[1].1.is_empty(), "declared, and its values unread");
        assert_eq!(faults.len(), 3, "{faults:?}");
    }

    fn names(q: &Qualifiers<'_>, author: &str, landing: &str) -> Vec<String> {
        q.covering("permits", Some(author), Some(landing))
            .into_keys()
            .map(String::from)
            .collect()
    }

    /// The `in` entry is on the class the link reaches; the author's own file says nothing.
    #[test]
    fn either_end_declares_and_direction_says_which_links() {
        let status = "[{name: status, values: [pending]}]";
        for (classes, what) in [
            ([class("agency", &permits("site", OUT, status))], "out"),
            ([class("agency", &permits("site", "", status))], "absent"),
            ([class("site", &permits("agency", IN, status))], "in"),
        ] {
            let q = Qualifiers::of(&classes);
            assert_eq!(names(&q, "agency", "site"), ["status"], "{what}");
            assert!(names(&q, "site", "agency").is_empty(), "{what} reversed");
            assert!(names(&q, "agency", "river").is_empty(), "{what} elsewhere");
            assert!(q.covering("visits", None, None).is_empty(), "{what}");
            assert!(q.reach("agency") && !q.reach("river"), "{what}");
        }
    }

    /// Different values at the two ends: one disagreement, and a link may hold either.
    #[test]
    fn two_ends_that_differ_disagree_once_and_allow_the_union() {
        let classes = [
            class(
                "agency",
                &permits("site", OUT, "[{name: status, values: [pending, issued]}]"),
            ),
            class(
                "site",
                &permits("agency", IN, "[{name: status, values: [pending, denied]}]"),
            ),
        ];
        let q = Qualifiers::of(&classes);
        let covering = q.covering("permits", Some("agency"), Some("site"));
        assert_eq!(
            covering["status"].values,
            BTreeSet::from(["pending", "issued", "denied"])
        );
        let found = q.disagreements();
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].ends[0].0, ".yidam/corpus/agency.ont.yml");
        assert_eq!(found[0].ends[1].0, ".yidam/corpus/site.ont.yml");
    }

    #[test]
    fn two_ends_agree_whatever_the_order_and_different_links_never_disagree() {
        let agency = |target: &str, values: &str| {
            permits(
                target,
                OUT,
                &format!("[{{name: status, values: {values}}}]"),
            )
        };
        let same = [
            class("agency", &agency("site", "[a, b]")),
            class(
                "site",
                &permits("agency", IN, "[{name: status, values: [b, a]}]"),
            ),
        ];
        assert!(Qualifiers::of(&same).disagreements().is_empty());
        let apart = [
            class("agency", &agency("site", "[a, b]")),
            class("board", &agency("site", "[c]")),
        ];
        assert!(Qualifiers::of(&apart).disagreements().is_empty());
        // An entry with no target covers every class, so it can meet one that names its own.
        let any = [class(
            "agency",
            "edges:\n  - relationship: permits\n    qualifiers: [{name: status, values: [a]}]\n  \
             - relationship: permits\n    target: site\n    \
             qualifiers: [{name: status, values: [b]}]\n",
        )];
        assert_eq!(Qualifiers::of(&any).disagreements().len(), 1);
    }

    /// Declared, with values nobody can read: the name is known and no value is judged.
    #[test]
    fn unreadable_values_are_marked_and_disagree_with_nothing() {
        let classes = [
            class("agency", &permits("site", OUT, "[{name: status}]")),
            class(
                "site",
                &permits("agency", IN, "[{name: status, values: [a]}]"),
            ),
        ];
        let q = Qualifiers::of(&classes);
        assert!(q.covering("permits", None, None)["status"].unreadable);
        assert!(q.disagreements().is_empty());
    }

    #[test]
    fn written_links_keep_the_keys_the_link_type_drops() {
        let rel = ".yidam/corpus/agency/a.yml";
        let n = Node::parse(
            rel.into(),
            rel,
            "class: agency\nlinks:\n  - target: ../site/s.yml\n    relationship: permits\n    \
             status: pending\n",
        );
        let links = written_links(&n);
        assert_eq!(links.len(), 1);
        assert_eq!(
            links[0].get("status").and_then(Value::as_str),
            Some("pending")
        );
    }
}
