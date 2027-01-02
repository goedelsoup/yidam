use super::*;

pub const DANGLING_EDGE: CheckSpec = CheckSpec {
    id: "dangling-edge",
    title: "Edge pointing at nothing",
    severity: Severity::Error,
    rationale: "A broken edge is worse than a missing one: it asserts a relationship to something \
         that is not there, so a reader following it learns nothing and a traversal counting \
         it overstates the graph's connectivity. Renaming a node severs every edge into it, \
         which is why node filenames are meant to be stable.",
};

/// An edge whose target is not there.
///
/// Decided on the resolved graph (#925) rather than on a `dir.join(target)` written here, so
/// this check and `orphan-in` mean the same thing by *resolves* — they used to write the
/// join out separately, and only one of them normalized.
///
/// **A node the corpus holds is never dangling, whether or not it is a file.** That is the
/// `to.is_some()` arm, and it is the difference between a gate and an editor: `serve --lsp`
/// reads unsaved buffers as nodes, so a link to a node somebody has typed and not yet saved
/// resolves to a path that does not exist. On disk the two arms agree — a node came from the
/// walk — so nothing about a `lint` run changes.
/// Where the target is the path one node left, the finding names that node and carries the edit
/// (#3254). The edge dangles until the edit is made.
pub(crate) fn dangling_edge(nodes: &[Node], edges: &Edges, moves: &Moves) -> Check {
    let mut violations = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        // The resolved edges, in the order the file wrote them, with the targetless links
        // skipped — which is exactly the ones reported below. Advanced by `index` rather
        // than zipped, so the two orders cannot slide past each other.
        let mut resolved = edges.out(i).iter().peekable();
        for (index, link) in n.inst.links.iter().flatten().enumerate() {
            let Some(target) = link.target.as_deref() else {
                violations.push(Violation::new(&n.rel, "link entry with no `target:`"));
                continue;
            };
            let Some(edge) = resolved.next_if(|e| e.index == index) else {
                continue;
            };
            if edge.to.is_none() && !edge.resolved.exists() {
                let went = moves.of_link(&n.rel, target);
                let words = format!("target does not exist: {target}");
                let fix = went.as_ref().and_then(|went| {
                    let place = [Step::Key("links"), Step::At(index), Step::Key("target")];
                    let to = went.target_from(&n.rel);
                    moves::scalar_edit((&n.rel, &n.text, 1), &place, (target, &to))
                });
                violations.push(
                    moves::finding(&n.rel, words, went.as_ref())
                        .fixed_by(fix.into_iter().collect()),
                );
            }
        }
    }
    Check::new(&DANGLING_EDGE, violations).spanning_links()
}

pub const EDGE_LEAVES_THE_CORPUS: CheckSpec = CheckSpec {
    id: "edge-leaves-the-corpus",
    title: "Edge to a file outside the corpus",
    severity: Severity::Error,
    rationale: "An edge joins two nodes of one corpus, and a link may also name a class file, a \
         catalog entry or a decision record. A target anywhere else resolves to a file, so \
         `dangling-edge` passes it, and then nothing follows it: the file is no node here, so no query walks to it and no \
         export carries it. It also breaks when the other directory is not checked out beside \
         this one. Name a node of another corpus under `cites:`, which pins the commit it was \
         read at, and any other file from prose. A target that does not exist is \
         `dangling-edge`'s finding alone.",
};

/// An edge whose target exists, and is not in this corpus, its catalog or its decision records
/// (#3255).
///
/// A node the corpus holds is inside it, whatever its path, for the reason [`dangling_edge`]
/// gives. What is inside otherwise is [`LinkBounds::hold`]'s answer.
pub fn edge_leaves_the_corpus(nodes: &[Node], edges: &Edges, bounds: &LinkBounds) -> Check {
    let mut violations = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        for edge in edges.out(i) {
            if edge.to.is_some() || bounds.hold(&edge.resolved) || !edge.resolved.exists() {
                continue;
            }
            violations.push(Violation::new(
                &n.rel,
                format!(
                    "`{}` is outside this corpus, its catalog and its decisions, so nothing \
                     follows this edge — \
                     cite a node of another corpus under `cites:`",
                    edge.written_as(n).target.as_deref().unwrap_or_default()
                ),
            ));
        }
    }
    Check::new(&EDGE_LEAVES_THE_CORPUS, violations).spanning_links()
}

pub const UNLICENSED_EDGE: CheckSpec = CheckSpec {
    id: "unlicensed-edge",
    title: "Relationship the class does not declare",
    // Warn is the level for a class that has not declared a policy, which is every
    // class written before the field existed. `exhaustive` raises its own findings to
    // Error per violation, so one corpus can hold both kinds at once.
    severity: Severity::Warn,
    rationale:
        "An edge is licensed by the class that authors it, or by the class it lands on with \
         a `direction: in` entry naming the author. `edge_policy:` says whether those entries \
         bound the author's vocabulary or describe it. `exhaustive` closes it and makes \
         anything outside an error; `characteristic` says an undeclared relationship is a \
         deliberate coinage, and none are reported. A class that has said neither is warned \
         about but not gated — a relationship in no declaration is worth seeing, because a \
         traversal that walks by relationship will not find it, but a non-empty `edges:` on \
         its own never claimed to be complete. Only links landing on another instance are \
         read: a link to the class file or into the catalog is a citation, not a \
         relationship. A class that declares no `edges:` has said nothing and is not \
         checked.",
};

/// What one class declares under one relationship name.
#[derive(Default)]
struct Targets<'a> {
    /// Each class named, once, in the order first declared: two entries may name one target,
    /// differing only in `description:` (#2034).
    named: Vec<&'a str>,
    licensed: HashSet<&'a str>,
    /// The classes this one says author the relationship onto it, from the receiving end
    /// (#3169). Empty where no entry is [`crate::corpus::ClassEdge::is_received`]; `""` is any
    /// class.
    authors: HashSet<&'a str>,
}

/// Each class's declared edges, by class and then by relationship.
///
/// Read once, because a class may declare an edge for each class its nodes reach: scanning the
/// declarations at every link made `lint` three times slower over a corpus whose largest class
/// declares a thousand (#2685).
fn declared_targets(classes: &[Class]) -> Declarations<'_> {
    let by_class = classes
        .iter()
        .map(|c| {
            let mut by_relationship: HashMap<&str, Targets<'_>> = HashMap::new();
            for e in &c.edges {
                let targets = by_relationship.entry(&e.relationship).or_default();
                if targets.licensed.insert(&e.target) {
                    targets.named.push(&e.target);
                }
                if e.is_received() {
                    targets.authors.insert(&e.target);
                }
            }
            (c.name.as_str(), by_relationship)
        })
        .collect();
    Declarations { classes, by_class }
}

/// What [`declared_targets`] read, asked about one link at a time.
///
/// **Either end may declare an edge**, and one end is enough (#3169). `only-instance-of` has
/// always read both, and the two checks below read only the author's list. So `lint` told an
/// author that its class declares a relationship, and then that it does not.
struct Declarations<'a> {
    classes: &'a [Class],
    by_class: HashMap<&'a str, HashMap<&'a str, Targets<'a>>>,
}

impl<'a> Declarations<'a> {
    fn on(&self, class: &str, relationship: &str) -> Option<&Targets<'a>> {
        self.by_class.get(class)?.get(relationship)
    }

    /// Whether `landing` declares, from the receiving end, that `author` writes the relationship
    /// onto it. It licenses a link onto `landing` and onto no other class.
    fn received(&self, author: &str, relationship: &str, landing: &str) -> bool {
        self.on(landing, relationship)
            .is_some_and(|t| t.authors.contains(author) || t.authors.contains(""))
    }

    /// Every class that [`Self::received`] holds for, in the order the classes were read. Asked
    /// only to word a finding.
    fn receivers(&self, author: &str, relationship: &str) -> Vec<&'a str> {
        self.classes
            .iter()
            .map(|c| c.name.as_str())
            .filter(|c| self.received(author, relationship, c))
            .collect()
    }
}

/// Class names as a finding lists them.
fn either_of(names: &[&str]) -> String {
    names
        .iter()
        .map(|t| format!("`{t}`"))
        .collect::<Vec<_>>()
        .join(" or ")
}

/// One link between instances whose relationship neither end declares.
pub(crate) struct UndeclaredLink<'a> {
    /// Index of the authoring node.
    pub node: usize,
    /// The authoring node's class.
    pub class: &'a Class,
    /// The relationship as written; empty when the link names none.
    pub relationship: &'a str,
    /// Index of the node the link lands on.
    pub target: usize,
}

/// Every link between instances whose relationship neither end declares: not the authoring class,
/// and not the class it lands on with an entry that names the author.
///
/// The predicate, and nothing about whether it is a finding. [`unlicensed_edge`] exempts a
/// class that declares `characteristic` or no `edges:` at all, because a gate must not
/// enforce a contract nobody wrote. `yidam fit` (RFC-0080) reports the same links with both
/// exemptions lifted, because a report is not a gate. They read one predicate, so the two
/// cannot disagree about which links are outside a declaration.
///
/// In node order, then the order the file wrote the links. A node whose class has no
/// `.ont.yml` is skipped: there is no declaration to be outside of.
pub(crate) fn undeclared_links<'a>(
    nodes: &'a [Node],
    edges: &'a Edges,
    classes: &'a [Class],
) -> Vec<UndeclaredLink<'a>> {
    let by_name = classes_by_name(classes);
    let declared = declared_targets(classes);
    let mut found = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let Some(class) = by_name.get(class_of(n).as_str()).copied() else {
            continue;
        };
        for (edge, target) in edges.instance_links(i) {
            let relationship = edge
                .written_as(n)
                .relationship
                .as_deref()
                .unwrap_or_default();
            if declared.on(&class.name, relationship).is_some()
                || declared.received(&class.name, relationship, &class_of(&nodes[target]))
            {
                continue;
            }
            found.push(UndeclaredLink {
                node: i,
                class,
                relationship,
                target,
            });
        }
    }
    found
}

/// Edges between instances that neither end's class licenses.
///
/// **A declaration at the receiving end licenses the link under `exhaustive` too.** The policy
/// closes the author's vocabulary to what the ontology declares for it, and either end may
/// declare. Where the receiving end names another class, the finding says which, because
/// `only-instance-of` will have told the author that the relationship is declared.
///
/// A relationship appearing in no declaration is either a typo or a verb the corpus coined
/// deliberately, and **the ontology is the only thing that can tell those apart**. A class
/// declaring `edge_policy: exhaustive` has said its vocabulary is closed, so the finding is
/// an error. A class declaring `characteristic` has said the opposite, and there is no
/// finding. A class that has said neither gets a warning: the typo is worth seeing, and
/// gating on it would enforce a contract nobody wrote.
///
/// The default was chosen by measuring rather than by taste. Reading a non-empty `edges:`
/// as closed put 210 errors on a corpus whose 18 classes all declare `characteristic`,
/// documented it, and enforce it in their own schema — 107 distinct relationships, of which
/// `bears-on` alone carried 16. The two derived corpora that declare no policy trip this
/// check zero times whichever way the default falls, so the permissive reading costs
/// nothing that the strict one was buying.
pub fn unlicensed_edge(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    let mut violations = Vec::new();
    // Built for the first finding, and not at all over a corpus that has none.
    let mut declared = None;
    for link in undeclared_links(nodes, edges, classes) {
        let (n, class, rel) = (&nodes[link.node], link.class, link.relationship);
        // Silence about the *edges* is still silence, exactly as before: a class with no
        // `edges:` has named no relationships, and a policy on an empty list bounds nothing.
        if class.edges.is_empty() || class.edge_policy == EdgePolicy::Characteristic {
            continue;
        }
        let declared = declared.get_or_insert_with(|| declared_targets(classes));
        let receivers = declared.receivers(&class.name, rel);
        let elsewhere = match receivers.is_empty() {
            true => String::new(),
            false => format!(
                "from `{}` is declared to target {}, and this edge lands on a {}: there it ",
                class.name,
                either_of(&receivers),
                class_of(&nodes[link.target]),
            ),
        };
        let v = Violation::new(
            &n.rel,
            format!(
                "`{}` {elsewhere}is not a relationship `{}` declares{}",
                if rel.is_empty() { "(none)" } else { rel },
                class.rel,
                match class.edge_policy {
                    EdgePolicy::Exhaustive => ", whose vocabulary is `exhaustive`",
                    // Names the way out, because the commonest reason to see this is a
                    // corpus that coins verbs on purpose and has never been asked to
                    // say so.
                    _ => " — declare it, or set `edge_policy:` on the class",
                }
            ),
        );
        violations.push(match class.edge_policy {
            EdgePolicy::Exhaustive => v.at(Severity::Error),
            _ => v,
        });
    }
    Check::new(&UNLICENSED_EDGE, violations).spanning_links()
}

pub const EDGE_TARGET_CLASS: CheckSpec = CheckSpec {
    id: "edge-target-class",
    title: "Edge that resolves to a node of the wrong class",
    severity: Severity::Error,
    rationale: "`dangling-edge` catches an edge to nothing. This catches an edge to the wrong \
         thing — which resolves, traverses, and exports, and is simply false. The class \
         names the target class for each relationship it declares; a declaration that \
         names none licenses any target. A `direction: in` entry on the class the edge lands on \
         licenses it too.",
};

/// Licensed edges that land on a node of the wrong class.
///
/// This is the finding no existing check could produce. `dangling-edge` catches an edge to
/// nothing; nothing caught an edge to the wrong thing, and an edge to the wrong thing
/// resolves, traverses, and exports — it is simply false.
pub fn edge_target_class(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    let declared = declared_targets(classes);
    let mut violations = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let author = class_of(n);
        if !declared.by_class.contains_key(author.as_str()) {
            continue;
        }
        for (edge, t) in edges.instance_links(i) {
            let (link, to) = (edge.written_as(n), &nodes[t]);
            let rel = link.relationship.as_deref().unwrap_or_default();
            // Several declarations may share a relationship name; any one of them licenses
            // the target. A declaration with no `target` has named no class and licenses
            // every one of them.
            let Some(own) = declared.on(&author, rel) else {
                continue;
            };
            if own.licensed.contains("") {
                continue;
            }
            let actual = class_of(to);
            if own.licensed.contains(actual.as_str()) || declared.received(&author, rel, &actual) {
                continue;
            }
            let mut named = own.named.clone();
            let received = declared.receivers(&author, rel);
            named.extend(received.iter().filter(|c| !own.licensed.contains(*c)));
            violations.push(Violation::new(
                &n.rel,
                format!(
                    "`{rel}` is declared to target {} and this edge lands on `{}`, a {actual}",
                    either_of(&named),
                    link.target.as_deref().unwrap_or_default()
                ),
            ));
        }
    }
    Check::new(&EDGE_TARGET_CLASS, violations).spanning_links()
}

pub const EDGE_KEY_UNDECLARED: CheckSpec = CheckSpec {
    id: "edge-key-undeclared",
    title: "Edge key nothing declares",
    severity: Severity::Warn,
    rationale: "Every edge may carry `target`, `relationship`, `note`, `claim_tag` and `source`, \
         and one of a relationship that declares `qualifiers:` may carry those names too \
         (RFC-0097). Any other key is read by nothing: no check grades it, `query` cannot \
         filter on it, and the export drops it, which is the silence an undeclared node \
         property is an error for. Declare the key as a qualifier of the relationship, on the \
         class at either end, if it holds one of a closed set of values. Otherwise move it to \
         a node of its own, or into `note`.",
};

/// The class a link lands on, when its target is a node.
fn landing<'a>(edges: &Edges, i: usize, link: usize, classes: &'a [String]) -> Option<&'a str> {
    edges
        .out(i)
        .iter()
        .find(|e| e.index == link)
        .and_then(|e| e.to)
        .map(|t| classes[t].as_str())
}

/// Links carrying a key that no edge carries by right and no class declares for this one.
///
/// Read from the file's text rather than from [`crate::parse::CorpusLink`]: see
/// [`written_links`]. A node that did not parse says nothing here; `malformed-yaml` has the
/// file. Nor does a link one of whose ends has a class file that did not parse, because what
/// that class declares is not known.
pub fn edge_key_undeclared(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    let qualifiers = Qualifiers::of(classes);
    let class_names: Vec<String> = nodes.iter().map(class_of).collect();
    let mut violations = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        for (index, link) in written_links(n).iter().enumerate() {
            let yidam_core::yaml::Value::Mapping(entry) = link else {
                continue;
            };
            let text = |key: &str| entry.get(key).and_then(yidam_core::yaml::Value::as_str);
            let extra: Vec<String> = entry
                .keys()
                .map(|k| k.as_str().map_or_else(|| format!("{k:?}"), str::to_string))
                .filter(|k| !EDGE_KEYS.contains(&k.as_str()))
                .collect();
            if extra.is_empty() {
                continue;
            }
            let author = class_names[i].as_str();
            let landing = landing(edges, i, index, &class_names);
            if qualifiers.unreadable(author) || landing.is_some_and(|c| qualifiers.unreadable(c)) {
                continue;
            }
            let relationship = text("relationship").unwrap_or_default();
            let covering = qualifiers.covering(relationship, Some(author), landing);
            for key in extra {
                if covering.contains_key(key.as_str()) {
                    continue;
                }
                violations.push(Violation::new(
                    &n.rel,
                    format!(
                        "the edge to `{}` carries `{key}`, which no class declares as a \
                         qualifier of `{relationship}` here, so nothing checks or queries it",
                        text("target").unwrap_or("(none)"),
                    ),
                ));
            }
        }
    }
    Check::new(&EDGE_KEY_UNDECLARED, violations).spanning_links()
}

pub const EDGE_QUALIFIER_VALUE: CheckSpec = CheckSpec {
    id: "edge-qualifier-value",
    title: "Edge qualifier outside its declared values",
    severity: Severity::Error,
    rationale: "A class that lists `qualifiers:` on a relationship has said which values a link \
         of it may hold, and the list is closed. A value outside it is a misspelling or a state \
         the ontology does not know, and `query` filters on the exact value, so the link drops \
         out of every answer that asks for it. A value must be a string: quote one that YAML \
         reads as a number or a boolean. A link that carries no qualifier is not reported, \
         because a qualifier is optional (RFC-0097).",
};

/// Links whose qualifier holds a value the declarations covering the link do not list.
///
/// Reads no node when no class declares a qualifier, and otherwise only the nodes a
/// declaration could cover: the links' extra keys are not on the parsed node, so each read is
/// a second parse of the file.
pub fn edge_qualifier_value(nodes: &[Node], edges: &Edges, classes: &[Class]) -> Check {
    use yidam_core::yaml::Value;
    let qualifiers = Qualifiers::of(classes);
    if qualifiers.is_empty() {
        return Check::new(&EDGE_QUALIFIER_VALUE, vec![]).spanning_links();
    }
    let class_names: Vec<String> = nodes.iter().map(class_of).collect();
    let mut violations = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        if !qualifiers.reach(&class_names[i]) {
            continue;
        }
        for (index, link) in written_links(n).iter().enumerate() {
            let text = |key: &str| link.get(key).and_then(Value::as_str);
            let relationship = text("relationship").unwrap_or_default();
            let covering = qualifiers.covering(
                relationship,
                Some(&class_names[i]),
                landing(edges, i, index, &class_names),
            );
            for (name, allowed) in covering {
                let why = match link.get(name) {
                    None => continue,
                    Some(Value::String(s))
                        if allowed.unreadable || allowed.values.contains(s.as_str()) =>
                    {
                        continue
                    }
                    Some(Value::String(s)) => format!("`{name}: {s}`, which is not one of"),
                    Some(Value::Null) => format!("an empty `{name}`, which is not one of"),
                    Some(other) => format!(
                        "a `{name}` that is {}, not a string; it is one of",
                        value_kind(other)
                    ),
                };
                let values: Vec<String> = allowed.values.iter().map(|v| format!("`{v}`")).collect();
                violations.push(Violation::new(
                    &n.rel,
                    format!(
                        "the `{relationship}` edge to `{}` carries {why} {}",
                        text("target").unwrap_or("(none)"),
                        match values.is_empty() {
                            true => "the values its class should list".to_string(),
                            false => values.join(", "),
                        }
                    ),
                ));
            }
        }
    }
    Check::new(&EDGE_QUALIFIER_VALUE, violations).spanning_links()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dangling(nodes: &[Node]) -> Check {
        dangling_edge(nodes, &edges_of(nodes), &Moves::over(nodes))
    }
    use crate::cmd::lint::testkit::*;

    /// **The collision this field exists to resolve.** One corpus, one undeclared
    /// relationship, three ontologies that differ in nothing but `edge_policy:` — and three
    /// different answers, because the three say different things.
    ///
    /// Reported against a real derived corpus, where reading a non-empty `edges:` as closed
    /// produced 210 errors across 107 distinct relationships on 18 classes that every one
    /// declare `characteristic`, document it, and enforce it in their own schema.
    #[test]
    fn the_three_edge_policies_are_three_different_answers() {
        let instance = "class: gage\nproperties:\n  parameter: \"00060\"\n  claim_tag: open\nlinks:\n  - target: ../concept/hydropeaking.yml\n    relationship: bears-on\n";
        let with = |policy: &str| {
            let (nodes, _) = gage_corpus(instance);
            let classes = vec![
                class_from("gage", &format!("{GAGE}{policy}")),
                class_from("concept", "properties: []\nedges: []\n"),
            ];
            let c = unlicensed_edge(&nodes, &edges_of(&nodes), &classes);
            let gated = c.violations.iter().filter(|v| c.gates(v)).count();
            (c.violations.len(), gated)
        };

        assert_eq!(
            with("edge_policy: characteristic\n"),
            (0, 0),
            "`characteristic` says an undeclared relationship is a deliberate coinage — \
             the corpus answered the question and there is nothing to report"
        );
        assert_eq!(
            with("edge_policy: exhaustive\n"),
            (1, 1),
            "`exhaustive` closes the vocabulary, so the class asked for this gate"
        );
        assert_eq!(
            with(""),
            (1, 0),
            "silence names the relationships that exist without claiming the list is \
             complete — worth seeing, not a contract to gate on"
        );
    }

    /// `characteristic` licenses an *undeclared* relationship. It says nothing about where a
    /// **declared** one may land, and silencing that too would give up the one finding no
    /// other check can produce — two of which were real in the corpus that reported this.
    #[test]
    fn a_characteristic_class_still_has_its_declared_targets_checked() {
        let mut nodes = vec![
            node(
                ".yidam/corpus/gage/outlet.yml",
                "class: gage\nlinks:\n  - target: ../gage/bridge.yml\n    relationship: sources-from\n",
            ),
            node(".yidam/corpus/gage/bridge.yml", "class: gage\nlinks: []\n"),
        ];
        nodes.sort_by(|a, b| a.rel.cmp(&b.rel));
        let classes = vec![class_from(
            "gage",
            &format!("{GAGE}edge_policy: characteristic\n"),
        )];
        let c = edge_target_class(&nodes, &edges_of(&nodes), &classes);
        assert_eq!(c.violations.len(), 1, "{c:#?}");
        assert!(c.gates(&c.violations[0]), "a false edge is still false");
    }

    /// A policy on an empty `edges:` bounds nothing. Silence about the relationships
    /// outranks a statement about how to read them, or `edge_policy: exhaustive` on a class
    /// that has named none would forbid every edge its instances draw.
    #[test]
    fn a_policy_without_edges_still_licenses_everything() {
        let nodes = vec![
            node(
                ".yidam/corpus/reach/alpha.yml",
                "class: reach\nlinks:\n  - target: ../reach/beta.yml\n    relationship: whatever\n",
            ),
            node(".yidam/corpus/reach/beta.yml", "class: reach\nlinks: []\n"),
        ];
        let classes = vec![class_from("reach", "edges: []\nedge_policy: exhaustive\n")];
        assert!(unlicensed_edge(&nodes, &edges_of(&nodes), &classes).passed());
    }

    /// A policy the corpus coined is not one this check knows how to honour, and treating it
    /// as a closed vocabulary would gate on a misspelling. `yidam schema` publishes the enum,
    /// so the typo is underlined where it can be fixed as it is typed.
    #[test]
    fn an_unrecognized_policy_reads_as_unstated() {
        let (nodes, _) = gage_corpus(
            "class: gage\nlinks:\n  - target: ../concept/hydropeaking.yml\n    relationship: bears-on\n",
        );
        let classes = vec![
            class_from("gage", &format!("{GAGE}edge_policy: closed\n")),
            class_from("concept", "properties: []\nedges: []\n"),
        ];
        let c = unlicensed_edge(&nodes, &edges_of(&nodes), &classes);
        assert_eq!(c.violations.len(), 1);
        assert!(
            !c.gates(&c.violations[0]),
            "a typo must not close a vocabulary"
        );
    }

    /// Each half is read on its own: a class that declares properties and no edges has
    /// said nothing about edges, and must not have its links licensed against an empty
    /// list. This is the same trap `source_classes` documents, one field over.
    #[test]
    fn declaring_properties_says_nothing_about_edges() {
        let nodes = vec![
            node(
                ".yidam/corpus/reach/alpha.yml",
                "class: reach\nproperties:\n  datum: NAVD88\nlinks:\n  - target: ../reach/beta.yml\n    relationship: whatever\n",
            ),
            node(".yidam/corpus/reach/beta.yml", "class: reach\nlinks: []\n"),
        ];
        let classes = vec![class_from(
            "reach",
            "properties:\n  - name: datum\n    type: string\n",
        )];
        assert!(unlicensed_edge(&nodes, &edges_of(&nodes), &classes).passed());
        assert!(edge_target_class(&nodes, &edges_of(&nodes), &classes).passed());
        assert!(undeclared_property(&nodes, &classes, &NONE).passed());
    }

    #[test]
    fn a_relationship_the_class_does_not_declare_is_reported() {
        let (nodes, classes) = gage_corpus(
            "class: gage\nproperties:\n  parameter: \"00060\"\n  claim_tag: open\nlinks:\n  - target: ../concept/hydropeaking.yml\n    relationship: sourcs-from\n",
        );
        let c = unlicensed_edge(&nodes, &edges_of(&nodes), &classes);
        assert_eq!(c.violations.len(), 1);
        assert!(c.violations[0].detail.contains("`sourcs-from`"), "{c:#?}");
    }

    /// A link to the class file or into the catalog is a citation, not a relationship —
    /// the bootstrap skill says so, and requires the `instance-of` link that no class
    /// declares. Licensing those would report every instance in every corpus.
    #[test]
    fn structural_links_are_not_licensed_edges() {
        let (nodes, classes) = gage_corpus(
            "class: gage\nproperties:\n  parameter: \"00060\"\n  claim_tag: open\nlinks:\n  - target: ../gage.ont.yml\n    relationship: instance-of\n  - target: ../../catalog/usgs.md\n    relationship: sourced-from\n",
        );
        assert!(unlicensed_edge(&nodes, &edges_of(&nodes), &classes).passed());
        assert!(edge_target_class(&nodes, &edges_of(&nodes), &classes).passed());
    }

    /// A broken edge is `dangling-edge`'s finding, reported once. It resolves to no node,
    /// so it is not licensed here and is not reported twice.
    #[test]
    fn a_broken_edge_is_not_also_reported_as_unlicensed() {
        let (nodes, classes) = gage_corpus(
            "class: gage\nproperties:\n  parameter: \"00060\"\n  claim_tag: open\nlinks:\n  - target: ../concept/gone.yml\n    relationship: sourcs-from\n",
        );
        assert!(unlicensed_edge(&nodes, &edges_of(&nodes), &classes).passed());
        assert_eq!(dangling(&nodes).violations.len(), 1);
    }

    /// The finding no existing check could produce. `dangling-edge` catches an edge to
    /// nothing; an edge to the wrong thing resolves, traverses, and exports, and is false.
    #[test]
    fn an_edge_to_a_node_of_the_wrong_class_is_reported() {
        let mut nodes = vec![
            node(
                ".yidam/corpus/gage/outlet.yml",
                "class: gage\nproperties:\n  parameter: \"00060\"\n  claim_tag: open\nlinks:\n  - target: ../gage/bridge.yml\n    relationship: sources-from\n",
            ),
            node(".yidam/corpus/gage/bridge.yml", "class: gage\nlinks: []\n"),
        ];
        nodes.sort_by(|a, b| a.rel.cmp(&b.rel));
        let classes = vec![class_from("gage", GAGE)];
        let c = edge_target_class(&nodes, &edges_of(&nodes), &classes);
        assert_eq!(c.violations.len(), 1, "{c:#?}");
        assert!(c.violations[0].detail.contains("a gage"), "{c:#?}");
        // …and the relationship itself is declared, so it is not also unlicensed.
        assert!(unlicensed_edge(&nodes, &edges_of(&nodes), &classes).passed());
    }

    /// Two entries of one relationship may name one target, differing only in `description:`.
    /// The message names that class once, and in the order first declared (#2034).
    #[test]
    fn a_target_declared_twice_is_named_once() {
        let nodes = vec![
            node(
                ".yidam/corpus/report/a.yml",
                "class: report\nlinks:\n  - target: ../country/c.yml\n    relationship: reported-in\n",
            ),
            node(".yidam/corpus/country/c.yml", "class: country\nlinks: []\n"),
        ];
        let classes = vec![class_from(
            "report",
            "edges:\n  - relationship: reported-in\n    target: region\n    direction: out\n    description: first\n  - relationship: reported-in\n    target: basin\n    direction: out\n  - relationship: reported-in\n    target: region\n    direction: out\n    description: second\n",
        )];
        let c = edge_target_class(&nodes, &edges_of(&nodes), &classes);
        assert_eq!(c.violations.len(), 1, "{c:#?}");
        assert!(
            c.violations[0]
                .detail
                .contains("target `region` or `basin` and"),
            "{c:#?}"
        );
    }

    /// A declaration with no `target` has named no class, so it licenses any of them.
    #[test]
    fn a_declaration_naming_no_target_licenses_anything() {
        let nodes = vec![
            node(
                ".yidam/corpus/reach/alpha.yml",
                "class: reach\nlinks:\n  - target: ../gage/x.yml\n    relationship: relates-to\n",
            ),
            node(".yidam/corpus/gage/x.yml", "class: gage\nlinks: []\n"),
        ];
        let classes = vec![class_from(
            "reach",
            "edges:\n  - relationship: relates-to\n    direction: out\n",
        )];
        assert!(edge_target_class(&nodes, &edges_of(&nodes), &classes).passed());
    }

    /// A node `a/n` linking `b\x.yml`, in a directory holding what `files` says, and what
    /// `dangling-edge` reports for it (#1951).
    fn dangling_for_backslash_link(files: &[&str]) -> usize {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        std::fs::create_dir_all(a.join("b")).unwrap();
        let n = "class: a\nlinks:\n  - target: 'b\\x.yml'\n    relationship: cites\n";
        let mut nodes = vec![crate::corpus::Node::parse(a.join("n.yml"), "a/n.yml", n)];
        for f in files {
            std::fs::write(a.join(f), "class: a\n").unwrap();
            nodes.push(crate::corpus::Node::parse(
                a.join(f),
                format!("a/{f}"),
                "class: a\n",
            ));
        }
        dangling(&nodes).violations.len()
    }

    /// `\` is a separator on every platform, so `b\x.yml` is `a/b/x.yml` and nothing else.
    #[test]
    fn a_backslash_target_dangles_when_the_slashed_path_is_not_there() {
        assert_eq!(dangling_for_backslash_link(&["b/x.yml"]), 0);
        assert_eq!(dangling_for_backslash_link(&[]), 1);
    }

    /// The other side of the decision: a file whose name holds a `\` cannot be linked to, so
    /// a link at it is dangling when nothing sits at the slashed path, and is the slashed
    /// node when something does.
    #[cfg(unix)]
    #[test]
    fn a_file_named_with_a_backslash_cannot_be_linked_to() {
        assert_eq!(dangling_for_backslash_link(&["b\\x.yml"]), 1);
        assert_eq!(dangling_for_backslash_link(&["b\\x.yml", "b/x.yml"]), 0);
    }

    #[test]
    fn an_edge_key_outside_the_shape_is_reported() {
        let nodes = vec![node(
            ".yidam/corpus/reach/alpha.yml",
            "class: reach\nlinks:\n  - target: ../reach/beta.yml\n    relationship: permits\n    status: pending\n    note: fine\n",
        )];
        let c = edge_key_undeclared(&nodes, &edges_of(&nodes), &[]);
        assert_eq!(c.violations.len(), 1, "{c:#?}");
        assert!(c.violations[0].detail.contains("`status`"), "{c:#?}");
        assert_eq!(c.severity, Severity::Warn);
    }

    #[test]
    fn every_key_the_schema_names_is_clean() {
        let nodes = vec![node(
            ".yidam/corpus/reach/alpha.yml",
            "class: reach\nlinks:\n  - target: ../reach/beta.yml\n    relationship: permits\n    note: n\n    claim_tag: open\n    source: s\n",
        )];
        assert!(edge_key_undeclared(&nodes, &edges_of(&nodes), &[]).passed());
    }

    // ── link qualifiers (RFC-0097) ────────────────────────────────────────────

    /// An agency's links to a site and to a river, each entry as `links` writes it.
    fn permits(links: &str) -> Vec<Node> {
        vec![
            node(
                ".yidam/corpus/agency/a.yml",
                &format!("class: agency\nlinks:\n{links}"),
            ),
            node(".yidam/corpus/river/r.yml", "class: river\nlinks: []\n"),
            node(".yidam/corpus/site/s.yml", "class: site\nlinks: []\n"),
        ]
    }

    fn link(target: &str, extra: &str) -> String {
        format!("  - target: ../{target}.yml\n    relationship: permits\n{extra}")
    }

    fn declaring(name: &str, target: &str, direction: &str, qualifiers: &str) -> Class {
        class_from(
            name,
            &format!(
                "edges:\n  - relationship: permits\n    target: {target}\n    \
                 direction: {direction}\n    qualifiers: {qualifiers}\n"
            ),
        )
    }

    const STATUS: &str = "[{name: status, values: [pending, issued, denied]}]";

    fn details(c: &Check) -> Vec<&str> {
        c.violations.iter().map(|v| v.detail.as_str()).collect()
    }

    #[test]
    fn a_declared_value_and_an_absent_one_are_clean_from_either_end() {
        let nodes = permits(&format!(
            "{}{}",
            link("site/s", "    status: pending\n"),
            link("site/s", "")
        ));
        for classes in [
            vec![declaring("agency", "site", "out", STATUS)],
            vec![declaring("site", "agency", "in", STATUS)],
        ] {
            let edges = edges_of(&nodes);
            assert!(edge_qualifier_value(&nodes, &edges, &classes).passed());
            assert!(edge_key_undeclared(&nodes, &edges, &classes).passed());
        }
    }

    #[test]
    fn a_value_outside_the_set_and_one_not_a_string_are_errors() {
        let classes = [declaring("agency", "site", "out", STATUS)];
        for (written, says) in [
            ("pnding", "`status: pnding`, which is not one of"),
            ("Pending", "`status: Pending`, which is not one of"),
            ("3", "a `status` that is a number, not a string"),
            ("true", "a `status` that is a boolean, not a string"),
            ("[pending]", "a `status` that is a list, not a string"),
            ("", "an empty `status`"),
        ] {
            let nodes = permits(&link("site/s", &format!("    status: {written}\n")));
            let edges = edges_of(&nodes);
            let c = edge_qualifier_value(&nodes, &edges, &classes);
            assert_eq!(c.violations.len(), 1, "{written}: {c:#?}");
            assert!(c.gates(&c.violations[0]), "{written}");
            assert!(details(&c)[0].contains(says), "{written}: {c:#?}");
            assert!(
                details(&c)[0].contains("`denied`, `issued`, `pending`"),
                "{c:#?}"
            );
            // One mistake, one finding: the key itself is declared.
            assert!(edge_key_undeclared(&nodes, &edges, &classes).passed());
        }
    }

    /// `permits` toward a river declares nothing, so the same key there is still undeclared.
    #[test]
    fn a_key_declared_for_another_target_or_relationship_stays_undeclared() {
        let classes = [
            declaring("agency", "site", "out", STATUS),
            class_from("river", "edges: []\n"),
        ];
        let nodes = permits(&format!(
            "{}{}  - target: ../site/s.yml\n    relationship: visits\n    status: pending\n",
            link("river/r", "    status: pending\n"),
            link("site/s", "    status: pending\n    phase: one\n"),
        ));
        let edges = edges_of(&nodes);
        let c = edge_key_undeclared(&nodes, &edges, &classes);
        assert_eq!(c.violations.len(), 3, "{c:#?}");
        assert!(details(&c)[0].contains("../river/r.yml"), "{c:#?}");
        assert!(details(&c)[1].contains("`phase`"), "{c:#?}");
        assert!(details(&c)[2].contains("qualifier of `visits`"), "{c:#?}");
        assert!(edge_qualifier_value(&nodes, &edges, &classes).passed());
    }

    /// The two ends list different values: the class check reports it, and a link holding a
    /// value either end lists is not reported again.
    #[test]
    fn a_value_either_end_lists_is_allowed() {
        let classes = [
            declaring(
                "agency",
                "site",
                "out",
                "[{name: status, values: [pending]}]",
            ),
            declaring("site", "agency", "in", "[{name: status, values: [denied]}]"),
        ];
        let with = |v: &str| {
            let nodes = permits(&link("site/s", &format!("    status: {v}\n")));
            edge_qualifier_value(&nodes, &edges_of(&nodes), &classes)
                .violations
                .len()
        };
        assert_eq!((with("pending"), with("denied"), with("issued")), (0, 0, 1));
        assert_eq!(edge_qualifier_invalid(&classes).violations.len(), 1);
    }

    /// Values nobody can read judge no string, and a class nobody can read declares nothing
    /// that could be called missing.
    #[test]
    fn a_broken_declaration_is_not_reported_again_on_every_link() {
        let nodes = permits(&link("site/s", "    status: pending\n"));
        let edges = edges_of(&nodes);
        let unread = [declaring("agency", "site", "out", "[{name: status}]")];
        assert!(edge_qualifier_value(&nodes, &edges, &unread).passed());
        assert!(edge_key_undeclared(&nodes, &edges, &unread).passed());
        assert_eq!(edge_qualifier_invalid(&unread).violations.len(), 1);

        let malformed = [Class::parse(
            ".yidam/corpus/site.ont.yml",
            "label: \"unclosed\nedges: []\n",
        )];
        assert!(malformed[0].malformed.is_some());
        assert!(edge_key_undeclared(&nodes, &edges, &malformed).passed());
    }

    /// A dangling link has no class to land on, so any declaration of its relationship covers
    /// it, and its value is still held to the set.
    #[test]
    fn a_dangling_link_is_held_to_the_declarations_of_its_relationship() {
        let classes = [declaring("agency", "site", "out", STATUS)];
        let nodes = permits(&link("site/gone", "    status: pnding\n"));
        let edges = edges_of(&nodes);
        assert_eq!(
            edge_qualifier_value(&nodes, &edges, &classes)
                .violations
                .len(),
            1
        );
        assert!(edge_key_undeclared(&nodes, &edges, &classes).passed());
    }
}
