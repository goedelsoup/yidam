//! A node's id: its path under the corpus directory without its `.yml`, every directory kept.
//! `.yidam/corpus/a/x.yml` is `a/x`, and `.yidam/corpus/a/b/x.yml` is `a/b/x`.
//!
//! Before #1637 the id was spelled out at each site that needed one, and the sites did not
//! all spell it the same way. This module holds each rule the callers actually use, once,
//! under a name that says which one it is.
//!
//! - [`NodeId::of_rel`] — the strict rule. A repository-relative path under `.yidam/corpus/`
//!   ending `.yml`, or no id at all. The signals table, `derive`'s citation check and the
//!   local-citation corpus key on it.
//! - [`NodeId::written`] — the tolerant rule. The prefix and the suffix are each stripped when
//!   present, and a path missing either keeps what is left. The Gluon arm's projection keys on
//!   it, as do `lint`'s resolution-scope audit (over a resolved link target, which may land
//!   outside the corpus), `gather` and `pack` (over `query`'s `<class>/<name>.yml`), and the
//!   domain model, the warehouse and an installed dependency (over a path under the corpus
//!   directory, which every walk there ends `.yml`).
//!
//! The domain model and the warehouse once had a third rule, the class directory's name and
//! the file's stem, under which a node below its class directory lost the directories between
//! them: `a/b/x.yml` and `c/b/x.yml` were both `b/x`. The repository owner decided the id is
//! the whole path everywhere (#1637), and the rule went with its last caller.
//!
//! # The other form: a node's path with its `.yml`
//!
//! `query` lists a node as `gage/canyon-outlet.yml`: the path under the corpus directory, **with**
//! its `.yml`. `bench` reports a retrieved node the same way, and so does the language server
//! for a document it holds. That is [`NodePath`], and it is not an id: an id is that string
//! without its `.yml`. The form stays because `query`'s output is read by other tools, and an
//! owner's decision (#1637) kept it.
//!
//! It is read back by [`NodeId::written`] — `gather` and `pack` take the `<class>/<name>.yml`
//! `query` listed and key their own output on the id — and a test below holds that round trip.
//!
//! The three writers differ, and each difference is visible at its call site, not here:
//!
//! | writer | takes the corpus directory off | a path outside it |
//! |---|---|---|
//! | `query::exec::id_of` | the front, as a string, with the directory as an argument | kept whole |
//! | `bench::node_id` | wherever `.yidam/corpus/` first occurs, after slashing `\` | kept whole |
//! | the language server's `Server::node_id` | the front, as a `Path`, then slashed | no form at all |
//!
//! [`NodePath::under_corpus`] is the one place the form is built, from what is left once a
//! caller has taken the corpus directory off by its own rule. It adds nothing and strips
//! nothing: a path with no `.yml` stays without, and an `.ont.yml` keeps its suffix.
//!
//! **Where the id rules disagree** (each has a test below): `x.yaml` in directory `a` is no id by
//! the first rule and `a/x.yaml` by the second. No walk that feeds the second makes a node of
//! a `.yaml`, so the two agree on every node a corpus can hold. Neither rewrites a `\` — a
//! caller that wants separators normalised does it first, with [`crate::paths::slash_str`],
//! and the callers that do and do not are visible at the call site.
//!
//! # A link's target as a node's id
//!
//! [`link_target`] is the one rule the domain model, the warehouse and `pack` read a link by.
//! The target is resolved from the node's path by [`crate::corpus::resolve_target`]. Where it
//! lands inside the corpus directory, the answer is that node's id; anywhere else, the target
//! as written. Before #1637 those three walked `..` by hand from the node's directory instead,
//! and disagreed with the path resolver on a link that leaves the corpus and comes back, an
//! absolute target and `\`. `link_tests` below holds each case.

use std::fmt;
use std::path::Path;

/// The repository-relative directory every node's path starts with, as the ids strip it.
const CORPUS_PREFIX: &str = ".yidam/corpus/";

/// The corpus directory relative to the repository, for a caller that holds a node's path under
/// it and no root: the domain model, which may have come from a bundle, the warehouse and `pack`.
pub(crate) const CORPUS_DIR: &str = ".yidam/corpus";

/// What a link written as `target` in the node at `node` names, for a reader of the corpus
/// under `corpus_dir`: the id of what it lands on when that is inside `corpus_dir`, and
/// `target` as written, byte for byte, when it is not.
///
/// `node` is the node's own path, under `corpus_dir` and spelled from the same place, both
/// relative or both absolute. The target is resolved by [`crate::corpus::resolve_target`], so
/// an absolute target is that path; a `..` past the start of a relative path is dropped, which
/// a root the CLI resolves never meets, being absolute (#1967). Landing on `corpus_dir` answers
/// the empty id, and on a class file its id, `a.ont` for `a.ont.yml`: neither is a node's id.
pub(crate) fn link_target(corpus_dir: &Path, node: &Path, target: &str) -> String {
    let lands = super::resolve_target(node, target);
    match lands.strip_prefix(super::normalize(corpus_dir)) {
        Ok(under) => NodeId::written(&crate::paths::slash(under)).into_string(),
        Err(_) => target.to_string(),
    }
}

/// A node's id in this corpus: its path under the corpus directory, without `.yml`.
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

    /// The id a person typed by hand: the one reader of `neighbors`, `query --paths`, a
    /// `bench` goal's `expect` and a citation's `node:` (#1956).
    ///
    /// Surrounding space is trimmed, then any run of leading `/` and `./`, then one leading
    /// `{corpus_dir}/`, then one trailing `.yml`. So `a/x`, `a/x.yml`, `./a/x`, `/a/x` and
    /// `./.yidam/corpus/a/x.yml` are all `a/x`, and `a/x.yml.yml` is `a/x.yml`, as the strict
    /// rule has it. `corpus_dir` is repository-relative and slashed, with no trailing `/`:
    /// [`CORPUS_DIR`] for a caller that holds no corpus. No `\` is rewritten.
    pub(crate) fn typed(written: &str, corpus_dir: &str) -> Self {
        let mut rest = written.trim();
        while let Some(after) = rest.strip_prefix('/').or_else(|| rest.strip_prefix("./")) {
            rest = after;
        }
        let rest = rest
            .strip_prefix(corpus_dir)
            .and_then(|under| under.strip_prefix('/'))
            .unwrap_or(rest);
        Self(rest.strip_suffix(".yml").unwrap_or(rest).to_string())
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn into_string(self) -> String {
        self.0
    }
}

/// A node's path under the corpus directory, `.yml` kept: the form `query`, `bench` and the
/// language server write, as `gage/canyon-outlet.yml`. Not an id; see the module note.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct NodePath(String);

impl NodePath {
    /// The form of a node whose path under the corpus directory is `under_corpus`.
    ///
    /// The caller takes the corpus directory off the front by its own rule (a string prefix,
    /// the first `.yidam/corpus/` in a slashed path, a `Path` prefix) and decides what a path
    /// that is not under it becomes. This keeps `under_corpus` as it is: no `.yml` is added or
    /// removed and no separator is rewritten, so a caller that wants `\` slashed does it first.
    pub(crate) fn under_corpus(under_corpus: &str) -> Self {
        Self(under_corpus.to_string())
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

    /// The disagreement the module note lists, pinned so a change that unifies the rules has
    /// to say which way it went. A nested node is no longer one (#1637): see
    /// `a_nested_node_keeps_its_directories_by_every_rule`.
    #[test]
    fn the_rules_disagree_where_the_module_note_says() {
        assert_eq!(of_rel(".yidam/corpus/a/x.yaml"), None);
        assert_eq!(written(".yidam/corpus/a/x.yaml"), "a/x.yaml");
    }

    /// The form `query` lists goes back to the node's id through `written`, which is how
    /// `gather` and `pack` read it; and it is the id with its `.yml`.
    #[test]
    fn the_form_goes_back_to_the_nodes_id() {
        for (under_corpus, id) in [
            ("gage/canyon-outlet.yml", "gage/canyon-outlet"),
            ("a/b/x.yml", "a/b/x"),
            ("gage.ont.yml", "gage.ont"),
        ] {
            let form = NodePath::under_corpus(under_corpus).into_string();
            assert_eq!(form, under_corpus, "the form changes nothing it is given");
            assert_eq!(written(&form), id, "{form}");
            assert_eq!(
                format!("{id}.yml"),
                form,
                "an id is the form without its .yml"
            );
            let rel = format!("{CORPUS_PREFIX}{under_corpus}");
            assert_eq!(of_rel(&rel).as_deref(), Some(id), "the strict rule agrees");
        }
    }

    /// The form adds and strips nothing, so each writer's own rule is what the tests beside it
    /// pin. It is not the id of a path it was handed without `.yml`.
    #[test]
    fn the_form_neither_adds_nor_strips_a_suffix_or_a_separator() {
        for kept in ["a/x", "a/x.yaml", "a/x.yml.yml", r"a\x.yml", ""] {
            assert_eq!(NodePath::under_corpus(kept).into_string(), kept);
        }
    }

    #[test]
    fn an_id_reads_as_its_string() {
        let id = NodeId::written("gage/one.yml");
        assert_eq!(id.as_str(), "gage/one");
        assert_eq!(id.to_string(), "gage/one");
    }

    // ── one input table, every rule ───────────────────────────────────────────
    //
    // Each row is `(input, strict, tolerant)`. A change to one rule's handling of an
    // extension, a separator or a path outside the corpus fails the test named for that
    // concern.

    #[test]
    fn each_rule_strips_the_extension_it_names() {
        for (rel, strict, tolerant) in [
            (".yidam/corpus/a/x.yml", Some("a/x"), "a/x"),
            (".yidam/corpus/a/x.md", None, "a/x.md"),
            (".yidam/corpus/a/x.yaml", None, "a/x.yaml"),
            (".yidam/corpus/a/a.b.yml", Some("a/a.b"), "a/a.b"),
            (".yidam/corpus/a/x.yml.yml", Some("a/x.yml"), "a/x.yml"),
            (".yidam/corpus/a/é漢.yml", Some("a/é漢"), "a/é漢"),
        ] {
            assert_eq!(of_rel(rel).as_deref(), strict, "strict: {rel}");
            assert_eq!(written(rel), tolerant, "tolerant: {rel}");
        }
    }

    #[test]
    fn no_rule_rewrites_a_separator() {
        for (rel, strict, tolerant) in [
            (r".yidam\corpus\a\x.yml", None, r".yidam\corpus\a\x"),
            (r".yidam/corpus/a\x.yml", Some(r"a\x"), r"a\x"),
        ] {
            assert_eq!(of_rel(rel).as_deref(), strict, "strict: {rel}");
            assert_eq!(written(rel), tolerant, "tolerant: {rel}");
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

    /// The decision #1637 records: a node below its class directory is its whole path, by
    /// both rules and with or without the corpus prefix, so `a/b/x.yml` and `c/b/x.yml` are
    /// two nodes.
    #[test]
    fn a_nested_node_keeps_its_directories_by_every_rule() {
        let rel = ".yidam/corpus/a/b/x.yml";
        assert_eq!(of_rel(rel).as_deref(), Some("a/b/x"));
        assert_eq!(written(rel), "a/b/x");
        assert_eq!(written("a/b/x.yml"), "a/b/x");
        assert_ne!(written("a/b/x.yml"), written("c/b/x.yml"));
    }
}

/// [`link_target`]'s one rule, case by case, for a node at `.yidam/corpus/a/n.yml`.
#[cfg(test)]
mod link_tests {
    use std::path::Path;

    use super::{link_target, CORPUS_DIR};

    const FROM: &str = ".yidam/corpus/a/n.yml";

    fn resolve(target: &str) -> String {
        link_target(Path::new(CORPUS_DIR), Path::new(FROM), target)
    }

    #[test]
    fn a_link_inside_the_corpus_is_the_id_it_lands_on() {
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
            assert_eq!(resolve(target), id, "{target}");
        }
    }

    /// A link resolves from every directory of its node, so a sibling of a node below its
    /// class directory is reached by the id that sibling has.
    #[test]
    fn a_link_resolves_from_every_directory_of_its_node() {
        let nested = |target| {
            link_target(
                Path::new(CORPUS_DIR),
                Path::new(".yidam/corpus/a/b/x.yml"),
                target,
            )
        };
        assert_eq!(nested("y.yml"), "a/b/y");
        assert_eq!(nested("../z.yml"), "a/z");
        assert_eq!(nested("../../c/b/x.yml"), "c/b/x");
        assert_eq!(nested("../../../skills/x.md"), "../../../skills/x.md");
    }

    /// Only `.yml` is stripped, and a `#fragment` is not split off: the id keeps it.
    #[test]
    fn only_yml_is_stripped_and_a_fragment_is_kept() {
        for (target, id) in [
            ("../b/x.md", "b/x.md"),
            ("../b/x.yaml", "b/x.yaml"),
            ("x.yml#frag", "a/x.yml#frag"),
            ("../b/x.yml#frag", "b/x.yml#frag"),
        ] {
            assert_eq!(resolve(target), id, "{target}");
        }
    }

    /// A link that leaves the corpus and comes back in is the node it comes back to. The hand
    /// walk this replaced gave up at the first `..` past the corpus and kept the text.
    #[test]
    fn a_link_out_of_the_corpus_and_back_is_the_node_it_reaches() {
        assert_eq!(resolve("../../corpus/a/x.yml"), "a/x");
        assert_eq!(resolve("../../corpus/b/../a/x.yml"), "a/x");
    }

    /// A link that leaves the corpus and stays out is kept exactly as the node wrote it: the
    /// catalog link every example node carries, a sibling directory whose name starts with
    /// `corpus`, and a climb above the repository.
    #[test]
    fn a_link_that_stays_out_of_the_corpus_is_kept_as_written() {
        for target in [
            "../../catalog/c.md",
            "../../catalog/../catalog/c.md",
            "../../corpusx/x.yml",
            "../../../../up.yml",
        ] {
            assert_eq!(resolve(target), target);
        }
    }

    /// An absolute target is that path. It is not under a relative corpus directory, so it is
    /// kept as written; the hand walk read it as relative, and `/abs.yml` was `a/abs`. Under an
    /// absolute corpus directory it is the node it names.
    #[test]
    fn an_absolute_target_is_the_path_it_names() {
        assert_eq!(resolve("/abs.yml"), "/abs.yml");
        assert_eq!(
            link_target(
                Path::new("/r/.yidam/corpus"),
                Path::new("/r/.yidam/corpus/a/n.yml"),
                "/r/.yidam/corpus/b/x.yml",
            ),
            "b/x"
        );
    }

    /// The separator is the platform's to the path resolver. On Unix a `\` is part of the file
    /// name, which lands in the corpus, and the id slashes it. The hand walk kept it: `a/b\x`.
    #[cfg(unix)]
    #[test]
    fn a_backslash_lands_in_the_corpus_and_the_id_slashes_it() {
        assert_eq!(resolve(r"b\x.yml"), "a/b/x");
    }

    /// The empty target and `.` land on the node's own directory, `..` on the corpus directory
    /// itself and `../a.ont.yml` on a class file. Each is answered as an id no node has, as the
    /// hand walk answered it.
    #[test]
    fn a_link_to_a_directory_or_a_class_file_is_an_id_no_node_has() {
        assert_eq!(resolve(""), "a");
        assert_eq!(resolve("."), "a");
        assert_eq!(resolve(".."), "");
        assert_eq!(resolve("../a.ont.yml"), "a.ont");
    }

    /// The corpus directory and the node may be spelled with `.` and `..`: both are normalised
    /// before one is taken off the other.
    #[test]
    fn the_corpus_directory_is_compared_normalised() {
        assert_eq!(
            link_target(
                Path::new("r/./x/../.yidam/corpus"),
                Path::new("r/./x/../.yidam/corpus/a/n.yml"),
                "y.yml",
            ),
            "a/y"
        );
    }
}
