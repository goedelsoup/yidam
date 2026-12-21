//! A decision record: one `.yidam/decisions/*.yml` file, parsed once.

use std::path::{Path, PathBuf};

/// A decision record, and whether its bytes were the document they were read as.
///
/// The fourth record a yidam repository is written in, and the last one whose parse failure was
/// invisible. `read_decision` was `yidam_core::yaml::from_str(&text).unwrap_or_default()`, so one
/// unclosed quote turned a record that governed a phase into a `Decision` with no `id:` and no
/// `summary:` — which [`crate::cmd::decisions::decision_id`] then names by its file stem and
/// the log renders with an em dash. Nothing in the repository could say the difference between
/// that and a record nobody had filled in, and a corpus lost a phase's decision to it (#1056).
///
/// So the parse outcome is recorded where the parse happens, as it is for a [`super::Node`] and
/// a [`super::Class`], and [`crate::cmd::lint::checks::malformed_yaml`] reports it.
pub struct DecisionRecord {
    pub path: PathBuf,
    pub rel: String,
    pub decision: crate::parse::Decision,
    /// Why the bytes did not parse, when they did not. See [`super::parse_or_default`].
    pub malformed: Option<String>,
}

impl DecisionRecord {
    /// The only constructor, for the reason [`super::Node::parse`] is: [`Self::malformed`] is
    /// unforgeable only while the parse and the record it produced cannot be separated.
    pub(crate) fn parse(path: PathBuf, rel: impl Into<String>, text: &str) -> Self {
        let (decision, malformed) = super::parse_or_default(text);
        Self {
            path,
            rel: rel.into(),
            decision,
            malformed,
        }
    }

    /// How this record is identified: its `id:`, or its file stem when it declares none.
    ///
    /// Both forms are accepted because both are what a reader would write. The fallback is the
    /// log's own, and lives here rather than beside the log — a second rule for naming one
    /// record is a second answer to *which record is this*, and `find_decision` resolves a
    /// pointer by the same name the log prints.
    pub(crate) fn id(&self) -> String {
        self.decision.id.clone().unwrap_or_else(|| {
            self.path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        })
    }

    /// The filename, which is what a link in the log's own directory points at.
    pub(crate) fn filename(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    }
}

/// The decision records a corpus holds, by the two things a node can write to reach one.
///
/// A `source:` names a record, and a `links:` target or a prose link points at its file. Two
/// checks ask whether a value reaches a held record: `edge-source-unresolved` and its entry
/// sibling ask it of a name, and `verified-unsourced` asks it of a name and of a path
/// (RFC-0091). They read one index so that a record an edge may rest on and a record a node's
/// `[verified]` claim may rest on are the same set.
///
/// A record whose YAML did not parse is still held: it is in [`Self::paths`], and in
/// [`Self::names`] by its file stem. `malformed-yaml` reports the file, and reporting every
/// edge that names it as well would put one defect on many nodes.
pub(crate) struct DecisionIndex {
    /// Decision records by declared `id:` and by file stem. Both, because the corpus that asked
    /// keeps them equal and a corpus that does not has not said which it addresses one by.
    /// Each name maps to the record's [`DecisionRecord::id`], so a caller can say which record
    /// a name reached and not only that it reached one (#2387).
    names: std::collections::HashMap<String, String>,
    /// Decision records by normalized path, which is what a link resolves to, each mapped to
    /// the record's [`DecisionRecord::id`].
    paths: std::collections::HashMap<PathBuf, String>,
}

impl DecisionIndex {
    pub(crate) fn build(decisions: &[DecisionRecord]) -> Self {
        let stem = |p: &std::path::Path| p.file_stem().map(|s| s.to_string_lossy().into_owned());
        let mut names = std::collections::HashMap::new();
        let mut paths = std::collections::HashMap::new();
        for d in decisions {
            let id = d.id();
            // The first record to claim a name keeps it, so a corpus where one record's `id:`
            // is another's stem is answered the same way on every run.
            for name in d.decision.id.clone().into_iter().chain(stem(&d.path)) {
                names.entry(name).or_insert_with(|| id.clone());
            }
            paths.entry(super::normalize(&d.path)).or_insert(id);
        }
        Self { names, paths }
    }

    /// Whether `written` is a held record's `id:` or file stem, exactly as written.
    ///
    /// The caller trims, as both edge checks do before they ask. Nothing is folded here, so a
    /// name `edge-source-unresolved` reports cannot be one `verified-unsourced` accepts.
    pub(crate) fn names(&self, written: &str) -> bool {
        self.names.contains_key(written)
    }

    /// The id of the record `written` names, under [`Self::names`]'s rule.
    pub(crate) fn named(&self, written: &str) -> Option<&str> {
        self.names.get(written).map(String::as_str)
    }

    /// The id of the record whose file `path`, already normalized, is.
    pub(crate) fn held_at(&self, path: &Path) -> Option<&str> {
        self.paths.get(path).map(String::as_str)
    }
}

/// Every decision record under `dir`, in the walk's order.
///
/// Takes the directory rather than a root, because `due` and the log resolve one from a path
/// they already hold, and because a decisions directory is the one part of a repository that is
/// read without a [`super::Corpus`] in hand.
pub(crate) fn load_decisions(root: &Path, dir: &Path) -> Vec<DecisionRecord> {
    crate::walk::walk_decision_files(dir)
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .to_string();
            DecisionRecord::parse(p, rel, &text)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(stem: &str, yaml: &str) -> DecisionRecord {
        let rel = format!(".yidam/decisions/{stem}.yml");
        DecisionRecord::parse(PathBuf::from(format!("/repo/{rel}")), rel, yaml)
    }

    /// A record answers to its `id:` and to its file stem, and to nothing else. The value is
    /// compared as written, so a caller that wants padding ignored trims it first.
    #[test]
    fn a_record_is_named_by_its_id_and_by_its_stem() {
        let index = DecisionIndex::build(&[record("0007-walk-depth", "id: walk-depth\n")]);
        assert!(index.names("walk-depth"));
        assert!(index.names("0007-walk-depth"));
        assert!(!index.names(" walk-depth"));
        assert!(!index.names("0007-walk-depth.yml"));
        assert!(!index.names(""));
    }

    /// A link reaches a record by its file, through a normalized path.
    #[test]
    fn a_record_is_held_by_its_normalized_path() {
        let index = DecisionIndex::build(&[record("0007-walk-depth", "id: walk-depth\n")]);
        let written = Path::new("/repo/.yidam/corpus/concept/../../decisions/0007-walk-depth.yml");
        assert_eq!(
            index.held_at(&crate::corpus::normalize(written)),
            Some("walk-depth")
        );
        assert_eq!(
            index.held_at(Path::new("/repo/.yidam/decisions/other.yml")),
            None
        );
    }

    /// A record that did not parse has no `id:`. It is held by its path and named by its stem,
    /// so one broken file is one `malformed-yaml` finding and not one per node that names it.
    #[test]
    fn a_malformed_record_is_held_and_named_by_its_stem() {
        let broken = record("0007-walk-depth", "id: 'walk-depth\n");
        assert!(broken.malformed.is_some());
        let index = DecisionIndex::build(&[broken]);
        assert!(index.names("0007-walk-depth"));
        assert!(!index.names("walk-depth"));
        assert_eq!(
            index.held_at(Path::new("/repo/.yidam/decisions/0007-walk-depth.yml")),
            Some("0007-walk-depth")
        );
    }
}
