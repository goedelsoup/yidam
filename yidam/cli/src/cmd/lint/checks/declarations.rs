use super::*;
use crate::corpus::{alias_findings, fold_label, Aggregate, Cardinality, GroupFault, KeptAlias};

// ── what a class declares for the warehouse: metrics and edge bounds ─────────

pub const METRIC_DECLARATION_INVALID: CheckSpec = CheckSpec {
    id: "metric-declaration-invalid",
    title: "Class declares a metric that cannot be computed",
    severity: Severity::Error,
    rationale: "A `metrics:` entry names a `count` of the class's instances, or the `sum`, \
         `avg`, `min` or `max` of one `number` property, optionally split `by` one `string` \
         property. An entry with no name, an aggregate outside the five, an `over` or `by` \
         naming no property of the right type, or a name a property or another metric already \
         has, is a figure nobody can compute or tell apart. Each entry is judged alone, and a \
         reported entry is not exported; the rest of the class is unaffected (RFC-0071).",
};

/// One finding per fault of each `metrics:` entry that fails RFC-0071 §3.
///
/// Reported on the class file, as [`list_declaration_invalid`] reports a declaration. The
/// judgement is [`Class::metric_verdicts`]'s, which every later reader of a metric shares.
pub fn metric_declaration_invalid(classes: &[Class]) -> Check {
    let violations = classes
        .iter()
        .flat_map(|c| {
            c.metric_verdicts().into_iter().flat_map(move |v| {
                let label = v.label();
                v.judgement
                    .err()
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |fault| Violation::new(&c.rel, format!("{label} {fault}")))
            })
        })
        .collect();
    Check::new(&METRIC_DECLARATION_INVALID, violations)
}

// ── the other names a node or a class goes by ───────────────────────────────

pub const ALIAS_DECLARATION_INVALID: CheckSpec = CheckSpec {
    id: "alias-declaration-invalid",
    title: "Node or class declares an alias that cannot be read or adds no name",
    // Warn is the instance's level. A finding on a class is raised to Error per violation,
    // because a class's declaration governs every instance (RFC-0076 §4).
    severity: Severity::Warn,
    rationale: "`aliases:` lists the other names a node or a class goes by, each a string or a \
         `{name, kind}` with `kind` `former` or `abbreviation`. An entry that is not one of \
         those, an empty name or punctuation alone, or a name equal to the label or to an earlier \
         entry once case and prose punctuation fold as labels do, adds no name anything can \
         find it by. A class's \
         `alias_properties:` names `string` or list-of-`string` properties it declares, and \
         not `retrievable:` ones. An instance's finding is a warning; a class's is an error, \
         because every instance reads it (RFC-0076).",
};

/// One finding per alias entry that cannot be read or adds no name, on instances and on
/// classes, and one per `alias_properties:` entry that names no property of names.
///
/// An instance is read against its class's [`Class::alias_sources`], so a property the class
/// names wrongly is reported once, on the class, and read from no instance. A class's own
/// `aliases:` stand beside its label and its name; its findings are raised to Error.
pub fn alias_declaration_invalid(nodes: &[Node], classes: &[Class]) -> Check {
    let by_name = classes_by_name(classes);
    let mut violations = Vec::new();
    for n in nodes {
        let class = by_name.get(class_of(n).as_str()).copied();
        for (place, name, finding) in alias_findings(n.alias_entries(class), &n.alias_beside()) {
            violations.push(Violation::new(&n.rel, entry_detail(&place, name, &finding)));
        }
    }
    for c in classes {
        for (place, name, finding) in alias_findings(c.own_alias_verdicts(), &c.alias_beside()) {
            violations.push(
                Violation::new(&c.rel, entry_detail(&place, name, &finding)).at(Severity::Error),
            );
        }
        for v in c.alias_property_verdicts() {
            let Err(fault) = v.judgement else { continue };
            let place = match v.index {
                Some(i) => format!("alias_properties[{i}]"),
                None => "alias_properties".to_string(),
            };
            violations
                .push(Violation::new(&c.rel, format!("`{place}` {fault}")).at(Severity::Error));
        }
    }
    Check::new(&ALIAS_DECLARATION_INVALID, violations)
}

fn entry_detail(place: &str, name: Option<String>, finding: &impl std::fmt::Display) -> String {
    match name {
        Some(name) => format!("`{place}` `{name}` {finding}"),
        None => format!("`{place}` {finding}"),
    }
}

pub const ALIAS_COLLIDES: CheckSpec = CheckSpec {
    id: "alias-collides",
    title: "Alias that is already another node's or another class's name",
    // Warn is the instance's level. A finding on a class is raised to Error per violation,
    // because a class alias two classes claim makes a class argument ambiguous (RFC-0076 §4).
    severity: Severity::Warn,
    rationale: "An alias is a name its node or class is found by. An instance's alias equal to \
         the label, an alias or the slug of another instance of its class, once case and prose \
         punctuation fold as labels do, finds two nodes, and a search by it cannot say which \
         was meant. A class's alias equal to the name, the label or an alias of another class \
         makes a class argument ambiguous. Instances are compared within their class, classes \
         with classes, and never one with the other, so `Mercury` the planet and the element \
         are two names. An entry `alias-declaration-invalid` reports is not compared. An \
         instance's finding is a warning, because two people can share a name; a class's is \
         an error, because no two classes are meant to (RFC-0076).",
};

/// How another node or class holds a name an alias collides with. Ordered by which a finding
/// names when one holds it more than one way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Held {
    Name,
    Label,
    Alias,
    Slug,
}

impl Held {
    fn what(self) -> &'static str {
        match self {
            Self::Name => "the name",
            Self::Label => "the label",
            Self::Alias => "an alias",
            Self::Slug => "the slug",
        }
    }
}

/// Every folded name in one scope, with who holds it and how: an index into the nodes or the
/// classes compared.
type HeldNames = HashMap<String, Vec<(usize, Held)>>;

/// How many others a finding names before it counts the rest.
const ALIAS_OTHERS_NAMED: usize = 3;

/// Each other once, by the first way [`Held`] orders that it holds the name, sorted by who.
fn alias_others<'a>(found: impl Iterator<Item = (&'a str, Held)>) -> Vec<(&'a str, Held)> {
    let mut best: BTreeMap<&str, Held> = BTreeMap::new();
    for (who, held) in found {
        best.entry(who)
            .and_modify(|b| *b = (*b).min(held))
            .or_insert(held);
    }
    best.into_iter().collect()
}

/// `the label of `a`, an alias of `b``, naming the first [`ALIAS_OTHERS_NAMED`] and counting
/// the rest. `kind` goes before each name: `class ` on the class side.
fn alias_others_named(others: &[(&str, Held)], kind: &str) -> String {
    let shown = others
        .iter()
        .take(ALIAS_OTHERS_NAMED)
        .map(|(who, held)| format!("{} of {kind}`{who}`", held.what()))
        .collect::<Vec<_>>()
        .join(", ");
    match others.len().saturating_sub(ALIAS_OTHERS_NAMED) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// An alias that is already another node's name within its class, or another class's name
/// (RFC-0076 §4).
///
/// **Two scopes that never cross.** An instance's alias is compared with the label, the aliases
/// and the slug of every other instance of its class; a class's alias with the name, the label
/// and the aliases of every other class. A node search and a class argument are two lookups,
/// and neither reads the other's names, so an instance alias equal to a class name is nothing.
/// Nor is an alias equal to a node of another class: `Mercury` is a planet and an element.
///
/// **Compared by [`fold_label`]**, the fold `alias-declaration-invalid` uses, so the two agree
/// on what one name is. A slug is folded as written: a hyphen between
/// two letters or digits is a space, so `united-auto-workers` is `United Auto Workers`.
///
/// **Only the entries [`alias_declaration_invalid`] lets through are compared**
/// ([`Node::kept_aliases`]), so one mistake is one finding: an alias that repeats the node's
/// own label is that check's, and is not also reported here against a twin that shares the
/// label (that pair is for `label-shared`, #2081).
///
/// **One finding per alias entry, on the file that declares it, naming the others**, as
/// `label-shared` (#2081) reports each node of a pair. So two nodes that both declare `UAW` are two
/// findings, one on each, and the baseline's `(check, node)` identity holds on both sides; an
/// alias equal to a label that another node holds and declares no alias for is one finding.
/// Built from one folded-name map per class, so a class of thousands is not a pairwise scan.
pub fn alias_collides(nodes: &[Node], classes: &[Class]) -> Check {
    let by_name = classes_by_name(classes);
    let mut violations = Vec::new();

    let of: Vec<String> = nodes.iter().map(class_of).collect();
    let kept: Vec<Vec<KeptAlias>> = nodes
        .iter()
        .zip(&of)
        .map(|(n, c)| n.kept_aliases(by_name.get(c.as_str()).copied()))
        .collect();
    let mut instances: HashMap<&str, HeldNames> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if of[i].is_empty() {
            continue;
        }
        let names = instances.entry(of[i].as_str()).or_default();
        let label = n.inst.label.as_deref().map(fold_label);
        let aliases = kept[i].iter().map(|a| (a.folded.clone(), Held::Alias));
        let held = label
            .map(|l| (l, Held::Label))
            .into_iter()
            .chain(aliases)
            .chain([(fold_label(stem_of(&n.rel)), Held::Slug)]);
        for (folded, h) in held.filter(|(f, _)| !f.is_empty()) {
            names.entry(folded).or_default().push((i, h));
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        let class = of[i].as_str();
        let Some(names) = instances.get(class) else {
            continue;
        };
        for a in &kept[i] {
            let Some(held) = names.get(&a.folded) else {
                continue;
            };
            let others = alias_others(
                held.iter()
                    .filter(|(j, _)| *j != i)
                    .map(|&(j, h)| (nodes[j].rel.as_str(), h)),
            );
            if others.is_empty() {
                continue;
            }
            violations.push(Violation::new(
                &n.rel,
                format!(
                    "`{}` `{}` is also {} in `{class}` once case and punctuation fold, so a \
                     search by it cannot say which node is meant",
                    a.place,
                    a.name,
                    alias_others_named(&others, ""),
                ),
            ));
        }
    }

    let own: Vec<Vec<KeptAlias>> = classes.iter().map(Class::kept_aliases).collect();
    let mut ontology: HeldNames = HashMap::new();
    for (i, c) in classes.iter().enumerate() {
        let aliases = own[i].iter().map(|a| (a.folded.clone(), Held::Alias));
        let held = [
            (fold_label(&c.name), Held::Name),
            (fold_label(&c.label), Held::Label),
        ]
        .into_iter()
        .chain(aliases);
        for (folded, h) in held.filter(|(f, _)| !f.is_empty()) {
            ontology.entry(folded).or_default().push((i, h));
        }
    }
    for (i, c) in classes.iter().enumerate() {
        for a in &own[i] {
            let Some(held) = ontology.get(&a.folded) else {
                continue;
            };
            // Another class is another name: a second file declaring this class is not one.
            let others = alias_others(
                held.iter()
                    .filter(|(j, _)| classes[*j].name != c.name)
                    .map(|&(j, h)| (classes[j].name.as_str(), h)),
            );
            if others.is_empty() {
                continue;
            }
            violations.push(
                Violation::new(
                    &c.rel,
                    format!(
                        "`{}` `{}` is also {} once case and punctuation fold, so a class \
                         argument `{}` cannot say which class is meant",
                        a.place,
                        a.name,
                        alias_others_named(&others, "class "),
                        a.name,
                    ),
                )
                .at(Severity::Error),
            );
        }
    }

    violations.sort_by(|a, b| a.node.cmp(&b.node));
    Check::new(&ALIAS_COLLIDES, violations)
}

/// The units a sum cannot add. Closed and short on purpose (RFC-0071 §3).
const RATIO_UNITS: &[&str] = &["percent", "%", "ratio"];

pub const METRIC_SUMS_A_RATIO: CheckSpec = CheckSpec {
    id: "metric-sums-a-ratio",
    title: "Class declares a sum over a percentage or a ratio",
    severity: Severity::Warn,
    rationale: "A sum of percentages or ratios is almost always a number with no meaning: two \
         regions at 40% are not at 80%. A `sum` metric whose `over` property declares `unit: \
         percent`, `%` or `ratio` is reported; `avg`, `min` and `max` over one are not. A \
         warning, not an error, because a closed list of units can be wrong both ways: it \
         cannot see a ratio declared with no unit, and the metric it reports is still valid \
         and still exported (RFC-0071).",
};

/// A valid `sum` whose `over` property's unit, trimmed and ASCII case-folded, is one of
/// [`RATIO_UNITS`].
///
/// Valid metrics only: an invalid one is already an error, and naming it twice would report
/// one mistake twice.
pub fn metric_sums_a_ratio(classes: &[Class]) -> Check {
    let violations = classes
        .iter()
        .flat_map(|c| {
            c.valid_metrics().into_iter().filter_map(move |m| {
                let over = m
                    .over
                    .as_deref()
                    .filter(|_| m.aggregate == Aggregate::Sum)?;
                let unit = &c.properties.iter().find(|p| p.name == over)?.unit;
                let folded = unit.trim().to_ascii_lowercase();
                RATIO_UNITS.contains(&folded.as_str()).then(|| {
                    Violation::new(
                        &c.rel,
                        format!(
                            "metric `{}` sums `{over}`, whose unit is `{unit}` — a sum of \
                             ratios has no meaning; use `avg`, `min` or `max`, or sum the \
                             counts the ratio is made of",
                            m.name
                        ),
                    )
                })
            })
        })
        .collect();
    Check::new(&METRIC_SUMS_A_RATIO, violations)
}

pub const EDGE_CARDINALITY_INVALID: CheckSpec = CheckSpec {
    id: "edge-cardinality-invalid",
    title: "Class declares an edge bound that cannot be read",
    severity: Severity::Error,
    rationale: "An edge's `cardinality:` is one of `one`, `zero-or-one`, `one-or-more` or \
         `many`, and bounds a group: every entry of one relationship in one direction, \
         whatever its target. A value outside the four, two entries of a group declaring \
         different values, or one declaring a value where another declares none, leaves \
         nothing saying which bound the class meant. Such a group is not checked on instances \
         and not exported with a bound. A declaration with no direction counts as `out` \
         (RFC-0072).",
};

/// One finding per fault of each edge group [`Class::edge_groups`] finds unbounded.
pub fn edge_cardinality_invalid(classes: &[Class]) -> Check {
    let four = Cardinality::ALL.map(Cardinality::as_str).join("`, `");
    let pairs = |declared: &[(String, Cardinality)]| {
        declared
            .iter()
            .map(|(target, c)| format!("`{}` to `{target}`", c.as_str()))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let violations = classes
        .iter()
        .flat_map(|c| {
            c.edge_groups().into_iter().flat_map(|g| {
                let group = format!("`{}` ({})", g.relationship, g.direction.as_str());
                g.judgement
                    .err()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|fault| {
                        let detail = match fault {
                            GroupFault::NotAString { target, written } => format!(
                                "{group} to `{target}` declares `cardinality: {written}`, which \
                                 is not a string — write one of `{four}`"
                            ),
                            GroupFault::Unknown { target, written } => format!(
                                "{group} to `{target}` declares `cardinality: {written}`, which \
                                 is not one of `{four}`"
                            ),
                            GroupFault::Disagree(declared) => format!(
                                "{group} declares different bounds: {} — the bound is on the \
                                 relationship and direction, so declare one value on every entry",
                                pairs(&declared)
                            ),
                            GroupFault::PartlyDeclared {
                                declared,
                                undeclared,
                            } => format!(
                                "{group} declares {} and no bound to {} — declare it on every \
                                 entry of the group, or on none",
                                pairs(&declared),
                                undeclared
                                    .iter()
                                    .map(|t| format!("`{t}`"))
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                        };
                        Violation::new(&c.rel, detail)
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    Check::new(&EDGE_CARDINALITY_INVALID, violations)
}

pub const EDGE_QUALIFIER_INVALID: CheckSpec = CheckSpec {
    id: "edge-qualifier-invalid",
    title: "Class declares an edge qualifier that cannot be read",
    severity: Severity::Error,
    rationale: "An edge's `qualifiers:` is a list of `{name, values}`, and each names one key a \
         link of that relationship may carry and the closed set of strings it may hold. A name \
         is missing, declared twice, taken by a key every link has, or not one `query` can \
         write; or the values are missing, empty, repeated or not strings. `name` and `values` \
         are the only keys, so one such as `required` is reported rather than ignored. Either \
         end of a relationship may declare its qualifiers, and two declarations that cover the \
         same links must list the same values: until they do, a link may hold a value from \
         either (RFC-0097).",
};

/// One finding per fault of each entry's `qualifiers:`, and one per pair of declarations that
/// cover the same links with different values, on the first of the two class files.
pub fn edge_qualifier_invalid(classes: &[Class]) -> Check {
    let mut violations = Vec::new();
    for c in classes {
        for e in &c.edges {
            let (declared, mut faults) = e.qualifier_verdict();
            faults.extend(
                declared
                    .iter()
                    .filter(|q| !crate::cmd::query::lang::ident_ok(q.name))
                    .map(|q| {
                        format!(
                            "qualifier `{}` is not a name `query` can write: use letters, \
                             digits, `-` and `_`, starting with a letter or `_`",
                            q.name
                        )
                    }),
            );
            violations.extend(faults.into_iter().map(|fault| {
                Violation::new(
                    &c.rel,
                    format!("`{}` to `{}`: {fault}", e.relationship, e.target),
                )
            }));
        }
    }
    let listed = |values: &[&str]| {
        values
            .iter()
            .map(|v| format!("`{v}`"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for d in Qualifiers::of(classes).disagreements() {
        let [(first, a), (second, b)] = &d.ends;
        violations.push(Violation::new(
            *first,
            format!(
                "`{}` declares qualifier `{}` twice for the same links with different values: {} \
                 here, and {} in `{second}` — list the same values in both, or declare it once",
                d.relationship,
                d.name,
                listed(a),
                listed(b),
            ),
        ));
    }
    Check::new(&EDGE_QUALIFIER_INVALID, violations)
}

pub const EDGE_TARGET_NOT_A_STRING: CheckSpec = CheckSpec {
    id: "edge-target-not-a-string",
    title: "Class declares an edge whose target is not a string",
    severity: Severity::Error,
    rationale: "An edge's `target:` names a class, and a class is named by a string. A \
         number, a boolean, a list or a mapping names none, and the readers of the file do \
         not agree on what it means instead: this gate holds links to a class spelled as the \
         value is written, which no class is, while the SDKs and `licensed_edges` hold the \
         target as empty, which licenses a link to any class. Quote the value if a class \
         really has that name. An absent target is not reported.",
};

/// One finding per `edges:` entry whose `target` is written and is not a YAML string.
///
/// Not read from [`crate::corpus::ClassEdge::target`], a `String` that `42` and `"42"` both
/// reach: the reader keeps the scalar as written and cannot say afterwards which it was. The
/// class's one parse kept the answer, as [`Class::targets_not_strings`]. A class that was not
/// read that way has its text parsed here, as every class once was (#2743). A file that does
/// not parse is `malformed-yaml`'s finding.
pub fn edge_target_not_a_string(classes: &[Class]) -> Check {
    use yidam_core::yaml::Value;
    let violations = classes
        .iter()
        .filter(|c| c.malformed.is_none())
        .flat_map(|c| {
            let found = match &c.targets_not_strings {
                Some(found) => found.clone(),
                None => {
                    let doc: Value = yidam_core::yaml::from_str(&c.text).unwrap_or_default();
                    crate::corpus::targets_not_strings(&doc)
                }
            };
            found.into_iter().map(move |(relationship, target)| {
                let kind = match target {
                    Value::Bool(_) => "a boolean",
                    Value::Number(_) => "a number",
                    Value::Sequence(_) => "a list",
                    _ => "a mapping",
                };
                let written = yidam_core::yaml::to_string(&target)
                    .map(|s| s.trim_end().replace('\n', " "))
                    .unwrap_or_default();
                Violation::new(
                    &c.rel,
                    format!(
                        "`{relationship}` declares `target: {written}`, which is {kind} and \
                         names no class — write the class's name, in quotes if it is spelled \
                         like one"
                    ),
                )
            })
        })
        .collect();
    Check::new(&EDGE_TARGET_NOT_A_STRING, violations)
}

pub const EDGE_TARGET_UNKNOWN_CLASS: CheckSpec = CheckSpec {
    id: "edge-target-unknown-class",
    title: "Class declares an edge to a class nothing declares",
    severity: Severity::Error,
    rationale: "An edge's `target:` names the class at the other end, and a class is a \
         `<class>.ont.yml` of this corpus. A name with no such file is a typo, or what a rename \
         left behind, and no link can satisfy the entry: a link that should is reported as \
         landing on the wrong class, at the node and not at the line that is wrong. Until an \
         instance links by the edge, nothing else says anything. Write the class's name, add the \
         class, or remove the entry. An absent target names no class and is not reported, and \
         nor is an entry with a `package:`, whose class is in a dependency (RFC-0100).",
};

/// One finding per relationship and target an `edges:` entry declares to no class of `defined`
/// (#3165). Two entries that differ only in `direction:` are one fault, and one finding.
///
/// **A class of an installed dependency is not known here.** No reader of `target:` looks past
/// this corpus: `edge-target-class` compares it with the class of a node the walk found, and a
/// link into a dependency leaves the corpus. RFC-0100 §2.2 names one with `package:`, and an
/// entry that carries the key is passed over.
///
/// The entries are read from the class's text, and only where [`Class::edges`] holds a target
/// that is not known. The typed edge holds neither the `package:` key nor whether the target was
/// written as a string, which is `edge-target-not-a-string`'s finding.
pub fn edge_target_unknown_class(classes: &[Class], defined: &HashSet<String>) -> Check {
    use yidam_core::yaml::Value;
    let unknown = |target: &str| !target.is_empty() && !defined.contains(target);
    let mut violations = Vec::new();
    for c in classes {
        if c.malformed.is_some() || !c.edges.iter().any(|e| unknown(&e.target)) {
            continue;
        }
        let doc: Value = yidam_core::yaml::from_str(&c.text).unwrap_or_default();
        let Some(Value::Sequence(entries)) = doc.get("edges") else {
            continue;
        };
        let mut said = HashSet::new();
        for entry in entries {
            let text = |key: &str| entry.get(key).and_then(Value::as_str);
            let Some(target) = text("target").filter(|t| unknown(t)) else {
                continue;
            };
            let relationship = text("relationship").unwrap_or_default();
            let seam = entry.get("package").is_some_and(|p| !p.is_null());
            if seam || !said.insert((relationship, target)) {
                continue;
            }
            violations.push(Violation::new(
                &c.rel,
                format!(
                    "`{target}` is the target of `{relationship}`, and there is no \
                     `{target}.ont.yml` — write the name of a class this corpus declares, or add \
                     the class"
                ),
            ));
        }
    }
    Check::new(&EDGE_TARGET_UNKNOWN_CLASS, violations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ont(yaml: &str) -> Vec<Class> {
        vec![Class::parse(".yidam/corpus/case_report.ont.yml", yaml)]
    }

    const PROPERTIES: &str = "properties:\n  \
        - name: cases\n    type: number\n    unit: cases\n  \
        - name: positivity\n    type: number\n    unit: \" Percent \"\n  \
        - name: share\n    type: number\n    unit: ratio\n  \
        - name: pct\n    type: number\n    unit: \"%\"\n  \
        - name: region\n    type: string\n  \
        - name: reported\n    type: date\n";

    fn metrics(entries: &str) -> Vec<String> {
        let check = metric_declaration_invalid(&ont(&format!("{PROPERTIES}metrics:\n{entries}")));
        check.violations.iter().map(|v| v.detail.clone()).collect()
    }

    fn one(entries: &str) -> String {
        let found = metrics(entries);
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].clone()
    }

    #[test]
    fn a_valid_declaration_passes_every_check() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  \
             - name: total_cases\n    aggregate: sum\n    over: cases\n    by: region\n  \
             - name: reports\n    aggregate: count\n  \
             - name: peak_positivity\n    aggregate: max\n    over: positivity\n\
             edges:\n  \
             - relationship: reported-in\n    target: region\n    direction: out\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: country\n    cardinality: one\n  \
             - relationship: cites\n    target: source\n    direction: out\n"
        );
        let classes = ont(&yaml);
        assert!(metric_declaration_invalid(&classes).violations.is_empty());
        assert!(metric_sums_a_ratio(&classes).violations.is_empty());
        assert!(edge_cardinality_invalid(&classes).violations.is_empty());
    }

    #[test]
    fn each_metric_fault_has_its_own_message() {
        let cases: &[(&str, &str)] = &[
            ("  - reports\n", "metrics[0] is not a mapping"),
            ("  - aggregate: count\n", "metrics[0] has no `name`"),
            (
                "  - name: \" \"\n    aggregate: count\n",
                "metrics[0] has no `name`",
            ),
            (
                "  - name: [a]\n    aggregate: count\n",
                "metrics[0] has a `name` that is not a string",
            ),
            (
                "  - name: cases\n    aggregate: count\n",
                "metric `cases` has the name of a property",
            ),
            ("  - name: m\n", "metric `m` has no `aggregate`"),
            (
                "  - name: m\n    aggregate: {x: 1}\n",
                "metric `m` has an `aggregate` that is not a string",
            ),
            (
                "  - name: m\n    aggregate: median\n",
                "metric `m` has `aggregate: median`, which is not one of",
            ),
            (
                "  - name: m\n    aggregate: avg\n",
                "metric `m` is a `avg` with no `over`",
            ),
            (
                "  - name: m\n    aggregate: count\n    over: cases\n",
                "metric `m` is a `count` with an `over`",
            ),
            (
                "  - name: m\n    aggregate: sum\n    over: deaths\n",
                "metric `m` has `over: deaths`, which names no property",
            ),
            (
                "  - name: m\n    aggregate: sum\n    over: reported\n",
                "metric `m` has `over: reported`, whose type is `date`, not `number`",
            ),
            (
                "  - name: m\n    aggregate: count\n    by: county\n",
                "metric `m` has `by: county`, which names no property",
            ),
            (
                "  - name: m\n    aggregate: count\n    by: reported\n",
                "metric `m` has `by: reported`, whose type is `date`, not `string`",
            ),
        ];
        for (entry, expected) in cases {
            let found = one(entry);
            assert!(found.starts_with(expected), "{entry}: {found}");
        }
    }

    #[test]
    fn a_repeated_name_is_reported_once_on_the_later_entry() {
        let found = metrics(
            "  - name: reports\n    aggregate: count\n  - name: reports\n    aggregate: count\n",
        );
        assert_eq!(
            found,
            vec!["metric `reports` repeats the name of an earlier metric"]
        );
    }

    #[test]
    fn by_equal_to_over_is_its_own_reason() {
        let found = metrics("  - name: m\n    aggregate: sum\n    over: cases\n    by: cases\n");
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(
            found[1],
            "metric `m` has the same property as its `by` and its `over`"
        );
    }

    #[test]
    fn a_sum_over_each_ratio_unit_is_warned_and_folded() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  \
             - name: a\n    aggregate: sum\n    over: positivity\n  \
             - name: b\n    aggregate: sum\n    over: share\n  \
             - name: c\n    aggregate: sum\n    over: pct\n"
        );
        let check = metric_sums_a_ratio(&ont(&yaml));
        assert_eq!(check.severity, Severity::Warn);
        let found: Vec<_> = check.violations.iter().map(|v| v.detail.clone()).collect();
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found[0].starts_with("metric `a` sums `positivity`, whose unit is ` Percent `"));
    }

    #[test]
    fn a_sum_over_a_count_and_an_avg_over_a_ratio_are_not_warned() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  \
             - name: a\n    aggregate: sum\n    over: cases\n  \
             - name: b\n    aggregate: avg\n    over: positivity\n  \
             - name: c\n    aggregate: max\n    over: share\n"
        );
        assert!(metric_sums_a_ratio(&ont(&yaml)).violations.is_empty());
    }

    #[test]
    fn an_invalid_sum_over_a_ratio_is_not_warned_as_well() {
        let yaml = format!(
            "{PROPERTIES}metrics:\n  - name: positivity\n    aggregate: sum\n    over: share\n"
        );
        let classes = ont(&yaml);
        assert_eq!(metric_declaration_invalid(&classes).violations.len(), 1);
        assert!(metric_sums_a_ratio(&classes).violations.is_empty());
    }

    fn bounds(edges: &str) -> Vec<String> {
        edge_cardinality_invalid(&ont(&format!("edges:\n{edges}")))
            .violations
            .iter()
            .map(|v| v.detail.clone())
            .collect()
    }

    #[test]
    fn a_bound_outside_the_four_is_reported() {
        assert_eq!(
            bounds("  - relationship: cites\n    target: source\n    cardinality: single\n"),
            vec![
                "`cites` (out) to `source` declares `cardinality: single`, which is not one of \
                 `one`, `zero-or-one`, `one-or-more`, `many`"
            ]
        );
    }

    #[test]
    fn a_bound_that_is_not_a_string_is_reported() {
        let found = bounds("  - relationship: cites\n    target: source\n    cardinality: 1\n");
        assert_eq!(found.len(), 1);
        assert!(
            found[0].contains("`cardinality: 1`, which is not a string"),
            "{found:?}"
        );
    }

    #[test]
    fn two_bounds_in_one_group_are_reported() {
        let found = bounds(
            "  - relationship: reported-in\n    target: region\n    direction: out\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: country\n    cardinality: many\n",
        );
        assert_eq!(
            found,
            vec![
                "`reported-in` (out) declares different bounds: `one` to `region`, `many` to \
                 `country` — the bound is on the relationship and direction, so declare one \
                 value on every entry"
            ]
        );
    }

    #[test]
    fn a_bound_on_some_entries_only_is_reported() {
        let found = bounds(
            "  - relationship: reported-in\n    target: region\n    direction: in\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: country\n    direction: in\n",
        );
        assert_eq!(
            found,
            vec![
                "`reported-in` (in) declares `one` to `region` and no bound to `country` — \
                 declare it on every entry of the group, or on none"
            ]
        );
    }

    #[test]
    fn the_two_directions_of_one_relationship_are_two_groups() {
        assert!(bounds(
            "  - relationship: reported-in\n    target: region\n    direction: out\n    \
             cardinality: one\n  \
             - relationship: reported-in\n    target: region\n    direction: in\n    \
             cardinality: many\n",
        )
        .is_empty());
    }

    // ── edge-qualifier-invalid ───────────────────────────────────────────────

    fn qualified(qualifiers: &str) -> Vec<String> {
        let check = edge_qualifier_invalid(&ont(&format!(
            "edges:\n  - relationship: permits\n    target: site\n    qualifiers: {qualifiers}\n"
        )));
        assert_eq!(check.severity, Severity::Error);
        check.violations.iter().map(|v| v.detail.clone()).collect()
    }

    #[test]
    fn a_readable_qualifier_passes_and_each_fault_is_a_finding() {
        assert!(qualified("[{name: status, values: [pending, issued]}]").is_empty());
        assert_eq!(
            qualified("[{name: note, values: [a]}, {name: s, values: [a, a]}]"),
            vec![
                "`permits` to `site`: qualifier `note` takes the name of a key every link has",
                "`permits` to `site`: qualifier `s` lists `a` twice",
            ]
        );
        let found = qualified("[{name: permit status, values: [a]}]");
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].contains("not a name `query` can write"),
            "{found:?}"
        );
    }

    /// One contradiction, one finding, naming both files.
    #[test]
    fn two_ends_listing_different_values_are_one_finding() {
        let end = |name: &str, target: &str, direction: &str, value: &str| {
            Class::parse(
                format!(".yidam/corpus/{name}.ont.yml"),
                format!(
                    "edges:\n  - relationship: permits\n    target: {target}\n    \
                     direction: {direction}\n    \
                     qualifiers: [{{name: status, values: [pending, {value}]}}]\n"
                ),
            )
        };
        let c = edge_qualifier_invalid(&[
            end("agency", "site", "out", "issued"),
            end("site", "agency", "in", "denied"),
        ]);
        assert_eq!(c.violations.len(), 1, "{c:#?}");
        assert_eq!(c.violations[0].node, ".yidam/corpus/agency.ont.yml");
        assert!(
            c.violations[0].detail.contains(
                "`pending`, `issued` here, and `pending`, `denied` in \
                           `.yidam/corpus/site.ont.yml`"
            ),
            "{c:#?}"
        );
        let same = [
            end("agency", "site", "out", "issued"),
            end("site", "agency", "in", "issued"),
        ];
        assert!(edge_qualifier_invalid(&same).passed());
    }

    // ── alias-declaration-invalid ────────────────────────────────────────────

    const UNION: &str = "class: union\nlabel: Union\ndescription: A labour union.\n\
        properties:\n  \
        - {name: ticker, type: string, description: d}\n  \
        - {name: formerly, type: list, items: string, description: d}\n  \
        - {name: founded, type: date, description: d}\n";

    fn union(extra: &str) -> Class {
        Class::parse(".yidam/corpus/union.ont.yml", format!("{UNION}{extra}"))
    }

    fn member(text: &str) -> Node {
        let rel = ".yidam/corpus/union/uaw.yml";
        Node::parse(PathBuf::from(rel), rel, text)
    }

    fn aliases(nodes: &[Node], classes: &[Class]) -> Vec<(String, String, Option<Severity>)> {
        alias_declaration_invalid(nodes, classes)
            .violations
            .iter()
            .map(|v| (v.node.clone(), v.detail.clone(), v.severity))
            .collect()
    }

    #[test]
    fn a_well_declared_node_and_class_pass() {
        let c = union("aliases: [Labor Union, {name: Trade Union, kind: former}]\nalias_properties: [ticker, formerly]\n");
        let n = member(
            "class: union\nlabel: United Auto Workers\ndescription: d\n\
             aliases: [UAW, {name: International Union UAW, kind: former}]\n\
             properties:\n  ticker: UAWX\n  formerly: [Auto Workers Union]\n",
        );
        assert!(aliases(&[n], &[c]).is_empty());
    }

    #[test]
    fn every_instance_fault_is_a_warning() {
        let c = union("alias_properties: [ticker, formerly]\n");
        let n = member(
            "class: union\nlabel: UAW\n\
             aliases:\n  - U.A.W.\n  - {name: Auto Workers, kind: nickname}\n  - 7\n  \
             - {kind: former}\n  - \"..\"\n  - Auto Workers\n  - auto-workers\n\
             properties:\n  ticker: [3]\n  formerly: [AUTO WORKERS, Other]\n",
        );
        let got = aliases(&[n], &[c]);
        let details: Vec<&str> = got.iter().map(|(_, d, _)| d.as_str()).collect();
        assert_eq!(
            details,
            vec![
                "`aliases[0]` `U.A.W.` is the label `UAW` once case and punctuation fold",
                "`aliases[1]` has `kind: nickname`; a kind is `former` or `abbreviation`, or is left out",
                "`aliases[2]` is a number, not a string or a `{name, kind}` mapping",
                "`aliases[3]` has no `name:`",
                "`aliases[4]` `..` is punctuation alone, so it names nothing",
                "`aliases[6]` `auto-workers` repeats `aliases[5]` once case and punctuation fold",
                "`properties.ticker[0]` is a number, not a string",
                "`properties.formerly[0]` `AUTO WORKERS` repeats `aliases[5]` once case and punctuation fold",
            ]
        );
        assert!(
            got.iter().all(|(_, _, s)| s.is_none()),
            "an instance finding stays a warning"
        );
    }

    #[test]
    fn aliases_that_is_not_a_list_is_one_warning() {
        let got = aliases(&[member("label: UAW\naliases: UAW\n")], &[union("")]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].1, "`aliases` is a string, not a list");
    }

    #[test]
    fn every_class_fault_is_an_error() {
        let c = union(
            "aliases: [Union, unions, UNIONS, {name: 4}]\n\
             alias_properties: [ticker, absent, founded, 5]\n",
        );
        let got = aliases(&[], &[c]);
        let details: Vec<&str> = got.iter().map(|(_, d, _)| d.as_str()).collect();
        assert_eq!(
            details,
            vec![
                "`aliases[0]` `Union` is the label `Union` once case and punctuation fold",
                "`aliases[2]` `UNIONS` repeats `aliases[1]` once case and punctuation fold",
                "`aliases[3]` has a `name:` that is a number",
                "`alias_properties[1]` names `absent`, which the class does not declare",
                "`alias_properties[2]` names `founded`, whose type is `date`; an alias property \
                 is `string` or a `list` of `string`",
                "`alias_properties[3]` is a number, not a property name",
            ]
        );
        assert!(got
            .iter()
            .all(|(n, _, s)| n == ".yidam/corpus/union.ont.yml" && *s == Some(Severity::Error)));
    }

    #[test]
    fn a_class_alias_stands_beside_the_class_name() {
        let c = Class::parse(
            ".yidam/corpus/labor_union.ont.yml",
            "class: labor_union\nlabel: Union\ndescription: d\naliases: [Labor Union]\n",
        );
        let got = aliases(&[], &[c]);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].1,
            "`aliases[0]` `Labor Union` is the class name `labor_union` once case and punctuation fold"
        );
    }

    #[test]
    fn a_retrievable_alias_property_is_an_error_and_is_not_read() {
        let c = Class::parse(
            ".yidam/corpus/union.ont.yml",
            "class: union\nlabel: Union\ndescription: d\nproperties:\n  \
             - {name: ticker, type: string, retrievable: true, description: d}\n\
             alias_properties: ticker\n",
        );
        let n = member("label: UAW\nproperties: {ticker: UAW}\n");
        let got = aliases(&[n], &[c]);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(
            got[0].1,
            "`alias_properties` is a string, not a list of property names"
        );
        let c = Class::parse(
            ".yidam/corpus/union.ont.yml",
            "class: union\nlabel: Union\ndescription: d\nproperties:\n  \
             - {name: ticker, type: string, retrievable: true, description: d}\n\
             alias_properties: [ticker]\n",
        );
        let n = member("label: UAW\nproperties: {ticker: UAW}\n");
        let got = aliases(&[n], &[c]);
        assert_eq!(got.len(), 1, "the instance's ticker is not read: {got:?}");
        assert!(got[0].1.contains("which is also `retrievable:`"));
    }

    #[test]
    fn an_alias_is_not_prose() {
        // `node-too-long` and `missing-description` read the declared prose keys, and
        // `aliases:` is not one: a node of names alone has said nothing.
        let n = member("label: UAW\naliases: [United Auto Workers, U.A.W.]\n");
        let prose = crate::prose::ProseFields::default();
        assert!(crate::prose::text(&n.inst, &prose, "union").is_empty());
        assert!(!missing_description(std::slice::from_ref(&n), &prose).passed());
    }

    // ── alias-collides ───────────────────────────────────────────────────────

    fn at(class: &str, slug: &str, text: &str) -> Node {
        let rel = format!(".yidam/corpus/{class}/{slug}.yml");
        Node::parse(PathBuf::from(&rel), &rel, format!("class: {class}\n{text}"))
    }

    fn kind(name: &str, text: &str) -> Class {
        Class::parse(
            format!(".yidam/corpus/{name}.ont.yml"),
            format!("class: {name}\ndescription: d\n{text}"),
        )
    }

    fn collides(nodes: &[Node], classes: &[Class]) -> Vec<(String, String, Option<Severity>)> {
        alias_collides(nodes, classes)
            .violations
            .iter()
            .map(|v| (v.node.clone(), v.detail.clone(), v.severity))
            .collect()
    }

    #[test]
    fn an_alias_that_is_another_instances_label_is_a_warning_on_the_alias() {
        let got = collides(
            &[
                at(
                    "union",
                    "uaw",
                    "label: United Auto Workers\naliases: [U.A.W.]\n",
                ),
                at("union", "local-12", "label: UAW\n"),
            ],
            &[union("")],
        );
        assert_eq!(
            got,
            vec![(
                ".yidam/corpus/union/uaw.yml".to_string(),
                "`aliases[0]` `U.A.W.` is also the label of `.yidam/corpus/union/local-12.yml` \
                 in `union` once case and punctuation fold, so a search by it cannot say which \
                 node is meant"
                    .to_string(),
                None,
            )]
        );
    }

    /// Both declared the name, so each is told, as `label-shared` (#2081) tells each of a pair.
    #[test]
    fn two_instances_sharing_an_alias_are_each_reported() {
        let got = collides(
            &[
                at(
                    "union",
                    "uaw",
                    "label: United Auto Workers\naliases: [The Union]\n",
                ),
                at("union", "cio", "label: CIO\naliases: [the union]\n"),
            ],
            &[union("")],
        );
        let got: Vec<(&str, &str)> = got
            .iter()
            .map(|(n, d, _)| (n.as_str(), d.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                (
                    ".yidam/corpus/union/cio.yml",
                    "`aliases[0]` `the union` is also an alias of `.yidam/corpus/union/uaw.yml` \
                     in `union` once case and punctuation fold, so a search by it cannot say \
                     which node is meant"
                ),
                (
                    ".yidam/corpus/union/uaw.yml",
                    "`aliases[0]` `The Union` is also an alias of `.yidam/corpus/union/cio.yml` \
                     in `union` once case and punctuation fold, so a search by it cannot say \
                     which node is meant"
                ),
            ]
        );
    }

    /// A slug folds as a label does, so its hyphens are spaces; the node's own slug is its own.
    #[test]
    fn a_slug_is_a_name_and_a_nodes_own_slug_is_not_a_collision() {
        let got = collides(
            &[
                at(
                    "union",
                    "united-auto-workers",
                    "label: UAW\naliases: [United Auto Workers]\n",
                ),
                at(
                    "union",
                    "local-12",
                    "label: Local 12\naliases: [United Auto-Workers]\n",
                ),
            ],
            &[union("")],
        );
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0].0, ".yidam/corpus/union/local-12.yml");
        assert!(
            got[0].1.contains(
                "is also an alias of `.yidam/corpus/union/united-auto-workers.yml` in `union`"
            ),
            "the label and alias outrank the slug when one node holds the name twice: {got:?}"
        );
        assert_eq!(got[1].0, ".yidam/corpus/union/united-auto-workers.yml");
        assert!(got[1]
            .1
            .contains("is also an alias of `.yidam/corpus/union/local-12.yml`"));

        let got = collides(
            &[
                at("union", "united-auto-workers", "label: UAW\n"),
                at(
                    "union",
                    "local-12",
                    "label: Local 12\naliases: [United Auto Workers]\n",
                ),
            ],
            &[union("")],
        );
        assert_eq!(got.len(), 1);
        assert!(got[0].1.contains(
            "is also the slug of `.yidam/corpus/union/united-auto-workers.yml` in `union`"
        ));
    }

    /// `Mercury` the planet and `Mercury` the element are two nodes.
    #[test]
    fn an_alias_equal_to_a_node_of_another_class_is_nothing() {
        let got = collides(
            &[
                at("planet", "mercury", "label: Mercury\n"),
                at("element", "hg", "label: Hg\naliases: [Mercury, planet]\n"),
            ],
            &[
                kind("planet", "label: Planet\n"),
                kind("element", "label: Element\n"),
            ],
        );
        assert!(got.is_empty(), "{got:?}");
    }

    /// RFC-0076 §4: a class argument and a node search are two lookups.
    #[test]
    fn the_instance_and_class_scopes_do_not_cross() {
        let got = collides(
            &[
                at(
                    "organization",
                    "ford",
                    "label: Ford\naliases: [Company, organization]\n",
                ),
                at("person", "henry-ford", "label: Henry Ford\n"),
            ],
            &[
                kind("organization", "label: Organization\naliases: [company]\n"),
                kind("person", "label: Person\naliases: [Henry Ford]\n"),
            ],
        );
        assert!(got.is_empty(), "{got:?}");
    }

    /// One mistake, one finding: an entry `alias-declaration-invalid` reports is not compared.
    #[test]
    fn an_entry_the_declaration_check_reports_is_not_compared() {
        let nodes = [
            // Repeats its own label, which a twin also holds: `label-shared`'s pair, not this.
            at(
                "union",
                "uaw",
                "label: UAW\naliases: [U.A.W., '...', 7, {kind: former}]\n",
            ),
            at("union", "uaw-2", "label: UAW\n"),
            // The repeat is that check's; the first entry is compared, once.
            at("union", "cio", "label: CIO\naliases: [AFL, a.f.l.]\n"),
            at("union", "afl", "label: AFL\n"),
        ];
        let got = collides(&nodes, &[union("")]);
        let details: Vec<&str> = got.iter().map(|(_, d, _)| d.as_str()).collect();
        assert_eq!(details.len(), 1, "{details:?}");
        assert!(details[0].starts_with("`aliases[0]` `AFL` is also the label of"));
        assert!(!alias_declaration_invalid(&nodes, &[union("")]).passed());
    }

    /// A class's `alias_properties:` values are aliases on both sides of the comparison.
    #[test]
    fn alias_property_values_take_part() {
        let c = union("alias_properties: [ticker, formerly]\n");
        let got = collides(
            &[
                at(
                    "union",
                    "uaw",
                    "label: United Auto Workers\nproperties: {ticker: CIO}\n",
                ),
                at(
                    "union",
                    "cio",
                    "label: Congress of Industrial Organizations\n",
                ),
                at(
                    "union",
                    "afl",
                    "label: AFL\nproperties: {formerly: [Federation]}\n",
                ),
                at("union", "fed", "label: Fed\naliases: [federation]\n"),
            ],
            std::slice::from_ref(&c),
        );
        let got: Vec<(&str, &str)> = got
            .iter()
            .map(|(n, d, _)| (n.as_str(), d.as_str()))
            .collect();
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[0].0, ".yidam/corpus/union/afl.yml");
        assert!(got[0].1.starts_with(
            "`properties.formerly[0]` `Federation` is also an alias of \
             `.yidam/corpus/union/fed.yml`"
        ));
        assert_eq!(got[1].0, ".yidam/corpus/union/fed.yml");
        assert!(got[1]
            .1
            .contains("is also an alias of `.yidam/corpus/union/afl.yml`"));
        assert_eq!(got[2].0, ".yidam/corpus/union/uaw.yml");
        assert!(got[2].1.starts_with(
            "`properties.ticker` `CIO` is also the slug of `.yidam/corpus/union/cio.yml`"
        ));

        // A property the class does not name is not an alias.
        let got = collides(
            &[
                at("union", "uaw", "label: UAW\nproperties: {founded: CIO}\n"),
                at("union", "cio", "label: CIO\n"),
            ],
            &[c],
        );
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn a_class_alias_that_is_another_classs_name_label_or_alias_is_an_error() {
        let classes = [
            kind(
                "organization",
                "label: Organization\naliases: [Company, firm, Body]\n",
            ),
            kind("company", "label: Corporation\n"),
            kind("business", "label: Firm\n"),
            kind("assembly", "label: Assembly\naliases: [body]\n"),
        ];
        let got = collides(&[], &classes);
        let details: Vec<(&str, &str)> = got
            .iter()
            .map(|(n, d, _)| (n.as_str(), d.as_str()))
            .collect();
        assert_eq!(
            details,
            vec![
                (
                    ".yidam/corpus/assembly.ont.yml",
                    "`aliases[0]` `body` is also an alias of class `organization` once case and \
                     punctuation fold, so a class argument `body` cannot say which class is meant"
                ),
                (
                    ".yidam/corpus/organization.ont.yml",
                    "`aliases[0]` `Company` is also the name of class `company` once case and \
                     punctuation fold, so a class argument `Company` cannot say which class is \
                     meant"
                ),
                (
                    ".yidam/corpus/organization.ont.yml",
                    "`aliases[1]` `firm` is also the label of class `business` once case and \
                     punctuation fold, so a class argument `firm` cannot say which class is meant"
                ),
                (
                    ".yidam/corpus/organization.ont.yml",
                    "`aliases[2]` `Body` is also an alias of class `assembly` once case and \
                     punctuation fold, so a class argument `Body` cannot say which class is meant"
                ),
            ]
        );
        assert!(got.iter().all(|(_, _, s)| *s == Some(Severity::Error)));
    }

    /// The class's own name and label are `alias-declaration-invalid`'s, and a class with no
    /// other class to collide with has nothing to report.
    #[test]
    fn a_class_alias_equal_to_its_own_name_is_not_a_collision() {
        let classes = [
            kind(
                "labor_union",
                "label: Union\naliases: [Labor Union, union, Guild]\n",
            ),
            kind("guild_hall", "label: Hall\n"),
        ];
        assert!(collides(&[], &classes).is_empty());
        assert!(!alias_declaration_invalid(&[], &classes).passed());
    }

    #[test]
    fn a_finding_names_three_others_and_counts_the_rest() {
        let mut nodes: Vec<Node> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|s| at("union", s, "label: Local\n"))
            .collect();
        nodes.push(at("union", "uaw", "label: UAW\naliases: [local]\n"));
        let got = collides(&nodes, &[union("")]);
        assert_eq!(got.len(), 1);
        assert_eq!(
            got[0].1,
            "`aliases[0]` `local` is also the label of `.yidam/corpus/union/a.yml`, the label \
             of `.yidam/corpus/union/b.yml`, the label of `.yidam/corpus/union/c.yml` and 2 \
             more in `union` once case and punctuation fold, so a search by it cannot say \
             which node is meant"
        );
    }

    fn targets(edges: &str) -> Vec<String> {
        edge_target_not_a_string(&ont(&format!("edges:\n{edges}")))
            .violations
            .iter()
            .map(|v| v.detail.clone())
            .collect()
    }

    #[test]
    fn a_target_that_is_a_number_or_a_boolean_is_reported() {
        assert_eq!(
            targets(
                "  - relationship: counts\n    target: 42\n  \
                 - relationship: affirms\n    target: true\n  \
                 - relationship: spans\n    target: 0x10\n"
            ),
            vec![
                "`counts` declares `target: 42`, which is a number and names no class — write \
                 the class's name, in quotes if it is spelled like one",
                "`affirms` declares `target: true`, which is a boolean and names no class — \
                 write the class's name, in quotes if it is spelled like one",
                "`spans` declares `target: 16`, which is a number and names no class — write \
                 the class's name, in quotes if it is spelled like one",
            ]
        );
    }

    #[test]
    fn a_quoted_target_and_an_absent_one_are_not_reported() {
        assert!(targets(
            "  - relationship: counts\n    target: \"42\"\n  \
             - relationship: affirms\n    target: source\n  \
             - relationship: any\n"
        )
        .is_empty());
    }

    /// **Where the two class models read a target apart, this check is the finding** (#2707).
    /// `lint` reads a class through `ClassEdge`, which keeps a scalar as written, and `schema`
    /// reads it through the SDK, which holds a target that is not a string as absent. The
    /// source classes of one ontology then differ, here over a class whose name is the scalar:
    /// `lint` reads it as pointed at and the SDK does not. Each spelling is either read alike,
    /// or refused with the file by both, or reported here as an error.
    #[test]
    fn a_target_the_two_class_models_read_apart_is_one_this_check_reports() {
        use crate::corpus::{edge_views, source_classes};
        use std::collections::HashSet;
        for (written, name, apart) in [
            ("gage", "gage", false),
            ("\"42\"", "42", false),
            ("'true'", "true", false),
            ("42", "42", true),
            ("true", "true", true),
            ("4.5", "4.5", true),
            ("0x10", "0x10", true),
            ("!class gage", "gage", false),
        ] {
            let files = [
                (
                    ".yidam/corpus/author.ont.yml".to_string(),
                    format!(
                        "edges:\n  - relationship: r\n    target: {written}\n    direction: out\n"
                    ),
                ),
                (
                    format!(".yidam/corpus/{name}.ont.yml"),
                    "edges:\n  - relationship: q\n    target: elsewhere\n    direction: out\n"
                        .to_string(),
                ),
            ];
            let classes: Vec<Class> = files
                .iter()
                .map(|(rel, text)| Class::parse(rel.clone(), text.clone()))
                .collect();
            assert!(classes.iter().all(|c| c.malformed.is_none()), "{written}");
            let by_lint = source_classes(&edge_views(&classes));
            let contracts: Vec<_> = classes.iter().map(|c| c.contract().unwrap()).collect();
            let by_schema: HashSet<String> = yidam_core::ontology::source_classes(&contracts)
                .into_iter()
                .collect();
            assert_eq!(by_lint != by_schema, apart, "`target: {written}`");
            assert_eq!(
                edge_target_not_a_string(&classes).violations.len(),
                usize::from(apart),
                "`target: {written}`"
            );
        }

        // A null target is absent to both, however it is spelled, and nothing is reported:
        // `lint` once read `~` and `null` here as class names.
        for written in ["~", "null", ""] {
            let text =
                format!("edges:\n  - relationship: r\n    target: {written}\n    direction: out\n");
            let c = Class::parse(".yidam/corpus/author.ont.yml", text);
            assert!(c.malformed.is_none(), "`target: {written}`");
            assert_eq!(c.edges[0].target, "", "`target: {written}`");
            assert_eq!(c.contract().unwrap().edges[0].target, "");
            assert!(edge_target_not_a_string(std::slice::from_ref(&c))
                .violations
                .is_empty());
        }

        // A list or a mapping is refused with the file by both, in the words it always was:
        // `malformed-yaml` names it, and neither model reads an edge from it.
        for written in ["[gage]", "{class: gage}"] {
            let text =
                format!("edges:\n  - relationship: r\n    target: {written}\n    direction: out\n");
            let c = Class::parse(".yidam/corpus/author.ont.yml", text);
            assert_eq!(
                c.malformed.as_deref(),
                Some("expected string scalar at line 3, column 13"),
                "`target: {written}`"
            );
            assert!(c.edges.is_empty() && c.contract().is_err());
        }
    }
}
