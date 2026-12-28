//! The file formats `intersect` reads, as written: `role.toml`, a fixture, and a binding under
//! `.yidam/intersections/` (RFC-0079). A collation's own format is in [`super::collate`].
//!
//! Each struct is one table of one file, and an unknown key is refused. What a declaration
//! means against a corpus is checked where it is loaded, in [`super::role`] and
//! [`super::binding`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::newer::PinAt;

use super::maps::{self, Maps};

/// `role.toml`, as written.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct RoleFile {
    #[serde(default)]
    pub(super) description: String,
    pub(super) norms: NormsDecl,
    #[serde(default)]
    pub(super) classes: BTreeMap<String, RoleClassDecl>,
    #[serde(default)]
    pub(super) relationships: BTreeMap<String, RoleRelDecl>,
}

/// The local class whose nodes are the norms, and the property carrying each rule form.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct NormsDecl {
    pub(super) class: String,
    pub(super) selects: String,
    /// The property naming each norm's `judges` module, a `.rego` file beside `role.toml`.
    #[serde(default)]
    pub(super) judges: Option<String>,
    /// The property naming each norm's `measures` script, a `.glu` file beside `role.toml`.
    #[serde(default)]
    pub(super) measures: Option<String>,
    /// The property listing the role properties each norm's rule reads of a node it selects.
    #[serde(default)]
    pub(super) reads: Option<String>,
    /// The parameters a norm may hold, by name: each the name of a property on the norm's
    /// node, whose value its `measures` script reads beside `selected` (RFC-0087 §1).
    #[serde(default)]
    pub(super) parameters: BTreeMap<String, RolePropDecl>,
}

/// The one parameter type the first version carries (RFC-0087, open question 2).
pub(super) const PARAMETER_TYPE: &str = "number";

/// The signal a script's selection already arrives as, so no parameter may take its name.
pub(super) const SELECTED: &str = "selected";

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct RoleClassDecl {
    #[serde(default)]
    pub(super) description: String,
    #[serde(default)]
    pub(super) properties: BTreeMap<String, RolePropDecl>,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct RolePropDecl {
    pub(super) r#type: String,
    #[serde(default)]
    pub(super) description: String,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct RoleRelDecl {
    pub(super) from: String,
    pub(super) to: String,
    #[serde(default)]
    pub(super) description: String,
}

/// A fixture: a small subject written in the role's own vocabulary.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct FixtureFile {
    #[serde(default)]
    pub(super) nodes: Vec<FixtureNode>,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct FixtureNode {
    pub(super) id: String,
    pub(super) class: String,
    #[serde(default)]
    #[cfg_attr(test, schemars(with = "BTreeMap<String, serde_json::Value>"))]
    pub(super) properties: BTreeMap<String, toml::Value>,
    #[serde(default)]
    pub(super) links: Vec<FixtureLink>,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct FixtureLink {
    pub(super) relationship: String,
    pub(super) to: String,
}

/// `.yidam/intersections/<name>.toml`, as written.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct BindingFile {
    /// Whether a `violated` verdict fails `intersect run` on this binding (#2624). The host
    /// opts in: a default of true would make a dependency's rule a gate on the host's CI the
    /// day it is installed.
    #[serde(default)]
    pub(super) fail_on_violated: bool,
    pub(super) subject: SubjectDecl,
    #[serde(default)]
    pub(super) layers: Vec<LayerDecl>,
    #[serde(default)]
    pub(super) precedence: Vec<PrecedenceDecl>,
}

/// Which side the host follows where two layers both judge one node (RFC-0079 §10). A side that
/// names only its layer stands for the norm of the same name as the other side's (#2769).
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct PrecedenceDecl {
    /// A layer's name, or `<layer>:<norm>`.
    pub(super) over: String,
    /// A layer's name, or `<layer>:<norm>`.
    pub(super) by: String,
    /// A node in the host's own corpus that says why.
    pub(super) because: String,
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct SubjectDecl {
    pub(super) corpus: String,
}

#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct LayerDecl {
    /// What the report and `[[precedence]]` call the layer. Defaults to `corpus`.
    #[serde(default)]
    pub(super) name: Option<String>,
    pub(super) corpus: String,
    pub(super) role: String,
    /// Role class → the subject classes under it.
    #[serde(default)]
    pub(super) classes: maps::ClassMap,
    /// Role class → subject class → role property → subject property.
    #[serde(default)]
    pub(super) properties: maps::PropertyMap,
    /// Role relationship → the subject relationship, and which way it is written.
    #[serde(default)]
    pub(super) relationships: maps::RelationshipMap,
}

impl LayerDecl {
    /// The layer's three maps, as written.
    pub(super) fn maps(&self) -> Maps {
        Maps {
            classes: self.classes.clone(),
            properties: self.properties.clone(),
            relationships: self.relationships.clone(),
        }
    }

    /// Refuse maps that contradict each other, which the file shows whatever the role and the
    /// subject declare: a subject class under two role classes, or a property mapped for a class
    /// the layer does not bind.
    pub(super) fn refuse_contradiction(&self, file: &str) -> Result<()> {
        let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
        for (role_class, subject_classes) in &self.classes {
            for sc in subject_classes {
                if let Some(prev) = seen.insert(sc, role_class) {
                    if prev != role_class {
                        bail!(
                            "{file}: subject class `{sc}` sits under both `{prev}` and \
                             `{role_class}`; a subject class has one role class per layer"
                        );
                    }
                }
            }
        }
        for (role_class, by_subject) in &self.properties {
            for sc in by_subject.keys() {
                if seen.get(sc.as_str()) != Some(&role_class.as_str()) {
                    bail!(
                        "{file}: properties are mapped for `{role_class}` on `{sc}`, which the \
                         binding does not put under `{role_class}`"
                    );
                }
            }
        }
        Ok(())
    }
}

/// A file this command reads strictly, under the line that names a later release where `pin`
/// explains the refusal (#2592, #2763). `file` is what the error calls it.
pub(super) fn read_toml<T: serde::de::DeserializeOwned>(
    file: &str,
    text: &str,
    pin: &PinAt,
) -> Result<T> {
    toml::from_str(text).map_err(|e| {
        let newer = crate::newer::cause(&e, pin);
        let refused = anyhow::Error::new(e).context(format!("{file} does not load"));
        crate::newer::explained(refused, newer)
    })
}

/// The binding file `name` is read from, from the repository's root.
pub(crate) fn binding_file(name: &str) -> String {
    format!(".yidam/intersections/{name}.toml")
}

pub(super) fn binding_path(root: &Path, name: &str) -> PathBuf {
    root.join(".yidam")
        .join("intersections")
        .join(format!("{name}.toml"))
}

/// Every binding the host authors, by name. A collation beside them is not one (RFC-0086 §1).
pub(crate) fn binding_names(root: &Path) -> Result<Vec<String>> {
    Ok(intersection_names(root)?
        .into_iter()
        .filter(|n| shape_on_disk(root, n) != Some(Shape::Collation))
        .collect())
}

/// Every collation the host authors, by name.
pub(crate) fn collation_names(root: &Path) -> Result<Vec<String>> {
    Ok(intersection_names(root)?
        .into_iter()
        .filter(|n| shape_on_disk(root, n) == Some(Shape::Collation))
        .collect())
}

/// The two shapes a file under `.yidam/intersections/` may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// `[subject]` and `[[layers]]`: one subject read against layered rule corpora.
    Binding,
    /// `[template]` and `[[seats]]`: one role read against many subjects (RFC-0086).
    Collation,
}

/// The shape `text` is written in, read off its top-level tables. `None` where it does not
/// parse as TOML or names neither, so the typed read gives the error. A file with both is
/// refused: each command reads one shape of file and writes one report.
pub(super) fn shape(file: &str, text: &str) -> Result<Option<Shape>> {
    let Ok(table) = text.parse::<toml::Table>() else {
        return Ok(None);
    };
    match (
        table.contains_key("subject"),
        table.contains_key("template"),
    ) {
        (true, true) => bail!(
            "{file} has both `[subject]` and `[template]`: a binding is a subject and its \
             layers, read by `intersect run`, and a collation is a template and its seats, read \
             by `intersect collate`; a file is one or the other"
        ),
        (true, false) => Ok(Some(Shape::Binding)),
        (false, true) => Ok(Some(Shape::Collation)),
        (false, false) => Ok(None),
    }
}

/// The shape of `.yidam/intersections/<name>.toml` as the working tree holds it, where it
/// reads as one.
pub(super) fn shape_on_disk(root: &Path, name: &str) -> Option<Shape> {
    let text = std::fs::read_to_string(binding_path(root, name)).ok()?;
    shape(&binding_file(name), &text).ok().flatten()
}

/// Every `.toml` under `.yidam/intersections/`, binding or collation, by name.
fn intersection_names(root: &Path) -> Result<Vec<String>> {
    let dir = root.join(".yidam").join("intersections");
    let mut names: Vec<String> = match std::fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string))
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    names.sort();
    Ok(names)
}
