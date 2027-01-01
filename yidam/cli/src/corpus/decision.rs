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
    /// The file as it was read. `propose` writes questions under `yidam:` here as it does on a
    /// node (#2963), and [`crate::cmd::lint::checks::findings_malformed`] reads the block (#3188).
    pub text: String,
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
            text: text.to_string(),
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
    /// Each name maps to a place in [`Self::ids`], so a caller can say which record a name
    /// reached and not only that it reached one (#2387).
    names: std::collections::HashMap<String, usize>,
    /// Decision records by normalized path, which is what a link resolves to.
    paths: std::collections::HashMap<PathBuf, usize>,
    /// Each record's [`DecisionRecord::id`], in the order the index was built from.
    ids: Vec<String>,
}

impl DecisionIndex {
    pub(crate) fn build(decisions: &[DecisionRecord]) -> Self {
        let stem = |p: &std::path::Path| p.file_stem().map(|s| s.to_string_lossy().into_owned());
        let mut names = std::collections::HashMap::new();
        let mut paths = std::collections::HashMap::new();
        for (at, d) in decisions.iter().enumerate() {
            // The first record to claim a name keeps it, so a corpus where one record's `id:`
            // is another's stem is answered the same way on every run.
            for name in d.decision.id.clone().into_iter().chain(stem(&d.path)) {
                names.entry(name).or_insert(at);
            }
            paths.entry(super::normalize(&d.path)).or_insert(at);
        }
        let ids = decisions.iter().map(DecisionRecord::id).collect();
        Self { names, paths, ids }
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
        self.at(written).map(|at| self.ids[at].as_str())
    }

    /// Where the record `written` names is in the slice this was built from.
    fn at(&self, written: &str) -> Option<usize> {
        self.names.get(written).copied()
    }

    /// The id of the record whose file `path`, already normalized, is.
    pub(crate) fn held_at(&self, path: &Path) -> Option<&str> {
        self.paths.get(path).map(|&at| self.ids[at].as_str())
    }
}

/// Which records other records replace, read from `supersedes:` (#3312).
///
/// Every name goes through a [`DecisionIndex`], so the record a `supersedes:` replaces is the
/// record an edge's `source:` of the same spelling rests on.
///
/// A record that names itself replaces nothing. A record that did not parse names nothing, and
/// `malformed-yaml` reports it.
pub(crate) struct Supersessions {
    /// For each record, the records that name it, in the walk's order and each once.
    by: Vec<Vec<usize>>,
    /// Each name that reaches no record, with the record that wrote it.
    unresolved: Vec<(usize, String)>,
}

/// What replaced a record, each by [`DecisionRecord::id`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Replaced {
    /// The records that name it in `supersedes:`. Never empty.
    pub(crate) by: Vec<String>,
    /// The records at the end of the line: each reached by following `supersedes:` forward, and
    /// replaced by nothing itself. The same as [`Self::by`] where nothing replaced those. Empty
    /// where the records replace one another.
    pub(crate) latest: Vec<String>,
}

impl Supersessions {
    /// `index` has to have been built from `decisions`.
    pub(crate) fn build(decisions: &[DecisionRecord], index: &DecisionIndex) -> Self {
        let mut by = vec![Vec::new(); decisions.len()];
        let mut unresolved: Vec<(usize, String)> = Vec::new();
        for (from, d) in decisions.iter().enumerate() {
            // A blank name is a key nobody filled in.
            for name in d
                .decision
                .superseded()
                .into_iter()
                .filter(|n| !n.is_empty())
            {
                match index.at(name) {
                    Some(at) if at == from || by[at].contains(&from) => {}
                    Some(at) => by[at].push(from),
                    None if unresolved.iter().any(|(f, n)| *f == from && n == name) => {}
                    None => unresolved.push((from, name.to_string())),
                }
            }
        }
        Self { by, unresolved }
    }

    /// Each name in a `supersedes:` that reaches no record, by its record's place.
    pub(crate) fn unresolved(&self) -> &[(usize, String)] {
        &self.unresolved
    }

    /// What replaced the record `written` names, or `None` where nothing did or it names none.
    pub(crate) fn of(&self, index: &DecisionIndex, written: &str) -> Option<Replaced> {
        let start = index.at(written)?;
        if self.by[start].is_empty() {
            return None;
        }
        // In the order they are reached, so a report reads the same on every run.
        let mut reached = vec![start];
        let mut next = 0;
        while let Some(&at) = reached.get(next) {
            for &later in &self.by[at] {
                if !reached.contains(&later) {
                    reached.push(later);
                }
            }
            next += 1;
        }
        let named = |records: &mut dyn Iterator<Item = usize>| {
            records.map(|at| index.ids[at].clone()).collect()
        };
        Some(Replaced {
            by: named(&mut self.by[start].iter().copied()),
            latest: named(&mut reached.into_iter().filter(|&at| self.by[at].is_empty())),
        })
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
            let rel = crate::paths::rel_to(root, &p);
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

    /// What replaced `written`, as `(by, latest)`, over records given as `(stem, yaml)`.
    fn replaced(records: &[(&str, &str)], written: &str) -> Option<(Vec<String>, Vec<String>)> {
        let records: Vec<_> = records.iter().map(|(s, y)| record(s, y)).collect();
        let index = DecisionIndex::build(&records);
        let r = Supersessions::build(&records, &index).of(&index, written)?;
        Some((r.by, r.latest))
    }

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|n| (*n).to_string()).collect()
    }

    /// In a chain, both the record that replaced this one and the one that stands now.
    #[test]
    fn a_chain_names_the_next_record_and_the_last() {
        let chain = [
            ("a", "id: a\n"),
            ("b", "id: b\nsupersedes: a\n"),
            ("c", "id: c\nsupersedes: [b]\n"),
            ("d", "id: d\nsupersedes: c\n"),
        ];
        let got = |written| replaced(&chain, written);
        assert_eq!(got("a"), Some((names(&["b"]), names(&["d"]))));
        assert_eq!(got("c"), Some((names(&["d"]), names(&["d"]))));
        assert_eq!(got("d"), None);
        assert_eq!(got("nothing"), None);
    }

    /// Two records may each replace a part of one.
    #[test]
    fn every_record_that_replaces_one_is_named_once() {
        let split = [
            ("a", "id: a\n"),
            ("b", "id: b\nsupersedes: [a, a]\n"),
            ("c", "id: c\nsupersedes: a\n"),
            ("d", "id: d\nsupersedes: c\n"),
        ];
        let want = (names(&["b", "c"]), names(&["b", "d"]));
        assert_eq!(replaced(&split, "a"), Some(want));
    }

    #[test]
    fn a_record_that_names_itself_is_not_replaced() {
        assert_eq!(replaced(&[("a", "id: a\nsupersedes: a\n")], "a"), None);
        // By its stem too, which is the same record.
        let other = [("0001-a", "id: a\nsupersedes: 0001-a\n")];
        assert_eq!(replaced(&other, "a"), None);
    }

    /// Each is replaced, and no record stands at the end of the line.
    #[test]
    fn two_records_that_replace_each_other_have_no_latest() {
        let pair = [
            ("a", "id: a\nsupersedes: b\n"),
            ("b", "id: b\nsupersedes: a\n"),
        ];
        assert_eq!(replaced(&pair, "a"), Some((names(&["b"]), names(&[]))));
        assert_eq!(replaced(&pair, "b"), Some((names(&["a"]), names(&[]))));
    }

    /// The first record to claim a name keeps it, here as in [`DecisionIndex::named`]: `b` is the
    /// first record's `id:`, and the second record's stem.
    #[test]
    fn a_name_two_records_claim_replaces_the_one_an_edge_reaches() {
        let records = [
            ("a", "id: b\n"),
            ("b", "id: other\n"),
            ("c", "id: c\nsupersedes: b\n"),
        ];
        assert!(replaced(&records, "a").is_some());
        assert!(replaced(&records, "b").is_some());
        assert_eq!(replaced(&records, "other"), None);
    }

    /// A record that did not parse is replaced by its stem, and replaces nothing.
    #[test]
    fn a_malformed_record_is_replaced_by_its_stem_and_replaces_nothing() {
        let records = [
            ("a", "id: 'a\n"),
            ("b", "id: b\nsupersedes: a\n"),
            ("c", "supersedes: b\nsummary: \"unclosed\n"),
        ];
        assert_eq!(
            replaced(&records, "a"),
            Some((names(&["b"]), names(&["b"])))
        );
        assert_eq!(replaced(&records, "b"), None);
    }

    #[test]
    fn a_name_that_reaches_no_record_is_kept_once_and_a_blank_one_is_not() {
        let records = [
            record("a", "id: a\nsupersedes: [gone, '', gone, b]\n"),
            record("b", "id: b\nsupersedes: ''\n"),
            record("c", "id: c\nsupersedes: []\n"),
        ];
        let index = DecisionIndex::build(&records);
        let read = Supersessions::build(&records, &index);
        assert_eq!(read.unresolved(), [(0, "gone".to_string())]);
    }
}
