use super::*;

/// How many twins a finding names before it counts the rest.
const NAMED: usize = 3;

/// Prose punctuation that separates words and tells no two labels apart.
const SEPARATORS: &[char] = &[
    ',', ';', ':', '!', '"', '(', ')', '[', ']', '{', '}', '/', '_', '\u{201C}', '\u{201D}',
];

/// A full stop, an apostrophe, or a single quote: `.`, `'`, `‘`, `’`. Dropped, and not read as
/// a space, because inside a name it joins: `U.A.W.` is `UAW` and `O'Brien` is `OBrien`. This is
/// the rule RFC-0076 §2 states for an alias, and a label and an alias are compared by this one
/// function. Around a word, as a quote or a closing stop, dropping and spacing give one answer.
const DROPPED: &[char] = &['.', '\'', '\u{2018}', '\u{2019}'];

/// A hyphen or dash: `-`, `‐`, `‑`, `–`, `—`. Not U+2212, which is only ever a minus sign.
const HYPHENS: &[char] = &['-', '\u{2010}', '\u{2011}', '\u{2013}', '\u{2014}'];

/// A label as [`label_shared`] compares it: lowercased, a full stop or apostrophe dropped, and
/// other prose punctuation and runs of whitespace read as one space.
///
/// **Keep by default, fold a short named set** (#1911). The obvious fold drops everything that
/// is not a letter or a digit, and measured over 11,372 instances in 19 corpora it invents four
/// pairs and finds none: two labels that differ only by `+` against `−`, and two that differ
/// only by a superscript. Those are opposite effects and different quantities, so a fold that
/// equates them reports the corpus's most careful distinctions as its duplicates. Every
/// character this function does not name is therefore kept:
///
/// - a letter or digit of any script, superscripts included;
/// - `+` and `−`, and a hyphen or dash that is not between two letters or digits, which is
///   where a sign sits;
/// - a `.` or `,` between two digits, so `1.5` is not `15`;
/// - every other symbol (`=`, `%`, `°`, `&`), and a `?`, so an open question (`? Label`) never
///   pairs with the node it asks about.
///
/// What is folded is what two people typing one name disagree about: case, the full stop after
/// `Inc` or inside an initialism, an apostrophe, a comma, straight against typographic quotes,
/// and a hyphen against a space inside a compound. A stop or apostrophe is dropped where the
/// rest become a space (see [`DROPPED`]), so `O'Brien` is `OBrien` and is not `O Brien`. No
/// Unicode normalisation is applied, so a composed and a decomposed accent are two labels; the
/// cost is a pair this check misses, never one it invents.
pub(crate) fn fold_label(label: &str) -> String {
    let chars: Vec<char> = label.to_lowercase().chars().collect();
    let around = |i: usize, is: fn(&char) -> bool| {
        i.checked_sub(1).and_then(|p| chars.get(p)).is_some_and(is)
            && chars.get(i + 1).is_some_and(is)
    };
    let mut out = String::with_capacity(label.len());
    for (i, &c) in chars.iter().enumerate() {
        let in_a_number = (c == '.' || c == ',') && around(i, |c| c.is_numeric());
        if DROPPED.contains(&c) && !in_a_number {
            continue;
        }
        let separates = if c.is_whitespace() {
            true
        } else if HYPHENS.contains(&c) {
            around(i, |c| c.is_alphanumeric())
        } else {
            SEPARATORS.contains(&c) && !in_a_number
        };
        if !separates {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// The paths in `twins`, backticked: the first [`NAMED`] of them, then a count of the rest.
fn named(twins: &[&str]) -> String {
    let shown = twins
        .iter()
        .take(NAMED)
        .map(|t| format!("`{t}`"))
        .collect::<Vec<_>>()
        .join(", ");
    match twins.len().saturating_sub(NAMED) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Whether instance `a` links instance `b`, or `b` links `a`.
fn instances_linked(edges: &Edges, a: usize, b: usize) -> bool {
    edges.instance_links(a).any(|(_, t)| t == b) || edges.instance_links(b).any(|(_, t)| t == a)
}

/// Whether either class declares an edge whose other end is the other class.
fn classes_linked(a: &Class, b: &Class) -> bool {
    a.edges.iter().any(|e| e.target == b.name) || b.edges.iter().any(|e| e.target == a.name)
}

pub const LABEL_SHARED: CheckSpec = CheckSpec {
    id: "label-shared",
    title: "Two instances of one class, or two classes, under one label",
    severity: Severity::Warn,
    rationale:
        "The label is what every index, export, and graph rendering shows, so two instances of \
         one class under one label are two rows a reader cannot tell apart, and may be one thing \
         written twice. Two classes under one label are the same question asked of the ontology. \
         Labels are compared after folding case and prose punctuation, and never signs, digits \
         or superscripts: `+0.02` and `−0.02` are two labels. Instances are compared within a \
         class only, and a class only with a class. A pair is quiet once either links the other, \
         or either class declares an edge to the other, because that is the corpus saying it \
         knows they are two. Otherwise say in the label what tells them apart, or merge them. \
         Warn, because every pair measured in 19 corpora is one measure sliced several ways \
         under one name: a label that says too little, and no duplicate.",
};

/// Two instances of one class, or two classes, whose labels are the same once case and prose
/// punctuation are folded (#1911).
///
/// **The exact level is the only one that finds anything.** Measured over 19 derived corpora:
/// 11,372 instances hold 95 that share a label with another of their class, all in one corpus
/// and all slices of one measure whose label omits the cut. Slug distance, description
/// similarity and class-blind comparison produce nothing but noise, and the embedding level
/// the issue also proposed is not `lint`'s to read. 238 classes hold no two under one label, so
/// the class arm fires on nothing measured: it is the same rule, kept because a class is a node
/// and the second `person.ont.yml` under another file name is the copy nobody means to make.
///
/// **A link is the exemption, and no field declares one.** The case the issue feared, a father
/// and son of one name, is in `allen-county-ohio` under two labels and with each linking the
/// other: authors who split a pair say so in the graph. So a node is reported only against the
/// twins it has no link with, in either direction, and two classes are quiet once either
/// declares an edge whose other end is the other. Two unrelated nodes of one name have a label
/// that says too little, and the fix is in the label.
///
/// **One finding per node, naming the others**, as `interval-overlap` reports its holders, so
/// the baseline's `(check, node)` identity holds and a group of six is six findings and not
/// fifteen pairs. The detail opens with the label in backticks, which is what lands the span on
/// the `label:` line.
///
/// A node with no label is `missing-label`'s, and a label that folds to nothing is not
/// compared. Warn, because the population is not empty: a corpus may already hold these.
pub fn label_shared(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    let mut violations = Vec::new();

    let mut instances: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        let folded = n.inst.label.as_deref().map(fold_label).unwrap_or_default();
        if !folded.is_empty() {
            instances.entry((class_of(n), folded)).or_default().push(i);
        }
    }
    for ((class, _), members) in &instances {
        for &a in members {
            let twins: Vec<&str> = members
                .iter()
                .filter(|&&b| b != a && !instances_linked(edges, a, b))
                .map(|&b| nodes[b].rel.as_str())
                .collect();
            if twins.is_empty() {
                continue;
            }
            violations.push(Violation::new(
                &nodes[a].rel,
                format!(
                    "`{}` is also the label of {} in `{class}`: say in the label what tells \
                     them apart, link them if they are related, or merge them",
                    nodes[a].inst.label.as_deref().unwrap_or_default().trim(),
                    named(&twins),
                ),
            ));
        }
    }

    let mut ontology: BTreeMap<String, Vec<&Class>> = BTreeMap::new();
    for c in classes {
        let folded = fold_label(&c.label);
        if !folded.is_empty() {
            ontology.entry(folded).or_default().push(c);
        }
    }
    for members in ontology.values() {
        for a in members {
            let twins: Vec<&str> = members
                .iter()
                .filter(|b| b.rel != a.rel && !classes_linked(a, b))
                .map(|b| b.rel.as_str())
                .collect();
            if twins.is_empty() {
                continue;
            }
            violations.push(Violation::new(
                &a.rel,
                format!(
                    "`{}` is also the label of {}: say in the label what tells the classes \
                     apart, declare an edge between them if they are related, or merge them",
                    a.label.trim(),
                    named(&twins),
                ),
            ));
        }
    }

    violations.sort_by(|a, b| a.node.cmp(&b.node));
    Check::new(&LABEL_SHARED, violations)
}

/// A class's declared properties, and its edges as `(relationship, target, direction)`.
type Shape = (BTreeSet<String>, BTreeSet<(String, String, String)>);

/// One property as a class declares it, nested fields included: its name and what it holds.
fn property_shape(p: &crate::corpus::ClassProperty) -> String {
    let fields = p
        .fields
        .iter()
        .map(property_shape)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(",");
    format!("{}:{}[{}]{{{fields}}}", p.name, p.r#type, p.items)
}

/// What a class declares its instances carry, with the prose taken out: each property's name
/// and type, and each edge's relationship, other end and direction. `None` for a class that
/// declares no properties.
///
/// A target naming the class itself is read as *self*, so a class copied with its self-edge
/// renamed along with it still has the shape it was copied from.
fn shape(c: &Class) -> Option<Shape> {
    if c.properties.is_empty() {
        return None;
    }
    let properties = c.properties.iter().map(property_shape).collect();
    let edges = c
        .edges
        .iter()
        .map(|e| {
            let target = if e.target == c.name {
                "<self>"
            } else {
                e.target.as_str()
            };
            (
                e.relationship.clone(),
                target.to_string(),
                e.direction.clone().unwrap_or_default(),
            )
        })
        .collect();
    Some((properties, edges))
}

pub const CLASS_SHAPE_SHARED: CheckSpec = CheckSpec {
    id: "class-shape-shared",
    title: "Two classes that declare the same properties and edges",
    severity: Severity::Warn,
    rationale:
        "A class is told from another by what its instances carry: the properties it types and \
         the edges it licenses. Two classes that declare the same of both are one contract under \
         two names, and nothing an instance holds says which class it belongs in. Names and \
         types are compared, and each edge's relationship, target and direction; descriptions \
         are not, because a copy is usually reworded. A class that declares no properties is \
         not compared. There is nothing to exempt: declaring the property or edge that differs \
         is what makes them two, and an edge from one to the other is such a difference. Warn, \
         because no pair exists among 238 classes in 19 corpora and the first one found may be \
         meant.",
};

/// Two classes whose declared properties and edges are the same (#1911).
///
/// **The class half of the near-copy question, asked of what a class is.** An instance's
/// identity is its label; a class's is its contract, and [`label_shared`] alone would miss the
/// copy that matters most — `person.ont.yml` duplicated as `individual.ont.yml`, relabelled
/// and reworded, with every property and edge intact. So this reads the contract and nothing
/// else: property names and types, edge relationships, targets and directions. Descriptions,
/// labels, policies and bounds are left out, because those are what a copy changes first.
///
/// **Exact, because the near levels measured as noise.** Over 238 classes and 1,508
/// same-corpus pairs: no two share a shape, no two share a property set, one pair overlaps at
/// 80% of its property names and is two different things, and the four pairs with names one
/// token apart are each a class and its specialisation. A threshold would report the
/// specialisations and find no copy.
///
/// **No exemption, because the fix is the declaration.** Two classes that are really two
/// differ in something an instance carries, and writing that property or edge is both the
/// repair and the record. An edge from one to the other is such a difference, so the related
/// pair [`label_shared`] exempts by its link is quiet here by the same act.
///
/// A class that declares no properties has no contract to compare — three of the 238 — and
/// reporting every pair of them would be a finding about an ontology being unfinished.
pub fn class_shape_shared(classes: &[Class]) -> Check {
    let mut by_shape: BTreeMap<Shape, Vec<&Class>> = BTreeMap::new();
    for c in classes {
        if let Some(s) = shape(c) {
            by_shape.entry(s).or_default().push(c);
        }
    }
    let mut violations = Vec::new();
    for members in by_shape.values().filter(|m| m.len() > 1) {
        for a in members {
            let twins: Vec<&str> = members
                .iter()
                .filter(|b| b.rel != a.rel)
                .map(|b| b.rel.as_str())
                .collect();
            violations.push(Violation::new(
                &a.rel,
                format!(
                    "declares the same properties and edges as {}, so nothing an instance \
                     carries tells them apart: merge them, or declare what differs",
                    named(&twins),
                ),
            ));
        }
    }
    violations.sort_by(|a, b| a.node.cmp(&b.node));
    Check::new(&CLASS_SHAPE_SHARED, violations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::lint::testkit::*;

    fn person(name: &str, label: &str, links: &[&str]) -> Node {
        labelled("person", name, label, links)
    }

    fn labelled(class: &str, name: &str, label: &str, links: &[&str]) -> Node {
        let links = match links {
            [] => String::new(),
            _ => format!(
                "links:\n{}",
                links
                    .iter()
                    .map(|t| format!("  - target: {t}\n    relationship: related-to\n"))
                    .collect::<String>()
            ),
        };
        node(
            &format!(".yidam/corpus/{class}/{name}.yml"),
            &format!("class: {class}\nlabel: \"{label}\"\n{links}"),
        )
    }

    fn shared(nodes: &[Node], classes: &[Class]) -> Check {
        label_shared(nodes, &edges_of(nodes), classes)
    }

    fn reported(c: &Check) -> Vec<&str> {
        c.violations.iter().map(|v| v.node.as_str()).collect()
    }

    const NAMED_THING: &str = "properties:\n  - name: born\n    type: date\n";

    // ── the fold ──────────────────────────────────────────────────────────────

    /// What two people typing one name disagree about is folded.
    #[test]
    fn case_and_prose_punctuation_fold() {
        assert_eq!(
            fold_label("Lima-Locomotive Works, Inc."),
            "lima locomotive works inc"
        );
        assert_eq!(
            fold_label("  lima   locomotive works inc "),
            "lima locomotive works inc"
        );
        assert_eq!(fold_label("O’Brien (elder)"), fold_label("o'brien elder"));
        assert_eq!(fold_label("1990–1995"), fold_label("1990-1995"));
    }

    /// RFC-0076 §2: a full stop or an apostrophe is dropped, so it joins what it sits between.
    /// Any other separator is a space, and a character that is not a separator is kept, so
    /// `AT&T` is neither `ATT` nor `AT T`.
    #[test]
    fn a_full_stop_and_an_apostrophe_join_what_they_sit_between() {
        assert_eq!(fold_label("U.A.W."), "uaw");
        assert_eq!(fold_label("U.A.W. Local 12"), fold_label("UAW local 12"));
        assert_eq!(fold_label("O'Brien"), fold_label("OBrien"));
        assert_eq!(fold_label("O’Brien"), fold_label("obrien"));
        assert_ne!(fold_label("O'Brien"), fold_label("O Brien"));
        assert_eq!(fold_label("the ‘old’ mill"), fold_label("The old mill."));
        assert_ne!(fold_label("AT&T"), fold_label("ATT"));
        assert_ne!(fold_label("AT&T"), fold_label("AT T"));
    }

    /// The two hazards measured in #1911: a crude fold equates a positive effect with a
    /// negative one, and a squared quantity with the quantity.
    #[test]
    fn a_sign_and_a_superscript_are_kept() {
        assert_ne!(fold_label("e = +0.02"), fold_label("e = −0.02"));
        assert_ne!(fold_label("e = -0.02"), fold_label("e = 0.02"));
        assert_ne!(fold_label("e = –0.02"), fold_label("e = 0.02"));
        assert_ne!(fold_label("Spearman ρ²"), fold_label("Spearman ρ"));
        assert_ne!(fold_label("R2"), fold_label("R"));
    }

    /// A separator between two digits is part of the number.
    #[test]
    fn a_decimal_point_and_a_thousands_comma_are_kept() {
        assert_ne!(fold_label("1.5 cfs"), fold_label("15 cfs"));
        assert_ne!(fold_label("1,000"), fold_label("1 000"));
        assert_eq!(fold_label("Rule 4."), fold_label("rule 4"));
    }

    /// An open question's `?` is kept, so it does not pair with the node it asks about.
    #[test]
    fn a_question_does_not_fold_onto_its_subject() {
        assert_ne!(fold_label("? Traversal"), fold_label("Traversal"));
        assert_eq!(fold_label("?  traversal"), fold_label("? Traversal"));
    }

    #[test]
    fn punctuation_alone_folds_to_nothing() {
        assert_eq!(fold_label(" ... "), "");
        assert_eq!(fold_label(""), "");
    }

    // ── label-shared: instances ───────────────────────────────────────────────

    /// The reported case: two instances of one class under one label. Each is reported, and
    /// each names the other, with the label first so the span lands on its line.
    #[test]
    fn two_instances_of_one_class_under_one_label_are_both_reported() {
        let nodes = [
            person("a", "Samuel A. Baxter", &[]),
            person("b", "samuel a baxter", &[]),
            person("c", "Someone Else", &[]),
        ];
        let c = shared(&nodes, &[]);
        assert_eq!(
            reported(&c),
            [".yidam/corpus/person/a.yml", ".yidam/corpus/person/b.yml"]
        );
        let a = &c.violations[0].detail;
        assert!(
            a.starts_with("`Samuel A. Baxter` is also the label of"),
            "{a}"
        );
        assert!(
            a.contains("`.yidam/corpus/person/b.yml` in `person`"),
            "{a}"
        );
        assert!(c.violations[1].detail.contains("person/a.yml"));
        assert_eq!(c.severity, Severity::Warn);
    }

    /// An organization and its site may share a name; only one class is ever compared.
    #[test]
    fn one_label_in_two_classes_is_not_reported() {
        let nodes = [
            labelled("organization", "lima", "Lima Locomotive Works", &[]),
            labelled("site", "lima", "Lima Locomotive Works", &[]),
        ];
        assert!(shared(&nodes, &[]).violations.is_empty());
    }

    /// The exemption: a father and son of one name are quiet once either links the other.
    #[test]
    fn a_pair_is_quiet_once_either_links_the_other() {
        for (from_a, from_b) in [(&["b.yml"][..], &[][..]), (&[][..], &["a.yml"][..])] {
            let nodes = [
                person("a", "Samuel Baxter", from_a),
                person("b", "Samuel Baxter", from_b),
            ];
            let c = shared(&nodes, &[]);
            assert!(c.violations.is_empty(), "{:?}", c.violations);
        }
    }

    /// A link exempts the pair it joins and nothing else: the third is still a twin of both.
    #[test]
    fn a_linked_pair_is_still_reported_against_an_unlinked_third() {
        let nodes = [
            person("a", "Samuel Baxter", &["b.yml"]),
            person("b", "Samuel Baxter", &[]),
            person("c", "Samuel Baxter", &[]),
        ];
        let c = shared(&nodes, &[]);
        assert_eq!(c.violations.len(), 3, "{:?}", c.violations);
        let a = &c.violations[0].detail;
        assert!(
            a.contains("person/c.yml") && !a.contains("person/b.yml"),
            "{a}"
        );
        let third = &c.violations[2].detail;
        assert!(third.contains("person/a.yml") && third.contains("person/b.yml"));
    }

    /// The measured case is a group, not a pair: one finding per node, the list capped.
    #[test]
    fn a_group_is_one_finding_per_node_and_names_three() {
        let nodes: Vec<Node> = ["a", "b", "c", "d", "e", "f"]
            .iter()
            .map(|n| labelled("measure", n, "Median flow", &[]))
            .collect();
        let c = shared(&nodes, &[]);
        assert_eq!(c.violations.len(), 6);
        let a = &c.violations[0].detail;
        assert!(a.contains("measure/d.yml` and 2 more in `measure`"), "{a}");
        assert!(!a.contains("measure/e.yml"), "{a}");
    }

    /// `? Traversal` and `Traversal` are a question and its subject, and a sign is a sign.
    #[test]
    fn labels_the_fold_keeps_apart_are_not_reported() {
        let nodes = [
            labelled("concept", "q", "? Traversal", &[]),
            labelled("concept", "t", "Traversal", &[]),
            labelled("measure", "up", "elasticity = +0.02", &[]),
            labelled("measure", "down", "elasticity = −0.02", &[]),
        ];
        assert!(shared(&nodes, &[]).violations.is_empty());
    }

    /// No label is `missing-label`'s finding, and an empty one is nothing to compare.
    #[test]
    fn missing_and_empty_labels_are_not_compared() {
        let nodes = [
            node(".yidam/corpus/person/a.yml", "class: person\n"),
            node(".yidam/corpus/person/b.yml", "class: person\n"),
            person("c", "", &[]),
            person("d", "...", &[]),
        ];
        assert!(shared(&nodes, &[]).violations.is_empty());
    }

    // ── label-shared: classes ─────────────────────────────────────────────────

    /// Two classes under one label are reported on each, naming the other class file.
    #[test]
    fn two_classes_under_one_label_are_both_reported() {
        let classes = [
            class_from("person", &format!("label: Person\n{NAMED_THING}")),
            class_from("individual", "label: person.\n"),
            class_from("office", "label: Office\n"),
        ];
        let c = shared(&[], &classes);
        assert_eq!(
            reported(&c),
            [
                ".yidam/corpus/individual.ont.yml",
                ".yidam/corpus/person.ont.yml"
            ]
        );
        let d = &c.violations[1].detail;
        assert!(d.starts_with("`Person` is also the label of"), "{d}");
        assert!(d.contains("`.yidam/corpus/individual.ont.yml`"), "{d}");
    }

    /// The class exemption: an edge whose other end is the twin, declared from either side.
    #[test]
    fn two_classes_are_quiet_once_either_declares_an_edge_to_the_other() {
        let edge = "edges:\n  - relationship: version-of\n    target: bill\n    direction: out\n";
        let classes = [
            class_from("bill", "label: Bill\n"),
            class_from("bill-version", &format!("label: Bill\n{edge}")),
        ];
        assert!(shared(&[], &classes).violations.is_empty());
    }

    /// A class and an instance are never compared, and a class with no label is not either.
    #[test]
    fn a_class_is_compared_only_with_a_class() {
        let nodes = [person("a", "Person", &[])];
        let classes = [
            class_from("person", "label: Person\n"),
            class_from("office", NAMED_THING),
            class_from("party", NAMED_THING),
        ];
        assert!(shared(&nodes, &classes).violations.is_empty());
    }

    // ── class-shape-shared ────────────────────────────────────────────────────

    const PERSON: &str = "properties:\n  - name: born\n    type: date\n  - name: died\n    \
                          type: date\nedges:\n  - relationship: member-of\n    target: \
                          organization\n    direction: out\n";

    /// The copy the label check misses: relabelled and reworded, every declaration intact.
    #[test]
    fn two_classes_declaring_the_same_properties_and_edges_are_reported() {
        let reworded = "description: A human being.\nproperties:\n  - name: died\n    type: \
                        date\n    description: When they died.\n  - name: born\n    type: \
                        date\nedges:\n  - relationship: member-of\n    target: organization\n    \
                        direction: out\n";
        let classes = [
            class_from("person", &format!("label: Person\n{PERSON}")),
            class_from("individual", &format!("label: Individual\n{reworded}")),
            class_from(
                "organization",
                "properties:\n  - name: founded\n    type: date\n",
            ),
        ];
        let c = class_shape_shared(&classes);
        assert_eq!(
            reported(&c),
            [
                ".yidam/corpus/individual.ont.yml",
                ".yidam/corpus/person.ont.yml"
            ]
        );
        assert!(c.violations[0]
            .detail
            .contains("as `.yidam/corpus/person.ont.yml`"));
        assert_eq!(c.severity, Severity::Warn);
        assert!(shared(&[], &classes).violations.is_empty());
    }

    /// Declaring what differs is the fix: a property, a type, an edge, or its direction.
    #[test]
    fn any_declared_difference_makes_two_classes() {
        let differing = [
            format!("{PERSON}  - relationship: parent-of\n    target: person\n"),
            PERSON.replace("name: died\n    type: date", "name: died\n    type: string"),
            PERSON.replace("name: died", "name: dissolved"),
            PERSON.replace("direction: out", "direction: in"),
            PERSON.replace("target: organization", "target: person"),
        ];
        for other in differing {
            let classes = [
                class_from("person", PERSON),
                class_from("individual", &other),
            ];
            let c = class_shape_shared(&classes);
            assert!(c.violations.is_empty(), "{other}: {:?}", c.violations);
        }
    }

    /// A class copied with its self-edge renamed along with it is still the same shape.
    #[test]
    fn a_self_edge_renamed_with_the_copy_is_the_same_shape() {
        let own = |name: &str| {
            format!("{PERSON}  - relationship: parent-of\n    target: {name}\n    direction: out\n")
        };
        let classes = [
            class_from("person", &own("person")),
            class_from("individual", &own("individual")),
        ];
        assert_eq!(class_shape_shared(&classes).violations.len(), 2);
    }

    /// A class that declares no properties has no contract to compare.
    #[test]
    fn classes_declaring_no_properties_are_not_compared() {
        let edge = "edges:\n  - relationship: cites\n    target: source\n    direction: out\n";
        let classes = [
            class_from("note", edge),
            class_from("memo", edge),
            class_from("stub", "label: Stub\n"),
            class_from("draft", "properties: []\n"),
        ];
        assert!(class_shape_shared(&classes).violations.is_empty());
    }

    /// Three of one shape is one finding per class, each naming the other two.
    #[test]
    fn a_group_of_one_shape_names_every_other_member() {
        let classes = [
            class_from("a", NAMED_THING),
            class_from("b", NAMED_THING),
            class_from("c", NAMED_THING),
        ];
        let c = class_shape_shared(&classes);
        assert_eq!(c.violations.len(), 3);
        let a = &c.violations[0].detail;
        assert!(a.contains("b.ont.yml") && a.contains("c.ont.yml"), "{a}");
    }
}
