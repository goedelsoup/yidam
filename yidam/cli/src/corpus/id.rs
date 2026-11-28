//! A node's id: `<class>/<name>`, the path under the corpus directory without its `.yml`.
//!
//! Before #1637 the id was spelled out at each site that needed one, and the sites did not
//! all spell it the same way. They still do not, and this module does not pretend otherwise:
//! it holds each rule the callers actually use, once, under a name that says which one it is.
//! Choosing one rule for all of them changes an id somewhere, and is a decision for its own
//! change rather than a side effect of this one.
//!
//! - [`NodeId::of_rel`] — the strict rule. A repository-relative path under `.yidam/corpus/`
//!   ending `.yml`, or no id at all. The signals table, `derive`'s citation check and the
//!   local-citation corpus key on it.
//! - [`NodeId::written`] — the tolerant rule. The prefix and the suffix are each stripped when
//!   present, and a path missing either keeps what is left. The Gluon arm's projection keys on
//!   it.
//! - [`NodeId::in_class`] — the class-directory rule. The id is the class directory's name and
//!   the file's stem, so a node in a nested directory loses the segments between them, and any
//!   extension is dropped rather than `.yml` alone. The domain model and the warehouse key on
//!   it, because a bundle carries a class name and a file name and no path.
//!
//! **Where the rules disagree** (each has a test below): `.yidam/corpus/a/b/x.yml` is `a/b/x`
//! by the first two rules and `b/x` by the third; `x.yaml` in class `a` is `a/x` by the third
//! and no id, or `a/x.yaml`, by the others. None of the three rewrites a `\` — a caller that
//! wants separators normalised does it first, with [`crate::paths::slash_str`], and the callers
//! that do and do not are visible at the call site.

use std::fmt;
use std::path::Path;

/// The repository-relative directory every node's path starts with, as the ids strip it.
const CORPUS_PREFIX: &str = ".yidam/corpus/";

/// A node's id in this corpus: `<class>/<name>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NodeId(String);

impl NodeId {
    /// The id of the node at `rel`, a repository-relative path, or `None` for a path that is
    /// not under `.yidam/corpus/` or does not end `.yml`.
    ///
    /// Byte-wise on the string as given: no `./` is trimmed and no `\` is rewritten, so a
    /// caller holding a native path slashes it first. An `.ont.yml` is not refused here; every
    /// caller hands this a node's path, and the walk never makes a node of a class file.
    pub(crate) fn of_rel(rel: &str) -> Option<Self> {
        rel.strip_prefix(CORPUS_PREFIX)?
            .strip_suffix(".yml")
            .map(|id| Self(id.to_string()))
    }

    /// The id a path is written as, stripping `.yidam/corpus/` and `.yml` where each is
    /// present and keeping the rest where it is not.
    ///
    /// Each fallback is to the value that reached *that* step, not to the argument: chaining
    /// both onto the argument throws the prefix away again whenever the suffix does not match,
    /// which is a wrong id rather than an error.
    #[cfg_attr(
        not(any(test, feature = "calculators-gluon")),
        expect(
            dead_code,
            reason = "its one caller is the Gluon arm's marshalling, which is behind `calculators-gluon`"
        )
    )]
    pub(crate) fn written(rel: &str) -> Self {
        let rel = rel.strip_prefix(CORPUS_PREFIX).unwrap_or(rel);
        Self(rel.strip_suffix(".yml").unwrap_or(rel).to_string())
    }

    /// The id of the file `filename` in the class directory `class`: `<class>/<stem>`.
    ///
    /// The stem is [`Path::file_stem`]'s, so the last extension goes whatever it is, and a name
    /// with none — or a dotfile — is kept whole.
    pub(crate) fn in_class(class: &str, filename: &str) -> Self {
        let stem = Path::new(filename).file_stem().map_or_else(
            || filename.to_string(),
            |s| s.to_string_lossy().into_owned(),
        );
        Self(format!("{class}/{stem}"))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of_rel(rel: &str) -> Option<String> {
        NodeId::of_rel(rel).map(NodeId::into_string)
    }

    fn written(rel: &str) -> String {
        NodeId::written(rel).into_string()
    }

    fn in_class(class: &str, filename: &str) -> String {
        NodeId::in_class(class, filename).into_string()
    }

    #[test]
    fn the_strict_rule_names_only_a_yml_under_the_corpus() {
        assert_eq!(
            of_rel(".yidam/corpus/gage/canyon-outlet.yml").as_deref(),
            Some("gage/canyon-outlet")
        );
        assert_eq!(of_rel(".yidam/corpus/a/b/x.yml").as_deref(), Some("a/b/x"));
        assert_eq!(
            of_rel(".yidam/corpus/a/x.tar.yml").as_deref(),
            Some("a/x.tar")
        );
        for not_a_node in [
            "docs/cli-reference.md",
            "gage/one.yml",
            ".yidam/corpus/gage/one.yaml",
            ".yidam/corpus/gage/one.md",
            ".yidam/corpus/gage/",
            "./.yidam/corpus/gage/one.yml",
            "/.yidam/corpus/gage/one.yml",
            ".yidam/corpusx/one.yml",
            ".yidam\\corpus\\gage\\one.yml",
        ] {
            assert_eq!(of_rel(not_a_node), None, "{not_a_node}");
        }
    }

    #[test]
    fn the_strict_rule_rewrites_no_separator() {
        // A `\` inside the corpus survives into the id. The callers that slash first get
        // `a/b/x`; the ones that do not get this.
        assert_eq!(
            of_rel(".yidam/corpus/a\\x.yml").as_deref(),
            Some("a\\x"),
            "the caller decides whether a `\\` is a separator"
        );
        assert_eq!(of_rel(".yidam/corpus/a.ont.yml").as_deref(), Some("a.ont"));
    }

    #[test]
    fn the_tolerant_rule_keeps_what_it_cannot_strip() {
        assert_eq!(written(".yidam/corpus/gage/one.yml"), "gage/one");
        assert_eq!(written(".yidam/corpus/gage/one.yaml"), "gage/one.yaml");
        assert_eq!(written(".yidam/corpus/a/b/x.yml"), "a/b/x");
        assert_eq!(written("gage/one.yml"), "gage/one");
        assert_eq!(written("gage/one"), "gage/one");
        assert_eq!(written("docs/x.md"), "docs/x.md");
        assert_eq!(written(".yidam/corpusx/one.yml"), ".yidam/corpusx/one");
        assert_eq!(written(""), "");
    }

    #[test]
    fn the_class_rule_is_the_directory_and_the_stem() {
        assert_eq!(in_class("gage", "one.yml"), "gage/one");
        assert_eq!(in_class("gage", "one.yaml"), "gage/one");
        assert_eq!(in_class("gage", "one.md"), "gage/one");
        assert_eq!(in_class("gage", "one.tar.yml"), "gage/one.tar");
        assert_eq!(in_class("gage", "one"), "gage/one");
        assert_eq!(in_class("gage", ".yml"), "gage/.yml");
        assert_eq!(in_class("gage", ""), "gage/");
    }

    /// The disagreements the module note lists, pinned so a change that unifies the rules has
    /// to say which way each one went.
    #[test]
    fn the_rules_disagree_where_the_module_note_says() {
        assert_eq!(of_rel(".yidam/corpus/a/b/x.yml").as_deref(), Some("a/b/x"));
        assert_eq!(in_class("b", "x.yml"), "b/x");

        assert_eq!(of_rel(".yidam/corpus/a/x.yaml"), None);
        assert_eq!(written(".yidam/corpus/a/x.yaml"), "a/x.yaml");
        assert_eq!(in_class("a", "x.yaml"), "a/x");
    }

    #[test]
    fn an_id_reads_as_its_string() {
        let id = NodeId::written("gage/one.yml");
        assert_eq!(id.as_str(), "gage/one");
        assert_eq!(id.to_string(), "gage/one");
    }
}
