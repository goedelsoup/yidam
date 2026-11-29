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
//!   it, as do `lint`'s resolution-scope audit (over a resolved link target, which may land
//!   outside the corpus) and `gather` and `pack` (over `query`'s `<class>/<name>.yml`).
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
//!
//! A link is resolved to a node by two functions as well, [`crate::corpus::resolve_target`]
//! and [`crate::model::resolve_link_target`], and they disagree on targets that leave the
//! corpus, absolute targets and `\`. `link_tests` below pins each case.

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
    /// which is a wrong id rather than an error. One `.yml` is stripped, not every trailing
    /// one: `x.yml.yml` is `x.yml`, as the strict rule has it.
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

    // ── one input table, every rule ───────────────────────────────────────────
    //
    // Each row is `(input, strict, tolerant)`, and the class rule is fed the input's parent
    // directory name and file name, as the domain model's walk does. A change to one rule's
    // handling of an extension, a separator or a path outside the corpus fails the test named
    // for that concern.

    fn class_rule(rel: &str) -> String {
        let p = Path::new(rel);
        let class = p
            .parent()
            .and_then(Path::file_name)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file = p
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        in_class(&class, &file)
    }

    #[test]
    fn each_rule_strips_the_extension_it_names() {
        for (rel, strict, tolerant, class) in [
            (".yidam/corpus/a/x.yml", Some("a/x"), "a/x", "a/x"),
            (".yidam/corpus/a/x.md", None, "a/x.md", "a/x"),
            (".yidam/corpus/a/x.yaml", None, "a/x.yaml", "a/x"),
            (".yidam/corpus/a/a.b.yml", Some("a/a.b"), "a/a.b", "a/a.b"),
            (
                ".yidam/corpus/a/x.yml.yml",
                Some("a/x.yml"),
                "a/x.yml",
                "a/x.yml",
            ),
            (".yidam/corpus/a/é漢.yml", Some("a/é漢"), "a/é漢", "a/é漢"),
        ] {
            assert_eq!(of_rel(rel).as_deref(), strict, "strict: {rel}");
            assert_eq!(written(rel), tolerant, "tolerant: {rel}");
            assert_eq!(class_rule(rel), class, "class: {rel}");
        }
    }

    #[test]
    fn no_rule_rewrites_a_separator() {
        for (rel, strict, tolerant, class) in [
            (
                r".yidam\corpus\a\x.yml",
                None,
                r".yidam\corpus\a\x",
                r"/.yidam\corpus\a\x",
            ),
            (
                r".yidam/corpus/a\x.yml",
                Some(r"a\x"),
                r"a\x",
                r"corpus/a\x",
            ),
        ] {
            assert_eq!(of_rel(rel).as_deref(), strict, "strict: {rel}");
            assert_eq!(written(rel), tolerant, "tolerant: {rel}");
            // The class rule is fed by `Path`, which splits on `\` where that is a separator.
            #[cfg(unix)]
            assert_eq!(class_rule(rel), class, "class: {rel}");
            #[cfg(not(unix))]
            let _ = class;
        }
        // Slashing first is the caller's half, and gives the id the forward-slash path has.
        assert_eq!(
            of_rel(&crate::paths::slash_str(r".yidam\corpus\a\x.yml")).as_deref(),
            Some("a/x")
        );
    }

    #[test]
    fn a_path_outside_the_corpus_has_no_strict_id_and_keeps_its_spelling() {
        for (rel, tolerant) in [
            ("docs/x.yml", "docs/x"),
            (
                "../elsewhere/.yidam/corpus/a/x.yml",
                "../elsewhere/.yidam/corpus/a/x",
            ),
            ("./.yidam/corpus/a/x.yml", "./.yidam/corpus/a/x"),
            (".yidam/corpusx/a/x.yml", ".yidam/corpusx/a/x"),
            ("/a/x.yml", "/a/x"),
            (".yidam/catalog/c.md", ".yidam/catalog/c.md"),
        ] {
            assert_eq!(of_rel(rel), None, "strict: {rel}");
            assert_eq!(written(rel), tolerant, "tolerant: {rel}");
        }
    }

    #[test]
    fn a_nested_node_keeps_its_directories_except_by_the_class_rule() {
        let rel = ".yidam/corpus/a/b/x.yml";
        assert_eq!(of_rel(rel).as_deref(), Some("a/b/x"));
        assert_eq!(written(rel), "a/b/x");
        assert_eq!(class_rule(rel), "b/x");
    }
}

/// The two link resolvers over one table: [`crate::corpus::resolve_target`], which resolves a
/// target against the authoring node's path, and [`crate::model::resolve_link_target`], which
/// resolves it against the node's class directory and answers an id. They are not one function
/// (#1637), and these pin where they agree and where they do not, so a change that merges them
/// has to say which way each disagreement went.
#[cfg(test)]
mod link_tests {
    use std::path::Path;

    use super::NodeId;

    const FROM: &str = ".yidam/corpus/a/n.yml";

    /// The path-based resolver, carried to an id the way `lint`'s scope audit carries it.
    fn by_path(target: &str) -> String {
        let resolved = crate::paths::slash(&crate::corpus::resolve_target(Path::new(FROM), target));
        NodeId::written(&resolved).into_string()
    }

    fn by_class(target: &str) -> String {
        crate::model::resolve_link_target("a", target)
    }

    #[test]
    fn both_resolvers_agree_on_a_link_inside_the_corpus() {
        for (target, id) in [
            ("x.yml", "a/x"),
            ("./x.yml", "a/x"),
            ("../b/x.yml", "b/x"),
            ("sub/./x.yml", "a/sub/x"),
            ("x.yml/", "a/x"),
            ("a//x.yml", "a/a/x"),
            ("é漢.yml", "a/é漢"),
            ("a.b.yml", "a/a.b"),
        ] {
            assert_eq!(by_path(target), id, "by path: {target}");
            assert_eq!(by_class(target), id, "by class: {target}");
        }
    }

    /// Only `.yml` is stripped, and a `#fragment` is not split off by either: the id keeps it.
    #[test]
    fn both_resolvers_strip_only_yml_and_keep_a_fragment() {
        for (target, id) in [
            ("../b/x.md", "b/x.md"),
            ("../b/x.yaml", "b/x.yaml"),
            ("x.yml#frag", "a/x.yml#frag"),
            ("../b/x.yml#frag", "b/x.yml#frag"),
        ] {
            assert_eq!(by_path(target), id, "by path: {target}");
            assert_eq!(by_class(target), id, "by class: {target}");
        }
    }

    /// A target that climbs out of the corpus is returned as written by the class resolver and
    /// as the path it lands on by the path resolver.
    #[test]
    fn a_link_out_of_the_corpus_is_no_node_by_either() {
        assert_eq!(by_path("../../catalog/c.md"), ".yidam/catalog/c.md");
        assert_eq!(by_class("../../catalog/c.md"), "../../catalog/c.md");
        assert_eq!(by_path("../../corpusx/x.yml"), ".yidam/corpusx/x");
        assert_eq!(by_class("../../corpusx/x.yml"), "../../corpusx/x.yml");
    }

    #[test]
    fn the_class_resolver_splits_on_forward_slashes_only() {
        assert_eq!(by_class(r"b\x.yml"), r"a/b\x");
        // The path resolver leaves the separator to the platform; on this one a `\` is part
        // of the file name, which `slash` then rewrites.
        #[cfg(unix)]
        assert_eq!(
            crate::corpus::resolve_target(Path::new(FROM), r"b\x.yml"),
            Path::new(r".yidam/corpus/a/b\x.yml")
        );
    }

    /// Where the two disagree today. Each is a separate question (#1637's report), and each
    /// line here has to change on purpose.
    #[test]
    fn the_resolvers_disagree_where_the_report_says() {
        // Out and back in: the class resolver gives up at the first `..` past the corpus.
        assert_eq!(by_path("../../corpus/a/x.yml"), "a/x");
        assert_eq!(by_class("../../corpus/a/x.yml"), "../../corpus/a/x.yml");
        // Above the repository: the path resolver stops at the start of a relative path.
        assert_eq!(by_path("../../../../up.yml"), "up");
        assert_eq!(by_class("../../../../up.yml"), "../../../../up.yml");
        // An absolute target: replaced by the path resolver, read as relative by the class one.
        assert_eq!(by_path("/abs.yml"), "/abs");
        assert_eq!(by_class("/abs.yml"), "a/abs");
        // A backslash: a separator after `slash`, a name character to the class resolver.
        assert_eq!(by_path(r"b\x.yml"), "a/b/x");
        assert_eq!(by_class(r"b\x.yml"), r"a/b\x");
        // An empty target is where they meet again: the authoring node's directory, by path,
        // and its class, by class — the same string, and no node's id.
        assert_eq!(by_path(""), "a");
        assert_eq!(by_class(""), "a");
    }
}
