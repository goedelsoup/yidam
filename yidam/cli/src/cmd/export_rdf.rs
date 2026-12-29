use anyhow::{Context, Result};
use oxrdf::{Graph, Literal, NamedNode, NamedNodeRef, Triple};
use serde_json::json;
use std::collections::BTreeMap;

use super::export::unix_to_iso;
use crate::model::{corpus_nodes, DomainModel};

/// The ontology namespace — an origin this project demonstrably owns.
///
/// It was `https://yidam.dev/ontology#` and that domain does not resolve: `curl` answers 000,
/// not 404. It shipped in every corpus's exported triples, which makes it worse than a dead
/// link — an unowned namespace already published in other people's data is registrable by a
/// stranger, who would then be authoritative for terms this project minted (RFC-0032 §2).
///
/// `goedelsoup.github.io/yidam` was where the docs site was served when this was chosen. The site
/// has since moved to `yidam.goedelsoup.io/docs` and **the namespace has not moved with it**: it is
/// an identifier in triples people have already exported, and a second one would split their graphs.
/// The old origin is still this project's, and redirects to the new one. No page describes these
/// terms yet, so the URIs resolve to a 404. The gate below asserts *ownership* rather than
/// resolution, deliberately, because a check keyed on an artifact that does not exist yet goes
/// red the day it lands and teaches everyone to ignore it.
const YIDAM_NS: &str = "https://goedelsoup.github.io/yidam/ontology#";

/// Every prefix a subject or predicate this exporter mints is allowed to have.
///
/// `urn:yidam:` for identity, the namespace above for terms. Read by
/// `every_minted_iri_is_owned_or_a_urn`, which is the guard RFC-0032 §2 asks for: the export
/// already tests *other people's* alignment IRIs for a scheme it can dereference and never
/// applied that test to its own.
///
/// **Written as a literal, and deliberately not built from [`YIDAM_NS`].** The first version of
/// this list was `&["urn:yidam:", YIDAM_NS]`, which is vacuous: moving the namespace back to
/// `https://yidam.dev/` moved the allow-list with it and the guard stayed green. A guard whose
/// notion of *allowed* is derived from the value under test passes by construction. Mutation
/// testing is what found it, which is the second time in this file's history that a check had to
/// be broken on purpose before it was worth its green.
///
/// The cost is that moving to a different owned origin means editing two places. That is the
/// right cost: *is this origin ours* is a claim a person makes, not one a constant can.
///
/// Test-only: it is an assertion about the constant above, not an input to the export. It lives
/// here rather than in the test module so that a reader changing [`YIDAM_NS`] sees the claim they
/// are also making.
#[cfg(test)]
const MINTED_PREFIXES: &[&str] = &["urn:yidam:", "https://goedelsoup.github.io/"];
const OWL_NS: &str = "http://www.w3.org/2002/07/owl#";
const RDFS_NS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const RDF_NS: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const SKOS_NS: &str = "http://www.w3.org/2004/02/skos/core#";
const PROV_NS: &str = "http://www.w3.org/ns/prov#";
const XSD_NS: &str = "http://www.w3.org/2001/XMLSchema#";

/// The corpus mapped to RDF terms — the shared intermediate both the Turtle
/// and JSON-LD serializers consume, so the two outputs cannot drift.
/// A class's foundational alignment, as RDF needs it.
///
/// Both halves reach the graph. `ontology` and `ty` become literals unconditionally, so a
/// corpus that declared an alignment without looking up an IRI still exports the fact that it
/// did — which `bfo_anchor:` never managed, being a bare URI with nowhere to say *which*
/// ontology it came from and no UFO form at all. `iri` becomes `skos:exactMatch` when the
/// class supplies one.
#[derive(Clone)]
struct Alignment {
    ontology: String,
    ty: String,
    iri: Option<String>,
}

/// Read `foundational_type:`, falling back to the retired `bfo_anchor:` for one release.
///
/// The fallback exists because #613 found the two had never been connected: bootstrap wrote
/// `foundational_type:` (when it was not telling authors to write `bfo_type:`) and this
/// export read `bfo_anchor:`, so no corpus could satisfy both. Any corpus that guessed
/// `bfo_anchor:` from the old `domain-computer.md` still exports, and `lint` now names the
/// field so the repair is visible rather than silent.
fn alignment_of(content: &str) -> Option<Alignment> {
    let v = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(content).ok()?;
    let ft = &v["foundational_type"];
    if let Some(ontology) = ft["ontology"].as_str() {
        return Some(Alignment {
            ontology: ontology.to_string(),
            ty: ft["type"].as_str().unwrap_or_default().to_string(),
            iri: ft["iri"].as_str().map(str::to_string),
        });
    }
    v["bfo_anchor"].as_str().map(|anchor| Alignment {
        ontology: "bfo".to_string(),
        ty: String::new(),
        iri: Some(anchor.to_string()),
    })
}

/// The other names a thing goes by, split by the SKOS property each one is written as
/// (RFC-0076 §5): `skos:altLabel` for an alias with no kind or kind `abbreviation`,
/// `skos:hiddenLabel` for a `former` one. Each is the name as written, in the order the lint keeps
/// them, so both serialisations read the same list.
#[derive(Default)]
struct Names {
    alt: Vec<String>,
    hidden: Vec<String>,
}

impl Names {
    fn of(kept: Vec<crate::corpus::KeptAlias>) -> Self {
        let mut names = Self::default();
        for a in kept {
            match a.kind {
                Some(yidam_core::alias::AliasKind::Former) => names.hidden.push(a.name),
                Some(yidam_core::alias::AliasKind::Abbreviation) | None => names.alt.push(a.name),
            }
        }
        names
    }
}

struct RdfView {
    dataset_iri: String,
    domain: String,
    commit: String,
    /// `None` for a projection, whose genesis is the host repository's (RFC-0064 §2.2): the
    /// bundle and `status` say `null` there, and a `genesisDate` of `"unknown"` is a malformed
    /// date to anyone reading the graph.
    genesis: Option<String>,
    generated_at_iso: String,
    /// class name → its declared foundational alignment, when it has one.
    classes: BTreeMap<String, Option<Alignment>>,
    /// class name → its own aliases. A class's names are not its instances' (RFC-0076 §1).
    class_names: BTreeMap<String, Names>,
    instances: Vec<RdfInstance>,
    /// Relationship names (beyond the plain "link") in use, for property decls.
    relationships: Vec<String>,
    /// Link targets that resolve to no known instance; typed `owl:Thing`.
    unresolved: Vec<String>,
}

struct RdfInstance {
    iri: String,
    class: String,
    label: String,
    description: String,
    /// The node's own `aliases:` and its class's `alias_properties:` values.
    names: Names,
    /// (target IRI, property local name — "linksTo" or a sanitized relationship)
    links: Vec<(String, String)>,
}

/// The RDF subject for one node: a `urn:yidam:` name, never a `yidam://` IRI.
///
/// Three things were wrong with `yidam://corpus/{id}`. No RDF consumer can dereference the
/// scheme; the authority slot held the collection kind `corpus` rather than a corpus, so two
/// corpora holding `concept/foo` minted the *same subject* and merging their triples silently
/// conflated two nodes; and it was a fourth hand-built spelling of an id.
///
/// So the name is built by [`yidam_core::uri::render_reference`] — the one place an identifier is
/// built — and re-schemed. `yidam://<corpus>/node/<class>/<name>` becomes
/// `urn:yidam:<corpus>/node/<class>/<name>`. That is a transformation of the rendered form rather
/// than a second assembly from parts, which is the distinction RFC-0032 §4.6 is about: one
/// renderer, and a scheme swap on its output.
///
/// **A locator where the corpus declares a base, a URN where it does not.** RFC-0032 §4.2: a
/// subject is what a stranger reads, so under a top-level `public_base` (RFC-0027 §5) it is
/// `<base>/node/<class>/<name>`, built by [`yidam_core::uri::render_locator`] and not assembled
/// here (#2290). Without one it is the URN, unchanged.
///
/// **Only a node this corpus owns is placed under its base.** A locator under a base asserts that
/// the base's publisher serves the node. A dependency's node, and a catalog entry, are not the
/// host's to assert: the lock records no base for a dependency (RFC-0027 §5), and the host's
/// would be false. Both keep the URN, which names without placing (RFC-0032 §4.2 *Dependency
/// subjects*). A link from a host node to one of them is therefore rendered exactly as it is
/// without a base, so declaring `public_base` moves the host's own subjects and the edges between
/// them together and never turns a foreign edge into a claim of ownership.
fn instance_iri(corpus: &str, public_base: Option<&str>, id: &str) -> String {
    let reference = reference_for(corpus, id);
    match public_base {
        Some(base) if is_owned_node(&reference) => {
            yidam_core::uri::render_locator(base, &reference)
        }
        _ => urn_of(&reference),
    }
}

/// Whether `reference` names a node inside this corpus: a node kind whose path does not leave it.
/// [`reference_for`] keeps an escaping target (`../../tonpa/<pkg>/…`, which is how a link into a
/// dependency reads) as a node with its `..` intact, so the segment is the test.
fn is_owned_node(reference: &yidam_core::uri::Reference) -> bool {
    reference.kind == yidam_core::uri::Kind::Node
        && !reference.path.split('/').any(|segment| segment == "..")
}

/// A link target as a reference, which is not always a node.
///
/// [`link_target`](crate::corpus::link_target) returns a target verbatim when it
/// escapes the corpus directory, and every such target in the measured corpora is one shape:
/// `../../catalog/<file>.md` — 37 of 185 subjects in one corpus and 18 of 810 in another, 55 in
/// total, all of them catalog entries. Minting those as nodes produced
/// `urn:yidam:<hash>/node/../../catalog/x.md`: a subject with relative path segments inside it,
/// claiming to be a node, for a thing that is a catalog entry.
///
/// RFC-0032's grammar already has the `catalog` kind for this, so the fix is to use it rather than
/// to invent an escape. Nothing else escapes — the measurement found exactly one shape — so this
/// is complete rather than a first case.
fn reference_for(corpus: &str, target: &str) -> yidam_core::uri::Reference {
    let (kind, path) = match target.rsplit_once("catalog/") {
        Some((prefix, entry)) if prefix.contains("..") || prefix.is_empty() => (
            yidam_core::uri::Kind::Catalog,
            entry.strip_suffix(".md").unwrap_or(entry).to_string(),
        ),
        _ => (yidam_core::uri::Kind::Node, target.to_string()),
    };
    yidam_core::uri::Reference {
        corpus: Some(corpus.to_string()),
        kind,
        path,
        rev: None,
        fragment: None,
    }
}

/// What names the corpus in a subject: the genesis hash, short.
///
/// **The declared package name was the first answer and it was wrong**, which measuring found
/// before this shipped: zero of the sixteen corpora with tracked nodes declare one — none of them
/// has a `.yidam/tonpa.toml` at all — so every subject would have carried the same fallback and
/// two corpora holding `concept/foo` would still have minted the same subject. The fix for §2
/// would have left §2 in place.
///
/// Twelve hex characters, because a subject is read by machines and a full 40 in every triple buys
/// nothing; git's own collision margin at twelve is far beyond the number of corpora that will
/// ever exist. It is a slug by construction, so it needs no escaping and
/// `reference_conforms` holds for every subject this exporter mints.
///
/// The readable name still belongs in an identifier a person types — that is RFC-0032 §4.5 and it
/// is unchanged. The two are different jobs, which is the same split §4.2 makes between an
/// identifier and a locator.
fn corpus_component(model: &DomainModel) -> Result<String> {
    // `corpus_id` is twelve characters of the genesis hash for an authored corpus, and the
    // producer's declared id for a projection (RFC-0064 §2.2).
    match &model.provenance.corpus_id {
        Some(id) => Ok(id.clone()),
        // Refused rather than substituted. A constant here — `local`, `unknown`, anything —
        // is the same string for every corpus that reaches this branch, so two of them merged
        // into one triple store would conflate their nodes: exactly the defect §2 is about,
        // reintroduced by the code that fixes it. An export that stops is recoverable; a
        // published subject that silently names another corpus's node is not.
        //
        // The branch is reachable, and by two different routes. A repository with no root
        // commit to name — an empty one, a shallow clone without it — and a corpus that is a
        // *directory inside* a repository rather than one itself, which is #792: git walks up,
        // so every corpus nested in one host was handed the host's genesis and the four under
        // `examples/` all minted `urn:yidam:094509a128f4`.
        //
        // The message has to name both, because the older wording ("git answered nothing")
        // is false for the second and its advice — "pass --root" — is what the person just
        // did. A refusal that describes the wrong cause sends them somewhere there is
        // nothing to find.
        None => anyhow::bail!(
            "the RDF export names its subjects with this corpus's own genesis commit, and \
             this corpus has none. Either it is not a git repository, or it is a directory \
             inside one — in which case git answers with the enclosing repository, whose \
             genesis names a different corpus and is shared by every corpus nested in it. \
             Every other format works without this; RDF does not, because a subject that \
             cannot say which corpus it belongs to conflates nodes when two corpora are \
             merged into one store. Give the corpus a repository of its own — `git init` in \
             it, or copy it out with `yidam clone` — or export a format that does not name \
             subjects."
        ),
    }
}

/// A rendered identifier, re-schemed as a URN.
///
/// `yidam://` is not a registered scheme and nothing dereferences it. `urn:` is, and a URN is
/// the correct shape for a name that is deliberately *not* a location — which is what an
/// identifier that must survive a `.yiz` tarball, a private corpus and an offline clone is.
/// RFC-0032 considered and rejected `urn:yidam:` as the *primary* form, for reasons about client
/// familiarity that do not apply to an RDF subject; this is the one job it named a URN as better
/// at than either alternative.
fn urn_of(reference: &yidam_core::uri::Reference) -> String {
    let rendered = yidam_core::uri::render_reference(reference);
    match rendered.strip_prefix("yidam://") {
        Some(rest) => format!("urn:yidam:{rest}"),
        // Unreachable for a reference carrying a corpus, which every caller here supplies. Not
        // an `expect`: an export that panicked on a corpus it could not name would be a worse
        // failure than one that names it a little less well.
        None => format!("urn:yidam:{rendered}"),
    }
}

/// Relationship → RDF property local name: "causes" → "causes",
/// "relates to" → "relatesTo". Anything unusable falls back to "linksTo".
fn property_local_name(relationship: &str) -> String {
    let mut out = String::new();
    let mut upper_next = false;
    for ch in relationship.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(if upper_next {
                ch.to_ascii_uppercase()
            } else {
                ch
            });
            upper_next = false;
        } else {
            upper_next = !out.is_empty();
        }
    }
    if out.is_empty() || relationship == "link" {
        "linksTo".to_string()
    } else {
        out
    }
}

fn build_view(model: &DomainModel, public_base: Option<&str>) -> Result<RdfView> {
    let corpus = corpus_component(model)?;
    let nodes = corpus_nodes(model);
    let known: std::collections::HashSet<&str> = nodes.iter().map(|n| n.id.as_str()).collect();

    let mut classes: BTreeMap<String, Option<Alignment>> = BTreeMap::new();
    let mut class_names: BTreeMap<String, Names> = BTreeMap::new();
    let mut read_classes = Vec::new();
    for cls in &model.classes {
        let name = crate::model::file_stem(&cls.filename)
            .trim_end_matches(".ont")
            .to_string();
        let content = String::from_utf8_lossy(&cls.content);
        classes.insert(name.clone(), alignment_of(&content));
        let read = crate::corpus::Class::parse(cls.filename.clone(), content.into_owned());
        class_names.insert(name, Names::of(read.kept_aliases()));
        read_classes.push(read);
    }

    let by_name = crate::cmd::lint::checks::classes_by_name(&read_classes);

    let mut relationships: BTreeMap<String, ()> = BTreeMap::new();
    let mut unresolved: BTreeMap<String, ()> = BTreeMap::new();
    let mut instances = Vec::new();
    for (node, file) in nodes.iter().zip(&model.instances) {
        // Instances may belong to classes with no .ont.yml on disk yet;
        // the class still exists in RDF.
        classes.entry(node.class.clone()).or_insert(None);
        let links = node
            .links
            .iter()
            .map(|(target, relationship)| {
                if !known.contains(target.as_str()) {
                    // The IRI, not the id: `build_graph` and the JSON-LD renderer both read
                    // this and neither can see the package name, so re-deriving it there would
                    // mean two more places that build an identifier.
                    unresolved.insert(instance_iri(&corpus, public_base, target), ());
                }
                let prop = property_local_name(relationship);
                if prop != "linksTo" {
                    relationships.insert(prop.clone(), ());
                }
                (instance_iri(&corpus, public_base, target), prop)
            })
            .collect();
        instances.push(RdfInstance {
            iri: instance_iri(&corpus, public_base, &node.id),
            class: node.class.clone(),
            label: node.label.clone(),
            description: node.description.clone(),
            names: Names::of(
                crate::corpus::Node::parse(
                    std::path::PathBuf::new(),
                    file.rel.clone(),
                    String::from_utf8_lossy(&file.content).into_owned(),
                )
                .kept_aliases(by_name.get(node.class.as_str()).copied()),
            ),
            links,
        });
    }

    Ok(RdfView {
        // The dataset is the corpus itself, so it is named the same way its nodes are. It was
        // `yidam://corpus` — a bare authority, identical for every corpus that ever exported.
        dataset_iri: format!("urn:yidam:{corpus}"),
        domain: model.provenance.domain.clone(),
        commit: model.provenance.commit.clone(),
        genesis: model
            .provenance
            .generated_by
            .is_none()
            .then(|| model.provenance.genesis.clone()),
        generated_at_iso: unix_to_iso(model.provenance.generated_at),
        classes,
        class_names,
        instances,
        relationships: relationships.into_keys().collect(),
        unresolved: unresolved.into_keys().collect(),
    })
}

/// `skos:altLabel` and `skos:hiddenLabel` triples for `names`, plain literals as `rdfs:label` is.
fn insert_names(
    insert: &mut impl FnMut(&NamedNode, &NamedNode, oxrdf::Term),
    subject: &NamedNode,
    names: &Names,
) -> Result<()> {
    for (local, list) in [("altLabel", &names.alt), ("hiddenLabel", &names.hidden)] {
        let predicate = NamedNode::new(format!("{SKOS_NS}{local}"))?;
        for name in list {
            insert(
                subject,
                &predicate,
                Literal::new_simple_literal(name).into(),
            );
        }
    }
    Ok(())
}

/// Set `skos:altLabel` and `skos:hiddenLabel` on a JSON-LD object: a string for one name, an array
/// for several, nothing for none.
fn set_names(obj: &mut serde_json::Value, names: &Names) {
    for (key, list) in [
        ("skos:altLabel", &names.alt),
        ("skos:hiddenLabel", &names.hidden),
    ] {
        match list.as_slice() {
            [] => {}
            [one] => obj[key] = json!(one),
            many => obj[key] = json!(many),
        }
    }
}

fn build_graph(view: &RdfView) -> Result<Graph> {
    let mut graph = Graph::default();
    let node = |iri: &str| NamedNode::new(iri).with_context(|| format!("invalid IRI: {iri}"));
    let yidam = |local: &str| node(&format!("{YIDAM_NS}{local}"));
    let a = NamedNodeRef::new(&format!("{RDF_NS}type"))?.into_owned();
    let rdfs_label = node(&format!("{RDFS_NS}label"))?;
    let mut insert = |s: &NamedNode, p: &NamedNode, o: oxrdf::Term| {
        graph.insert(&Triple::new(s.clone(), p.clone(), o));
    };

    // Ontology header + provenance
    let dataset = node(&view.dataset_iri)?;
    insert(&dataset, &a, node(&format!("{OWL_NS}Ontology"))?.into());
    insert(
        &dataset,
        &rdfs_label,
        Literal::new_simple_literal(&view.domain).into(),
    );
    insert(
        &dataset,
        &node(&format!("{PROV_NS}generatedAtTime"))?,
        Literal::new_typed_literal(&view.generated_at_iso, node(&format!("{XSD_NS}dateTime"))?)
            .into(),
    );
    insert(
        &dataset,
        &yidam("commit")?,
        Literal::new_simple_literal(&view.commit).into(),
    );
    if let Some(genesis) = &view.genesis {
        insert(
            &dataset,
            &yidam("genesisDate")?,
            Literal::new_simple_literal(genesis).into(),
        );
    }

    // Classes
    for (class, align) in &view.classes {
        let class_node = yidam(class)?;
        insert(&class_node, &a, node(&format!("{OWL_NS}Class"))?.into());
        insert(
            &class_node,
            &rdfs_label,
            Literal::new_simple_literal(class).into(),
        );
        if let Some(names) = view.class_names.get(class) {
            insert_names(&mut insert, &class_node, names)?;
        }
        if let Some(align) = align {
            if !align.ontology.is_empty() {
                insert(
                    &class_node,
                    &yidam("foundationalOntology")?,
                    Literal::new_simple_literal(&align.ontology).into(),
                );
            }
            if !align.ty.is_empty() {
                insert(
                    &class_node,
                    &yidam("foundationalType")?,
                    Literal::new_simple_literal(&align.ty).into(),
                );
            }
            // Only an absolute IRI can be an `exactMatch` object. A class that wrote
            // something else into `iri:` gets it as a literal rather than a parse failure —
            // the alignment is still worth exporting, and `lint` is where a malformed IRI
            // is somebody's to fix.
            if let Some(iri) = &align.iri {
                if iri.starts_with("http") {
                    insert(
                        &class_node,
                        &node(&format!("{SKOS_NS}exactMatch"))?,
                        node(iri)?.into(),
                    );
                } else {
                    insert(
                        &class_node,
                        &yidam("foundationalIri")?,
                        Literal::new_simple_literal(iri).into(),
                    );
                }
            }
        }
    }

    // Properties: linksTo plus each named relationship as a subproperty
    let links_to = yidam("linksTo")?;
    insert(
        &links_to,
        &a,
        node(&format!("{OWL_NS}ObjectProperty"))?.into(),
    );
    for rel in &view.relationships {
        let prop = yidam(rel)?;
        insert(&prop, &a, node(&format!("{OWL_NS}ObjectProperty"))?.into());
        insert(
            &prop,
            &node(&format!("{RDFS_NS}subPropertyOf"))?,
            links_to.clone().into(),
        );
    }

    // Instances
    for inst in &view.instances {
        let subject = node(&inst.iri)?;
        insert(&subject, &a, yidam(&inst.class)?.into());
        if !inst.label.is_empty() {
            insert(
                &subject,
                &rdfs_label,
                Literal::new_simple_literal(&inst.label).into(),
            );
        }
        if !inst.description.is_empty() {
            insert(
                &subject,
                &node(&format!("{SKOS_NS}definition"))?,
                Literal::new_simple_literal(&inst.description).into(),
            );
        }
        insert_names(&mut insert, &subject, &inst.names)?;
        for (target_iri, prop) in &inst.links {
            insert(&subject, &yidam(prop)?, node(target_iri)?.into());
        }
    }

    // Unresolved targets exist as owl:Thing so links stay dereferenceable
    for target in &view.unresolved {
        let subject = node(target)?;
        insert(&subject, &a, node(&format!("{OWL_NS}Thing"))?.into());
        insert(
            &subject,
            &node(&format!("{RDFS_NS}comment"))?,
            Literal::new_simple_literal("unresolved link target").into(),
        );
    }

    Ok(graph)
}

/// Serialize the corpus as Turtle. Example SPARQL over the output —
/// "all nodes of class concept":
///
/// ```sparql
/// PREFIX yidam: <https://yidam.dev/ontology#>
/// SELECT ?node ?label WHERE { ?node a yidam:concept ; rdfs:label ?label . }
/// ```
pub(crate) fn render_rdf_turtle(model: &DomainModel, public_base: Option<&str>) -> Result<String> {
    let graph = build_graph(&build_view(model, public_base)?)?;
    let mut serializer = oxttl::TurtleSerializer::new()
        .with_prefix("yidam", YIDAM_NS)?
        .with_prefix("owl", OWL_NS)?
        .with_prefix("rdfs", RDFS_NS)?
        .with_prefix("skos", SKOS_NS)?
        .with_prefix("prov", PROV_NS)?
        .with_prefix("xsd", XSD_NS)?
        .for_writer(Vec::new());
    // `Graph::iter` walks interned ids, and oxrdf's interner hashes with a
    // per-process `RandomState`, so its order changes every run (#2145).
    // Sort by the N-Triples form of each term so one corpus always writes
    // one file; oxttl folds the now-adjacent subjects and predicates into
    // `;` and `,` lists. The graph holds no blank nodes, so the key is total.
    let mut triples: Vec<_> = graph.iter().collect();
    triples.sort_by_cached_key(|t| {
        (
            t.subject.to_string(),
            t.predicate.as_str().to_owned(),
            t.object.to_string(),
        )
    });
    for triple in triples {
        serializer.serialize_triple(triple)?;
    }
    let bytes = serializer.finish()?;
    Ok(String::from_utf8(bytes)?)
}

/// Serialize the corpus as JSON-LD (a `@graph` document with a `@context`
/// mapping the same vocabulary the Turtle output uses).
pub(crate) fn render_rdf_jsonld(model: &DomainModel, public_base: Option<&str>) -> Result<String> {
    let view = build_view(model, public_base)?;

    let mut graph = vec![json!({
        "@id": view.dataset_iri,
        "@type": "owl:Ontology",
        "rdfs:label": view.domain,
        "prov:generatedAtTime": {"@value": view.generated_at_iso, "@type": "xsd:dateTime"},
        "yidam:commit": view.commit,
    })];
    if let Some(genesis) = &view.genesis {
        graph[0]["yidam:genesisDate"] = json!(genesis);
    }

    for (class, align) in &view.classes {
        let mut obj = json!({
            "@id": format!("yidam:{class}"),
            "@type": "owl:Class",
            "rdfs:label": class,
        });
        if let Some(names) = view.class_names.get(class) {
            set_names(&mut obj, names);
        }
        if let Some(align) = align {
            if !align.ontology.is_empty() {
                obj["yidam:foundationalOntology"] = json!(align.ontology);
            }
            if !align.ty.is_empty() {
                obj["yidam:foundationalType"] = json!(align.ty);
            }
            if let Some(iri) = &align.iri {
                if iri.starts_with("http") {
                    obj["skos:exactMatch"] = json!({"@id": iri});
                } else {
                    obj["yidam:foundationalIri"] = json!(iri);
                }
            }
        }
        graph.push(obj);
    }

    graph.push(json!({
        "@id": "yidam:linksTo",
        "@type": "owl:ObjectProperty",
    }));
    for rel in &view.relationships {
        graph.push(json!({
            "@id": format!("yidam:{rel}"),
            "@type": "owl:ObjectProperty",
            "rdfs:subPropertyOf": {"@id": "yidam:linksTo"},
        }));
    }

    for inst in &view.instances {
        let mut obj = json!({
            "@id": inst.iri,
            "@type": format!("yidam:{}", inst.class),
        });
        if !inst.label.is_empty() {
            obj["rdfs:label"] = json!(inst.label);
        }
        if !inst.description.is_empty() {
            obj["skos:definition"] = json!(inst.description);
        }
        set_names(&mut obj, &inst.names);
        for (target_iri, prop) in &inst.links {
            let key = format!("yidam:{prop}");
            let entry = json!({"@id": target_iri});
            match obj.get_mut(&key) {
                Some(serde_json::Value::Array(arr)) => arr.push(entry),
                Some(existing) => {
                    let prev = existing.take();
                    obj[&key] = json!([prev, entry]);
                }
                None => obj[&key] = entry,
            }
        }
        graph.push(obj);
    }

    for target in &view.unresolved {
        graph.push(json!({
            "@id": target,
            "@type": "owl:Thing",
            "rdfs:comment": "unresolved link target",
        }));
    }

    let doc = json!({
        "@context": {
            "yidam": YIDAM_NS,
            "owl": OWL_NS,
            "rdfs": RDFS_NS,
            "skos": SKOS_NS,
            "prov": PROV_NS,
            "xsd": XSD_NS,
        },
        "@graph": graph,
    });
    Ok(serde_json::to_string_pretty(&doc)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{InstanceFile, OntClass, Provenance, RenderedViews};

    fn test_model() -> DomainModel {
        DomainModel {
            classes: vec![OntClass {
                filename: "concept.ont.yml".into(),
                content:
                    b"class: concept\nbfo_anchor: http://purl.obolibrary.org/obo/BFO_0000001\n"
                        .to_vec(),
            }],
            instances: vec![
                InstanceFile::new(
                    "concept/alpha.yml",
                    b"class: concept\nlabel: Alpha\ndescription: \"First, with \\\"quotes\\\".\"\n\
                               links:\n  - target: gamma.yml\n    relationship: causes\n\
                               \x20 - target: missing.yml\n"
                        .to_vec(),
                ),
                InstanceFile::new(
                    "concept/gamma.yml",
                    b"class: concept\nlabel: Gamma\nlinks: []\n".to_vec(),
                ),
            ],
            skills: vec![],
            decisions: vec![],
            roles: Vec::new(),
            index: None,
            provenance: Provenance {
                genesis_hash: Some("abcdef012345deadbeef".into()),
                corpus_id: Some("abcdef012345".into()),
                ..crate::model::test_provenance()
            },
            rendered: RenderedViews {
                corpus_index: String::new(),
                graph_check: String::new(),
                decisions_log: String::new(),
                skills_index: String::new(),
            },
        }
    }

    /// Every namespace this exporter does **not** mint, and is right not to.
    ///
    /// A guard that allowed anything would pass, so the foreign set is listed and the assertion
    /// below is over what is left: an IRI that is neither one of these nor one of ours is a
    /// namespace somebody invented in passing.
    const FOREIGN_NS: &[&str] = &[OWL_NS, RDFS_NS, RDF_NS, SKOS_NS, PROV_NS, XSD_NS];

    /// Every IRI in the output, or only the ones this exporter *mints*.
    ///
    /// The distinction is the difference between the two guards below, and getting it wrong is
    /// how the first draft of `every_minted_iri_is_owned_or_a_urn` failed: it flagged
    /// `http://purl.obolibrary.org/obo/BFO_0000001`, which a corpus declared as a foundational
    /// alignment. A `skos:exactMatch` object is *by definition* a foreign ontology's IRI — that
    /// is what an alignment is — so ownership cannot be asserted over objects.
    ///
    /// Subjects and predicates are ours: a subject is a thing this corpus is speaking about and a
    /// predicate is either a term we minted or a standard one. The scheme guard runs over
    /// everything, because *no* IRI in the output should be in a scheme nothing resolves.
    fn iris_of(ttl: &str, minted_only: bool) -> Vec<String> {
        let triples: Vec<_> = oxttl::TurtleParser::new()
            .for_reader(ttl.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .expect("valid Turtle");
        assert!(!triples.is_empty(), "the scan read no triples at all");
        let mut out = Vec::new();
        for triple in &triples {
            out.push(triple.subject.to_string());
            out.push(triple.predicate.as_str().to_string());
            if !minted_only {
                if let oxrdf::Term::NamedNode(n) = &triple.object {
                    out.push(n.as_str().to_string());
                }
            }
        }
        out.iter()
            .map(|s| s.trim_start_matches('<').trim_end_matches('>').to_string())
            .filter(|s| s.contains(':'))
            .collect()
    }

    /// No emitted IRI is in a scheme nothing can dereference.
    ///
    /// This is RFC-0032 §2 as a test. The export already applied the equivalent check to *other
    /// people's* alignment IRIs — `iri.starts_with("http")`, demoting anything else to a literal
    /// — and never applied it to its own subjects, which were `yidam://corpus/<class>/<name>`
    /// in a scheme no consumer resolves and with no corpus component, so two corpora holding
    /// `concept/foo` minted the same subject.
    ///
    /// Mutation-checked by putting `yidam://corpus` back: see
    /// `the_scheme_guard_catches_the_form_it_replaced`.
    #[test]
    fn no_emitted_iri_is_in_an_unresolvable_scheme() {
        let ttl = render_rdf_turtle(&test_model(), None).unwrap();
        for iri in iris_of(&ttl, false) {
            let scheme = iri.split(':').next().unwrap_or_default();
            assert!(
                matches!(scheme, "http" | "https" | "urn"),
                "emitted IRI in scheme {scheme:?}, which no RDF consumer resolves: {iri}"
            );
        }

        // And the same over JSON-LD, whose `@id`s are the same identifiers through a second
        // serializer. Both consume one `RdfView`, and a guard reading only one of them would
        // pass while the other drifted — which is the whole reason that intermediate exists.
        let jsonld = render_rdf_jsonld(&test_model(), None).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&jsonld).unwrap();
        // An `@id` may be a *compact* IRI — `yidam:concept` — which is a CURIE resolved through
        // `@context`, not a scheme. The first draft of this guard read `yidam:concept` as scheme
        // `yidam` and failed. Expanding through the context first is the stronger check anyway,
        // because it also asserts that what the prefix expands *to* is resolvable.
        let context = doc["@context"].as_object().expect("a JSON-LD @context");
        let expand = |s: &str| -> String {
            match s.split_once(':') {
                Some((prefix, local)) => match context.get(prefix).and_then(|v| v.as_str()) {
                    Some(ns) => format!("{ns}{local}"),
                    None => s.to_string(),
                },
                None => s.to_string(),
            }
        };
        let mut ids = 0usize;
        let mut check = |s: &str| {
            let full = expand(s);
            let scheme = full.split(':').next().unwrap_or_default();
            assert!(
                matches!(scheme, "http" | "https" | "urn"),
                "JSON-LD @id in scheme {scheme:?}: {s} (expands to {full})"
            );
            ids += 1;
        };
        fn walk(v: &serde_json::Value, check: &mut impl FnMut(&str)) {
            match v {
                serde_json::Value::Object(map) => {
                    for (k, inner) in map {
                        if k == "@id" {
                            if let Some(s) = inner.as_str() {
                                check(s);
                            }
                        }
                        walk(inner, check);
                    }
                }
                serde_json::Value::Array(items) => items.iter().for_each(|i| walk(i, check)),
                _ => {}
            }
        }
        // `@graph` holds every node *and* the dataset — the ontology object is the first entry
        // there, not a top-level `@id`. Walking the document root instead would read `@context`'s
        // namespace values as identifiers.
        walk(&doc["@graph"], &mut check);
        assert!(ids >= 3, "only {ids} @id(s) examined in the JSON-LD");
    }

    /// And every IRI this exporter mints is under an origin the project owns, or a URN.
    ///
    /// The scheme test above would pass a namespace at someone else's `https://` origin. This is
    /// the other half: `yidam.dev` was NXDOMAIN and shipping in every corpus's triples, which
    /// makes it registrable by a stranger who would then be authoritative for terms this project
    /// minted.
    #[test]
    fn every_minted_iri_is_owned_or_a_urn() {
        let ttl = render_rdf_turtle(&test_model(), None).unwrap();
        let mut checked = 0usize;
        for iri in iris_of(&ttl, true) {
            if FOREIGN_NS.iter().any(|ns| iri.starts_with(ns)) {
                continue;
            }
            checked += 1;
            assert!(
                MINTED_PREFIXES.iter().any(|p| iri.starts_with(p)),
                "minted IRI under no prefix this project owns: {iri}"
            );
        }
        // A scan that skipped everything would pass the loop above having checked nothing — the
        // shape every guard in this repository is written against.
        assert!(
            checked >= 5,
            "only {checked} minted IRI(s) examined, so this is reading the wrong triples"
        );
    }

    /// Every minted subject is a *conforming* reference, not merely an owned string.
    ///
    /// The guard above asks whether a prefix is ours. This asks whether what follows it is a
    /// reference at all, by parsing it back through [`yidam_core::uri`] and applying
    /// `reference_conforms` — the same predicate `name-not-a-slug` enforces on a corpus.
    ///
    /// It is here because the ownership guard passed while 20% of one real corpus's subjects were
    /// malformed: `link_target` returns a target verbatim when it escapes the corpus
    /// directory, and 55 subjects across two corpora were
    /// `urn:yidam:<hash>/node/../../catalog/<file>.md` — relative path segments inside an
    /// identifier, typed as a node, for a thing that is a catalog entry. A prefix check cannot see
    /// that. Parsing can.
    #[test]
    fn every_minted_subject_is_a_conforming_reference() {
        let ttl = render_rdf_turtle(&test_model(), None).unwrap();
        let mut checked = 0usize;
        for iri in iris_of(&ttl, true) {
            let Some(rest) = iri.strip_prefix("urn:yidam:") else {
                continue;
            };
            // The dataset subject is the corpus *itself* — `urn:yidam:<corpus>`, an authority
            // with no path — and that is deliberately not a reference: the grammar addresses
            // things in a corpus, and a corpus is what they are addressed relative to. It has
            // no `/`, which is how it is told apart here.
            if !rest.contains('/') {
                continue;
            }
            checked += 1;
            let reference = yidam_core::uri::parse_reference(&format!("yidam://{rest}"))
                .unwrap_or_else(|| panic!("minted subject does not parse: {iri}"));
            assert!(
                yidam_core::uri::reference_conforms(&reference),
                "minted subject is not a conforming reference: {iri}"
            );
        }
        assert!(
            checked >= 3,
            "only {checked} urn subject(s) examined, so this is reading the wrong triples"
        );
    }

    /// A link out of the corpus into the catalog is a `catalog` reference, not a node.
    #[test]
    fn a_catalog_link_is_typed_catalog_and_not_a_node_with_dots_in_it() {
        let reference = reference_for("abc123", "../../catalog/lsc-redbook.md");
        assert_eq!(reference.kind, yidam_core::uri::Kind::Catalog);
        assert_eq!(reference.path, "lsc-redbook");
        assert_eq!(
            urn_of(&reference),
            "urn:yidam:abc123/catalog/lsc-redbook",
            "the shape 55 subjects across two corpora had wrong"
        );
        assert!(yidam_core::uri::reference_conforms(&reference));

        // …and a node target is still a node.
        let node = reference_for("abc123", "concept/alpha");
        assert_eq!(node.kind, yidam_core::uri::Kind::Node);
        assert_eq!(node.path, "concept/alpha");
    }

    /// A corpus whose genesis commit cannot be read is refused, not given a shared name.
    ///
    /// Any constant here is the same string for every corpus that reaches the branch, so two of
    /// them merged into one store would conflate their nodes — the defect §2 is about,
    /// reintroduced by its own fix. The branch is reachable: a worktree copied out of its parent,
    /// a shallow clone without the root commit, or a `.yiz` extracted to a plain directory all
    /// land here, and the bundle manifest cannot supply it because it records `genesis` as an ISO
    /// date rather than a digest.
    #[test]
    fn a_corpus_with_no_genesis_commit_is_refused_rather_than_named_like_every_other() {
        let mut model = test_model();
        model.provenance.genesis_hash = None;
        model.provenance.corpus_id = None;
        let err =
            render_rdf_turtle(&model, None).expect_err("an unidentifiable corpus must not export");
        let message = err.to_string();
        assert!(
            message.contains("genesis commit"),
            "the refusal must say what is missing: {message}"
        );
        // Every other format is unaffected — RDF is the one whose output is meant to be merged
        // with other people's data, which is why it is the one that cannot guess.
        assert!(
            render_rdf_jsonld(&model, None).is_err(),
            "both serializers refuse, since both consume one view"
        );
    }

    /// The guards catch the form they replaced.
    ///
    /// Not a mutation of the source — a direct assertion that the old strings fail the two
    /// predicates the tests above apply. A guard is only worth its green if the thing it was
    /// written against would have gone red, and running that as a test rather than by hand means
    /// it stays true.
    #[test]
    fn the_scheme_guard_catches_the_form_it_replaced() {
        for old in ["yidam://corpus/concept/alpha", "yidam://corpus"] {
            let scheme = old.split(':').next().unwrap_or_default();
            assert!(
                !matches!(scheme, "http" | "https" | "urn"),
                "the old subject form would pass the scheme guard: {old}"
            );
        }
        // …and the old namespace passes the scheme test and fails the ownership one, which is
        // why both exist.
        let dead = "https://yidam.dev/ontology#concept";
        assert!(dead.starts_with("http"), "premise: it was an https IRI");
        assert!(
            !MINTED_PREFIXES.iter().any(|p| dead.starts_with(p)),
            "the NXDOMAIN namespace would pass the ownership guard"
        );
    }

    /// The acceptance-criteria round trip: parse the Turtle back and check
    /// the triples SPARQL "all nodes of class concept" would match.
    #[test]
    fn turtle_round_trips_through_oxttl_parser() {
        let ttl = render_rdf_turtle(&test_model(), None).unwrap();
        let triples: Vec<_> = oxttl::TurtleParser::new()
            .for_reader(ttl.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .expect("valid Turtle");

        let type_iri = format!("{RDF_NS}type");
        let concept_iri = format!("{YIDAM_NS}concept");
        let concept_instances: Vec<_> = triples
            .iter()
            .filter(|t| {
                t.predicate.as_str() == type_iri
                    && t.object.to_string() == format!("<{concept_iri}>")
            })
            .collect();
        assert_eq!(
            concept_instances.len(),
            2,
            "both instances typed as yidam:concept"
        );

        let causes = format!("{YIDAM_NS}causes");
        assert!(
            triples.iter().any(|t| t.predicate.as_str() == causes
                && t.subject.to_string() == "<urn:yidam:abcdef012345/node/concept/alpha>"),
            "named relationship becomes a yidam: property"
        );
    }

    #[test]
    fn turtle_has_ontology_header_and_provenance() {
        let ttl = render_rdf_turtle(&test_model(), None).unwrap();
        assert!(ttl.contains("owl:Ontology"));
        assert!(ttl.contains("test-domain"));
        assert!(ttl.contains("abc1234"));
        assert!(ttl.contains("2026-01-01"));
        assert!(ttl.contains("^^xsd:dateTime"));
        assert!(ttl.contains("skos:exactMatch <http://purl.obolibrary.org/obo/BFO_0000001>"));
    }

    /// #2145: `oxrdf::Graph` iterates in interned-id order, and its
    /// interner hashes with a fresh `RandomState` per graph, so an
    /// unsorted walk writes the same triples in a different order each
    /// render. Every `Graph::new()` here gets its own hash keys, so
    /// rendering a few times in one process is enough to catch it.
    #[test]
    fn turtle_is_byte_identical_across_renders() {
        let model = test_model();
        let first = render_rdf_turtle(&model, None).unwrap();
        for _ in 0..8 {
            assert_eq!(
                render_rdf_turtle(&model, None).unwrap(),
                first,
                "the same corpus must export the same Turtle"
            );
        }
    }

    #[test]
    fn unresolved_target_becomes_owl_thing() {
        // Parse rather than substring-match: oxttl folds a subject's
        // triples into one `;`-separated block, so the exact line a
        // triple lands on depends on its neighbours.
        let ttl = render_rdf_turtle(&test_model(), None).unwrap();
        let triples: Vec<_> = oxttl::TurtleParser::new()
            .for_reader(ttl.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(triples.iter().any(|t| {
            t.subject.to_string() == "<urn:yidam:abcdef012345/node/concept/missing>"
                && t.object.to_string() == format!("<{OWL_NS}Thing>")
        }));
        assert!(ttl.contains("unresolved link target"));
    }

    #[test]
    fn jsonld_is_valid_json_with_context_and_graph() {
        let jsonld = render_rdf_jsonld(&test_model(), None).unwrap();
        let doc: serde_json::Value = serde_json::from_str(&jsonld).unwrap();
        assert_eq!(doc["@context"]["yidam"], YIDAM_NS);
        let graph = doc["@graph"].as_array().unwrap();
        let alpha = graph
            .iter()
            .find(|o| o["@id"] == "urn:yidam:abcdef012345/node/concept/alpha")
            .expect("alpha present");
        assert_eq!(alpha["@type"], "yidam:concept");
        assert_eq!(
            alpha["yidam:causes"]["@id"],
            "urn:yidam:abcdef012345/node/concept/gamma"
        );
        assert_eq!(alpha["skos:definition"], "First, with \"quotes\".");
    }

    #[test]
    fn property_names_sanitize() {
        assert_eq!(property_local_name("causes"), "causes");
        assert_eq!(property_local_name("relates to"), "relatesTo");
        assert_eq!(property_local_name("link"), "linksTo");
        assert_eq!(property_local_name("???"), "linksTo");
    }
    /// #613 — the export read `bfo_anchor:` and bootstrap wrote `foundational_type:`, so no
    /// corpus could satisfy both and an aligned corpus exported no `skos:exactMatch` at all.
    /// These are the shapes that were never once exercised.
    mod foundational_alignment {
        use super::*;

        fn model_with(class_yaml: &str) -> DomainModel {
            let mut m = test_model();
            m.classes = vec![OntClass {
                filename: "concept.ont.yml".into(),
                content: class_yaml.as_bytes().to_vec(),
            }];
            m
        }

        #[test]
        fn an_iri_becomes_exact_match_in_both_serializations() {
            let m = model_with(
                "class: concept\nfoundational_type:\n  ontology: ufo\n  type: relator\n  iri: https://purl.org/nemo/gufo#Relator\n",
            );
            let ttl = render_rdf_turtle(&m, None).unwrap();
            let jsonld = render_rdf_jsonld(&m, None).unwrap();
            for (name, out) in [("turtle", &ttl), ("json-ld", &jsonld)] {
                assert!(
                    out.contains("https://purl.org/nemo/gufo#Relator"),
                    "{name} dropped the alignment IRI"
                );
                assert!(out.contains("relator"), "{name} dropped the type");
                assert!(out.contains("ufo"), "{name} dropped the ontology");
            }
        }

        #[test]
        fn an_alignment_without_an_iri_still_reaches_rdf() {
            // The regression that made this a bug: `bfo_anchor:` could carry a URI and
            // nothing else, so a corpus that had declared an alignment but not looked up an
            // IRI exported no trace of having done so.
            let m = model_with(
                "class: concept\nfoundational_type:\n  ontology: bfo\n  type: continuant\n",
            );
            let ttl = render_rdf_turtle(&m, None).unwrap();
            assert!(ttl.contains("continuant"), "the type must reach the graph");
            assert!(ttl.contains("foundationalOntology"), "so must the ontology");
            assert!(
                !ttl.contains("exactMatch"),
                "with no iri there is nothing to claim an exact match with"
            );
        }

        #[test]
        fn a_ufo_alignment_exports_which_no_bfo_anchor_ever_could() {
            let m =
                model_with("class: concept\nfoundational_type:\n  ontology: ufo\n  type: kind\n");
            assert!(render_rdf_turtle(&m, None).unwrap().contains("\"ufo\""));
        }

        #[test]
        fn the_retired_bfo_anchor_is_still_read() {
            // Read for one release so a corpus that guessed it from the old
            // `domain-computer.md` keeps exporting. `lint` names the field either way.
            let m = model_with(
                "class: concept\nbfo_anchor: http://purl.obolibrary.org/obo/BFO_0000002\n",
            );
            let ttl = render_rdf_turtle(&m, None).unwrap();
            assert!(ttl.contains("skos:exactMatch") || ttl.contains("exactMatch"));
            assert!(ttl.contains("BFO_0000002"));
        }

        #[test]
        fn foundational_type_wins_over_a_stray_bfo_anchor() {
            let m = model_with(
                "class: concept\nbfo_anchor: http://purl.obolibrary.org/obo/BFO_0000001\nfoundational_type:\n  ontology: bfo\n  type: continuant\n  iri: http://purl.obolibrary.org/obo/BFO_0000002\n",
            );
            let ttl = render_rdf_turtle(&m, None).unwrap();
            assert!(
                ttl.contains("BFO_0000002"),
                "the declared field is the answer"
            );
            assert!(
                !ttl.contains("BFO_0000001"),
                "the retired field must not also be emitted — two exactMatches is two claims"
            );
        }

        #[test]
        fn a_class_with_no_alignment_emits_none_of_it() {
            let m = model_with("class: concept\n");
            let ttl = render_rdf_turtle(&m, None).unwrap();
            assert!(!ttl.contains("foundational"));
            assert!(!ttl.contains("exactMatch"));
        }
    }

    /// #1637: each `x` node is a subject of its own, minted from its whole path, and `x`'s
    /// link is a triple whose object is its sibling's subject.
    #[test]
    fn a_nested_node_is_a_subject_of_its_own() {
        let model = DomainModel {
            provenance: Provenance {
                genesis_hash: Some("abcdef012345deadbeef".into()),
                corpus_id: Some("abcdef012345".into()),
                ..crate::model::test_provenance()
            },
            ..crate::model::nested_fixture::model()
        };
        let ttl = render_rdf_turtle(&model, None).unwrap();
        let triples: Vec<_> = oxttl::TurtleParser::new()
            .for_reader(ttl.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .expect("valid Turtle");
        let node = |id: &str| format!("urn:yidam:abcdef012345/node/{id}");
        let subjects: std::collections::BTreeSet<String> = triples
            .iter()
            .map(|t| t.subject.to_string())
            .filter_map(|s| Some(s.strip_prefix('<')?.strip_suffix('>')?.to_string()))
            .filter(|s| s.contains("/node/"))
            .collect();
        let expected: std::collections::BTreeSet<String> = crate::model::nested_fixture::IDS
            .iter()
            .map(|id| node(id))
            .collect();
        assert_eq!(subjects, expected, "{ttl}");
        assert!(
            triples.iter().any(|t| {
                t.subject.to_string() == format!("<{}>", node("a/b/x"))
                    && t.object.to_string() == format!("<{}>", node("a/b/y"))
            }),
            "{ttl}"
        );
    }

    /// RFC-0076 §5: a node's and a class's aliases reach both serialisations — `skos:altLabel`
    /// for an alias with no kind or kind `abbreviation`, `skos:hiddenLabel` for `former` — as
    /// plain literals, a class's `alias_properties:` values among the node's, and a class's own
    /// aliases on the `owl:Class` only.
    mod aliases {
        use super::*;

        const NODE: &str = "urn:yidam:abcdef012345/node/concept/alpha";

        fn model() -> DomainModel {
            let mut m = test_model();
            m.classes = vec![OntClass {
                filename: "concept.ont.yml".into(),
                content: b"class: concept\nlabel: Concept\n\
                    aliases: [Notion, {name: Idea, kind: former}, {name: Cpt, kind: abbreviation}]\n\
                    alias_properties: [ticker]\n\
                    properties:\n  - name: ticker\n    type: string\n    description: d\n"
                    .to_vec(),
            }];
            m.instances = vec![
                InstanceFile::new(
                    "concept/alpha.yml",
                    b"class: concept\nlabel: Alpha\n\
                      aliases:\n  - \"A \\\"quoted\\\" \\\\ name\"\n  - {name: Old Alpha, kind: former}\n  - {name: Al, kind: abbreviation}\n  - Alpha\n\
                      properties:\n  ticker: ALP\n"
                        .to_vec(),
                ),
                InstanceFile::new(
                    "concept/beta.yml",
                    b"class: concept\nlabel: Beta\n".to_vec(),
                ),
            ];
            m
        }

        fn literals(ttl: &str, subject: &str, predicate: &str) -> Vec<String> {
            let mut out: Vec<String> = oxttl::TurtleParser::new()
                .for_reader(ttl.as_bytes())
                .map(|t| t.expect("valid Turtle"))
                .filter(|t| {
                    t.subject.to_string() == format!("<{subject}>")
                        && t.predicate.as_str() == format!("{SKOS_NS}{predicate}")
                })
                .map(|t| match t.object {
                    oxrdf::Term::Literal(l) => {
                        assert!(l.language().is_none(), "no language tag");
                        assert_eq!(l.datatype().as_str(), format!("{XSD_NS}string"));
                        l.value().to_string()
                    }
                    other => panic!("not a literal: {other}"),
                })
                .collect();
            out.sort();
            out
        }

        fn strs(v: &serde_json::Value) -> Vec<String> {
            match v {
                serde_json::Value::Null => vec![],
                serde_json::Value::String(s) => vec![s.clone()],
                serde_json::Value::Array(a) => {
                    a.iter().map(|x| x.as_str().unwrap().to_string()).collect()
                }
                other => panic!("{other}"),
            }
        }

        fn object<'a>(doc: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
            doc["@graph"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["@id"] == id)
                .unwrap_or_else(|| panic!("{id} missing"))
        }

        #[test]
        fn turtle_writes_alt_and_hidden_labels_on_a_node_and_a_class() {
            let ttl = render_rdf_turtle(&model(), None).unwrap();
            let class = format!("{YIDAM_NS}concept");
            assert_eq!(
                literals(&ttl, NODE, "altLabel"),
                ["A \"quoted\" \\ name", "ALP", "Al"]
            );
            assert_eq!(literals(&ttl, NODE, "hiddenLabel"), ["Old Alpha"]);
            assert_eq!(literals(&ttl, &class, "altLabel"), ["Cpt", "Notion"]);
            assert_eq!(literals(&ttl, &class, "hiddenLabel"), ["Idea"]);
            assert!(ttl.contains("skos:altLabel"), "{ttl}");
            assert!(ttl.contains("skos:hiddenLabel"), "{ttl}");
        }

        #[test]
        fn json_ld_writes_alt_and_hidden_labels_on_a_node_and_a_class() {
            let doc: serde_json::Value =
                serde_json::from_str(&render_rdf_jsonld(&model(), None).unwrap()).unwrap();
            let node = object(&doc, NODE);
            assert_eq!(
                strs(&node["skos:altLabel"]),
                ["A \"quoted\" \\ name", "Al", "ALP"]
            );
            assert_eq!(node["skos:hiddenLabel"], "Old Alpha");
            let class = object(&doc, "yidam:concept");
            assert_eq!(strs(&class["skos:altLabel"]), ["Notion", "Cpt"]);
            assert_eq!(class["skos:hiddenLabel"], "Idea");
        }

        #[test]
        fn the_two_serialisations_carry_the_same_aliases() {
            let m = model();
            let ttl = render_rdf_turtle(&m, None).unwrap();
            let doc: serde_json::Value =
                serde_json::from_str(&render_rdf_jsonld(&m, None).unwrap()).unwrap();
            for (subject, id) in [
                (NODE.to_string(), NODE),
                (format!("{YIDAM_NS}concept"), "yidam:concept"),
            ] {
                for p in ["altLabel", "hiddenLabel"] {
                    let mut json = strs(&object(&doc, id)[format!("skos:{p}")]);
                    json.sort();
                    assert_eq!(literals(&ttl, &subject, p), json, "{id} {p}");
                }
            }
        }

        #[test]
        fn a_class_alias_is_not_inherited_by_its_instances() {
            let ttl = render_rdf_turtle(&model(), None).unwrap();
            let beta = "urn:yidam:abcdef012345/node/concept/beta";
            // `ticker` is read from a node's own properties, so beta has none; the class's
            // `Notion` and `Idea` are the class's alone.
            assert!(literals(&ttl, beta, "altLabel").is_empty());
            assert!(literals(&ttl, beta, "hiddenLabel").is_empty());
            let alpha_names = literals(&ttl, NODE, "altLabel");
            assert!(!alpha_names.contains(&"Notion".to_string()));
        }

        #[test]
        fn a_corpus_with_no_aliases_exports_neither_predicate() {
            let m = test_model();
            for out in [
                render_rdf_turtle(&m, None).unwrap(),
                render_rdf_jsonld(&m, None).unwrap(),
            ] {
                assert!(
                    !out.contains("altLabel") && !out.contains("hiddenLabel"),
                    "{out}"
                );
            }
        }
    }

    /// #2290 / RFC-0032 §4.2: `public_base` is what turns a subject into a locator.
    mod locator {
        use super::*;

        const BASE: &str = "https://corpus.example.org";

        fn subjects(ttl: &str) -> std::collections::BTreeSet<String> {
            oxttl::TurtleParser::new()
                .for_reader(ttl.as_bytes())
                .map(|t| t.expect("valid Turtle").subject.to_string())
                .filter_map(|s| Some(s.strip_prefix('<')?.strip_suffix('>')?.to_string()))
                .collect()
        }

        /// `test_model` plus a node linking into a dependency and into the catalog.
        fn model_with_foreign_links() -> DomainModel {
            let mut model = test_model();
            model.instances.push(InstanceFile::new(
                "concept/delta.yml",
                b"class: concept\nlabel: Delta\nlinks:\n\
                  \x20 - target: ../../tonpa/dep/corpus/concept/x.yml\n\
                  \x20 - target: ../../catalog/entry.md\n\
                  \x20 - target: gamma.yml\n"
                    .to_vec(),
            ));
            model
        }

        /// A host's nodes are `<base>/node/<class>/<name>`, each one parsed back by the same
        /// grammar that parses an identifier, and the edge between two of them follows.
        #[test]
        fn a_declared_base_renders_host_subjects_as_locators() {
            let ttl = render_rdf_turtle(&test_model(), Some(BASE)).unwrap();
            let host: Vec<String> = subjects(&ttl)
                .into_iter()
                .filter(|s| s.contains("/node/"))
                .collect();
            assert!(host.iter().all(|s| s.starts_with(BASE)), "{ttl}");
            assert!(
                host.contains(&format!("{BASE}/node/concept/alpha")),
                "{ttl}"
            );
            for s in &host {
                let path = s.strip_prefix(BASE).unwrap().trim_start_matches('/');
                let r = yidam_core::uri::parse_reference(path).expect("parses as a reference");
                assert_eq!(r.kind, yidam_core::uri::Kind::Node);
                assert_eq!(yidam_core::uri::render_locator(BASE, &r), *s);
            }
            assert!(
                ttl.contains(&format!("<{BASE}/node/concept/gamma>")),
                "alpha's edge to gamma follows the subject: {ttl}"
            );
            assert!(!ttl.contains("urn:yidam:abcdef012345/node/"), "{ttl}");
        }

        /// The base reaches JSON-LD too, and a trailing `/` is not doubled.
        #[test]
        fn a_declared_base_reaches_jsonld() {
            let jsonld =
                render_rdf_jsonld(&test_model(), Some("https://corpus.example.org/")).unwrap();
            let v: serde_json::Value = serde_json::from_str(&jsonld).unwrap();
            assert!(
                v["@graph"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|o| o["@id"] == format!("{BASE}/node/concept/alpha")),
                "{jsonld}"
            );
            assert!(!jsonld.contains("//node/"), "{jsonld}");
        }

        /// Without a base nothing is a locator, and the corpus's own dataset subject — which is
        /// not a node and has no path under a base — stays a URN under one.
        #[test]
        fn no_base_is_the_urn_form_and_the_dataset_stays_a_urn() {
            let plain = render_rdf_turtle(&test_model(), None).unwrap();
            assert!(!plain.contains("https://corpus.example.org"), "{plain}");
            assert!(
                subjects(&plain).contains("urn:yidam:abcdef012345/node/concept/alpha"),
                "{plain}"
            );
            let based = render_rdf_turtle(&test_model(), Some(BASE)).unwrap();
            assert!(
                subjects(&based).contains("urn:yidam:abcdef012345"),
                "{based}"
            );
        }

        /// A dependency's node and a catalog entry are not the host's to place under its base:
        /// each renders as it does without one, and the host's own edges move.
        #[test]
        fn a_dependency_or_catalog_target_keeps_its_urn() {
            let model = model_with_foreign_links();
            let plain = render_rdf_turtle(&model, None).unwrap();
            let based = render_rdf_turtle(&model, Some(BASE)).unwrap();
            let foreign = |ttl: &str| -> std::collections::BTreeSet<String> {
                subjects(ttl)
                    .into_iter()
                    .filter(|s| s.contains("tonpa") || s.contains("catalog"))
                    .collect()
            };
            assert_eq!(foreign(&plain).len(), 2, "{plain}");
            assert_eq!(foreign(&plain), foreign(&based), "{based}");
            assert!(foreign(&based).iter().all(|s| s.starts_with("urn:yidam:")));
            assert!(
                based.contains(&format!("<{BASE}/node/concept/delta>")),
                "{based}"
            );
        }
    }
}
