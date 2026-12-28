//! A role loaded from the corpus that carries it: its norms and its fixtures, each held to what
//! `role.toml` declares.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{bail, Context, Result};

use crate::cmd::lint::checks::class_of;
use crate::cmd::query::{check, exec, lang};
use crate::corpus::{Class, Edges, Node};
use crate::universal::Universal;

use super::decl::{read_toml, FixtureFile, RoleFile, PARAMETER_TYPE, SELECTED};
use super::opened::{node_id, Opened};
use super::report::{FileRow, ParameterRow};
use super::{judge, measure, names_missing, reduct};

/// One norm: a node of the role's norm class, and its `selects` parsed.
pub(super) struct Norm {
    /// `class/name`.
    pub(super) id: String,
    /// The node file, from the rule corpus's root.
    rel: String,
    sha256: String,
    pub(super) selects: String,
    /// `Err` is a `selects` that does not parse — a failure, reported, rather than a load
    /// error, because it is the same kind of mistake as one the role's check refuses.
    pub(super) query: std::result::Result<lang::Query, check::Rejection>,
    /// The module that judges what it selects, where the norm names one.
    pub(super) judge: Option<judge::Judge>,
    /// The script that measures what it selects, where the norm names one.
    pub(super) measure: Option<measure::Measure>,
    /// The role's declared parameters this norm holds a value for, by name. What its
    /// `measures` script is passed, and nothing else of the node.
    pub(super) parameters: Vec<ParameterRow>,
    /// The properties of the class it selects that its rule reads, as the norm lists them. A
    /// subject class that leaves one unbound is not put to the norm (RFC-0079 §4). Empty where
    /// the norm lists none, and then nothing is known of what its rule reads.
    pub(super) reads: Vec<String>,
}

impl Norm {
    /// Whether anything is evaluated over this norm's reduct.
    pub(super) fn has_rule(&self) -> bool {
        self.judge.is_some() || self.measure.is_some()
    }

    /// The files this one norm is read from: its node, its `judges` module and the test
    /// beside it, and its `measures` script.
    pub(super) fn files(&self) -> Vec<FileRow> {
        let judged = self.judge.iter().flat_map(|j| {
            std::iter::once((&j.module.rel, &j.module.sha256))
                .chain(j.test.iter().map(|t| (&t.rel, &t.sha256)))
        });
        let measured = self
            .measure
            .iter()
            .map(|m| (&m.script.rel, &m.script.sha256));
        std::iter::once((&self.rel, &self.sha256))
            .chain(judged)
            .chain(measured)
            .map(|(path, sha256)| FileRow {
                path: path.clone(),
                sha256: sha256.clone(),
            })
            .collect()
    }
}

pub(super) struct Fixture {
    pub(super) name: String,
    rel: String,
    sha256: String,
    nodes: Vec<Node>,
    edges: Edges,
}

/// The directory a fixture's node ids are read under.
pub(super) const FIXTURE_DIR: &str = "corpus";

impl Fixture {
    pub(super) fn view(&self) -> reduct::View<'_> {
        reduct::View {
            nodes: &self.nodes,
            edges: &self.edges,
            corpus_dir: FIXTURE_DIR,
        }
    }
}

pub(super) struct Role {
    pub(super) name: String,
    pub(super) file: RoleFile,
    pub(super) toml_rel: String,
    pub(super) toml_sha256: String,
    pub(super) schema: Vec<Class>,
    universal: Universal,
    pub(super) norms: Vec<Norm>,
    pub(super) fixtures: Vec<Fixture>,
}

impl Role {
    pub(super) fn schema(&self) -> check::Schema<'_> {
        check::Schema {
            classes: &self.schema,
            universal: &self.universal,
            authored: BTreeMap::new(),
        }
    }

    /// Every file this role contributed, with its hash.
    pub(super) fn files(&self, with_fixtures: bool) -> Vec<FileRow> {
        let mut files = vec![FileRow {
            path: self.toml_rel.clone(),
            sha256: self.toml_sha256.clone(),
        }];
        files.extend(self.norms.iter().map(|n| FileRow {
            path: n.rel.clone(),
            sha256: n.sha256.clone(),
        }));
        // Every rule file evaluated, once each though two norms may share a module.
        let mut judged: BTreeMap<&str, &str> = BTreeMap::new();
        for j in self.norms.iter().filter_map(|n| n.judge.as_ref()) {
            for f in std::iter::once(&j.module).chain(j.test.as_ref()) {
                judged.insert(&f.rel, &f.sha256);
            }
        }
        // A measure's script is listed in every build, evaluated or declined: the report says
        // which files the answer was read from, and a declined script is one of them.
        for m in self.norms.iter().filter_map(|n| n.measure.as_ref()) {
            judged.insert(&m.script.rel, &m.script.sha256);
        }
        files.extend(judged.into_iter().map(|(path, sha256)| FileRow {
            path: path.to_string(),
            sha256: sha256.to_string(),
        }));
        if with_fixtures {
            files.extend(self.fixtures.iter().map(|f| FileRow {
                path: f.rel.clone(),
                sha256: f.sha256.clone(),
            }));
        }
        files
    }
}

/// Every role a corpus carries, sorted by name.
///
/// All of them, even when one is asked for: a class named as the norm class by two roles is a
/// load error, and that cannot be seen from one role.
pub(super) fn load_roles(corpus: &Opened) -> Result<Vec<Role>> {
    let mut roles: Vec<Role> = Vec::new();
    for name in corpus.roles.names()? {
        let role = load_role(corpus, &name)?;
        if let Some(other) = roles
            .iter()
            .find(|r| r.file.norms.class == role.file.norms.class)
        {
            bail!(
                "roles `{}` and `{name}` in `{}` both name `{}` as their norm class; a class \
                 holds the norms of one role only",
                other.name,
                corpus.name,
                role.file.norms.class
            );
        }
        roles.push(role);
    }
    Ok(roles)
}

pub(super) fn load_role(corpus: &Opened, name: &str) -> Result<Role> {
    let toml_rel = format!(".yidam/roles/{name}/role.toml");
    let bytes = corpus
        .roles
        .read(name, "role.toml")
        .map_err(anyhow::Error::new)
        .and_then(|b| b.ok_or_else(|| anyhow::anyhow!("no such file")))
        .with_context(|| format!("role `{name}` has no readable {toml_rel}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let what = format!("{toml_rel} in `{}`", corpus.name);
    let file: RoleFile = read_toml(&what, &text, &corpus.manifest)?;
    crate::tiers::warn_keys(crate::tiers::Kind::Role, &text);

    for (parameter, decl) in &file.norms.parameters {
        if parameter == SELECTED {
            bail!(
                "{toml_rel}: parameter `{SELECTED}` is the signal a measure's selection already \
                 arrives as; name the parameter something else"
            );
        }
        if decl.r#type != PARAMETER_TYPE {
            bail!(
                "{toml_rel}: parameter `{parameter}` is of type `{}`; the first version carries \
                 numbers only, so a parameter's type is `{PARAMETER_TYPE}`",
                decl.r#type
            );
        }
    }

    for (rel, decl) in &file.relationships {
        for end in [&decl.from, &decl.to] {
            if !file.classes.contains_key(end) {
                bail!("{toml_rel}: relationship `{rel}` names `{end}`, which the role does not declare as a class");
            }
        }
    }

    let schema = role_schema(name, &file)?;
    let norms = load_norms(corpus, name, &file)?;
    let fixtures = load_fixtures(corpus, name, &file)?;

    Ok(Role {
        name: name.to_string(),
        toml_rel,
        toml_sha256: crate::deps::sha256_hex(&bytes),
        file,
        schema,
        universal: Universal::parse(""),
        norms,
        fixtures,
    })
}

/// The role as class files the query checker can read.
///
/// Each relationship is an edge on its `from` class, and every class is `exhaustive`, so a
/// hop the role does not declare is refused rather than allowed by silence.
fn role_schema(role: &str, file: &RoleFile) -> Result<Vec<Class>> {
    let mut out = Vec::new();
    for (name, decl) in &file.classes {
        let properties: Vec<serde_json::Value> = decl
            .properties
            .iter()
            .map(|(p, d)| {
                serde_json::json!({ "name": p, "type": d.r#type, "description": d.description })
            })
            .collect();
        let edges: Vec<serde_json::Value> = file
            .relationships
            .iter()
            .filter(|(_, r)| &r.from == name)
            .map(|(rel, r)| {
                serde_json::json!({
                    "relationship": rel,
                    "target": r.to,
                    "direction": "out",
                    "description": r.description,
                })
            })
            .collect();
        let doc = serde_json::json!({
            "class": name,
            "label": name,
            "description": decl.description,
            "edge_policy": "exhaustive",
            "properties": properties,
            "edges": edges,
        });
        let text = yidam_core::yaml::to_string(&doc)
            .with_context(|| format!("writing role `{role}`'s class `{name}` as a schema"))?;
        out.push(Class::parse(
            format!(".yidam/roles/{role}/{name}.ont.yml"),
            text,
        ));
    }
    Ok(out)
}

fn load_norms(corpus: &Opened, role: &str, file: &RoleFile) -> Result<Vec<Norm>> {
    let mut norms = Vec::new();
    for node in &corpus.nodes {
        if class_of(node) != file.norms.class {
            continue;
        }
        let id = node_id(node, &corpus.corpus_dir);
        let Some(selects) = exec::node_scalars(node, &file.norms.selects)
            .into_iter()
            .next()
        else {
            bail!(
                "norm `{id}` of role `{role}` carries no `{}`; every norm says what it selects",
                file.norms.selects
            );
        };
        let query = lang::parse(&selects).map_err(|e| check::Rejection {
            step: e.token,
            code: check::code::PARSE,
            message: e.message,
        });
        if let Ok(q) = &query {
            for step in &q.steps {
                if step.class == "*" {
                    bail!(
                        "norm `{id}` selects `*`; a norm names the role's classes, and `*` \
                         would be read against whatever the subject declares"
                    );
                }
                if step.anchor.is_some() {
                    bail!(
                        "norm `{id}` selects by a semantic anchor; an anchor ranks by an \
                         embedding of the subject, which the rule corpus did not compute"
                    );
                }
            }
        }
        let judge = match &file.norms.judges {
            Some(prop) => match exec::node_scalars(node, prop).into_iter().next() {
                Some(name) => Some(judge::load(&corpus.roles, role, &id, &name)?),
                None => None,
            },
            None => None,
        };
        let measure = match &file.norms.measures {
            Some(prop) => match exec::node_scalars(node, prop).into_iter().next() {
                Some(name) => Some(measure::load(&corpus.roles, role, &id, &name)?),
                None => None,
            },
            None => None,
        };
        let parameters = norm_parameters(node, &id, role, file)?;
        let reads = norm_reads(node, &id, role, file)?;
        if !reads.is_empty() && judge.is_none() && measure.is_none() {
            bail!(
                "norm `{id}` of role `{role}` lists what its rule reads ({}) and names no rule",
                reads.join(", ")
            );
        }
        norms.push(Norm {
            id,
            rel: format!("{}{}", corpus.rel_prefix, node.rel),
            sha256: crate::deps::sha256_hex(node.text.as_bytes()),
            selects,
            query,
            judge,
            measure,
            parameters,
            reads,
        });
    }
    norms.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(norms)
}

/// The values a norm holds for the role's declared parameters, in the order of their names.
///
/// A declared name the node does not carry, or carries as null, is passed nothing. A value
/// that is not a finite number is a load error in every build, whether or not this one runs
/// the script. A property the role does not declare is not read at all.
fn norm_parameters(
    node: &Node,
    id: &str,
    role: &str,
    file: &RoleFile,
) -> Result<Vec<ParameterRow>> {
    let mut out = Vec::new();
    for name in file.norms.parameters.keys() {
        let Some(value) = node
            .inst
            .properties
            .as_ref()
            .and_then(|m| m.get(yidam_core::yaml::Value::String(name.clone())))
        else {
            continue;
        };
        let number = match value {
            yidam_core::yaml::Value::Null => continue,
            yidam_core::yaml::Value::Number(n) => match (n.as_i64(), n.as_f64()) {
                (Some(i), _) => Some(serde_json::Number::from(i)),
                (None, Some(f)) => serde_json::Number::from_f64(f),
                _ => None,
            },
            _ => None,
        };
        let Some(number) = number else {
            bail!(
                "norm `{id}` of role `{role}` holds a `{name}` that is not a number; the role \
                 declares `{name}` a parameter of type `{PARAMETER_TYPE}`, and its value is an \
                 integer or a finite decimal"
            );
        };
        out.push(ParameterRow {
            name: name.clone(),
            value: serde_json::Value::Number(number),
        });
    }
    Ok(out)
}

/// The role properties a norm says its rule reads: one name, or a list of them.
///
/// Anything else is a load error, since a list read as empty would judge the nodes it was
/// written to leave out. Whether the role declares each name is `role_checked`'s to say.
fn norm_reads(node: &Node, id: &str, role: &str, file: &RoleFile) -> Result<Vec<String>> {
    use yidam_core::yaml::Value;
    let Some(property) = &file.norms.reads else {
        return Ok(Vec::new());
    };
    let value = node
        .inst
        .properties
        .as_ref()
        .and_then(|m| m.get(Value::String(property.clone())));
    let names: Option<Vec<String>> = match value {
        None | Some(Value::Null) => Some(Vec::new()),
        Some(Value::String(name)) => Some(vec![name.clone()]),
        Some(Value::Sequence(items)) => items
            .iter()
            .map(|i| i.as_str().map(str::to_string))
            .collect(),
        Some(_) => None,
    };
    names.with_context(|| {
        format!(
            "norm `{id}` of role `{role}` holds a `{property}` that is not a property's name or \
             a list of them"
        )
    })
}

pub(super) fn load_fixtures(corpus: &Opened, role: &str, file: &RoleFile) -> Result<Vec<Fixture>> {
    let files = &corpus.roles;
    let mut out = Vec::new();
    for stem in files.fixtures(role)? {
        let rel = format!(".yidam/roles/{role}/fixtures/{stem}.toml");
        let bytes = files
            .read(role, &format!("fixtures/{stem}.toml"))
            .map_err(anyhow::Error::new)
            .and_then(|b| b.ok_or_else(|| anyhow::anyhow!("no such file")))
            .with_context(|| format!("reading {rel}"))?;
        let text = String::from_utf8_lossy(&bytes);
        let parsed: FixtureFile = read_toml(&rel, &text, &corpus.manifest)?;
        crate::tiers::warn_keys(crate::tiers::Kind::Fixture, &text);
        let nodes = fixture_nodes(&rel, file, &parsed)?;
        out.push(Fixture {
            name: stem,
            rel,
            sha256: crate::deps::sha256_hex(&bytes),
            edges: Edges::build(&nodes),
            nodes,
        });
    }
    Ok(out)
}

/// A fixture's nodes, built in memory as the node files they stand for.
///
/// Each is parsed by [`Node::parse`] from the YAML a node file would hold, under a path no
/// corpus has, so the executor and the edge resolver read it exactly as they read a node on
/// disk.
fn fixture_nodes(rel: &str, role: &RoleFile, fixture: &FixtureFile) -> Result<Vec<Node>> {
    let mut classes: BTreeMap<&str, &str> = BTreeMap::new();
    for n in &fixture.nodes {
        let Some(class) = role.classes.get(&n.class) else {
            bail!(
                "{rel}: node `{}` is of class `{}`, which the role does not declare",
                n.id,
                n.class
            );
        };
        if classes.insert(&n.id, &n.class).is_some() {
            bail!("{rel}: two nodes are called `{}`", n.id);
        }
        if let Some(p) = n
            .properties
            .keys()
            .find(|p| !class.properties.contains_key(*p))
        {
            bail!(
                "{rel}: node `{}` sets `{p}`, which the role does not declare on `{}`",
                n.id,
                n.class
            );
        }
    }

    let mut nodes = Vec::new();
    for n in &fixture.nodes {
        let mut links = Vec::new();
        for link in &n.links {
            let Some(decl) = role.relationships.get(&link.relationship) else {
                bail!(
                    "{rel}: node `{}` links by `{}`, which the role does not declare",
                    n.id,
                    link.relationship
                );
            };
            if decl.from != n.class {
                bail!(
                    "{rel}: node `{}` links by `{}`, which the role authors on `{}`",
                    n.id,
                    link.relationship,
                    decl.from
                );
            }
            let Some(target_class) = classes.get(link.to.as_str()) else {
                bail!(
                    "{rel}: node `{}` links to `{}`, which the fixture does not hold",
                    n.id,
                    link.to
                );
            };
            if *target_class != decl.to {
                bail!(
                    "{rel}: node `{}` links by `{}` to a `{target_class}`; the role says it lands on `{}`",
                    n.id,
                    link.relationship,
                    decl.to
                );
            }
            links.push(serde_json::json!({
                "target": format!("../{target_class}/{}.yml", link.to),
                "relationship": link.relationship,
            }));
        }
        let properties: serde_json::Map<String, serde_json::Value> = n
            .properties
            .iter()
            .map(|(k, v)| (k.clone(), toml_to_json(v)))
            .collect();
        let doc = serde_json::json!({
            "class": n.class,
            "label": n.id,
            "properties": properties,
            "links": links,
        });
        let text = yidam_core::yaml::to_string(&doc)
            .with_context(|| format!("{rel}: writing node `{}`", n.id))?;
        let node_rel = format!("corpus/{}/{}.yml", n.class, n.id);
        nodes.push(Node::parse(
            PathBuf::from("/fixture").join(&node_rel),
            node_rel,
            text,
        ));
    }
    Ok(nodes)
}

fn toml_to_json(value: &toml::Value) -> serde_json::Value {
    match value {
        toml::Value::String(s) => serde_json::Value::String(s.clone()),
        toml::Value::Integer(i) => serde_json::Value::from(*i),
        toml::Value::Float(f) => serde_json::Value::from(*f),
        toml::Value::Boolean(b) => serde_json::Value::Bool(*b),
        toml::Value::Datetime(d) => serde_json::Value::String(d.to_string()),
        toml::Value::Array(a) => serde_json::Value::Array(a.iter().map(toml_to_json).collect()),
        toml::Value::Table(t) => serde_json::Value::Object(
            t.iter()
                .map(|(k, v)| (k.clone(), toml_to_json(v)))
                .collect(),
        ),
    }
}

/// The role `name`, loaded from the corpus `rules` carrying it, beside every other role it
/// carries.
pub(super) fn role_in(file: &str, rules: &Opened, name: &str) -> Result<Role> {
    let mut roles = load_roles(rules)?;
    let Some(at) = roles.iter().position(|r| r.name == name) else {
        return Err(names_missing(format!(
            "{file}: `{}` carries no role `{name}`{}",
            rules.name,
            match roles.is_empty() {
                true => String::new(),
                false => format!(
                    " (it carries {})",
                    roles
                        .iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            }
        )));
    };
    Ok(roles.swap_remove(at))
}
