//! A binding read and checked: its layers held to their role and their subject, the seats it
//! names, and the corpora those seats are read from.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::newer::PinAt;

use super::decl::{
    binding_file, binding_names, binding_path, read_toml, shape, shape_on_disk, BindingFile,
    LayerDecl, RoleFile, Shape,
};
use super::maps::{Direction, Maps, RelBinding};
use super::opened::Opened;
use super::pins::{require_pinned_layer, require_pinned_subject};
use super::precedence::{refuse_circle, refuse_sides, Circle};
use super::role::{role_in, Role};
use super::{collate, names_missing};

/// A binding's layer, checked against its role and its subject.
pub(super) struct Layer {
    /// The layer's name: its `name`, or its corpus.
    pub(super) name: String,
    pub(super) maps: Maps,
}

impl Layer {
    /// The layer a role's fixtures are read through: every role class bound to itself, every
    /// property to itself, every relationship to itself the same way round. A fixture is
    /// written in the role's vocabulary, so this is the binding it already is, and it lets
    /// one [`reduct::build`](super::reduct::build) serve `check` on fixtures and `run` on a subject.
    pub(super) fn identity(role: &RoleFile) -> Self {
        let maps = Maps {
            classes: role
                .classes
                .keys()
                .map(|c| (c.clone(), vec![c.clone()]))
                .collect(),
            properties: role
                .classes
                .iter()
                .map(|(c, decl)| {
                    let props = decl
                        .properties
                        .keys()
                        .map(|p| (p.clone(), p.clone()))
                        .collect();
                    (c.clone(), BTreeMap::from([(c.clone(), props)]))
                })
                .collect(),
            relationships: role
                .relationships
                .keys()
                .map(|r| {
                    (
                        r.clone(),
                        RelBinding {
                            relationship: r.clone(),
                            direction: Direction::Same,
                        },
                    )
                })
                .collect(),
        };
        Self {
            name: ".".to_string(),
            maps,
        }
    }
}

/// The seats a binding or a collation names, by corpus: what a landing pins or holds to
/// `HEAD`, and what a cluster pod has to install before it can evaluate (#2286, #2355).
pub(crate) struct Seats {
    /// The corpora read as subjects, each `.` or a dependency's name: a binding's one subject,
    /// or a collation's seats in the file's order.
    pub subjects: Vec<String>,
    /// Each rule corpus's `(corpus, role)`: a binding's layers in its order, or a collation's
    /// one template.
    pub layers: Vec<(String, String)>,
    /// A collation's seat names, in the file's order. Empty for a binding.
    pub seat_names: Vec<String>,
}

impl Seats {
    /// The seats of the binding or collation `name` from `text`, without evaluating it. `pin` is
    /// where the `.yidam.toml` of the state `text` was read at is.
    ///
    /// It is parsed as `intersect` parses it, so a file `intersect` refuses has no seats (#2770).
    pub(crate) fn of(name: &str, text: &str, pin: &PinAt) -> Result<Self> {
        match shape(&binding_file(name), text)? {
            Some(Shape::Collation) => Ok(collate::Collation::parse(name, text, pin)?.seats()),
            _ => Ok(Binding::parse(name, text.to_string(), pin)?.seats()),
        }
    }

    /// The seats of `name` as the working tree at `root` holds it, refused in the words
    /// `intersect` refuses it in.
    pub(crate) fn read(root: &Path, name: &str) -> Result<Self> {
        match shape_on_disk(root, name) {
            Some(Shape::Collation) => Ok(collate::Collation::read(root, name)?.seats()),
            _ => Ok(Binding::read(root, name)?.seats()),
        }
    }

    /// [`Seats::read`] for a run that has not started. `intersect collate` reports a seat whose
    /// maps contradict each other and reads the others, but no record lands from that table. So
    /// what such a seat's pod would only report is refused here.
    pub(crate) fn read_for_a_run(root: &Path, name: &str) -> Result<Self> {
        if shape_on_disk(root, name) == Some(Shape::Collation) {
            let collation = collate::Collation::read(root, name)?;
            collation.refuse_contradictions()?;
            return Ok(collation.seats());
        }
        Self::read(root, name)
    }

    /// Whether these are a collation's.
    pub(crate) fn is_collation(&self) -> bool {
        !self.seat_names.is_empty()
    }

    /// The command that lands this record from a checkout.
    pub(crate) fn land_command(&self, name: &str) -> String {
        match self.is_collation() {
            true => format!("yidam intersect collate {name} --land"),
            false => format!("yidam intersect run {name} --land"),
        }
    }

    /// The dependencies among them, each once, subjects first.
    pub(crate) fn dependencies(&self) -> Vec<&str> {
        let mut deps: Vec<&str> = Vec::new();
        let corpora = self
            .subjects
            .iter()
            .map(String::as_str)
            .chain(self.layers.iter().map(|(corpus, _)| corpus.as_str()));
        for corpus in corpora {
            if corpus != "." && !deps.contains(&corpus) {
                deps.push(corpus);
            }
        }
        deps
    }
}

/// `intersect run` reads a binding, and refuses a collation by naming the command that reads
/// one (RFC-0086 §1).
fn refuse_collation(file: &str, name: &str, text: &str) -> Result<()> {
    if shape(file, text)? == Some(Shape::Collation) {
        bail!(
            "{file} is a collation, `[template]` and `[[seats]]`, and not a binding; read it \
             with `yidam intersect collate {name}`"
        );
    }
    Ok(())
}

/// Check the binding's maps against the role and the subject. A name either does not declare
/// is [`names_missing`]; a map that contradicts another is a load error; what the binding leaves
/// out is a gap, computed later.
pub(super) fn check_layer(
    decl: LayerDecl,
    role: &Role,
    subject: &Opened,
    file: &str,
) -> Result<Layer> {
    // [`Binding::parse`] has refused these already. A collation's seat is held to them here, so
    // that one is reported and the other seats are read.
    decl.refuse_contradiction(file)?;
    for (role_class, subject_classes) in &decl.classes {
        if !role.file.classes.contains_key(role_class) {
            return Err(names_missing(format!(
                "{file}: `{role_class}` is not a class of role `{}`",
                role.name
            )));
        }
        for sc in subject_classes {
            if subject.class(sc).is_none() {
                return Err(names_missing(format!(
                    "{file}: `{sc}` is not a class the subject `{}` declares",
                    subject.name
                )));
            }
        }
    }

    for (role_class, by_subject) in &decl.properties {
        let Some(class_decl) = role.file.classes.get(role_class) else {
            return Err(names_missing(format!(
                "{file}: `{role_class}` is not a class of role `{}`",
                role.name
            )));
        };
        for (sc, props) in by_subject {
            for (role_prop, subject_prop) in props {
                let Some(prop_decl) = class_decl.properties.get(role_prop) else {
                    return Err(names_missing(format!(
                        "{file}: `{role_class}.{role_prop}` is not a property role `{}` declares",
                        role.name
                    )));
                };
                let Some(subject_type) = subject.property_type(sc, subject_prop) else {
                    return Err(names_missing(format!(
                        "{file}: `{sc}.{subject_prop}` is not a property the subject `{}` declares",
                        subject.name
                    )));
                };
                if subject_type != prop_decl.r#type {
                    return Err(names_missing(format!(
                        "{file}: `{role_class}.{role_prop}` is a `{}` and `{sc}.{subject_prop}` \
                         is a `{subject_type}`; a bound property keeps the role's type",
                        prop_decl.r#type
                    )));
                }
            }
        }
    }

    for (role_rel, binding) in &decl.relationships {
        let Some(rel_decl) = role.file.relationships.get(role_rel) else {
            return Err(names_missing(format!(
                "{file}: `{role_rel}` is not a relationship of role `{}`",
                role.name
            )));
        };
        // The subject edge is written by the class on this end, and the query checker
        // licenses a hop from the authoring class's `edges:` — so every subject class on the
        // authoring end must declare it.
        let (author, other) = match binding.direction {
            Direction::Same => (&rel_decl.from, &rel_decl.to),
            Direction::Reversed => (&rel_decl.to, &rel_decl.from),
        };
        let targets: Vec<&String> = decl.classes.get(other).into_iter().flatten().collect();
        for sc in decl.classes.get(author).into_iter().flatten() {
            let declared = subject.class(sc).is_some_and(|c| {
                c.edges.iter().any(|e| {
                    e.relationship == binding.relationship
                        && e.direction.as_deref() != Some("in")
                        && (e.target == "*" || targets.iter().any(|t| **t == e.target))
                })
            });
            if !declared {
                return Err(names_missing(format!(
                    "{file}: `{role_rel}` is bound to `{}` {}, and subject class `{sc}` under \
                     `{author}` declares no `{}` edge to a class under `{other}`",
                    binding.relationship,
                    match binding.direction {
                        Direction::Same => "the same way round",
                        Direction::Reversed => "reversed",
                    },
                    binding.relationship
                )));
            }
        }
    }

    refuse_two_unbound(&decl, role, file)?;

    Ok(Layer {
        maps: decl.maps(),
        name: decl.name.unwrap_or(decl.corpus),
    })
}

/// Refuse a layer that binds neither the class nor the relationship its role gives one name
/// (#2829). A gap names a term by its name alone, so the two gaps would read as one. With either
/// bound there is one gap at most on the name, and the layer is read.
fn refuse_two_unbound(decl: &LayerDecl, role: &Role, file: &str) -> Result<()> {
    let maps = decl.maps();
    for name in role.file.relationships.keys() {
        if role.file.classes.contains_key(name)
            && maps.subject_classes(name).is_empty()
            && !maps.relationships.contains_key(name)
        {
            bail!(
                "{} in `{}`: `{name}` is both a class and a relationship, and {file} binds \
                 neither; a gap names a term by its name alone, so bind one of them, or give one \
                 of them another name in the role",
                role.toml_rel,
                decl.corpus
            );
        }
    }
    Ok(())
}

/// A binding file, read and held to what can be checked of it alone: a layer at least, each
/// layer named once, no layer that is its own subject, no maps that contradict each other, and
/// each `[[precedence]]` entry between two of its layers, with no circle among them.
pub(crate) struct Binding {
    /// What `intersect` is given: `.yidam/intersections/<name>.toml` without the extension.
    pub(crate) name: String,
    /// The file, from the host's root.
    pub(crate) file: String,
    /// The bytes as read, which the landed record and a seat's comparison hash.
    pub(crate) text: String,
    pub(super) decl: BindingFile,
}

impl Binding {
    /// The binding `name` as the working tree holds it.
    pub(super) fn read(root: &Path, name: &str) -> Result<Self> {
        let path = binding_path(root, name);
        let file = binding_file(name);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let known = binding_names(root)?;
                bail!(
                    "no binding `{name}`: {file} does not exist{}",
                    match known.is_empty() {
                        true => String::from(", and this repository authors none"),
                        false => format!(" (this repository authors {})", known.join(", ")),
                    }
                )
            }
            Err(e) => return Err(e).with_context(|| format!("reading {file}")),
        };
        Self::parse(name, text, &PinAt::Disk(root.to_path_buf())).map_err(|e| {
            Circle::advise(
                e,
                "Remove one, or name norms on each side that do not meet.",
            )
        })
    }

    /// The binding `name` from `text`, wherever it was read. `pin` is where the `.yidam.toml` of
    /// that state is.
    pub(crate) fn parse(name: &str, text: String, pin: &PinAt) -> Result<Self> {
        let file = binding_file(name);
        refuse_collation(&file, name, &text)?;
        let decl: BindingFile = read_toml(&file, &text, pin)?;
        crate::tiers::warn_keys(crate::tiers::Kind::Binding, &text);
        if decl.layers.is_empty() {
            bail!("{file} names no layer");
        }
        let mut names = BTreeSet::new();
        for layer in &decl.layers {
            let named = layer.name.as_deref().unwrap_or(&layer.corpus);
            if named.is_empty() || named.contains(':') {
                bail!(
                    "{file}: `{named}` is not a layer's name: a name is not empty and has no \
                     `:`, which `[[precedence]]` reads as the start of a norm"
                );
            }
            if !names.insert(named.to_string()) {
                bail!(
                    "{file}: two layers are named `{named}`; a layer is named by its corpus \
                     unless it gives a `name`, so two layers reading one corpus need a `name` \
                     each"
                );
            }
            if layer.corpus == decl.subject.corpus {
                bail!(
                    "{file}: the subject and the layer `{named}` are both `{}`; a corpus's \
                     rules are read against another corpus",
                    layer.corpus
                );
            }
            layer.refuse_contradiction(&file)?;
        }
        refuse_circle(&file, &decl.precedence, &names)?;
        refuse_sides(&file, &decl)?;
        Ok(Self {
            name: name.to_string(),
            file,
            text,
            decl,
        })
    }

    /// The corpora it names, and the role each layer reads.
    fn seats(&self) -> Seats {
        Seats {
            subjects: vec![self.decl.subject.corpus.clone()],
            layers: self
                .layers()
                .map(|(_, corpus, role)| (corpus.to_string(), role.to_string()))
                .collect(),
            seat_names: Vec::new(),
        }
    }

    /// The subject's corpus: `.` or a dependency's name.
    pub(crate) fn subject(&self) -> &str {
        &self.decl.subject.corpus
    }

    /// Each layer's `(name, corpus, role)`, in the binding's order.
    pub(crate) fn layers(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.decl.layers.iter().map(|l| {
            (
                l.name.as_deref().unwrap_or(&l.corpus),
                l.corpus.as_str(),
                l.role.as_str(),
            )
        })
    }

    /// The subject classes a layer binds, under any role class. Empty for a layer the
    /// binding does not name.
    pub(crate) fn bound_classes(&self, layer: &str) -> BTreeSet<&str> {
        self.decl
            .layers
            .iter()
            .filter(|l| l.name.as_deref().unwrap_or(&l.corpus) == layer)
            .flat_map(|l| l.classes.values().flatten().map(String::as_str))
            .collect()
    }

    /// Whether the host's own corpus is read: as the subject, as a layer, or for a
    /// `[[precedence]]`'s `because`.
    pub(crate) fn reads_host(&self) -> bool {
        self.decl.subject.corpus == "."
            || self.decl.layers.iter().any(|l| l.corpus == ".")
            || !self.decl.precedence.is_empty()
    }
}

/// The corpora a binding's seats are read from, by name: `.` for the host's own and each
/// dependency's by its name. Each is opened once, however many seats read it.
///
/// Built from the working tree by [`Corpora::open`], and from a commit by
/// [`diff::State`](super::diff::state::State), so one [`evaluate`](super::evaluate::evaluate)
/// reads either.
#[derive(Default)]
pub(crate) struct Corpora(BTreeMap<String, Opened>);

impl Corpora {
    /// Open every seat of `binding` as the working tree holds it, each dependency held to
    /// its pin (RFC-0079 §11).
    pub(super) fn open(root: &Path, binding: &Binding) -> Result<Self> {
        let mut corpora = Self::default();
        if binding.reads_host() {
            corpora.insert(Opened::host(root));
        }
        if binding.subject() != "." {
            let dep = binding.subject();
            let locked = require_pinned_subject(root, dep)?;
            corpora.insert(Opened::dependency(root, dep, locked.as_ref())?);
        }
        for (_, corpus, role) in binding.layers() {
            if corpus == "." {
                continue;
            }
            let locked = require_pinned_layer(root, corpus, role)?;
            if !corpora.0.contains_key(corpus) {
                corpora.insert(Opened::dependency(root, corpus, locked.as_ref())?);
            }
        }
        Ok(corpora)
    }

    pub(super) fn insert(&mut self, opened: Opened) {
        self.0.insert(opened.name.clone(), opened);
    }

    pub(super) fn get(&self, name: &str) -> Option<&Opened> {
        self.0.get(name)
    }
}

/// A layer's role, loaded from the corpus that carries it, and the layer checked against it
/// and the subject. What `evaluate_layer` and a diff's reading of a layer both start from.
pub(super) fn role_and_layer(
    file: &str,
    decl: LayerDecl,
    subject: &Opened,
    rules: &Opened,
) -> Result<(Role, Layer)> {
    let role = role_in(file, rules, &decl.role)?;
    let layer = check_layer(decl, &role, subject, file)?;
    Ok((role, layer))
}
