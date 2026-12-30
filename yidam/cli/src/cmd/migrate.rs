//! `yidam migrate` — changing an ontology without breaking every corpus that adopted it.
//!
//! A typed ontology is only as good as its ability to change, and until the class contract
//! gated, changing one was merely tedious: hand-edit the class, grep for instances, hope.
//! Now it is a build break. Add a property and every instance trips `missing-property`;
//! retype one and they trip `property-type`; re-target an edge and they trip
//! `edge-target-class`. A corpus cannot adopt a *corrected* class definition without
//! failing its own gate in the interval — which is a strong incentive to leave the
//! definition wrong.
//!
//! # The operations that change a class
//!
//! | Operation | What it touches |
//! |---|---|
//! | class rename | the class file, its directory, every instance's `class:`, every edge `target:` at both ends, and every link that resolved into the directory |
//! | property rename | the declaration, and the key on every instance carrying it |
//! | property retype | the declaration, plus every instance value the new type only rewrites the *quoting* of — and it **refuses** a value the new type cannot admit at all |
//! | value rename | one item of the declaration's `values:` list, and the value on every instance holding it |
//! | edge re-target | the declaration; the mirror its old target held, which is removed; and a report of the instances now in violation |
//! | promote | a list property's entries, each into a node of another class, linked back; the declaration goes ([`crate::cmd::migrate_promote`]) |
//! | move property | the declaration, and each value to the one instance of the new class its owner is linked with ([`crate::cmd::migrate_move`]) |
//! | move edge | the declaration and its mirror, and each link to the one instance of the new class its author is linked with |
//! | remove property | the declaration and every value, each kept in the migration record ([`crate::cmd::migrate_remove`]) |
//! | remove edge | the declaration, its mirror and every link by it, each kept in the migration record |
//! | split | the class file copied under a new name, the named instances moved to it, and every edge at the class declared at both ([`crate::cmd::migrate_reclass`]) |
//! | merge | every instance moved to the other class, every edge at the class retargeted, and the class file deleted |
//! | retire | the class files, which have no instances, and every edge declared at them |
//!
//! Each of them names the decision record it belongs to, or drafts one (RFC-0093 §3). The rest
//! of [`Operation`] moves data or scaffolding between shapes and changes no class.
//!
//! # What it refuses to guess
//!
//! A retype is the operation with a wrong answer available. `type: string` → `type: date`
//! over a value reading `last spring` has no mechanical conversion, and inventing one — or
//! writing the field back as a string and calling it migrated — would put the corpus in a
//! state its own gate rejects while reporting success. So a retype that cannot be performed
//! is `blocked`, listing the instances and their values, and **nothing is written**.
//!
//! The check that decides is [`crate::cmd::lint::checks::property_type_violation`] — the
//! same predicate `property-type` gates on, not a second reading of it. A migration that
//! disagreed with the gate about what a valid value is would be a migration into a failing
//! build.
//!
//! A retype *into* `string` on a property that declares `values:` (RFC-0044) is held to that
//! set by the same rule: the set was carried and ignored on the type the property had, it
//! binds on `string`, and an instance outside it is reported and blocks. Widening the set or
//! fixing the value is a judgment about what the instance meant, and both are the author's.
//!
//! **Requoting is not guessing**, and it was refused along with the guesses until #1044. Two
//! of `property-type`'s messages name their own repair: a `number` holding `"24"` is told to
//! *unquote it*, and a `string` holding a bare `24` — or a `date` holding a bare `1985` — is
//! told to *quote it*. Those are the same bytes written the other way, and a retype that
//! refused them was asking an author to carry out an instruction character for character
//! before it would run. So it performs them, on the instances and nowhere else, and verifies
//! each one by parsing what it would write and putting that back through the gate's
//! predicate. `about 24` and `~24` still refuse: there is no number in them to unquote, and
//! the tilde was carrying a meaning the number cannot.
//!
//! # Line edits, not a YAML round-trip
//!
//! Every rewrite here is a line edit, as `rename`'s is. Parsing and re-emitting the
//! document would reformat every file it touched: comments dropped, block scalars
//! reflowed, key order normalized. The diff a reviewer reads is the whole value of an
//! epistemic commit, and a migration that produced a thousand-line diff for a two-field
//! change would not be read at all.

use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::paths::yidam_corpus_dir;
use crate::walk::{walk_corpus_instances, walk_ont_files};

use super::migrate_blocks::Unaliased;
use super::migrate_op::Kind;
use super::rename::{Edit, Unhandled};
use super::rename_filters;
use super::rename_questions;
use super::to_stage::{self, ToStage};
use crate::corpus::resolve_target;
use crate::yaml_text::{
    key_on, needs_escape, one_line, quoted, raw_scalar_on, reads_bare, scalar, scalar_on,
    single_quoted, unquoted,
};

/// Which migration to perform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    /// `<old>.ont.yml` and `corpus/<old>/` become `<new>`.
    ClassRename { old: String, new: String },
    /// A declared property changes name on the class and on every instance.
    PropertyRename {
        class: String,
        old: String,
        new: String,
    },
    /// A declared property changes type. Refuses when an instance would not satisfy it.
    PropertyRetype {
        class: String,
        property: String,
        new_type: String,
    },
    /// One value of a declared `values:` set (RFC-0044) changes name on the class and on every
    /// instance holding it.
    ///
    /// `property-rename`'s shape one level down: the set is closed, so a value cannot be
    /// renamed on the instances without the declaration, or on the declaration without every
    /// instance tripping `property-type` in the interval.
    ValueRename {
        class: String,
        property: String,
        from: String,
        to: String,
    },
    /// A declared relationship points at a different class.
    EdgeRetarget {
        class: String,
        relationship: String,
        new_target: String,
    },
    /// A list property's entries become nodes of another class, linked back to their owners
    /// (RFC-0093 §4). See [`crate::cmd::migrate_promote`].
    Promote(super::migrate_promote::Promote),
    /// Move a property's declaration and its values to another class (RFC-0093 §4). See
    /// [`crate::cmd::migrate_move`].
    MoveProperty(super::migrate_move::MoveProperty),
    /// Move an edge's declaration and its links to another class (RFC-0093 §4).
    MoveEdge(super::migrate_move::MoveEdge),
    /// Remove a property's declaration and its values (RFC-0093 §5). See
    /// [`crate::cmd::migrate_remove`].
    RemoveProperty(super::migrate_remove::RemoveProperty),
    /// Remove an edge's declaration and its links (RFC-0093 §5).
    RemoveEdge(super::migrate_remove::RemoveEdge),
    /// Move named instances of a class to a new one declared as it is (RFC-0093 §6). See
    /// [`crate::cmd::migrate_reclass`].
    Split(super::migrate_reclass::Split),
    /// Move every instance of a class to another, and delete the class (RFC-0093 §6).
    Merge(super::migrate_reclass::Merge),
    /// Delete classes that have no instances (RFC-0093 §6).
    Retire(super::migrate_reclass::Retire),
    /// Every reference written inside an evidence tag becomes a `references:` entry.
    ///
    /// The one operation here that migrates *data* rather than the ontology over it, and the
    /// reason it belongs anyway: it is the same event shape — a mechanical rewrite across
    /// hundreds of files under one commit subject, with a record of what it refused. See
    /// [`crate::cmd::migrate_references`].
    References,
    /// Every paragraph an earlier `propose` spliced into prose becomes a `yidam:` record.
    ///
    /// The one-time lift #712 left behind. Like [`Self::References`] it migrates *data* rather
    /// than the ontology over it, and for the same reason it belongs here: a mechanical rewrite
    /// across every node under one commit subject, with a record of what it refused. See
    /// [`crate::cmd::migrate_findings`].
    Findings,
    /// `AGENTS.md`'s whole-file reading list becomes the `yidam routes` block (#1135).
    ///
    /// Migrates neither the ontology nor the data but the scaffold, and belongs here for the
    /// same reason the two lifts do: a one-time mechanical rewrite with a record of what it
    /// refused. See [`crate::cmd::migrate_routes`].
    Routes,
    /// `ci.yml` and `CLAUDE.md` get the regions `yidam-vendor-update` rewrites (#1054), and
    /// `.claude/settings.json` the loop's two hooks (#1444).
    ///
    /// Migrates the scaffold, as [`Self::Routes`] does, and for the same reason. See
    /// [`crate::cmd::migrate_scaffold`].
    Scaffold {
        entries: Vec<super::migrate_scaffold::Entry>,
    },
    /// Every catalog location of kind `doi` or `pmc` becomes `kind: identifier` (RFC-0048 §2).
    ///
    /// Migrates data, as [`Self::References`] does, and for the same reason. See
    /// [`crate::cmd::migrate_locations`].
    Locations,
    /// Every unpinned `file` location whose entry dates its read in prose gains `commit:`, and
    /// `repo:` for a sibling's commit (RFC-0051 §7).
    ///
    /// Migrates data, as [`Self::Locations`] does, and for the same reason. See
    /// [`crate::cmd::migrate_pins`].
    Pins,
    /// Every catalog entry's `used-by:` block is deleted; the citations are the record
    /// (RFC-0053 §2.2).
    ///
    /// Migrates data, as [`Self::Locations`] does, and for the same reason. See
    /// [`crate::cmd::migrate_used_by`].
    UsedBy,
}

impl Operation {
    /// Whether this changes a class definition, and so belongs to a decision record.
    ///
    /// Every variant is named, so a new operation cannot be added without answering.
    pub(crate) fn changes_a_class(&self) -> bool {
        match self {
            Self::ClassRename { .. }
            | Self::PropertyRename { .. }
            | Self::PropertyRetype { .. }
            | Self::ValueRename { .. }
            | Self::EdgeRetarget { .. }
            | Self::Promote(_)
            | Self::MoveProperty(_)
            | Self::MoveEdge(_)
            | Self::RemoveProperty(_)
            | Self::RemoveEdge(_)
            | Self::Split(_)
            | Self::Merge(_)
            | Self::Retire(_) => true,
            Self::References
            | Self::Findings
            | Self::Routes
            | Self::Scaffold { .. }
            | Self::Locations
            | Self::Pins
            | Self::UsedBy => false,
        }
    }

    /// Whether the plan holds whole files, which [`super::migrate_restructure::apply`] writes.
    fn restructures(&self) -> bool {
        matches!(
            self,
            Self::Promote(_)
                | Self::MoveProperty(_)
                | Self::MoveEdge(_)
                | Self::RemoveProperty(_)
                | Self::RemoveEdge(_)
                | Self::Split(_)
                | Self::Merge(_)
                | Self::Retire(_)
                // Its plan may take a mirror out of a class file (#3051).
                | Self::EdgeRetarget { .. }
        )
    }

    /// The kind, as the migration record and the report name it.
    pub fn kind(&self) -> Kind {
        match self {
            Self::ClassRename { .. } => Kind::ClassRename,
            Self::PropertyRename { .. } => Kind::PropertyRename,
            Self::PropertyRetype { .. } => Kind::PropertyRetype,
            Self::ValueRename { .. } => Kind::ValueRename,
            Self::EdgeRetarget { .. } => Kind::EdgeRetarget,
            Self::Promote(_) => Kind::Promote,
            Self::MoveProperty(_) => Kind::MoveProperty,
            Self::MoveEdge(_) => Kind::MoveEdge,
            Self::RemoveProperty(_) => Kind::RemoveProperty,
            Self::RemoveEdge(_) => Kind::RemoveEdge,
            Self::Split(_) => Kind::Split,
            Self::Merge(_) => Kind::Merge,
            Self::Retire(_) => Kind::Retire,
            Self::References => Kind::References,
            Self::Findings => Kind::Findings,
            Self::Routes => Kind::Routes,
            Self::Scaffold { .. } => Kind::Scaffold,
            Self::Locations => Kind::Locations,
            Self::Pins => Kind::Pins,
            Self::UsedBy => Kind::UsedBy,
        }
    }

    /// One line, for the commit subject and the record's summary.
    pub fn summary(&self) -> String {
        match self {
            Self::ClassRename { old, new } => format!("class `{old}` → `{new}`"),
            Self::PropertyRename { class, old, new } => {
                format!("`{class}.{old}` → `{class}.{new}`")
            }
            Self::PropertyRetype {
                class,
                property,
                new_type,
            } => format!("`{class}.{property}` is now `{new_type}`"),
            Self::ValueRename {
                class,
                property,
                from,
                to,
            } => format!("`{class}.{property}`: `{from}` → `{to}`"),
            Self::EdgeRetarget {
                class,
                relationship,
                new_target,
            } => format!("`{class}` — `{relationship}` now targets `{new_target}`"),
            Self::Promote(p) => p.summary(),
            Self::MoveProperty(m) => m.summary(),
            Self::MoveEdge(m) => m.summary(),
            Self::RemoveProperty(m) => m.summary(),
            Self::RemoveEdge(m) => m.summary(),
            Self::Split(m) => m.summary(),
            Self::Merge(m) => m.summary(),
            Self::Retire(m) => m.summary(),
            // Replaced once planned: what this migration *is* is how much of the corpus it
            // reaches, which is not known until the corpus has been read. This stable form is
            // what `free_stem` slugs, so it must not begin with the operation's own name —
            // `references-references-out-of-evidence-tags.yml` is a filename a corpus keeps.
            Self::References => "evidence tags into the reference field".to_string(),
            // Replaced once planned, for the reason above, and a stable form that does not
            // begin with the operation's own name for the same one.
            Self::Findings => "legacy propose paragraphs into records".to_string(),
            // Replaced once planned, and for the same reasons as the two above.
            Self::Routes => "AGENTS.md reading list into a generated block".to_string(),
            // A stable form that does not begin with the operation's own name, as above.
            Self::Scaffold { .. } => {
                "ci.yml and CLAUDE.md regions a re-vendor updates, and the loop's \
                               hooks in .claude/settings.json"
                    .to_string()
            }
            // A stable form that does not begin with the operation's own name, as above.
            Self::Locations => "doi and pmc catalog locations into identifiers".to_string(),
            // A stable form that does not begin with the operation's own name, as above.
            Self::Pins => "reads dated in catalog prose into commit pins".to_string(),
            // A stable form that does not begin with the operation's own name, as above.
            Self::UsedBy => "stored citer lists out of the catalog".to_string(),
        }
    }
}

/// An instance the migration leaves in a state the gate will reject.
///
/// Distinct from `blocked`, which stops the migration. This is work the migration *creates*
/// and cannot do: re-targeting an edge is a decision about the ontology, and which instances
/// should now point elsewhere is a decision about the corpus. Reporting them is the whole
/// difference between "migrated" and "migrated and quietly broke forty nodes".
#[derive(Debug, serde::Serialize)]
pub struct Violation {
    pub node: String,
    pub detail: String,
}

#[derive(Debug, serde::Serialize)]
pub struct MigrateReport {
    pub corpus_dir: String,
    /// The operation, as [`Operation::kind`] names it: `class-rename`, `promote`, `pins`.
    pub operation: Kind,
    pub summary: String,
    /// Whether anything was written. False for `--dry-run`, and false whenever `blocked` is
    /// non-empty.
    pub applied: bool,
    /// File moves. One per instance for a class rename; empty otherwise.
    pub moves: Vec<Edit>,
    pub edits: Vec<Edit>,
    /// The `moved-from:` line written into each instance a class rename moves, so that its
    /// ages carry across the move (#1192) — the line `rename` writes, placed the same way.
    /// Reported under the instance's new path. Empty for every other operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub moved_from: Vec<Edit>,
    /// Files this migration creates, repository-relative: the nodes a promotion writes, and the
    /// class it drafts for them. Empty for every other operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub created: Vec<String>,
    /// What this deletes and writes nowhere else, by the file it came from: each item's source
    /// text, comments and spelling included. Parsed, `-0.00920` would come back `-0.0092`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub removed: BTreeMap<String, Vec<String>>,
    /// Instances `move-property --keep` left holding their value, and why each had nowhere to
    /// send it. Empty for every other operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Violation>,
    /// The decision record a class change belongs to. `None` for a migration that changes no
    /// class.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<super::migrate_restructure::DecisionNote>,
    /// What a restructuring writes. Not reported: `edits` and `created` say the same in the
    /// terms a reader wants.
    #[serde(skip)]
    pub changes: Vec<super::migrate_restructure::FileChange>,
    /// What the migration record is named, and the decision beside it. See [`free_stem`].
    #[serde(skip)]
    pub stem: String,
    /// What a restructuring counts, and how many: `value`, `link`. Its edits are several to each.
    #[serde(skip)]
    pub units: Option<(usize, &'static str)>,
    /// What an edge retarget did about the declaration at the other end, in sentences. Printed
    /// with the plan; `edits` and `removed` carry the same facts for a reader of the report.
    #[serde(skip)]
    pub mirror: Vec<String>,
    /// That a class rename drops an alias, because it is the class's name now. A sentence,
    /// printed with the plan; `edits` and `removed` carry the same fact, as for `mirror`.
    #[serde(skip)]
    pub unaliased: Option<String>,
    /// Instances this migration leaves in violation. Reported, never silently fixed.
    pub violations: Vec<Violation>,
    /// Markdown references to a renamed path, and each goal whose query this affects and does not
    /// rewrite. Reported, never rewritten.
    pub unhandled: Vec<Unhandled>,
    /// How many of `unhandled` are goals. The goal set was read where there is one, so then every
    /// row in that file is a goal, and otherwise the row is the set that could not be. A row in
    /// the question set is always that set, which a split or a merge reads too.
    #[serde(skip)]
    pub goals_left: usize,
    /// References lifted out of evidence-tag details. Empty for every ontology operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lifted: Vec<super::migrate_references::Lift>,
    /// Evidence-tag details naming nothing addressable.
    ///
    /// **A count and not a list.** 614 details across the measured corpora are prose — "owner
    /// attestation, no document in hand" — and printing them as work to do would tell an author
    /// to fix 614 details that are correct. What a detail *should* have resolved to is
    /// `reference-not-in-the-grammar`'s question, not this one.
    #[serde(skip_serializing_if = "is_zero")]
    pub prose_details: usize,
    /// Findings lifted out of legacy `propose` paragraphs. Empty for every other operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<super::migrate_findings::Lifted>,
    /// Paragraphs an author has reworded past recognition.
    ///
    /// A count and not a list, for the reason [`Self::prose_details`] gives: those sentences are
    /// somebody's prose now, and listing them would read as work to do.
    #[serde(skip_serializing_if = "is_zero")]
    pub prose_findings: usize,
    /// The reading list `migrate routes` replaces, and the block it writes. `None` for every
    /// other operation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub routes: Option<super::migrate_routes::Routes>,
    /// The two files `migrate scaffold` marks, and what goes inside each region. `None` for
    /// every other operation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scaffold: Option<super::migrate_scaffold::Scaffold>,
    /// Names a deleted `used-by` list claimed that carry no citation to the entry. Empty for
    /// every other operation.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub claimed: Vec<super::migrate_used_by::Claimed>,
    /// Why this cannot proceed. Non-empty means nothing was touched.
    pub blocked: Vec<String>,
    /// Where the migration record was written, once applied.
    pub record: String,
    /// A commit subject in the closed vocabulary.
    ///
    /// `migrate`, which GRAPH.md defines as "Data or schema moved" — the same verb `rename`
    /// reaches for, and for the same reason: inventing one costs twice, because
    /// `lint --commits` reports it and `classify_commit` files it as Epistemic.
    pub commit_subject: String,
    /// What to stage before that commit: the paths the printed `git add` names. JSON has it on
    /// every run, empty where there is nothing to stage (#2898).
    pub(crate) to_stage: ToStage,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

pub(super) fn slash(p: &Path) -> String {
    crate::paths::slash(p)
}

impl MigrateReport {
    pub(super) fn new(root: &Path, corpus: &Path, op: &Operation) -> Self {
        Self {
            corpus_dir: slash(corpus.strip_prefix(root).unwrap_or(corpus)),
            operation: op.kind(),
            summary: op.summary(),
            applied: false,
            moves: vec![],
            edits: vec![],
            moved_from: vec![],
            created: vec![],
            removed: BTreeMap::new(),
            mirror: vec![],
            unaliased: None,
            kept: vec![],
            decision: None,
            changes: vec![],
            stem: free_stem(root, op),
            units: None,
            violations: vec![],
            unhandled: vec![],
            goals_left: 0,
            lifted: vec![],
            prose_details: 0,
            findings: vec![],
            prose_findings: 0,
            routes: None,
            scaffold: None,
            claimed: vec![],
            blocked: vec![],
            record: String::new(),
            commit_subject: String::new(),
            to_stage: ToStage::default(),
        }
    }

    /// Mark this as written, and work out what stages `files`, the records and both halves of
    /// every move.
    pub(super) fn finish(&mut self, root: &Path, files: impl IntoIterator<Item = String>) {
        let halves = self
            .moves
            .iter()
            .flat_map(|m| [m.from.clone(), m.to.clone()]);
        let drafted = self.decision.iter().filter(|d| d.drafted);
        let files = files
            .into_iter()
            .chain(halves)
            .chain([self.record.clone()])
            .chain(drafted.map(|d| d.file.clone()))
            .collect::<Vec<_>>();
        self.to_stage = to_stage::to_stage(root, files);
        self.applied = true;
    }
}

/// The class file for `name`, whether or not it exists.
pub(super) fn ont_path(corpus: &Path, name: &str) -> PathBuf {
    corpus.join(format!("{name}.ont.yml"))
}

/// For each line of a class file, the top-level key it sits under: `properties`, `edges`,
/// `metrics`, or empty before the first.
///
/// A line at column 0 that is not blank, a comment, or a `- ` list item opens a new key. A
/// block list may sit at column 0 under its key, so an item there continues the block. A
/// quoted key is its inside: `"metrics":` is the `metrics` block, as YAML reads it.
fn top_level_blocks(text: &str) -> Vec<&str> {
    let mut current = "";
    text.lines()
        .map(|line| {
            let opens = !line.is_empty()
                && !line.starts_with([' ', '\t', '#', '-'])
                && !line.trim().is_empty();
            if opens {
                let key = line.split(':').next().unwrap_or_default().trim();
                current = unquoted(key).unwrap_or(key);
            }
            current
        })
        .collect()
}

/// For each line of a class or instance file, whether it is a key at the first level of the
/// top-level `properties:` block: a key of one item of a class's property list, or a key of
/// an instance's property mapping.
///
/// A line nested deeper is not, whatever it spells. A `list` property's `fields:` are
/// properties with `name:` lines of their own (RFC-0050), and an instance's list items and
/// mapping values carry keys of their own; a field that shares the property's name is a
/// different thing (#2031).
///
/// The level is read off the file rather than assumed. A class list's dash column is the
/// first item's, and an item's keys sit at the column its first key does, after the `- `; an
/// instance's keys sit at the column of the first line under `properties:`. A `- ` line is
/// never a key at the level, which is what keeps a sequence written at its key's own column
/// — `fields:` then `- name: order` beneath it — out.
pub(super) fn property_level(text: &str) -> Vec<bool> {
    let mut dash: Option<usize> = None;
    let mut keys: Option<usize> = None;
    let mut first = true;
    text.lines()
        .zip(top_level_blocks(text))
        .map(|(line, block)| {
            let trimmed = line.trim_start();
            let indent = line.len() - trimmed.len();
            if block != "properties" || trimmed.is_empty() || trimmed.starts_with('#') {
                return false;
            }
            let item = trimmed == "-" || trimmed.starts_with("- ");
            if indent == 0 && !item {
                // The `properties:` line itself: whatever follows is its first level.
                (dash, keys, first) = (None, None, true);
                return false;
            }
            if std::mem::take(&mut first) && item {
                dash = Some(indent);
            }
            if item && dash == Some(indent) {
                // A new item of the class's list. Its first key may share the dash's line or,
                // after a bare `-`, open the next one.
                let rest = &trimmed[1..];
                let key = rest.trim_start();
                if key.is_empty() || key.starts_with('#') {
                    keys = None;
                    return false;
                }
                keys = Some(indent + 1 + rest.len() - key.len());
                return true;
            }
            let level = *keys.get_or_insert(indent);
            !item && indent == level
        })
        .collect()
}

/// For each line of a class file, the `name:` of the top-level property whose list item it
/// sits in, or `None` outside `properties:` and in an item whose name the scan cannot read.
///
/// The item's own keys are the ones [`property_level`] marks, in whatever order they are
/// written: a `name:` after the item's `type:` still names it, and a `list` property's
/// field, whose `name:` sits deeper, never does (#2036). An item opens at a key line that
/// starts with `- `, or at the first key after a bare `-`.
pub(super) fn property_owners(text: &str) -> Vec<Option<String>> {
    let mut names: Vec<Option<String>> = vec![];
    let mut bare = false;
    let items: Vec<Option<usize>> = text
        .lines()
        .zip(top_level_blocks(text))
        .zip(property_level(text))
        .map(|((line, block), top)| {
            if block != "properties" {
                return None;
            }
            let trimmed = line.trim_start();
            if top && (trimmed.starts_with("- ") || bare) {
                names.push(None);
            }
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                bare = trimmed.strip_prefix('-').is_some_and(|rest| {
                    let rest = rest.trim();
                    rest.is_empty() || rest.starts_with('#')
                });
            }
            let at = names.len().checked_sub(1)?;
            if top {
                if let Some((_, _, name)) = scalar_on(line, "name") {
                    names[at] = Some(name);
                }
            }
            Some(at)
        })
        .collect();
    items
        .into_iter()
        .map(|at| at.and_then(|i| names[i].clone()))
        .collect()
}

/// Whether a line opens a block value for `key`: `key:` with nothing after it but a comment.
/// A class list item's first key may share its `- ` line.
pub(super) fn opens_block(line: &str, key: &str) -> bool {
    key_on(line, key).is_some_and(|(_, _, after)| {
        let rest = line[after..].trim_start();
        rest.is_empty() || rest.starts_with('#')
    })
}

/// A mapping key line — `  <name>:` — with the key's byte range, inside its quotes where it has
/// them.
///
/// Used for the instance side of a property rename, where the property *is* the key.
fn mapping_key_on(line: &str, key: &str) -> Option<(usize, usize)> {
    let indent = line.len() - line.trim_start().len();
    // Only a nested key: a top-level `class:` is not a property of the property bag.
    if indent == 0 {
        return None;
    }
    // The key opens the line, so a list item's first key is not one.
    let (start, end, _) = key_on(line, key).filter(|(start, _, _)| start - indent <= 1)?;
    Some((start, end))
}

/// An item of a flow-form `values: [a, b, c]` line reading `value`, with its byte range.
///
/// The item is matched as written or as it reads, and the range is the item as written,
/// quotes included — a value rename rewrites the whole token, as a requote does. Not a YAML
/// parse, for the reason [`raw_scalar_on`] is not: every other byte of the line stays.
fn values_item_on(line: &str, value: &str) -> Option<(usize, usize)> {
    let (start, _, list) = raw_scalar_on(line, "values")?;
    let (s, t) = flow_items(&list)
        .into_iter()
        .find(|&(s, t)| spells(&list[s..t], value))?;
    Some((start + s, start + t))
}

/// Each item of a flow list written `[a, b, c]`, as the byte range it is written on. None where
/// `list` is not one. A comma in a quoted item, or in a mapping or a list that is itself an
/// item, does not end one.
pub(super) fn flow_items(list: &str) -> Vec<(usize, usize)> {
    let inner = list.strip_prefix('[').and_then(|l| l.strip_suffix(']'));
    let Some(inner) = inner else {
        return vec![];
    };
    let mut items = vec![];
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut item_start = 0;
    for (i, c) in inner
        .char_indices()
        .chain(std::iter::once((inner.len(), ',')))
    {
        match quote {
            // Inside double quotes a backslash takes the next character with it.
            Some(_) if escaped => escaped = false,
            Some('"') if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            // A quote opens a scalar only where one can start: `[the director's post]` has none.
            None if matches!(c, '"' | '\'')
                && inner[..i]
                    .trim_end()
                    .chars()
                    .next_back()
                    .is_none_or(|before| matches!(before, ',' | ':' | '[' | '{')) =>
            {
                quote = Some(c)
            }
            None if matches!(c, '[' | '{') => depth += 1,
            None if matches!(c, ']' | '}') => depth = depth.saturating_sub(1),
            None if c == ',' && depth == 0 => {
                let raw = &inner[item_start..i];
                let item = raw.trim();
                if !item.is_empty() {
                    let s = 1 + item_start + raw.len() - raw.trim_start().len();
                    items.push((s, s + item.len()));
                }
                item_start = i + 1;
            }
            None => {}
        }
    }
    items
}

/// A block-form list item — `  - <value>` — reading `value`, with the item's byte range.
///
/// The block spelling of [`values_item_on`]. A trailing comment is left where it is, and a `#`
/// inside the item's quotes is not one (#3094): the item is read as a key's value is.
fn list_item_on(line: &str, value: &str) -> Option<(usize, usize)> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    let rest = trimmed.strip_prefix("- ")?;
    let lead = rest.len() - rest.trim_start().len();
    let item = crate::yaml_text::written_value(rest).filter(|item| spells(item, value))?;
    let s = indent + 2 + lead;
    Some((s, s + item.len()))
}

/// Whether a scalar as written is `value`: the same bytes, or one quoted scalar that reads as it.
/// Read and not only unquoted, because [`scalar`] writes escapes.
///
/// Nothing else is read. An anchor or a tag is part of what is written, and a token that
/// matched would be replaced with it.
fn spells(written: &str, value: &str) -> bool {
    use yidam_core::yaml::Value;
    let quoted = written.starts_with(['"', '\''])
        && super::rename::flow_scalar(written, 0).is_some_and(|(_, _, end)| end == written.len());
    written == value
        || quoted
            && yidam_core::yaml::from_str::<Value>(written)
                .is_ok_and(|read| read.as_str() == Some(value))
}

/// `to`, written the way `written` was: quoted with the same quote where it had one that can
/// hold `to`, bare where a bare spelling reads back as itself, and otherwise quoted.
fn written_like(written: &str, to: &str) -> String {
    match written
        .chars()
        .next()
        .filter(|_| unquoted(written).is_some())
    {
        Some('"') if !to.contains('"') => quoted(to),
        Some('\'') if !to.contains('\'') && !to.contains(needs_escape) => single_quoted(to),
        _ => scalar(to),
    }
}

fn push_edit(edits: &mut Vec<Edit>, file: &str, line: usize, from: &str, to: &str) {
    edits.push(Edit {
        file: file.to_string(),
        line,
        from: from.to_string(),
        to: to.to_string(),
    });
}

pub(super) fn rel(root: &Path, path: &Path) -> String {
    slash(path.strip_prefix(root).unwrap_or(path))
}

// ── planning ──────────────────────────────────────────────────────────────────

pub(crate) fn plan(root: &Path, corpus: &Path, op: &Operation) -> MigrateReport {
    let mut report = MigrateReport::new(root, corpus, op);
    match op {
        Operation::ClassRename { old, new } => {
            plan_class_rename(root, corpus, old, new, &mut report)
        }
        Operation::PropertyRename { class, old, new } => {
            plan_property_rename(root, corpus, class, old, new, &mut report)
        }
        Operation::PropertyRetype {
            class,
            property,
            new_type,
        } => plan_property_retype(root, corpus, class, property, new_type, &mut report),
        Operation::ValueRename {
            class,
            property,
            from,
            to,
        } => plan_value_rename(root, corpus, class, property, from, to, &mut report),
        Operation::EdgeRetarget {
            class,
            relationship,
            new_target,
        } => plan_edge_retarget(root, corpus, class, relationship, new_target, &mut report),
        Operation::Promote(p) => super::migrate_promote::plan(root, corpus, p, &mut report),
        Operation::MoveProperty(m) => {
            super::migrate_move::plan_property(root, corpus, m, &mut report)
        }
        Operation::MoveEdge(m) => super::migrate_move::plan_edge(root, corpus, m, &mut report),
        Operation::RemoveProperty(m) => {
            super::migrate_remove::plan_property(root, corpus, m, &mut report)
        }
        Operation::RemoveEdge(m) => super::migrate_remove::plan_edge(root, corpus, m, &mut report),
        Operation::Split(m) => super::migrate_reclass::plan_split(root, corpus, m, &mut report),
        Operation::Merge(m) => super::migrate_reclass::plan_merge(root, corpus, m, &mut report),
        Operation::Retire(m) => super::migrate_reclass::plan_retire(root, corpus, m, &mut report),
        Operation::References => {
            super::migrate_references::plan(root, corpus, &mut report);
            report.summary = super::migrate_references::summary(&report);
        }
        Operation::Findings => {
            super::migrate_findings::plan(root, corpus, &mut report);
            report.summary = super::migrate_findings::summary(&report);
        }
        Operation::Routes => {
            super::migrate_routes::plan(root, &mut report);
            report.summary = super::migrate_routes::summary(&report);
        }
        Operation::Scaffold { entries } => {
            super::migrate_scaffold::plan(root, entries, &mut report);
            report.summary = super::migrate_scaffold::summary(entries);
        }
        Operation::Locations => super::migrate_locations::plan(root, &mut report),
        Operation::Pins => super::migrate_pins::plan(root, &mut report),
        Operation::UsedBy => super::migrate_used_by::plan(root, &mut report),
    }
    check_moves(root, &mut report);
    plan_bench_sets(root, op, &mut report);
    plan_goal_filters(root, corpus, op, &mut report);
    if report.blocked.is_empty() {
        // A reference lift's unit of work is a reference and not an edit: only the tags it
        // collapses are edits, so counting those would report a third of what it did.
        let (count, unit, files) = if matches!(op, Operation::References) {
            (
                report.lifted.len(),
                "reference",
                report
                    .lifted
                    .iter()
                    .map(|l| l.node.as_str())
                    .collect::<BTreeSet<_>>()
                    .len(),
            )
        } else if matches!(op, Operation::Findings) {
            // A findings lift makes no edits at all: its unit is a paragraph replaced by a
            // record, and counting edits would report that it did nothing.
            (
                report.findings.len(),
                "finding",
                report
                    .findings
                    .iter()
                    .map(|l| l.node.as_str())
                    .collect::<BTreeSet<_>>()
                    .len(),
            )
        } else if let Some(routes) = &report.routes {
            // A routes migration makes no edits either: its unit is a bullet of the list the
            // block replaces, in the one file it writes.
            (
                routes.replaced.len(),
                "bullet",
                usize::from(!routes.already),
            )
        } else if matches!(op, Operation::Locations) {
            // Two edits per location, one when its value already carried the scheme: counting
            // edits would report a number that means neither.
            (
                super::migrate_locations::rewritten(&report),
                "location",
                report
                    .edits
                    .iter()
                    .map(|e| e.file.as_str())
                    .collect::<BTreeSet<_>>()
                    .len(),
            )
        } else if matches!(op, Operation::Pins) {
            // One or two inserted lines per location: counting them would report a number that
            // means neither.
            (
                super::migrate_pins::pinned(&report),
                "pin",
                report
                    .edits
                    .iter()
                    .map(|e| e.file.as_str())
                    .collect::<BTreeSet<_>>()
                    .len(),
            )
        } else if matches!(op, Operation::UsedBy) {
            // One edit per deleted line: the unit is the list, one per entry.
            let n = super::migrate_used_by::deleted(&report);
            (n, "list", n)
        } else if let Some(scaffold) = &report.scaffold {
            // Nor a scaffold migration: its unit is a file given a region.
            let n = scaffold.files.iter().filter(|f| f.to_write()).count();
            (n, "file", n)
        } else if matches!(op, Operation::Promote(_)) {
            // Its unit is a node written; the edits are the lists those came out of.
            (
                super::migrate_promote::promoted(&report),
                "node",
                report.changes.len(),
            )
        } else if let Some((n, unit)) = report.units {
            (n, unit, report.changes.len())
        } else {
            (
                report.edits.len(),
                "edit",
                report
                    .edits
                    .iter()
                    .map(|e| e.file.as_str())
                    .collect::<BTreeSet<_>>()
                    .len(),
            )
        };
        report.commit_subject = format!(
            "migrate: {} ({count} {unit}(s) across {files} file(s))",
            // A subject is one line, and a value may hold a line break.
            act(op.kind(), &op.summary()).replace(['\r', '\n'], " ")
        );
    }
    report
}

/// Refuse a plan that moves two files to one path, or one onto a file that stays (#3046).
///
/// Read off the planned moves and not asked of each operation, as [`plan_bench_sets`] is. Every
/// node keeps its path below its class, so no operation plans one today. One that did would lose
/// a node: the second write goes over the first.
fn check_moves(root: &Path, report: &mut MigrateReport) {
    if !report.blocked.is_empty() {
        return;
    }
    let leaving: BTreeSet<&str> = report.moves.iter().map(|m| m.from.as_str()).collect();
    let mut arriving: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for m in &report.moves {
        arriving.entry(&m.to).or_default().push(&m.from);
    }
    let mut refused = vec![];
    for (to, from) in arriving {
        if from.len() > 1 {
            refused.push(format!(
                "{} would each become {to} — rename one of them first",
                from.join(" and ")
            ));
        } else if !leaving.contains(to) && root.join(to).exists() {
            refused.push(format!(
                "{}: {to} already exists — rename one of them first",
                from.concat()
            ));
        }
    }
    if !refused.is_empty() {
        report.blocked = refused;
        report.edits.clear();
        report.moves.clear();
        report.moved_from.clear();
    }
}

/// Follow every node this moves into the question set and the goal set, which name nodes by id
/// (#2670, #2718).
///
/// Read off the planned moves and not asked of each operation, so an operation that starts
/// moving nodes is covered without being named here. Today those are a class rename, a split
/// and a merge.
fn plan_bench_sets(root: &Path, op: &Operation, report: &mut MigrateReport) {
    let node = |path: &str| {
        crate::corpus::id::NodeId::of_rel(path)
            .filter(|_| !path.ends_with(".ont.yml"))
            .map(|id| id.as_str().to_string())
    };
    let ids: BTreeMap<String, String> = report
        .moves
        .iter()
        .filter_map(|m| Some((node(&m.from)?, node(&m.to)?)))
        .collect();
    let class = match op {
        Operation::ClassRename { old, new } => Some((old.as_str(), new.as_str())),
        _ => None,
    };
    // A class with no instances moves no node, and a goal's query can still name it.
    if (ids.is_empty() && class.is_none()) || !report.blocked.is_empty() {
        return;
    }
    let change = rename_questions::Change {
        ids: &|id| ids.get(id).cloned(),
        class,
    };
    let mut refused = vec![];
    for set in rename_questions::SETS {
        match rename_questions::respell(root, set, &change) {
            rename_questions::Outcome::Untouched => {}
            rename_questions::Outcome::Unreadable(left) => report.unhandled.push(left),
            rename_questions::Outcome::Edited { edits, was, now } => {
                report.edits.extend(edits);
                if op.restructures() {
                    report.changes.push(super::migrate_restructure::FileChange {
                        file: set.file.to_string(),
                        was: Some(was),
                        now: Some(now),
                    });
                }
            }
            rename_questions::Outcome::Refused(why) => refused.extend(why),
        }
    }
    if !refused.is_empty() {
        report.blocked.extend(refused);
        report.edits.clear();
        report.moves.clear();
        report.moved_from.clear();
    }
}

/// Follow a renamed property or value into the filters of the goal set's queries, and name each
/// goal this affects and cannot rewrite (#2887, #2931).
fn plan_goal_filters(root: &Path, corpus: &Path, op: &Operation, report: &mut MigrateReport) {
    if !report.blocked.is_empty() {
        return;
    }
    let changes = filter_changes(root, corpus, op, report);
    if changes.is_empty() {
        return;
    }
    let done = rename_questions::refilter(root, &changes);
    report.edits.extend(done.edits);
    // A split and a merge read the set for its ids already, and named it there if it does not read.
    let named = |u: &Unhandled| report.unhandled.iter().any(|v| v.file == u.file);
    if let Some(unread) = done.unread.filter(|u| !named(u)) {
        report.unhandled.push(unread);
    }
    report.goals_left = done.left.len();
    report.unhandled.extend(done.left);
}

/// What `op` changes that a goal's query may name, or nothing.
fn filter_changes<'a>(
    root: &Path,
    corpus: &Path,
    op: &'a Operation,
    report: &MigrateReport,
) -> Vec<rename_filters::Change<'a>> {
    use rename_filters::{Change, Links};
    // Planned, so the class file parsed: this reads it again as it still is.
    let declared =
        |class: &str| read_declaration(corpus, class, &mut MigrateReport::new(root, corpus, op));
    let edges = |class: &str| declared(class).map(|c| c.edges).unwrap_or_default();
    // Where the links that `class` authors by `relationship` land.
    let lands = |class: &str, relationship: &str| -> Vec<String> {
        edges(class)
            .into_iter()
            .filter(|e| e.relationship == relationship && e.direction != "in")
            .map(|e| e.target)
            .collect()
    };
    let lost = |class, property, what| Change::Lost {
        class,
        property,
        what,
    };
    let moved = report.units.map_or(0, |(n, _)| n);
    match op {
        Operation::PropertyRename { class, old, new } => {
            vec![Change::Property { class, old, new }]
        }
        Operation::ValueRename {
            class,
            property,
            from,
            to,
        } => {
            let Some(contract) = declared(class) else {
                return vec![];
            };
            let of = |(name, kind): (String, String)| (name == *property).then_some(kind);
            vec![Change::Value {
                class,
                property,
                from,
                to,
                set: declared_values(&contract, property),
                declared: declared_properties(&contract)
                    .into_iter()
                    .find_map(of)
                    .unwrap_or_default(),
            }]
        }
        Operation::PropertyRetype {
            class,
            property,
            new_type,
        } => vec![lost(class, property, format!("is now `{new_type}`"))],
        Operation::MoveProperty(m) => {
            vec![lost(&m.from, &m.property, format!("moved to `{}`", m.to))]
        }
        Operation::RemoveProperty(m) => {
            vec![lost(&m.class, &m.property, "was removed".to_string())]
        }
        Operation::Promote(p) => p
            .sources()
            .into_iter()
            .map(|class| lost(class, &p.property, format!("became `{}` nodes", p.to)))
            .collect(),
        Operation::MoveEdge(m) => vec![Change::Edge {
            class: &m.from,
            relationship: &m.relationship,
            targets: lands(&m.from, &m.relationship),
            links: Links::All,
            what: format!("moved from `{}` to `{}`", m.from, m.to),
        }],
        Operation::RemoveEdge(m) => {
            let from = format!("was removed from `{}`", m.class);
            let (targets, links, what) = match &m.target {
                Some(t) => {
                    let what = format!("{from} where it targets `{t}`");
                    (vec![t.clone()], Links::Landing, what)
                }
                None => (lands(&m.class, &m.relationship), Links::All, from),
            };
            vec![Change::Edge {
                class: &m.class,
                relationship: &m.relationship,
                targets,
                links,
                what,
            }]
        }
        Operation::EdgeRetarget {
            class,
            relationship,
            new_target,
        } => {
            let was = declared(class).and_then(|c| declared_edge_target(&c, relationship));
            // An edge that names no target has no line to rewrite, so nothing changed.
            let Some(was) = was.filter(|t| !t.is_empty()) else {
                return vec![];
            };
            vec![Change::Edge {
                class,
                relationship,
                what: format!("now targets `{new_target}` from `{class}`, and not `{was}`"),
                targets: vec![was],
                links: Links::Named,
            }]
        }
        Operation::Split(m) => vec![Change::Class {
            class: &m.class,
            what: format!(
                "which no longer has the {moved} instance(s) that are now `{}`",
                m.new
            ),
        }],
        Operation::Merge(m) => {
            let mut out = vec![Change::Class {
                class: &m.class,
                what: format!("which was merged into `{}`", m.into),
            }];
            if moved > 0 {
                out.push(Change::Class {
                    class: &m.into,
                    what: format!("which now has the {moved} instance(s) of `{}` too", m.class),
                });
            }
            out
        }
        // It had no instance, so a `*` step answers as it did. Only a step at the class is lost,
        // and a hop that ends at it has one.
        Operation::Retire(m) => {
            let gone = |class| Change::Class {
                class,
                what: "which was retired".to_string(),
            };
            m.classes.iter().map(|c| gone(c.as_str())).collect()
        }
        _ => vec![],
    }
}

/// A class must exist to be migrated, and the name it is going to must be free.
pub(super) fn check_class(corpus: &Path, class: &str, report: &mut MigrateReport) -> bool {
    if !ont_path(corpus, class).is_file() {
        report
            .blocked
            .push(format!("class `{class}` has no {class}.ont.yml"));
        return false;
    }
    true
}

/// Refuse `name` where a migration is about to give it to a class, a property or a type, and it
/// is not an identifier that YAML reads as text (#2928).
///
/// Refused and not quoted: [`crate::cmd::query::lang::ident_ok`] is the rule a query reads a
/// class or a property by, so a quoted one would parse and never be asked for. That rule admits
/// `true` and `yes`, which a YAML reader may take for a boolean: the Python SDK reads `yes` as
/// one. [`reads_bare`] knows those words.
pub(super) fn check_new_name(kind: &str, name: &str, report: &mut MigrateReport) {
    if !crate::cmd::query::lang::ident_ok(name) {
        report.blocked.push(format!(
            "`{name}` is not a {kind} name: use letters, digits, `-` and `_`, starting with a \
             letter or `_`"
        ));
    } else if !reads_bare(name) {
        report.blocked.push(format!(
            "`{name}` is not a {kind} name: written bare, some YAML readers do not take it as text"
        ));
    }
}

/// How many of the edges a class file declares name `class` as their target, as the parser
/// reads the file. None where it does not parse: `lint` reports that file, and the scan of its
/// lines stands alone.
fn edges_at(text: &str, class: &str) -> usize {
    use yidam_core::yaml::Value;
    let read = yidam_core::yaml::from_str::<Value>(text).ok();
    let edges = read.as_ref().and_then(|v| v.get("edges")?.as_sequence());
    edges
        .into_iter()
        .flatten()
        .filter(|e| e.get("target").and_then(Value::as_str) == Some(class))
        .count()
}

/// The class file `text` without the aliases that are `new`, the name the class is taking
/// (#3166). `None` where it declares none.
///
/// An alias equal to the class's own name adds no name, and `alias-declaration-invalid` is an
/// error on it, so the rename that makes the two equal takes the alias out. Which entries those
/// are is that check's own judgement.
fn without_own_name(
    file: &str,
    text: &str,
    new: &str,
) -> std::result::Result<Option<Unaliased>, String> {
    let class = crate::corpus::Class::parse(file.to_string(), text.to_string());
    let gone: Vec<usize> = class
        .aliases_that_are(new)
        .into_iter()
        .map(|(at, _)| at)
        .collect();
    match gone.is_empty() {
        true => Ok(None),
        false => super::migrate_blocks::without_aliases(file, text, &gone).map(Some),
    }
}

fn plan_class_rename(root: &Path, corpus: &Path, old: &str, new: &str, report: &mut MigrateReport) {
    if !check_class(corpus, old, report) {
        return;
    }
    if old == new {
        report.blocked.push("the two names are the same".into());
    }
    if ont_path(corpus, new).exists() || corpus.join(new).exists() {
        report.blocked.push(format!(
            "`{new}` already exists — renaming onto it would lose it"
        ));
    }
    check_new_name("class", new, report);
    // Another class's other name. Taking it would leave a class argument that names two classes,
    // and which of them should keep it is a decision about the ontology (#3166).
    let this = format!("{old}.ont.yml");
    for class in crate::corpus::read_classes(corpus) {
        if class.rel == this {
            continue;
        }
        for (at, written) in class.aliases_that_are(new) {
            report.blocked.push(format!(
                "`{new}` is an alias of class `{}`: {}/{} declares `{written}` at `aliases[{at}]` \
                 — remove it there first, or choose another name",
                class.name, report.corpus_dir, class.rel
            ));
        }
    }
    if !report.blocked.is_empty() {
        return;
    }

    // The class file itself: its `class:` field, and the file's own name.
    let ont = ont_path(corpus, old);
    let ont_rel = rel(root, &ont);
    let text = std::fs::read_to_string(&ont).unwrap_or_default();
    for (i, line) in text.lines().enumerate() {
        if let Some((_, _, value)) = scalar_on(line, "class") {
            if value == old {
                push_edit(&mut report.edits, &ont_rel, i + 1, old, new);
            }
        }
    }
    match without_own_name(&ont_rel, &text, new) {
        Ok(None) => {}
        Ok(Some(dropped)) => {
            report.unaliased = Some(format!(
                "`{new}` was an alias of this class and is now its name, so the alias is dropped."
            ));
            report.edits.extend(dropped.edits);
            report.removed.insert(ont_rel.clone(), dropped.removed);
        }
        Err(why) => report.blocked.push(why),
    }
    // Moves carry REPOSITORY-relative paths, both sides. They used to be corpus-relative
    // for instances and repo-relative for the class file, and `apply` re-appended `.yml` to
    // a name that already had one — which produced `canyon-outlet.yml.yml` and six dangling
    // edges. One convention, applied by one `root.join`.
    report.moves.push(Edit {
        file: ont_rel,
        line: 0,
        from: format!("{}/{old}.ont.yml", report.corpus_dir),
        to: format!("{}/{new}.ont.yml", report.corpus_dir),
    });

    // Every class that names this one as an edge target, the renamed class included. An edge
    // is declared from both ends, so a class rename that fixed only its own side would leave the
    // mirror pointing at a class that no longer exists — and `edge-target-class` would report
    // the instances rather than the declaration, which is the finding a reader cannot act on.
    // A class may also declare an edge at itself, and that edge's mirror: its own file was
    // passed over here, and kept the old name in both (#3050).
    for path in walk_ont_files(corpus) {
        let file = rel(root, &path);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let mut found = 0;
        for (i, line) in text.lines().enumerate() {
            // `rename`'s reader, which `apply` places these by: it finds a target in a flow
            // mapping too, `- {relationship: feeds, target: gage}`.
            for (_, _, value) in super::rename::targets_on(line) {
                if value == old {
                    push_edit(&mut report.edits, &file, i + 1, old, new);
                    found += 1;
                }
            }
        }
        // What the file declares is what the parse reads. An edge the scan did not find would
        // be left on the old name with nothing said, so the rename is refused instead.
        let declared = edges_at(&text, old);
        if found < declared {
            report.blocked.push(format!(
                "{file}: declares {declared} edge(s) at `{old}`, and {found} of them on a line \
                 this can rewrite — write each edge's `target:` on a line of its own, and \
                 migrate again"
            ));
        }
    }

    // Every instance: its own `class:`, and its file's new home.
    let old_dir = corpus.join(old);
    for path in walk_corpus_instances(corpus) {
        let id = slash(path.strip_prefix(corpus).unwrap_or(&path));
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let file = rel(root, &path);
        let moving = path.starts_with(&old_dir);

        if moving {
            for (i, line) in text.lines().enumerate() {
                if let Some((_, _, value)) = scalar_on(line, "class") {
                    if value == old {
                        push_edit(&mut report.edits, &file, i + 1, old, new);
                    }
                }
            }
            // The whole path below the class directory, which is part of the node's id: two nodes
            // of one file name in two directories went to one path, and the first was lost (#3046).
            let below = id.split_once('/').map_or(id.as_str(), |(_, below)| below);
            let to = format!("{new}/{below}");
            report.moves.push(Edit {
                file: file.clone(),
                line: 0,
                from: format!("{}/{id}", report.corpus_dir),
                to: format!("{}/{to}", report.corpus_dir),
            });
            // Without it the history replay sees a delete and an add, and every instance
            // restarts its uncited and open-question ages: a class rename would reset each
            // orphan's escalation clock and drop each overdue question off `due` (#1192).
            report.moved_from.push(super::rename::moved_from_line(
                format!("{}/{to}", report.corpus_dir),
                &text,
                super::rename::relative_target(&to, &id),
            ));
        }

        // Links, from both sides. A link written by a moving instance keeps its
        // destination and gains a new origin; a link written at a moving instance keeps its
        // origin and gains a new destination. Both are `../<class>/<file>`, so both change
        // exactly when one end is inside the renamed directory.
        let (edits, refused) =
            super::rename::respell(&file, &file, &text, &["target"], |_, value| {
                let resolved = slash(&resolve_target(Path::new(&id), value));
                // What moves is the *class directory*, and every instance keeps its path below
                // it — so a rename preserves every instance's depth. A link
                // therefore changes when its TARGET moved, and never merely because its owner
                // did. Rewriting on the owner rebuilt links that had not changed, and rebuilt
                // them wrongly: `../../catalog/x.md` leaves the corpus, `normalize` swallows
                // the escape, and the round trip came back one level short.
                //
                // The class file is a target too. `instance-of` points at `../<class>.ont.yml`
                // from every instance in the class, and that file is being renamed with the
                // directory — missing it left every instance pointing at nothing.
                let moved = |p: &str| -> Option<String> {
                    if let Some(rest) = p.strip_prefix(&format!("{old}/")) {
                        return Some(format!("{new}/{rest}"));
                    }
                    if p == format!("{old}.ont.yml") {
                        return Some(format!("{new}.ont.yml"));
                    }
                    None
                };
                let target = moved(&resolved)?;
                let owner = moved(&id).unwrap_or_else(|| id.clone());
                let rewritten = super::rename::relative_target(&owner, &target);
                (rewritten != value).then_some(rewritten)
            });
        report.edits.extend(edits);
        report.blocked.extend(refused);
    }
    if !report.blocked.is_empty() {
        report.edits.clear();
        report.moves.clear();
        report.moved_from.clear();
        report.removed.clear();
        return;
    }

    report.unhandled = prose_mentions(root, &format!("{}/{old}/", report.corpus_dir));
}

fn plan_property_rename(
    root: &Path,
    corpus: &Path,
    class: &str,
    old: &str,
    new: &str,
    report: &mut MigrateReport,
) {
    if !check_class(corpus, class, report) {
        return;
    }
    let Some(contract) = read_declaration(corpus, class, report) else {
        return;
    };
    if old == new {
        report.blocked.push("the two names are the same".into());
    }
    check_new_name("property", new, report);
    let declared = declared_properties(&contract);
    if !declared.iter().any(|(n, _)| n == old) {
        report
            .blocked
            .push(format!("`{class}` declares no property `{old}`"));
    }
    if declared.iter().any(|(n, _)| n == new) {
        report.blocked.push(format!(
            "`{class}` already declares `{new}` — renaming onto it would merge two properties"
        ));
    }
    // A property and a metric may not share a name (RFC-0071 §3), so a rename onto a
    // metric's name is refused as one onto a property's is.
    if contract.metrics.iter().any(|m| m.name == new) {
        report.blocked.push(format!(
            "`{class}` declares a metric `{new}` — a property and a metric may not share a name"
        ));
    }
    if !report.blocked.is_empty() {
        return;
    }

    // The declaration, and each metric's `over:` and `by:` that names it (RFC-0071 §6). A
    // metric's own `name:` is not a property's name and is never rewritten, even when it
    // happens to spell the old one; nor is a `list` property's field's (#2031).
    let ont = ont_path(corpus, class);
    let ont_rel = rel(root, &ont);
    let text = std::fs::read_to_string(&ont).unwrap_or_default();
    let mut lines = vec![];
    let mut references = 0;
    let scan = text
        .lines()
        .zip(top_level_blocks(&text))
        .zip(property_level(&text));
    for (i, ((line, block), top)) in scan.enumerate() {
        let keys: &[&str] = match (block, top) {
            ("metrics", _) => &["over", "by"],
            (_, true) => &["name"],
            _ => &[],
        };
        if keys
            .iter()
            .any(|key| scalar_on(line, key).is_some_and(|(_, _, v)| v == old))
        {
            lines.push(i + 1);
            references += usize::from(block == "metrics");
        }
    }
    // The rewrite is one scalar per line, so a metric written in flow style — `- {name: t,
    // aggregate: sum, over: amount}` — has no line it can rewrite. Renaming the property out
    // from under it would leave the metric naming nothing, which `metric-declaration-invalid`
    // reports at Error: refused, with nothing written, rather than reported as done.
    let named = contract
        .metrics
        .iter()
        .flat_map(|m| [&m.over, &m.by])
        .filter(|n| *n == old)
        .count();
    if references < named {
        let metrics: Vec<String> = contract
            .metrics
            .iter()
            .filter(|m| m.over == old || m.by == old)
            .map(|m| format!("`{}`", m.name))
            .collect();
        report.blocked.push(format!(
            "metric {} names `{old}` on a line migrate cannot rewrite — write each metric as a \
             block mapping, one key per line, and migrate again",
            metrics.join(", ")
        ));
        return;
    }
    // The parse found the property, so a scan that did not — a flow-style item, `- {name:
    // city, type: string}` — would rename every instance and leave the declaration behind.
    if lines.len() == references {
        report.blocked.push(format!(
            "`{class}` declares `{old}` on a line migrate cannot rewrite — write each property \
             as a block mapping, one key per line, and migrate again"
        ));
        return;
    }

    // Every instance carrying it. The property is a mapping *key* on the instance and a
    // `name:` value on the class — the same rename, two different shapes. Only a key at the
    // first level of `properties:` is the property; a list item's or a value's own key that
    // spells it is not (#2031).
    let mut keys = vec![];
    for path in instances_of(corpus, class) {
        let file = rel(root, &path);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let before = keys.len();
        for (i, (line, top)) in text.lines().zip(property_level(&text)).enumerate() {
            if top && mapping_key_on(line, old).is_some() {
                keys.push((file.clone(), i + 1));
            }
        }
        // The same cross-check as the declaration's: a key the parse reads and the scan
        // cannot place — a flow mapping, a quoted key — is refused rather than left behind.
        let carried = crate::parse::parse_instance(&text)
            .properties
            .is_some_and(|m| m.contains_key(yidam_core::yaml::Value::String(old.to_string())));
        if carried && keys.len() == before {
            report.blocked.push(format!(
                "{file}: `{old}` is written on a line migrate cannot rewrite — write \
                 `properties:` as a block mapping, one key per line, and migrate again"
            ));
        }
    }
    if !report.blocked.is_empty() {
        return;
    }
    for line in lines {
        push_edit(&mut report.edits, &ont_rel, line, old, new);
    }
    for (file, line) in keys {
        push_edit(&mut report.edits, &file, line, old, new);
    }
}

fn plan_value_rename(
    root: &Path,
    corpus: &Path,
    class: &str,
    property: &str,
    from: &str,
    to: &str,
    report: &mut MigrateReport,
) {
    if !check_class(corpus, class, report) {
        return;
    }
    let Some(contract) = read_declaration(corpus, class, report) else {
        return;
    };
    if from == to {
        report.blocked.push("the two values are the same".into());
    }
    if to.is_empty() {
        report.blocked.push("the new value is empty".into());
    }
    if !declared_properties(&contract)
        .iter()
        .any(|(n, _)| n == property)
    {
        report
            .blocked
            .push(format!("`{class}` declares no property `{property}`"));
        return;
    }
    // The set as the gate reads it, so a value the declaration spells in a form this cannot
    // locate is refused below rather than half-renamed.
    let set = declared_values(&contract, property);
    if set.is_empty() {
        report.blocked.push(format!(
            "`{class}.{property}` declares no `values:` — there is no set to rename within"
        ));
    } else {
        if !set.iter().any(|v| v == from) {
            report.blocked.push(format!(
                "`{class}.{property}` declares no value `{from}` — its set is [{}]",
                set.join(", ")
            ));
        }
        if set.iter().any(|v| v == to) {
            report.blocked.push(format!(
                "`{class}.{property}` already declares `{to}` — renaming onto it would merge two values"
            ));
        }
    }
    if !report.blocked.is_empty() {
        return;
    }

    // The declaration: the one item of the property's `values:` list, in whichever of the
    // two list spellings the class wrote it. Scoped to the property's own list item, as the
    // file is a list of property mappings and two of them may declare the same value; and to
    // that item's own `values:` key, as a `list` property's field of the same name declares
    // a set of its own (#2036).
    let ont = ont_path(corpus, class);
    let ont_rel = rel(root, &ont);
    let text = std::fs::read_to_string(&ont).unwrap_or_default();
    let mut block: Option<usize> = None;
    let mut edits = vec![];
    let scan = text
        .lines()
        .zip(property_level(&text))
        .zip(property_owners(&text));
    for (i, ((line, top), owner)) in scan.enumerate() {
        if owner.as_deref() != Some(property) {
            block = None;
            continue;
        }
        if line.trim().is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if let Some(open) = block {
            if indent > open {
                if let Some((s, e)) = list_item_on(line, from) {
                    edits.push((ont_rel.clone(), i + 1, line[s..e].to_string()));
                }
                continue;
            }
            block = None;
        }
        if !top {
            continue;
        }
        if let Some((s, e)) = values_item_on(line, from) {
            edits.push((ont_rel.clone(), i + 1, line[s..e].to_string()));
        } else if opens_block(line, "values") {
            // The key's own column, which is past the dash when it shares the item's line.
            let body = line.trim_start();
            let key = body.strip_prefix("- ").unwrap_or(body).trim_start();
            block = Some(indent + body.len() - key.len());
        }
    }
    if edits.is_empty() {
        // The parser saw the value and the line scan did not: a flow list broken across
        // lines, a flow-style item, or a spelling this does not read. Refusing keeps the two
        // halves together.
        report.blocked.push(format!(
            "`{class}.{property}` declares `{from}` in a form this cannot rewrite in place — \
             edit the `values:` list by hand"
        ));
        return;
    }

    // Every instance holding it, as written or inside its quotes. An instance holding some
    // other value is outside this rename: in the set, it stays; outside it, `property-type`
    // already reports it and a rename is not the repair.
    for path in instances_of(corpus, class) {
        let file = rel(root, &path);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        if let Some((line, written)) = property_value_line(&text, property) {
            if spells(&written, from) {
                edits.push((file, line, written));
                continue;
            }
        }
        // The same cross-check as the declaration's: a value the parse reads and the scan
        // cannot place — a flow mapping, a quoted key — would be left outside the renamed set.
        let held = crate::parse::parse_instance(&text)
            .properties
            .as_ref()
            .and_then(|m| m.get(yidam_core::yaml::Value::String(property.to_string())))
            .and_then(yidam_core::yaml::Value::as_str)
            == Some(from);
        if held {
            report.blocked.push(format!(
                "{file}: `{property}` holds `{from}` on a line migrate cannot rewrite — write \
                 `properties:` as a block mapping, one key per line, and migrate again"
            ));
        }
    }
    if !report.blocked.is_empty() {
        return;
    }
    for (file, line, written) in edits {
        push_edit(
            &mut report.edits,
            &file,
            line,
            &written,
            &written_like(&written, to),
        );
    }
}

/// The line an instance writes a property's value on, and that value exactly as written.
///
/// Scoped to the first level of the top-level `properties:` block. A property's name can also
/// be a key under `links:`, inside another property's own mapping, or in a `list` property's
/// items (#2036), and a value edit that landed on one of those would rewrite something the
/// migration never named.
pub(super) fn property_value_line(text: &str, property: &str) -> Option<(usize, String)> {
    text.lines()
        .zip(property_level(text))
        .enumerate()
        .find_map(|(i, (line, top))| {
            if !top || line.trim_start().starts_with("- ") {
                return None;
            }
            raw_scalar_on(line, property).map(|(_, _, written)| (i + 1, written))
        })
}

/// What a retype can do with one instance value.
pub(super) enum Requote {
    /// The bytes to write in place of the ones there now.
    Write(String),
    /// The other spelling was tried and is no better, and this says what it would have been
    /// and what is wrong with it.
    ///
    /// Worth a sentence of its own because `property-type`'s cannot serve here: its `number`
    /// arm reads *unquote it* whether or not unquoting helps, so a refusal that printed only
    /// the gate's finding would tell an author to do the thing this just declined to do.
    Refused(String),
    /// Nothing to try: no quotes to drop, and nothing a quote would change.
    Nothing,
}

/// Write one value the other way, or say why that cannot be done.
///
/// The two conversions `property-type` already names in its own findings: *unquote it* for a
/// `number` holding `"24"`, and *quote it* for a type that wants text holding a bare `24`. A
/// scalar has exactly one other spelling, so there is nothing here to choose between — which
/// is what separates this from the guesses the module note refuses.
///
/// The candidate is **parsed and re-checked** rather than reasoned about, and two things are
/// asked of it:
///
/// 1. The new type admits it, by [`super::lint::checks::property_type_violation`] — the
///    predicate that gates, for the reason the refusal in [`plan_property_retype`] gives.
///    Whether dropping a pair of quotes produces a number is a question about YAML and not
///    about quotes: `yidam_core::yaml` reads `00060` and `1__0` as text, so unquoting either would
///    leave `property-type` reporting the instance it reported before.
/// 2. It still says what the corpus wrote. `"0x1A"` unquoted is the number **26** — the YAML
///    reader reads bases the gate's own parser does not — and a retype that turned a code into 26
///    while reporting success would be the invention this module exists to refuse.
pub(super) fn requote(new_type: &str, value: &yidam_core::yaml::Value, written: &str) -> Requote {
    use yidam_core::yaml::Value;
    // The line has to be the one this value was read from. `written` comes from a text scan
    // and `value` from a parse of the whole document, and a key that is not the property's
    // own — or a block scalar, whose value is not on this line at all — would offer bytes
    // that say something else.
    if yidam_core::yaml::from_str::<Value>(written).ok().as_ref() != Some(value) {
        return Requote::Nothing;
    }
    // Which way to write it is the *value's* shape and not the new type's: text in quotes has
    // quotes to lose, and a number or a boolean has bytes to quote. A bare string has neither,
    // which is why `cubic feet per second` retyped to `date` is refused rather than quoted —
    // it is already text, and the quotes were never what was wrong with it.
    let (candidate, verb) = match (value, unquoted(written)) {
        (Value::String(_), Some(bare)) => (bare.to_string(), "unquoting"),
        (Value::Number(_) | Value::Bool(_), None) => (format!("\"{written}\""), "quoting"),
        _ => return Requote::Nothing,
    };
    let Ok(parsed) = yidam_core::yaml::from_str::<Value>(&candidate) else {
        return Requote::Nothing;
    };
    if super::lint::checks::property_type_violation(new_type, &parsed).is_some() {
        return Requote::Refused(format!(
            "{verb} it gives `{candidate}`, which `{new_type}` does not accept either"
        ));
    }
    let reads_back = match (&parsed, &value) {
        // Unquoted: the same quantity the text spelled, read by the parser the gate and
        // `query`'s ordering share rather than by a third one.
        (Value::Number(n), Value::String(text)) => {
            let read = super::lint::checks::numeric_value(&n.to_string());
            read.is_some() && read == super::lint::checks::numeric_value(text)
        }
        // Quoted: the bare bytes, now text — byte for byte, so `0x1A` becomes `"0x1A"` and
        // never `"26"`. What the corpus wrote is what it meant.
        (Value::String(s), _) => *s == written,
        _ => false,
    };
    if !reads_back {
        let read = yidam_core::yaml::to_string(&parsed)
            .unwrap_or_default()
            .trim()
            .to_string();
        return Requote::Refused(format!(
            "{verb} it gives `{candidate}`, which YAML reads as `{read}` rather than as what \
             is written"
        ));
    }
    Requote::Write(candidate)
}

fn plan_property_retype(
    root: &Path,
    corpus: &Path,
    class: &str,
    property: &str,
    new_type: &str,
    report: &mut MigrateReport,
) {
    if !check_class(corpus, class, report) {
        return;
    }
    let Some(contract) = read_declaration(corpus, class, report) else {
        return;
    };
    let declared = declared_properties(&contract);
    let Some((_, current)) = declared.iter().find(|(n, _)| n == property) else {
        report
            .blocked
            .push(format!("`{class}` declares no property `{property}`"));
        return;
    };
    if current == new_type {
        report
            .blocked
            .push(format!("`{class}.{property}` is already `{new_type}`"));
        return;
    }
    check_new_name("type", new_type, report);
    // A metric aggregates over a `number` and groups by a `string` (RFC-0071 §3). A retype
    // that took its property off that type would leave the metric invalid, so it is refused
    // by name: the author removes or redefines the metric first (RFC-0071 §6).
    for m in &contract.metrics {
        for (key, named, needs) in [("over", &m.over, "number"), ("by", &m.by, "string")] {
            if named == property && new_type != needs {
                report.blocked.push(format!(
                    "metric `{}` names `{property}` in `{key}:`, which must be a `{needs}` — \
                     remove or redefine the metric first",
                    m.name
                ));
            }
        }
    }
    if !report.blocked.is_empty() {
        return;
    }

    // The refusal, and the one conversion that is not a guess. Every instance's value is
    // tested against the new type by the predicate `property-type` gates on — so a migration
    // that succeeds leaves a corpus its own gate accepts, and one that would not is not
    // performed at all. A value the new type rejects only for how it is *written* is requoted
    // instead; see [`requote`].
    //
    // Held back rather than pushed as they are found: an instance further down may have no
    // conversion, and a retype that rewrote half a class before refusing would leave the
    // corpus in a state neither type describes.
    let mut values: Vec<(String, usize, String, String)> = Vec::new();
    // A `string` may declare a closed set (RFC-0044), and a retype *into* `string` is the
    // moment the set starts to bind — on the type the property had, it was carried and
    // ignored. Consulted for the reason the type predicate is: a migration that left an
    // instance outside the set would be a migration into a failing build. Read once, here,
    // and empty on every other type.
    let set = match new_type {
        "string" => declared_values(&contract, property),
        _ => vec![],
    };
    for path in instances_of(corpus, class) {
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let inst = crate::parse::parse_instance(&text);
        let Some(value) = inst
            .properties
            .as_ref()
            .and_then(|m| m.get(yidam_core::yaml::Value::String(property.to_string())))
        else {
            continue;
        };
        // What the new type will see: the value as it stands, or as the requote writes it.
        // `None` is a value that was refused above, which needs no second finding.
        let admitted = match super::lint::checks::property_type_violation(new_type, value) {
            None => Some(value.clone()),
            Some(why) => {
                let located = property_value_line(&text, property);
                let outcome = located.as_ref().map_or(Requote::Nothing, |(_, written)| {
                    requote(new_type, value, written)
                });
                match (outcome, located) {
                    (Requote::Write(to), Some((line, from))) => {
                        let parsed = yidam_core::yaml::from_str(&to).ok();
                        values.push((rel(root, &path), line, from, to));
                        parsed
                    }
                    // The gate's finding, then what this tried. Both, because the finding is
                    // what a reader will search for and the clause is the part that says what
                    // to do next.
                    (outcome, _) => {
                        let clause = match outcome {
                            Requote::Refused(why) => format!(": {why}"),
                            _ => String::new(),
                        };
                        report.blocked.push(format!(
                            "{}: `{property}` {why} — no mechanical conversion to \
                             `{new_type}`{clause}",
                            rel(root, &path)
                        ));
                        None
                    }
                }
            }
        };
        if let Some(why) = admitted
            .as_ref()
            .and_then(|v| super::lint::checks::declared_value_violation(&set, v))
        {
            // Not a conversion this can make: `resigned to enter Congress` against
            // `resigned` is a judgment about what the instance meant, which is the guess the
            // module note refuses. The two repairs are both the author's.
            report.blocked.push(format!(
                "{}: `{property}` {why} — widen `values:` on the declaration, or fix the value",
                rel(root, &path)
            ));
        }
    }
    if !report.blocked.is_empty() {
        report.blocked.push(
            "nothing was written. Fix these values first, then retype — a migration that \
             left the corpus failing its own gate would be a migration into a broken build."
                .into(),
        );
        return;
    }

    let ont = ont_path(corpus, class);
    let ont_rel = rel(root, &ont);
    let text = std::fs::read_to_string(&ont).unwrap_or_default();
    // The `type:` belonging to this property: its own list item's, not that of a `list`
    // property's field of the same name (#2036).
    let declaration = text
        .lines()
        .zip(property_level(&text))
        .zip(property_owners(&text))
        .enumerate()
        .find_map(|(i, ((line, top), owner))| {
            if !top || owner.as_deref() != Some(property) {
                return None;
            }
            scalar_on(line, "type").map(|(_, _, value)| (i + 1, value))
        });
    match declaration {
        Some((line, value)) if value == *current => {
            push_edit(&mut report.edits, &ont_rel, line, &value, new_type);
        }
        _ if current.is_empty() => {
            report.blocked.push(format!(
                "`{class}.{property}` declares no `type:` to change — add one by hand"
            ));
            return;
        }
        // The parse read a type the scan cannot place: a flow-style item, `- {name: city,
        // type: string}`. Retyping the instances without the declaration is refused.
        _ => {
            report.blocked.push(format!(
                "`{class}` declares `{property}` on a line migrate cannot rewrite — write each \
                 property as a block mapping, one key per line, and migrate again"
            ));
            return;
        }
    }
    // After the declaration, never before it: the test above is asking whether the class file
    // was rewritten, and an instance's edit would have answered it for something else.
    for (file, line, from, to) in values {
        push_edit(&mut report.edits, &file, line, &from, &to);
    }
}

fn plan_edge_retarget(
    root: &Path,
    corpus: &Path,
    class: &str,
    relationship: &str,
    new_target: &str,
    report: &mut MigrateReport,
) {
    if !check_class(corpus, class, report) {
        return;
    }
    if !ont_path(corpus, new_target).is_file() {
        report.blocked.push(format!(
            "`{new_target}` has no {new_target}.ont.yml — re-targeting at a class that does \
             not exist would make every edge a violation"
        ));
    }
    let Some(contract) = read_declaration(corpus, class, report) else {
        return;
    };
    let Some(old_target) = declared_edge_target(&contract, relationship) else {
        if report.blocked.is_empty() {
            let named = contract
                .edges
                .iter()
                .filter(|e| e.relationship == relationship);
            let authors: Vec<String> = named.map(|e| format!("`{}`", e.target)).collect();
            report.blocked.push(if authors.is_empty() {
                format!("`{class}` declares no relationship `{relationship}`")
            } else {
                format!(
                    "`{class}` declares `{relationship}` `direction: in`: {} authors it — \
                     re-target it from there",
                    authors.join(" and ")
                )
            });
        }
        return;
    };
    if old_target == new_target {
        report.blocked.push(format!(
            "`{class}` — `{relationship}` already targets `{new_target}`"
        ));
    }
    if !report.blocked.is_empty() {
        return;
    }

    // The declaration on this class, which is the only one that moves. Read for its direction:
    // a class may author a relationship and be the other end of one of the same name (#3024).
    use super::migrate_move::text_of;
    use yidam_core::yaml::Value;
    let named = |e: &Value| text_of(e, "relationship") == Some(relationship);
    let is_in = |e: &Value| text_of(e, "direction") == Some("in");
    let mut docs = super::migrate_blocks::Docs::default();
    let Some(own) = docs.read(root, &ont_path(corpus, class), report) else {
        return;
    };
    let edges = docs
        .get(&own)
        .map_or_else(Vec::new, |d| d.items("edges").to_vec());
    let Some(authored) = edges.iter().position(|e| named(e) && !is_in(e)) else {
        return;
    };
    docs.edit(&own, report, |d| {
        d.set("edges", authored, "target", new_target)
    });
    // The mirror at the old target says that this class authors the relationship to it. That
    // stops being true here, so the mirror goes: it was rewritten to name the new target as
    // the author, which no class declares (#3051). It stays where this class still authors
    // the relationship to the old target by another declaration.
    let still = edges.iter().enumerate().any(|(i, e)| {
        i != authored && named(e) && !is_in(e) && text_of(e, "target") == Some(&old_target)
    });
    let mirror = |e: &Value| named(e) && is_in(e) && text_of(e, "target") == Some(class);
    let there = ont_path(corpus, &old_target);
    let mut removed = 0;
    if !still && there.is_file() {
        if let Some(file) = docs.read(root, &there, report) {
            removed = super::migrate_remove::take_items(
                &mut docs,
                &file,
                "edges",
                |_, e| mirror(e),
                report,
            );
        }
    }
    // A mirror is optional (GRAPH.md), and one for the new target would need words this cannot
    // write, so none is added. Where the old end had one, the plan says the new end has none.
    if removed > 0 {
        report.mirror.push(format!(
            "`{old_target}` declared `{relationship}` `direction: in` from `{class}`. `{class}` \
             no longer authors it to `{old_target}`, so that declaration is removed."
        ));
        let here = ont_path(corpus, new_target);
        let held = docs
            .read(root, &here, report)
            .and_then(|file| docs.get(&file).map(|d| d.items("edges").iter().any(mirror)));
        if held == Some(false) {
            report.mirror.push(format!(
                "`{new_target}` declares no `{relationship}` `direction: in` from `{class}`. \
                 One is optional and this writes none: add it to {} if `{new_target}` should \
                 say so from its end.",
                rel(root, &here)
            ));
        }
    }
    docs.finish(report);
    if !report.blocked.is_empty() {
        return;
    }

    // What this migration creates and cannot do. Which instances should now point
    // elsewhere is a decision about the corpus, not about the ontology.
    for path in instances_of(corpus, class) {
        let id = slash(path.strip_prefix(corpus).unwrap_or(&path));
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let inst = crate::parse::parse_instance(&text);
        for link in inst.links.as_deref().unwrap_or(&[]) {
            if link.relationship.as_deref() != Some(relationship) {
                continue;
            }
            let Some(target) = link.target.as_deref() else {
                continue;
            };
            let resolved = slash(&resolve_target(Path::new(&id), target));
            let lands_in = crate::paths::class_of_path(Path::new(&resolved));
            if lands_in == new_target {
                continue;
            }
            report.violations.push(Violation {
                node: rel(root, &path),
                detail: format!(
                    "`{relationship}` still lands on `{target}`, a {lands_in} — re-point it \
                     at a {new_target} or drop the edge"
                ),
            });
        }
    }
}

/// The class's declaration, or `None` with the reason pushed onto `blocked`.
///
/// **A class file that does not parse blocks the plan (#1636).** It was read as a class
/// declaring nothing, so a property rename reported "declares no property" about a property
/// the file plainly declares. Read through [`crate::corpus::Class`], so the verdict is the
/// one `lint` reports as `malformed-yaml`.
pub(super) fn read_declaration(
    corpus: &Path,
    class: &str,
    report: &mut MigrateReport,
) -> Option<yidam_core::ontology::OntologyClass> {
    let path = ont_path(corpus, class);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    // `<root>/.yidam/corpus`, so the pin is two directories up.
    let pin = corpus.ancestors().nth(2).map(Path::to_path_buf);
    let pin = pin.map_or(crate::newer::PinAt::Nowhere, crate::newer::PinAt::Disk);
    let read = crate::corpus::Class::parse(path.to_string_lossy().into_owned(), text);
    match read.explained(&pin).contract() {
        Ok(declared) => Some(declared),
        Err(reason) => {
            report.blocked.push(format!(
                "`{class}.ont.yml` does not parse ({reason}) — fix it first; `yidam lint` \
                 reports it as malformed-yaml"
            ));
            None
        }
    }
}

/// `(name, type)` for each property the class declares.
fn declared_properties(declared: &yidam_core::ontology::OntologyClass) -> Vec<(String, String)> {
    declared
        .properties
        .iter()
        .map(|p| (p.name.clone(), p.property_type.clone()))
        .collect()
}

/// The closed set a property declares (RFC-0044), or empty.
fn declared_values(declared: &yidam_core::ontology::OntologyClass, property: &str) -> Vec<String> {
    declared
        .properties
        .iter()
        .find(|p| p.name == property)
        .map(|p| p.values.clone())
        .unwrap_or_default()
}

/// The class that a relationship the declaring class authors lands on.
fn declared_edge_target(
    declared: &yidam_core::ontology::OntologyClass,
    relationship: &str,
) -> Option<String> {
    declared
        .edges
        .iter()
        .find(|e| e.relationship == relationship && e.direction != "in")
        .map(|e| e.target.clone())
}

pub(super) fn instances_of(corpus: &Path, class: &str) -> Vec<PathBuf> {
    let dir = corpus.join(class);
    walk_corpus_instances(corpus)
        .into_iter()
        .filter(|p| p.starts_with(&dir))
        .collect()
}

/// Markdown mentioning a path this migration moves. Reported, never rewritten.
///
/// The same over-inclusive text scan `rename` performs, for the same reason: the reader is
/// being asked to check rather than to act, and a line naming the old path in an argument
/// is worth seeing even when it is not a link. The built-in authorship regions —
/// `.yidam/.vendor/` and the unpacked dependencies under `.yidam/tonpa/` — are excluded: a
/// finding there is one nobody can act on.
pub(super) fn prose_mentions(root: &Path, needle: &str) -> Vec<Unhandled> {
    let mut out = Vec::new();
    for path in crate::walk::walk_linkable_files(&root.join(".yidam")) {
        let builtin = crate::authorship::Authorship::builtin_covering(&rel(root, &path));
        if builtin.is_some() || path.extension().is_some_and(|x| x == "yml") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            if !line.contains(needle) {
                continue;
            }
            out.push(Unhandled {
                file: rel(root, &path),
                line: i + 1,
                text: line.trim().to_string(),
            });
        }
    }
    out
}

// ── applying ──────────────────────────────────────────────────────────────────

/// One record of one migration, written into `.yidam/migrations/`.
///
/// # Why not `.yidam/decisions/`
///
/// A decision record is *argued*: `context`, `decision`, `rationale`, written by somebody
/// who weighed alternatives. A migration record is *mechanical* — which operation ran, over
/// which files, rewriting what. Filing them together would make `decisions-log` a list of
/// two different kinds of thing, and would cost the property that makes a decision record
/// worth reading: that a person wrote it.
///
/// The decision *behind* a migration still belongs in `.yidam/decisions/`, and this record
/// can cite it. Two nodes and an edge is the graph working; one record doing both jobs is
/// the graph being avoided.
///
/// It also lets this shape be closed and typed, which a decision record deliberately is
/// not — a corpus is free to carry its own fields there and this is generated output.
#[derive(Debug, serde::Serialize)]
pub struct MigrationRecord {
    /// Set while a restructuring is being written, and gone once it is. A record that carries
    /// it belongs to a run that stopped partway.
    #[serde(flatten)]
    pub unfinished: Option<Unfinished>,
    /// The operation, as [`Operation::kind`] names it: `class-rename`, `promote`, `pins`.
    pub operation: &'static str,
    pub summary: String,
    /// Files rewritten, repository-relative.
    pub files: Vec<String>,
    pub edits: usize,
    pub moves: usize,
    /// Instances this migration left in violation, if any. Recorded because the next reader
    /// of this file is the person who has to deal with them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub violations: Vec<String>,
    /// For `used-by`: each entry's names the deleted list claimed and nothing cites. Kept
    /// because the deleted lines are the one thing that migration loses (RFC-0053 §2.2).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub claimed_not_citing: BTreeMap<String, Vec<String>>,
    /// The decision record this change belongs to, repository-relative. Absent for a migration
    /// that changes no class.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<String>,
    /// The source text of what this deleted, by the file it came from. It may be written
    /// nowhere else (RFC-0093 §5).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub removed: BTreeMap<String, Vec<String>>,
}

/// What a record holds until its migration has finished: enough to put everything back.
#[derive(Debug, serde::Serialize)]
pub struct Unfinished {
    pub unfinished: bool,
    /// Files this was creating, repository-relative.
    pub creating: Vec<String>,
    /// Files this was changing or deleting, whole, as they were.
    pub before: BTreeMap<String, String>,
}

const RECORD_HEADER: &str = "\
# One ontology migration, as performed.
#
# GENERATED by `yidam migrate`. This is the mechanical half of the event: what was
# rewritten, where. The ARGUMENT for it — why the class was wrong — belongs in
# .yidam/decisions/, and this record is meant to be read beside one.
#
# Kept because a migration is otherwise invisible in the log: a wave of mechanical edits
# across forty files, under one commit subject, with nothing saying which operation
# produced them or what it refused to touch.
";

const UNFINISHED_HEADER: &str = "\
# A migration that did not finish.
#
# `yidam migrate` writes this before it changes a file and replaces it when it is done, so
# this text on disk means the run stopped partway. `before:` holds every file it was changing
# or deleting, whole. To undo it: put those back, delete the files under `creating:`, delete
# this record, and run the migration again.
";

pub(super) fn record_file(stem: &str) -> String {
    format!(".yidam/migrations/{stem}.yml")
}

/// The first name for this migration's record that no earlier run took.
///
/// The same operation can run twice over one corpus: a merge, a split that undoes it, and the
/// merge again. The first record may hold the only copy of what that run deleted, and the
/// decision beside it argues for that run, so the second takes `-2` for both.
///
/// `op.summary()` and not the report's: they are the same string for every ontology operation,
/// and a reference lift recomputes its summary from what it found, which would put the corpus's
/// finding counts in the record's filename and change it on every run.
fn free_stem(root: &Path, op: &Operation) -> String {
    // A filename-safe form of the thing being migrated.
    let summary = crate::slug::slug(&op.summary(), crate::slug::Cap::None, "");
    let stem = format!("{}-{summary}", op.kind());
    let taken = |stem: &str| root.join(record_file(stem)).symlink_metadata().is_ok();
    if !taken(&stem) {
        return stem;
    }
    (2..)
        .map(|n: usize| format!("{stem}-{n}"))
        .find(|s| !taken(s))
        .unwrap_or(stem)
}

/// Apply the plan. Content edits land before any move, so nothing observes a half-state.
///
/// The same ordering `rename` uses and for the same reason: an edit is located by
/// `(file, line)`, and moving a file first would invalidate every path recorded against it.
fn apply(root: &Path, corpus: &Path, op: &Operation, report: &mut MigrateReport) -> Result<()> {
    // A restructuring creates files and deletes runs of lines, so its plan holds whole files.
    if op.restructures() {
        return super::migrate_restructure::apply(root, op, report);
    }
    // A reference lift rewrites byte spans inside prose and appends a block, neither of which
    // the `(file, line, from, to)` model below can express. Its own apply re-derives the plan
    // for the same reason this one re-locates every edit.
    if matches!(op, Operation::References) {
        // Both, and not `lifted` alone: a node that already declares a reference its tag still
        // spells out has a tag to collapse and nothing to write, and guarding on the write alone
        // would silently decline to do the half that remains.
        if report.lifted.is_empty() && report.edits.is_empty() {
            return Ok(());
        }
        super::migrate_references::apply(root, corpus, report)?;
        if !report.blocked.is_empty() {
            return Ok(());
        }
        // Return rather than fall through: the loop below re-reads and re-writes every file it
        // has an edit for, and re-writing a file this has already rewritten would join its lines
        // a second time over content the plan no longer describes.
        let files: BTreeSet<String> = report
            .lifted
            .iter()
            .map(|l| l.node.clone())
            .chain(report.edits.iter().map(|e| e.file.clone()))
            .collect();
        return write_record(root, op, report, files.into_iter().collect());
    }
    // A findings lift removes a paragraph from a block scalar *and* writes a record elsewhere in
    // the document. That is a whole-file rewrite rather than a smaller edit, which is why it did
    // not fit in #712 — and the same escape the reference lift takes above.
    if matches!(op, Operation::Findings) {
        if report.findings.is_empty() {
            return Ok(());
        }
        super::migrate_findings::apply(root, corpus, report)?;
        if !report.blocked.is_empty() {
            return Ok(());
        }
        let files: BTreeSet<String> = report.findings.iter().map(|l| l.node.clone()).collect();
        return write_record(root, op, report, files.into_iter().collect());
    }
    // A routes migration replaces a run of lines with a block of a different length, which a
    // one-for-one line edit cannot express. The same escape as the two lifts above.
    if matches!(op, Operation::Routes) {
        let Some(routes) = report.routes.clone().filter(|r| !r.already) else {
            return Ok(());
        };
        super::migrate_routes::apply(root, report)?;
        return write_record(root, op, report, vec![routes.file]);
    }
    // A scaffold migration wraps a span of lines in markers, and may move one: the same escape.
    if let Operation::Scaffold { entries } = &op {
        if report.scaffold.as_ref().is_none_or(|s| s.nothing_to_do()) {
            return Ok(());
        }
        let written = super::migrate_scaffold::apply(root, entries, report)?;
        return write_record(root, op, report, written);
    }
    // A pin inserts lines below a `value:`, which a one-for-one line edit cannot express: the
    // same escape as the routes migration's. Nothing to pin writes no record, as below.
    if matches!(op, Operation::Pins) {
        if report.edits.is_empty() {
            return Ok(());
        }
        let written = super::migrate_pins::apply(root, report)?;
        return write_record(root, op, report, written);
    }
    // A deletion removes lines, which a one-for-one line edit cannot express either. Nothing
    // to delete writes no record, as below.
    if matches!(op, Operation::UsedBy) {
        if report.edits.is_empty() {
            return Ok(());
        }
        let written = super::migrate_used_by::apply(root, report)?;
        return write_record(root, op, report, written);
    }
    // Nothing to rewrite writes no record: run twice, the second run is a no-op, not an event.
    if matches!(op, Operation::Locations) && report.edits.is_empty() {
        return Ok(());
    }
    let mut by_file: BTreeMap<&str, Vec<&Edit>> = Default::default();
    // An alias a class rename drops is a deletion, which a one-for-one line edit cannot express.
    // It is made below, on the file's text once every other edit is in it.
    let drops = |e: &Edit| matches!(op, Operation::ClassRename { .. }) && e.to.is_empty();
    for e in &report.edits {
        let edits = by_file.entry(&e.file).or_default();
        if !drops(e) {
            edits.push(e);
        }
    }
    // Every file's new text first, and the writes only once each edit has been placed: an edit
    // that cannot be is a refusal with nothing touched, not a count that includes it (#1614).
    let mut written = vec![];
    let mut skipped = vec![];
    for (file, edits) in &by_file {
        let path = root.join(file);
        let text = std::fs::read_to_string(&path)?;
        if let Some(set) = rename_questions::set_at(file) {
            let (out, missed) = rename_questions::apply(set, &text, edits);
            skipped.extend(missed.into_iter().map(super::rename::unplaced));
            written.push((path, out));
            continue;
        }
        // Re-locate rather than trusting a recorded span: the plan and the apply are two
        // reads of the same file, and rewriting a range that has moved would corrupt it.
        let (mut out, missed) = super::rename::apply_edits(&text, edits, |line, e| {
            [
                "target",
                "class",
                "name",
                "type",
                "relationship",
                "over",
                "by",
            ]
            .iter()
            .find_map(|key| scalar_on(line, key).filter(|(_, _, v)| *v == e.from))
            .map(|(s, t, _)| (s, t))
            .or_else(|| {
                // A class rename's link edits are read with `rename`'s reader, which also
                // finds a target in a flow mapping or under a quoted key.
                matches!(op, Operation::ClassRename { .. })
                    .then(|| super::rename::place(line, &["target"], &e.from))
                    .flatten()
            })
            .or_else(|| {
                // A retype's instance edits change the *quoting* of a value, on a key the
                // class names rather than one of the seven above: `length_km: "24"` becomes
                // `length_km: 24`. The span is the value as written, quotes included —
                // `scalar_on` reports the value inside them, and rewriting that range puts
                // the same bytes back.
                let Operation::PropertyRetype { property, .. } = op else {
                    return None;
                };
                raw_scalar_on(line, property)
                    .filter(|(_, _, v)| *v == e.from)
                    .map(|(s, t, _)| (s, t))
            })
            .or_else(|| {
                // A value rename's edits are all whole tokens: the instance value as
                // written, or one item of the declaration's list in either spelling.
                let Operation::ValueRename { property, .. } = op else {
                    return None;
                };
                raw_scalar_on(line, property)
                    .filter(|(_, _, v)| *v == e.from)
                    .map(|(s, t, _)| (s, t))
                    .or_else(|| values_item_on(line, &e.from))
                    .or_else(|| list_item_on(line, &e.from))
            })
            .or_else(|| {
                // A location's edits are its `kind:` and its `value:`, as written — quotes
                // included, so a quoted value keeps its quotes around the new one.
                if !matches!(op, Operation::Locations) {
                    return None;
                }
                ["kind", "value"].iter().find_map(|key| {
                    raw_scalar_on(line, key)
                        .filter(|(_, _, v)| *v == e.from)
                        .map(|(s, t, _)| (s, t))
                })
            })
            .or_else(|| mapping_key_on(line, &e.from))
        });
        skipped.extend(missed.into_iter().map(super::rename::unplaced));
        if let Operation::ClassRename { old, new } = op {
            if path == ont_path(corpus, old) {
                match without_own_name(file, &out, new) {
                    Ok(None) => {}
                    Ok(Some(dropped)) => out = dropped.text,
                    Err(why) => skipped.push(why),
                }
            }
        }
        written.push((path, out));
    }
    if !skipped.is_empty() {
        report.blocked = skipped;
        return Ok(());
    }
    for (path, out) in written {
        std::fs::write(&path, out)?;
    }

    for m in &report.moves {
        let (from, to) = (root.join(&m.from), root.join(&m.to));
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Never `git mv`, which would stage the move and none of the edits (#2847).
        std::fs::rename(&from, &to)?;
    }

    // After the moves: each line is written into the file at its new name.
    for e in &report.moved_from {
        super::rename::write_moved_from(&root.join(&e.file), e)?;
    }

    // The now-empty class directory. Left behind, `walk_ont_files` ignores it and
    // `graph-check` never sees it — but a reader opening the corpus does, and an empty
    // directory named after a class that no longer exists reads as a class with no
    // instances rather than as debris.
    if let Operation::ClassRename { old, .. } = op {
        super::migrate_restructure::remove_emptied(root, report);
        // Refused for one that holds anything. A class with no instances moved nothing out of it.
        let _ = std::fs::remove_dir(corpus.join(old));
    }

    write_record(
        root,
        op,
        report,
        by_file.keys().map(|f| f.to_string()).collect(),
    )
}

/// The text of the record `report` leaves.
pub(super) fn record_text(
    op: &Operation,
    report: &MigrateReport,
    files: Vec<String>,
    unfinished: Option<Unfinished>,
) -> Result<String> {
    let header = match unfinished {
        Some(_) => UNFINISHED_HEADER,
        None => RECORD_HEADER,
    };
    let record = MigrationRecord {
        unfinished,
        operation: op.kind().as_str(),
        summary: report.summary.clone(),
        files,
        edits: report.edits.len(),
        moves: report.moves.len(),
        violations: report
            .violations
            .iter()
            .map(|v| format!("{}: {}", v.node, v.detail))
            .collect(),
        claimed_not_citing: report
            .claimed
            .iter()
            .map(|c| (c.entry.clone(), c.names.clone()))
            .collect(),
        decision: report.decision.as_ref().map(|d| d.file.clone()),
        removed: report.removed.clone(),
    };
    let body = yidam_core::yaml::to_string(&record)?;
    Ok(format!("{header}{body}"))
}

/// The record, and the report's word that it was written.
fn write_record(
    root: &Path,
    op: &Operation,
    report: &mut MigrateReport,
    files: Vec<String>,
) -> Result<()> {
    let text = record_text(op, report, files.clone(), None)?;
    let file = record_file(&report.stem);
    super::migrate_write::write_whole(&root.join(&file), &text)?;
    report.record = file;
    if let Some(draft) = super::migrate_restructure::drafted(report) {
        super::migrate_write::write_whole(&root.join(&draft.file), &draft.text)?;
    }
    report.finish(root, files);
    Ok(())
}

/// The summary, with the operation in front where the summary alone does not say what was done:
/// "`stage` from `gage`" is what a removal and a move would both leave.
fn act(operation: Kind, summary: &str) -> String {
    match operation.leads_its_summary() {
        true => format!("{operation} {summary}"),
        false => summary.to_string(),
    }
}

/// The report as prose. Every operation is named, so one that has no rendering does not compile.
pub(crate) fn render_migrate(r: &MigrateReport) -> String {
    match r.operation {
        // Before the generic refusal, which cannot print the block a refusal hands over to paste.
        Kind::Routes => render_routes(r),
        Kind::Scaffold => render_scaffold(r),
        Kind::References => refused(r).unwrap_or_else(|| render_references(r)),
        Kind::Findings => refused(r).unwrap_or_else(|| render_findings(r)),
        Kind::Locations => refused(r).unwrap_or_else(|| render_locations(r)),
        Kind::Pins => refused(r).unwrap_or_else(|| render_pins(r)),
        Kind::UsedBy => refused(r).unwrap_or_else(|| render_used_by(r)),
        // These move nodes, so what a set they could not follow names is ids.
        Kind::ClassRename | Kind::Split | Kind::Merge => render_edits(r, "ids"),
        Kind::PropertyRename
        | Kind::PropertyRetype
        | Kind::ValueRename
        | Kind::EdgeRetarget
        | Kind::Promote
        | Kind::MoveProperty
        | Kind::MoveEdge
        | Kind::RemoveProperty
        | Kind::RemoveEdge
        | Kind::Retire => render_edits(r, "queries"),
    }
}

/// Why this cannot proceed, or `None` for a plan that can.
fn refused(r: &MigrateReport) -> Option<String> {
    if r.blocked.is_empty() {
        return None;
    }
    let mut out = format!("Cannot migrate — {}:\n", one_line(&r.summary));
    for b in &r.blocked {
        let _ = writeln!(out, "  {}", one_line(b));
    }
    Some(out.trim_end().to_string())
}

/// A plan as its edits, one line each, and everything it reports beside them. `what` is what a
/// bench set this could not follow names: `ids` or `queries`.
fn render_edits(r: &MigrateReport, what: &str) -> String {
    if let Some(refusal) = refused(r) {
        return refusal;
    }
    // A deleted file is a change no edit describes, so it is counted beside them. A moved one
    // leaves its old name too, and is listed below as the move it is.
    let files: BTreeSet<&str> = r.edits.iter().map(|e| e.file.as_str()).collect();
    let deleted = r
        .changes
        .iter()
        .filter(|c| c.now.is_none() && !r.moves.iter().any(|m| m.from == c.file))
        .count();
    let mut out = format!(
        "{} {}\n{} edit(s) across {} file(s)",
        if r.applied {
            "Migrated"
        } else {
            "Would migrate"
        },
        // A value is in it as it was typed, and may hold a line break.
        one_line(&act(r.operation, &r.summary)),
        r.edits.len(),
        files.len()
    );
    if deleted > 0 {
        let _ = write!(out, ", and {deleted} file(s) deleted");
    }
    out.push('\n');
    for e in &r.edits {
        let (from, to) = (one_line(&e.from), one_line(&e.to));
        if to.is_empty() {
            let _ = writeln!(out, "  {}:{}  {from} removed", e.file, e.line);
        } else if from.is_empty() {
            let _ = writeln!(out, "  {}:{}  {to} added", e.file, e.line);
        } else {
            let _ = writeln!(out, "  {}:{}  {from} → {to}", e.file, e.line);
        }
    }
    for c in &r.created {
        let _ = writeln!(out, "  new   {c}");
    }
    for m in &r.moves {
        let _ = writeln!(out, "  move  {} → {}", m.from, m.to);
    }
    out.push_str(&super::migrate_remove::render(r));
    if let Some(line) = &r.unaliased {
        let _ = writeln!(out, "\n{line}");
    }
    if !r.mirror.is_empty() {
        let _ = writeln!(out, "\nThe declaration at the other end:");
        for line in &r.mirror {
            let _ = writeln!(out, "  {line}");
        }
    }
    if !r.kept.is_empty() {
        let _ = write!(
            out,
            "\n{} instance(s) kept their value, with no one instance to send it to:\n",
            r.kept.len()
        );
        for k in &r.kept {
            let _ = writeln!(out, "  {}: {}", k.node, k.detail);
        }
    }
    if !r.moved_from.is_empty() {
        let _ = writeln!(
            out,
            "\nThe moved instances record where they came from, so their ages carry:"
        );
        for e in &r.moved_from {
            let _ = writeln!(
                out,
                "  {}:{}  {}",
                e.file,
                e.line,
                super::rename::moved_from_text(e)
            );
        }
    }
    if !r.violations.is_empty() {
        let _ = write!(
            out,
            "\n{} instance(s) now in violation — this migration cannot decide these:\n",
            r.violations.len()
        );
        for v in &r.violations {
            let _ = writeln!(out, "  {}: {}", v.node, v.detail);
        }
    }
    let (left, prose) = rename_questions::apart(&r.unhandled);
    let (goals, unread): (Vec<&Unhandled>, _) = left
        .into_iter()
        .partition(|u| r.goals_left > 0 && u.file == rename_questions::GOALS.file);
    out.push_str(&rename_questions::render_unread(&unread, what));
    out.push_str(&rename_questions::render_left(&goals));
    if !prose.is_empty() {
        let _ = write!(
            out,
            "\n{} prose reference(s) NOT rewritten — check these by hand:\n",
            prose.len()
        );
        for u in &prose {
            let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, u.text);
        }
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    if let Some(d) = &r.decision {
        let _ = write!(
            out,
            "\ndecision: {}{}",
            d.file,
            if d.drafted {
                " (drafted: its rationale is yours to write)"
            } else {
                ""
            }
        );
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// A locations migration, one line per location rather than one per edit.
fn render_locations(r: &MigrateReport) -> String {
    let n = super::migrate_locations::rewritten(r);
    let mut out = if n == 0 {
        // Not "would migrate 0": this ran, and found nothing to move.
        "Nothing to migrate — no catalog location of kind `doi` or `pmc` is written in a form \
         this rewrites.\n"
            .to_string()
    } else {
        format!(
            "{} {}\n{n} location(s) across {} entr(ies)\n",
            if r.applied {
                "Migrated"
            } else {
                "Would migrate"
            },
            r.summary,
            r.edits
                .iter()
                .map(|e| e.file.as_str())
                .collect::<BTreeSet<_>>()
                .len()
        )
    };
    for e in &r.edits {
        let _ = writeln!(out, "  {}:{}  {} → {}", e.file, e.line, e.from, e.to);
    }
    if !r.unhandled.is_empty() {
        let _ = write!(
            out,
            "\n{} location(s) NOT rewritten — `catalog-location-malformed` still reports \
             these:\n",
            r.unhandled.len()
        );
        for u in &r.unhandled {
            let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, u.text);
        }
    }
    if n == 0 {
        return out.trim_end().to_string();
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// A used-by migration, one line per entry rather than one per deleted line.
fn render_used_by(r: &MigrateReport) -> String {
    let n = super::migrate_used_by::deleted(r);
    if n == 0 && r.unhandled.is_empty() {
        // Not "would migrate 0": this ran, and found nothing to delete.
        return "Nothing to migrate — no catalog entry declares `used-by:`.".to_string();
    }
    let mut out = String::new();
    if n > 0 {
        let _ = writeln!(
            out,
            "{} {}\n{n} list(s)",
            if r.applied {
                "Migrated"
            } else {
                "Would migrate"
            },
            r.summary,
        );
        let mut seen = BTreeSet::new();
        for e in &r.edits {
            if seen.insert(e.file.as_str()) {
                let _ = writeln!(out, "  {}:{}", e.file, e.line);
            }
        }
    }
    if !r.claimed.is_empty() {
        let _ = write!(
            out,
            "\n{} entr(ies) listed a file that does not cite them. Either the list was \
             stale or the file should cite the entry; add the link if it should:\n",
            r.claimed.len()
        );
        for c in &r.claimed {
            let _ = writeln!(out, "  {}", c.entry);
            for name in &c.names {
                let _ = writeln!(out, "    - {name}");
            }
        }
    }
    if !r.unhandled.is_empty() {
        let _ = write!(
            out,
            "\n{} entr(ies) left as written — the reason is on each:\n",
            r.unhandled.len()
        );
        for u in &r.unhandled {
            let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, u.text);
        }
    }
    if n == 0 {
        return out.trim_end().to_string();
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// A pins migration, one line per location rather than one per inserted line.
fn render_pins(r: &MigrateReport) -> String {
    let n = super::migrate_pins::pinned(r);
    let mut out = if n == 0 {
        // Not "would migrate 0": this ran, and found nothing to pin.
        "Nothing to migrate — no unpinned `file` location has a read its entry dates at a \
         commit that resolves.\n"
            .to_string()
    } else {
        format!(
            "{} {}\n{n} location(s) across {} entr(ies)\n",
            if r.applied {
                "Migrated"
            } else {
                "Would migrate"
            },
            r.summary,
            r.edits
                .iter()
                .map(|e| e.file.as_str())
                .collect::<BTreeSet<_>>()
                .len()
        )
    };
    let mut lines: Vec<(&str, usize, String)> = Vec::new();
    for e in &r.edits {
        match lines.last_mut() {
            Some((f, l, text)) if *f == e.file && *l == e.line && e.to.starts_with("repo: ") => {
                let _ = write!(text, ", {}", e.to);
            }
            _ => lines.push((&e.file, e.line, e.to.clone())),
        }
    }
    for (file, line, text) in lines {
        let _ = writeln!(out, "  {file}:{line}  {text}");
    }
    if !r.unhandled.is_empty() {
        let _ = write!(
            out,
            "\n{} location(s) left unpinned — the reason is on each:\n",
            r.unhandled.len()
        );
        for u in &r.unhandled {
            let _ = writeln!(out, "  {}:{}  {}", u.file, u.line, u.text);
        }
    }
    if n == 0 {
        return out.trim_end().to_string();
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// A reference lift, by node rather than by edit.
///
/// One line per node and not one per reference: the largest measured corpus lifts 695 of them,
/// and a reader deciding whether to apply the migration is asking which nodes change and to
/// what — not to scroll a list as long as the corpus.
fn render_references(r: &MigrateReport) -> String {
    if r.lifted.is_empty() && r.edits.is_empty() {
        // Not "would migrate 0": this ran, and saying so is the difference between a corpus
        // with nothing to lift and a command that was never applied.
        return format!(
            "Nothing to lift — no evidence-tag detail names anything addressable that is not \
             already written down.\n{} detail(s) read as prose.",
            r.prose_details
        );
    }
    let mut by_node: BTreeMap<&str, (Vec<&str>, usize)> = Default::default();
    for l in &r.lifted {
        let entry = by_node.entry(&l.node).or_default();
        entry.0.push(&l.reference);
        if l.detail_cleared {
            entry.1 += 1;
        }
    }
    let mut out = format!(
        "{} {}\n{} reference(s) across {} node(s); {} tag(s) collapse to a bare standing\n",
        if r.applied {
            "Migrated"
        } else {
            "Would migrate"
        },
        r.summary,
        r.lifted.len(),
        by_node.len(),
        r.edits.len(),
    );
    for (node, (refs, collapses)) in &by_node {
        let _ = writeln!(
            out,
            "  {node}  {}{}",
            refs.join(", "),
            if *collapses > 0 {
                format!("  ({collapses} tag(s) collapsed)")
            } else {
                String::new()
            }
        );
    }
    if r.prose_details > 0 {
        let _ = write!(
            out,
            "\n{} detail(s) name nothing addressable and are left alone. \
             `yidam lint --explain reference-not-in-the-grammar` is where a detail that should \
             have resolved is reported.\n",
            r.prose_details
        );
    }
    if !r.blocked.is_empty() {
        let _ = write!(out, "\nNOT written:\n");
        for b in &r.blocked {
            let _ = writeln!(out, "  {b}");
        }
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// A findings lift, by node rather than by finding.
///
/// One line per node, as [`render_references`] does and for the same reason: a reader deciding
/// whether to apply this is asking which nodes change and what question moves on each.
fn render_findings(r: &MigrateReport) -> String {
    if r.findings.is_empty() {
        // Not "would migrate 0": this ran, and the corpus holding no legacy paragraph is the
        // answer rather than the absence of one.
        let mut out =
            "Nothing to lift — no node carries a paragraph an earlier `propose` wrote.".to_string();
        if r.prose_findings > 0 {
            let _ = write!(
                out,
                "\n{} paragraph(s) reworded past recognition, left as prose.",
                r.prose_findings
            );
        }
        return out;
    }
    let mut by_node: BTreeMap<&str, Vec<&str>> = Default::default();
    for l in &r.findings {
        by_node.entry(&l.node).or_default().push(&l.check);
    }
    let mut out = format!(
        "{} {}\n{} finding(s) across {} node(s)\n",
        if r.applied {
            "Migrated"
        } else {
            "Would migrate"
        },
        r.summary,
        r.findings.len(),
        by_node.len(),
    );
    for (node, checks) in &by_node {
        let _ = writeln!(out, "  {node}  {}", checks.join(", "));
    }
    if r.prose_findings > 0 {
        let _ = write!(
            out,
            "\n{} paragraph(s) reworded past recognition and left as prose. Those sentences are \
             the author's now, and this migration will not guess where its own words ended.\n",
            r.prose_findings
        );
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// A routes migration: the list it replaces, and the block — written, or to paste.
fn render_routes(r: &MigrateReport) -> String {
    let Some(routes) = &r.routes else {
        // Refused before there was a block to print: no `AGENTS.md`, or no routes vendored.
        let mut out = format!("Cannot migrate — {}:\n", r.summary);
        for b in &r.blocked {
            let _ = writeln!(out, "  {b}");
        }
        return out.trim_end().to_string();
    };
    if routes.already {
        // Not "would migrate 0 bullets": the answer is that the generator already reaches it.
        return format!(
            "Nothing to migrate — {} already carries the `yidam routes` block, and \
             `yidam regen` keeps it current.",
            routes.file
        );
    }
    if !r.blocked.is_empty() {
        let mut out = format!("Cannot migrate — {}:\n", r.summary);
        for b in &r.blocked {
            let _ = writeln!(out, "  {b}");
        }
        let _ = write!(
            out,
            "\n{} is left as it was. Paste this where its reading list belongs, then run \
             `yidam regen`:\n\n{}",
            routes.file, routes.block
        );
        return out;
    }
    let mut out = format!(
        "{} {}\n  {}:{}-{}  replaced by the block\n",
        if r.applied {
            "Migrated"
        } else {
            "Would migrate"
        },
        r.summary,
        routes.file,
        routes.line,
        routes.line + routes.lines - 1,
    );
    for b in &routes.replaced {
        let _ = writeln!(out, "    {b}");
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// The line for a file the hooks around a tool call go in, or `None` for any other.
fn tool_hooks_line(f: &super::migrate_scaffold::ScaffoldFile) -> Option<String> {
    let set = f.tool_hooks?;
    let (file, called) = (&f.file, set.called());
    if f.already {
        return Some(format!("  {file}  already runs the {called}\n"));
    }
    let mut out = format!("  {file}  adds the {called}: {}\n", f.wrapped.join(", "));
    if f.file == super::migrate_scaffold::CODEX_HOOKS {
        out.push_str("    Codex skips them until you review them in `/hooks`\n");
    }
    Some(out)
}

/// A scaffold migration: each file, and what its region takes in.
fn render_scaffold(r: &MigrateReport) -> String {
    let mut out = String::new();
    if !r.blocked.is_empty() {
        let _ = writeln!(out, "Cannot migrate — {}:", r.summary);
        for b in &r.blocked {
            let _ = writeln!(out, "  {b}");
        }
        let _ = write!(out, "\nNothing was written.");
        return out;
    }
    let Some(scaffold) = &r.scaffold else {
        return out;
    };
    if scaffold.nothing_to_do() {
        let _ = writeln!(out, "Nothing to migrate:");
    } else {
        let verb = if r.applied {
            "Migrated"
        } else {
            "Would migrate"
        };
        let _ = writeln!(out, "{verb} {}:", r.summary);
    }
    for f in &scaffold.files {
        if let Some(line) = tool_hooks_line(f) {
            out.push_str(&line);
            continue;
        }
        // Not a region: an entry point is created once, and a re-vendor never touches it.
        if f.file == super::migrate_scaffold::GEMINI
            || f.file == super::migrate_scaffold::VSCODE_MCP
            || f.file == super::migrate_scaffold::ANTIGRAVITY_HOOKS
            || f.file == super::migrate_scaffold::CODEX_HOOKS
            || f.file == super::migrate_scaffold::CODEX_MCP
            || f.file == super::native_skills::README
        {
            if f.already {
                let _ = writeln!(out, "  {}  already in place", f.file);
            } else {
                let _ = writeln!(out, "  {}  creates it: {}", f.file, f.wrapped.join(", "));
                if f.file == super::migrate_scaffold::CODEX_HOOKS {
                    let _ = writeln!(
                        out,
                        "    Codex runs them once you trust the project and, in `/hooks`, the hooks"
                    );
                }
                if f.file == super::migrate_scaffold::CODEX_MCP {
                    let _ = writeln!(out, "    Codex loads it once you trust the project");
                }
                if f.file == super::native_skills::README {
                    let _ = writeln!(out, "    `yidam regen native-skills` then lists the skills");
                }
            }
            continue;
        }
        // Not a region: the hooks are installed once and a re-vendor never touches them.
        if f.file == super::migrate_scaffold::SETTINGS {
            if f.already {
                let _ = writeln!(out, "  {}  already runs the loop's hooks", f.file);
            } else {
                let _ = writeln!(
                    out,
                    "  {}  adds the loop's hooks: {}",
                    f.file,
                    f.wrapped.join(", ")
                );
            }
            continue;
        }
        if f.absent {
            let _ = writeln!(out, "  {}  absent, so there is nothing to mark", f.file);
        } else if f.already {
            let _ = writeln!(out, "  {}  already carries its region", f.file);
        } else if f.owned {
            let _ = writeln!(
                out,
                "  {}  carries none of the template's sections, so none of it is the re-vendor's",
                f.file
            );
        } else if f.wrapped.is_empty() {
            let _ = writeln!(
                out,
                "  {}  an empty region, which the next re-vendor fills with the corpus gate",
                f.file
            );
        } else {
            let _ = writeln!(
                out,
                "  {}  the region takes in: {}",
                f.file,
                f.wrapped.join(", ")
            );
        }
    }
    if scaffold.nothing_to_do() {
        return out.trim_end().to_string();
    }
    let _ = write!(
        out,
        "\nEverything inside a region is replaced by the scaffold's at the next \
         `mise run yidam-vendor-update`, so a step added inside one of those jobs or sections \
         shows up in that diff as removed. Move it to a job or section of its own, outside.\n"
    );
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

/// Perform one ontology migration.
///
/// `decision` is the record the change belongs to, for a migration that changes a class; one is
/// drafted where it is absent.
pub fn migrate(
    op: Operation,
    decision: Option<&str>,
    dry_run: bool,
    format: crate::report::Format,
) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    crate::paths::require_yidam_repo(&root)?;
    crate::projection::refuse_if_projection(&root, "migrate")?;
    let corpus = yidam_corpus_dir(&root);
    let stopped = super::migrate_write::unfinished(&root)?;
    let mut report = if stopped.is_empty() {
        let mut report = plan(&root, &corpus, &op);
        super::migrate_restructure::decide(&root, &op, decision, &mut report);
        report
    } else {
        // Not planned, dry run or not: a plan over files a stopped run half changed is a plan
        // for a corpus nobody wrote, and its own refusals would bury this one.
        let mut report = MigrateReport::new(&root, &corpus, &op);
        report.blocked = stopped.iter().map(ToString::to_string).collect();
        report
    };

    if report.blocked.is_empty() && !dry_run {
        apply(&root, &corpus, &op, &mut report)?;
    }

    // The refusal is the report, as `rename`'s is: no `Error:` line under it (#1614).
    let blocked = !report.blocked.is_empty();
    crate::report::gate(&root, format, report, !blocked, |r| {
        println!("{}", render_migrate(r))
    })
}

/// The ontology migrations, each naming exactly what it changes.
///
/// Subcommands rather than flags on one command: they take different arguments and mean
/// different things, and a single `--operation` with every operand optional would let
/// a caller ask for a retype while naming a relationship.
#[derive(clap::Subcommand, Debug, Clone, PartialEq, Eq)]
pub enum MigrateCommand {
    /// Rename a class: its definition, its directory, and every edge that named it
    ///
    /// An alias of the class that is its new name is dropped. A name that another class declares
    /// as an alias is refused.
    Class {
        /// The class as it is now, e.g. `gage`
        old: String,
        /// What it becomes, e.g. `station`
        new: String,
    },
    /// Rename a declared property on a class and on every instance carrying it
    Property {
        /// The class that declares it
        class: String,
        /// The property as it is now
        old: String,
        /// What it becomes
        new: String,
    },
    /// Change a declared property's type; requotes an instance value where only the quoting differs, refuses the rest
    Retype {
        /// The class that declares it
        class: String,
        /// The property to retype
        property: String,
        /// The new type — `string`, `text`, `date`, `number`, `ref`, `claim`, `quotation`,
        /// `list`, or one this corpus coined
        new_type: String,
    },
    /// Rename one value of a declared `values:` set, on the declaration and on every instance holding it
    Value {
        /// The class that declares it
        class: String,
        /// The property whose `values:` list holds it
        property: String,
        /// The value as it is now
        from: String,
        /// What it becomes
        to: String,
    },
    /// Lift every reference written inside an evidence tag into the node's `references:` field
    ///
    /// A detail reading `[verified — #362]` names an issue that no consumer can follow. This
    /// writes `issue/362` to the node and, where the detail was the reference and nothing else,
    /// collapses the tag to `[verified]`. Where the reference sits inside a sentence the
    /// sentence is left exactly as written. Idempotent; run it with `--dry-run` first.
    References,
    /// Lift every paragraph an earlier `propose` spliced into prose into a `yidam:` record
    ///
    /// Before #712 a finding was an English sentence appended to `description:`, identified on
    /// the way back out by grepping for its own opening words. It is a record now. This is the
    /// one-time lift of the paragraphs a released binary already wrote: the check and the
    /// finding's words become a record under the node's own key, and the paragraph goes.
    ///
    /// A paragraph an author has reworded past recognition is left exactly as written — it is
    /// their prose now, and this will not guess where the tool's sentence ended. Idempotent;
    /// run it with `--dry-run` first.
    Findings,
    /// Put the `yidam routes` block into `AGENTS.md`, in place of its whole-file reading list
    ///
    /// A derivation made before RFC-0039 has no markers for `yidam routes` to write between,
    /// so `yidam regen` leaves its reading list as genesis installed it. This replaces the
    /// bullet list under *Before taking substantive action* with the block, once, and touches
    /// no other line. A list holding a line that links no vendored prelude file is refused,
    /// with the block printed to paste. Idempotent; run it with `--dry-run` first.
    Routes,
    /// Mark the part of `ci.yml` and `CLAUDE.md` that a re-vendor updates
    ///
    /// Genesis installs both files once, and a derivation made before #1054 has no markers, so
    /// `mise run yidam-vendor-update` reaches neither and a gate added upstream never reaches
    /// its CI. This wraps the `privacy` and `corpus` jobs, and the template's `CLAUDE.md`
    /// sections, in the regions the re-vendor rewrites. A workflow with neither job gets an
    /// empty region the re-vendor fills. It also adds the loop's two `yidam hook` entries to
    /// `.claude/settings.json`, creating it if absent, and refuses a file that declares its own
    /// `hooks`. `--entry gemini` and `--entry vscode-mcp` also create `GEMINI.md` (one line,
    /// importing `AGENTS.md`) and `.vscode/mcp.json` (the `yidam serve --mcp` server), and
    /// `--entry antigravity-hooks` creates `.agents/hooks.json` (the session-start hook), and
    /// `--entry codex-hooks` creates `.codex/hooks.json` (both hooks), and `--entry codex-mcp`
    /// creates `.codex/config.toml` (the server, at this root's pin). Each is written where
    /// absent, a file of your own is not edited, and nothing is written unless asked.
    ///
    /// `--entry claude-guard-hooks` adds two hooks to `.claude/settings.json`: one refuses an
    /// agent's edit under `.yidam/.vendor/`, the other a `git commit` whose subject is outside
    /// the vocabulary. `--entry claude-lint-hook` adds one that lints a corpus file after an
    /// edit. The `codex-` and `antigravity-` forms add the same to `.codex/hooks.json` and
    /// `.agents/hooks.json`. These six do edit a file you have, unless it already declares that
    /// kind of hook. `--entry native-skills` creates `.agents/skills/README.md`, which turns on
    /// `yidam regen native-skills`.
    ///
    /// Idempotent; run it with `--dry-run` first.
    Scaffold {
        /// Another harness's entry point to create too; repeat for more than one
        #[arg(long = "entry", value_enum)]
        entries: Vec<super::migrate_scaffold::Entry>,
    },
    /// Rewrite every catalog location of kind `doi` or `pmc` as `kind: identifier`
    ///
    /// RFC-0048 gave the catalog one kind for every identifier scheme. `kind: doi, value: X`
    /// becomes `kind: identifier, value: doi:X`, and `pmc` likewise. A value that is a URL, or a
    /// location written as a flow mapping, is reported and left as written. Idempotent; run it
    /// with `--dry-run` first.
    Locations,
    /// Pin every catalog read of code that its entry dates in prose, as `commit:` and `repo:`
    ///
    /// RFC-0051 gave a `file` location a `commit` to be read at. For each one without it, the
    /// last "read at <commit>" or "read again at <commit>" in the entry's body is written as
    /// `commit:`, in full, if it resolves here, or as `commit:` and `repo:` if it resolves in
    /// exactly one `path` dependency, and only if `value` exists at it. The prose is left as
    /// written. An entry that dates nothing, or a commit that resolves nowhere, is listed with
    /// the reason. Idempotent; run it with `--dry-run` first.
    Pins,
    /// Delete every catalog entry's `used-by:` list; the citations are the record
    ///
    /// RFC-0053 stopped storing what cites an entry: `yidam catalog audit` reports it from the
    /// citations. This deletes each `used-by:` block, `used-by: []` included, and edits no other
    /// file. A name the list claimed that carries no citation to the entry is listed, and kept
    /// in the migration record, so the author can add the link if the file should cite it.
    /// Idempotent; run it with `--dry-run` first.
    UsedBy,
    /// Point a declared relationship at a different class, and drop the mirror its old target held
    Edge {
        /// The class that declares it
        class: String,
        /// The relationship to re-target
        relationship: String,
        /// The class it should target instead
        new_target: String,
    },
    /// Turn each entry of a list property into a node of another class, linked back to its owner
    ///
    /// A class holding `parameters:` as a list of mappings has a class inside it. This writes
    /// one node per entry, links it to the node it came from, removes the list and its
    /// declaration, and drafts the class if there is none. A key the class does not declare, a
    /// value it does not admit, or an entry with no name is refused before anything is written.
    /// Run it with `--dry-run` first.
    Promote {
        /// The class that declares the list
        class: String,
        /// The list property to promote
        property: String,
        /// The class its entries become, drafted if it does not exist
        to: String,
        /// Another class holding the same list, promoted in the same act. Repeatable
        #[arg(long, value_name = "CLASS")]
        also: Vec<String>,
        /// The entry key each node is named from, after its owner's name
        #[arg(long, value_name = "KEY", default_value = "name")]
        name_from: String,
        /// The relationship each node carries to its owner. `<TO>-of` if not given
        #[arg(long, value_name = "RELATIONSHIP")]
        link: Option<String>,
        /// Write an entry's key as a differently named property. Repeatable
        #[arg(long, value_name = "KEY=PROPERTY", value_parser = key_property)]
        map: Vec<(String, String)>,
        /// The entry key holding a catalog entry's name, written as a `cites` link
        #[arg(long, value_name = "KEY")]
        cites: Option<String>,
    },
    /// Move a property, and the values held under it, to another class
    ///
    /// Each value goes to the one instance of <TO> its owner is linked with. Where that is none
    /// or several, --assign names it.
    MoveProperty {
        /// The class that declares the property
        from: String,
        /// The property to move
        property: String,
        /// The class it moves to
        to: String,
        /// Follow only links by this relationship to find where a value goes
        #[arg(long, value_name = "RELATIONSHIP")]
        via: Option<String>,
        /// Send one instance's value to a named instance of <TO>. Repeatable
        #[arg(long, value_name = "FROM=TO", value_parser = super::migrate_move::assignment)]
        assign: Vec<(String, String)>,
        /// Leave the declaration on <FROM>, with every value that has no single destination
        #[arg(long)]
        keep: bool,
    },
    /// Move an edge, and the links made by it, to another class
    ///
    /// Each link goes to the one instance of <TO> its author is linked with. Where that is none
    /// or several, --assign names it.
    MoveEdge {
        /// The class that declares the edge and authors its links
        from: String,
        /// The relationship to move
        relationship: String,
        /// The class it moves to
        to: String,
        /// Follow only links by this relationship to find where a link goes
        #[arg(long, value_name = "RELATIONSHIP")]
        via: Option<String>,
        /// Send one instance's links to a named instance of <TO>. Repeatable
        #[arg(long, value_name = "FROM=TO", value_parser = super::migrate_move::assignment)]
        assign: Vec<(String, String)>,
    },
    /// Remove a property, and every value held under it
    ///
    /// Each value is printed, and kept in the migration record.
    RemoveProperty {
        /// The class that declares the property
        class: String,
        /// The property to remove
        property: String,
    },
    /// Remove an edge, and every link made by it
    ///
    /// Each link is printed, and kept in the migration record.
    RemoveEdge {
        /// The class that declares the edge and authors its links
        class: String,
        /// The relationship to remove
        relationship: String,
        /// Remove only the declaration that names this class, and the links that land in it
        #[arg(long, value_name = "CLASS")]
        target: Option<String>,
    },
    /// Split a class in two, moving the instances you name to the new one
    ///
    /// The new class is declared exactly as the old one is, and every edge at the old one is
    /// declared at both. Its label and description are yours to write.
    Split {
        /// The class to split
        class: String,
        /// The class to create
        new: String,
        /// The instances that become the new class's, by name
        #[arg(required = true, value_name = "INSTANCE")]
        instances: Vec<String>,
    },
    /// Merge a class into another, moving every instance and deleting the class
    ///
    /// The other class keeps its own declarations. An instance holding something it does not
    /// declare is refused.
    Merge {
        /// The class that goes
        class: String,
        /// The class its instances become
        into: String,
    },
    /// Delete classes that have no instances, with every edge declared at them
    ///
    /// Each deleted declaration is printed, and kept in the migration record.
    Retire {
        /// The classes to delete
        #[arg(required = true, value_name = "CLASS")]
        classes: Vec<String>,
    },
}

/// `key=property`, both present.
fn key_property(text: &str) -> std::result::Result<(String, String), String> {
    match text.split_once('=') {
        Some((k, p)) if !k.is_empty() && !p.is_empty() => Ok((k.to_string(), p.to_string())),
        _ => Err("write it as KEY=PROPERTY".to_string()),
    }
}

impl From<MigrateCommand> for Operation {
    fn from(c: MigrateCommand) -> Self {
        match c {
            MigrateCommand::Class { old, new } => Self::ClassRename { old, new },
            MigrateCommand::Property { class, old, new } => {
                Self::PropertyRename { class, old, new }
            }
            MigrateCommand::Retype {
                class,
                property,
                new_type,
            } => Self::PropertyRetype {
                class,
                property,
                new_type,
            },
            MigrateCommand::Value {
                class,
                property,
                from,
                to,
            } => Self::ValueRename {
                class,
                property,
                from,
                to,
            },
            MigrateCommand::References => Self::References,
            MigrateCommand::Findings => Self::Findings,
            MigrateCommand::Routes => Self::Routes,
            MigrateCommand::Scaffold { entries } => Self::Scaffold { entries },
            MigrateCommand::Locations => Self::Locations,
            MigrateCommand::Pins => Self::Pins,
            MigrateCommand::UsedBy => Self::UsedBy,
            MigrateCommand::Edge {
                class,
                relationship,
                new_target,
            } => Self::EdgeRetarget {
                class,
                relationship,
                new_target,
            },
            MigrateCommand::Promote {
                class,
                property,
                to,
                also,
                name_from,
                link,
                map,
                cites,
            } => Self::Promote(super::migrate_promote::Promote {
                class,
                property,
                to,
                also,
                name_from,
                link,
                map,
                cites,
            }),
            MigrateCommand::MoveProperty {
                from,
                property,
                to,
                via,
                assign,
                keep,
            } => Self::MoveProperty(super::migrate_move::MoveProperty {
                from,
                property,
                to,
                via,
                assign,
                keep,
            }),
            MigrateCommand::MoveEdge {
                from,
                relationship,
                to,
                via,
                assign,
            } => Self::MoveEdge(super::migrate_move::MoveEdge {
                from,
                relationship,
                to,
                via,
                assign,
            }),
            MigrateCommand::RemoveProperty { class, property } => {
                Self::RemoveProperty(super::migrate_remove::RemoveProperty { class, property })
            }
            MigrateCommand::RemoveEdge {
                class,
                relationship,
                target,
            } => Self::RemoveEdge(super::migrate_remove::RemoveEdge {
                class,
                relationship,
                target,
            }),
            MigrateCommand::Split {
                class,
                new,
                instances,
            } => Self::Split(super::migrate_reclass::Split {
                class,
                new,
                instances,
            }),
            MigrateCommand::Merge { class, into } => {
                Self::Merge(super::migrate_reclass::Merge { class, into })
            }
            MigrateCommand::Retire { classes } => {
                Self::Retire(super::migrate_reclass::Retire { classes })
            }
        }
    }
}

/// `yidam migrate`'s arguments (#1629).
///
/// The subcommands, the mapping from each onto an [`Operation`], and the flags every
/// migration shares were declared in the binary. They are one file with the migrations now,
/// so [`MigrateArgs::operation`] is a function a unit test can call.
#[derive(clap::Args, Debug)]
pub struct MigrateArgs {
    #[command(subcommand)]
    operation: MigrateCommand,
    /// Print the plan and change nothing
    #[arg(long)]
    dry_run: bool,
    /// The decision record this change belongs to, by id. Drafted if not given; refused for a
    /// migration that changes no class
    #[arg(long, value_name = "ID")]
    decision: Option<String>,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl MigrateArgs {
    /// The migration the subcommand names. Reads nothing.
    pub(crate) fn operation(&self) -> Operation {
        self.operation.clone().into()
    }

    /// Run `yidam migrate` as these arguments ask.
    pub fn run(self) -> Result<()> {
        migrate(
            self.operation(),
            self.decision.as_deref(),
            self.dry_run,
            self.format.value,
        )
    }
}

/// The ending a file gives a line it did not have: its first line's, `"\n"` for a file with none.
///
/// The writers that add or move lines use this with [`super::rename::split_lines`], so an
/// untouched line keeps its own ending and a new one takes the file's (#1693).
pub(crate) fn file_eol(lines: &[(String, &'static str)]) -> &'static str {
    lines
        .iter()
        .map(|(_, eol)| *eol)
        .find(|eol| !eol.is_empty())
        .unwrap_or("\n")
}

/// Give every line but the last an ending, and the last one only when `trailing`.
///
/// A line added or moved to the end of a file that had no final newline would otherwise
/// run into the one before it, or carry an ending the file did not have.
pub(crate) fn settle_ends(lines: &mut [(String, &'static str)], eol: &'static str, trailing: bool) {
    let last = lines.len().saturating_sub(1);
    for (i, (_, e)) in lines.iter_mut().enumerate() {
        if i < last || trailing {
            if e.is_empty() {
                *e = eol;
            }
        } else {
            *e = "";
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{MigrateArgs, Operation};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: MigrateArgs,
    }

    fn parse(argv: &[&str]) -> MigrateArgs {
        Harness::try_parse_from(std::iter::once("migrate").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    fn op(argv: &[&str]) -> Operation {
        parse(argv).operation()
    }

    fn s(v: &str) -> String {
        v.to_string()
    }

    #[test]
    fn each_subcommand_with_operands_names_its_operation() {
        assert_eq!(
            op(&["class", "gage", "station"]),
            Operation::ClassRename {
                old: s("gage"),
                new: s("station"),
            }
        );
        assert_eq!(
            op(&["property", "gage", "site", "station"]),
            Operation::PropertyRename {
                class: s("gage"),
                old: s("site"),
                new: s("station"),
            }
        );
        assert_eq!(
            op(&["retype", "gage", "began", "date"]),
            Operation::PropertyRetype {
                class: s("gage"),
                property: s("began"),
                new_type: s("date"),
            }
        );
        assert_eq!(
            op(&["value", "gage", "status", "live", "active"]),
            Operation::ValueRename {
                class: s("gage"),
                property: s("status"),
                from: s("live"),
                to: s("active"),
            }
        );
        assert_eq!(
            op(&["edge", "gage", "measures", "reach"]),
            Operation::EdgeRetarget {
                class: s("gage"),
                relationship: s("measures"),
                new_target: s("reach"),
            }
        );
        assert_eq!(
            op(&[
                "promote",
                "gage",
                "ratings",
                "rating",
                "--also",
                "reach",
                "--map",
                "tag=claim_tag",
            ]),
            Operation::Promote(super::super::migrate_promote::Promote {
                class: s("gage"),
                property: s("ratings"),
                to: s("rating"),
                also: vec![s("reach")],
                name_from: s("name"),
                link: None,
                map: vec![(s("tag"), s("claim_tag"))],
                cites: None,
            })
        );
        assert_eq!(
            op(&[
                "move-property",
                "reach",
                "status",
                "gage",
                "--assign",
                "a=b",
                "--keep"
            ]),
            Operation::MoveProperty(super::super::migrate_move::MoveProperty {
                from: s("reach"),
                property: s("status"),
                to: s("gage"),
                via: None,
                assign: vec![(s("a"), s("b"))],
                keep: true,
            })
        );
        assert_eq!(
            op(&[
                "move-edge",
                "reach",
                "exhibits",
                "gage",
                "--via",
                "measured-by"
            ]),
            Operation::MoveEdge(super::super::migrate_move::MoveEdge {
                from: s("reach"),
                relationship: s("exhibits"),
                to: s("gage"),
                via: Some(s("measured-by")),
                assign: vec![],
            })
        );
        assert_eq!(
            op(&["remove-property", "reach", "status"]),
            Operation::RemoveProperty(super::super::migrate_remove::RemoveProperty {
                class: s("reach"),
                property: s("status"),
            })
        );
        assert_eq!(
            op(&["remove-edge", "reach", "exhibits", "--target", "gage"]),
            Operation::RemoveEdge(super::super::migrate_remove::RemoveEdge {
                class: s("reach"),
                relationship: s("exhibits"),
                target: Some(s("gage")),
            })
        );
        assert_eq!(
            op(&["split", "reach", "canyon", "lower-canyon", "upper"]),
            Operation::Split(super::super::migrate_reclass::Split {
                class: s("reach"),
                new: s("canyon"),
                instances: vec![s("lower-canyon"), s("upper")],
            })
        );
        assert_eq!(
            op(&["merge", "canyon", "reach"]),
            Operation::Merge(super::super::migrate_reclass::Merge {
                class: s("canyon"),
                into: s("reach"),
            })
        );
        assert_eq!(
            op(&["retire", "canyon", "bar"]),
            Operation::Retire(super::super::migrate_reclass::Retire {
                classes: vec![s("canyon"), s("bar")],
            })
        );
    }

    #[test]
    fn a_decision_is_read_before_the_subcommand_and_a_map_needs_both_halves() {
        let args = parse(&["--decision", "why", "class", "gage", "station"]);
        assert_eq!(args.decision.as_deref(), Some("why"));
        assert_eq!(parse(&["routes"]).decision, None);
        for bad in ["tag", "=claim_tag", "tag="] {
            let argv = ["migrate", "promote", "a", "b", "c", "--map", bad];
            assert!(Harness::try_parse_from(argv).is_err(), "{bad}");
        }
    }

    #[test]
    fn each_subcommand_without_operands_names_its_operation() {
        for (word, want) in [
            ("references", Operation::References),
            ("findings", Operation::Findings),
            ("routes", Operation::Routes),
            ("scaffold", Operation::Scaffold { entries: vec![] }),
            ("locations", Operation::Locations),
            ("pins", Operation::Pins),
            ("used-by", Operation::UsedBy),
        ] {
            assert_eq!(op(&[word]), want, "{word}");
        }
    }

    #[test]
    fn dry_run_is_off_unless_asked_and_read_before_the_subcommand() {
        assert!(!parse(&["routes"]).dry_run);
        assert!(parse(&["--dry-run", "routes"]).dry_run);
        assert!(parse(&["--format", "json", "routes"])
            .format
            .value
            .is_json());
    }

    #[test]
    fn a_migration_must_be_named() {
        assert!(
            Harness::try_parse_from(["migrate"]).is_err(),
            "no subcommand is refused"
        );
        assert!(Harness::try_parse_from(["migrate", "class", "gage"]).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two classes, `concept` and `gauge`, as `rename`'s tests build them.
    fn corpus() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        let corpus = root.join(".yidam/corpus");
        for class in ["concept", "gauge"] {
            std::fs::create_dir_all(corpus.join(class)).unwrap();
            std::fs::write(
                corpus.join(format!("{class}.ont.yml")),
                format!("class: {class}\nlabel: {class}\n"),
            )
            .unwrap();
        }
        (tmp, root, corpus)
    }

    /// #2703: `migrate` located a key by a rule of its own, which had no quoted key, no blank
    /// before the colon and one space after a list dash. A class rename moved such an instance
    /// to the new directory and left it saying the old class; a property rename left its key.
    #[test]
    fn a_key_yaml_reads_is_a_key_migrate_rewrites() {
        let (_t, root, corpus) = corpus();
        std::fs::write(
            corpus.join("gauge.ont.yml"),
            "\"class\": gauge\nlabel: gauge\nproperties:\n  -   \"name\" : amount\n      type: number\n",
        )
        .unwrap();
        for (file, text) in [
            ("quoted", "\"class\": gauge\nproperties:\n  \"amount\": 4\n"),
            ("single", "'class': 'gauge'\nproperties:\n  'amount' : 4\n"),
            ("spaced", "class : gauge\nproperties:\n  amount : 4\n"),
        ] {
            std::fs::write(corpus.join(format!("gauge/{file}.yml")), text).unwrap();
        }
        let op = property_rename("amount", "flow");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();
        let op = class_rename("gauge", "meter");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();

        let read = |file: &str| std::fs::read_to_string(corpus.join(file)).unwrap();
        assert_eq!(
            read("meter.ont.yml"),
            "\"class\": meter\nlabel: gauge\nproperties:\n  -   \"name\" : flow\n      type: number\n"
        );
        let body = |text: String| text.split("moved-from:").next().unwrap().to_string();
        assert_eq!(
            body(read("meter/quoted.yml")),
            "\"class\": meter\nproperties:\n  \"flow\": 4\n"
        );
        assert_eq!(
            body(read("meter/single.yml")),
            "'class': 'meter'\nproperties:\n  'flow' : 4\n"
        );
        assert_eq!(
            body(read("meter/spaced.yml")),
            "class : meter\nproperties:\n  flow : 4\n"
        );
    }

    fn class_rename(old: &str, new: &str) -> Operation {
        Operation::ClassRename {
            old: old.into(),
            new: new.into(),
        }
    }

    /// Two files planned onto one path, and one onto a file that stays, are each refused with both
    /// named (#3046). Onto a path that another move leaves is no collision.
    #[test]
    fn moves_that_would_lose_a_file_are_refused() {
        let (_t, root, corpus) = corpus();
        for file in ["concept/a.yml", "concept/b.yml", "gauge/a.yml"] {
            std::fs::write(corpus.join(file), "class: x\n").unwrap();
        }
        let planned = |moves: &[(&str, &str)]| {
            let mut report = MigrateReport::new(&root, &corpus, &class_rename("concept", "gauge"));
            for (from, to) in moves {
                push_edit(&mut report.moves, from, 0, from, to);
            }
            check_moves(&root, &mut report);
            (report.blocked, report.moves.len())
        };
        let [a, b, taken] =
            ["concept/a.yml", "concept/b.yml", "gauge/a.yml"].map(|f| format!(".yidam/corpus/{f}"));
        let free = ".yidam/corpus/gauge/b.yml";

        let (blocked, moves) = planned(&[(&a, free), (&b, free)]);
        assert_eq!(moves, 0);
        assert_eq!(
            blocked,
            [format!(
                "{a} and {b} would each become {free} — rename one of them first"
            )]
        );
        let (blocked, moves) = planned(&[(&a, &taken)]);
        assert_eq!(moves, 0);
        assert_eq!(
            blocked,
            [format!(
                "{a}: {taken} already exists — rename one of them first"
            )]
        );
        assert_eq!(planned(&[(&a, free), (&b, &a)]), (vec![], 2));
    }

    /// A class file that does not parse blocks every plan that reads its declaration, with
    /// the reason, rather than reporting it declares nothing (#1636). A class rename reads
    /// no declaration and is not blocked by it.
    #[test]
    fn an_unparseable_class_blocks_every_plan_that_reads_it() {
        let (_t, root, corpus) = corpus();
        std::fs::write(
            corpus.join("gauge.ont.yml"),
            "label: \"unclosed\nproperties:\n  - name: units\n    type: string\n",
        )
        .unwrap();
        let ops = [
            Operation::PropertyRename {
                class: "gauge".into(),
                old: "units".into(),
                new: "unit".into(),
            },
            Operation::PropertyRetype {
                class: "gauge".into(),
                property: "units".into(),
                new_type: "text".into(),
            },
            Operation::ValueRename {
                class: "gauge".into(),
                property: "units".into(),
                from: "cfs".into(),
                to: "cumecs".into(),
            },
            Operation::EdgeRetarget {
                class: "gauge".into(),
                relationship: "near".into(),
                new_target: "concept".into(),
            },
        ];
        for op in &ops {
            let r = plan(&root, &corpus, op);
            assert!(
                r.blocked
                    .iter()
                    .any(|b| b.contains("`gauge.ont.yml` does not parse")),
                "{:?}",
                r.blocked
            );
            assert!(
                !r.blocked.iter().any(|b| b.contains("declares no")),
                "an unreadable class is not one that declares nothing: {:?}",
                r.blocked
            );
        }
        let r = plan(&root, &corpus, &class_rename("gauge", "station"));
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
    }

    /// Each moved instance names the path it left, as a node `rename` moves does (#1192). A
    /// line already there is replaced, not doubled.
    #[test]
    fn a_class_rename_records_where_each_instance_came_from() {
        let (_t, root, corpus) = corpus();
        std::fs::write(corpus.join("gauge/a.yml"), "class: gauge\nlabel: A\n").unwrap();
        std::fs::write(
            corpus.join("gauge/b.yml"),
            "class: gauge\nmoved-from: ../concept/b.yml\nlabel: B\n",
        )
        .unwrap();
        std::fs::write(corpus.join("concept/c.yml"), "class: concept\n").unwrap();

        let op = class_rename("gauge", "station");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();

        assert_eq!(
            std::fs::read_to_string(corpus.join("station/a.yml")).unwrap(),
            "class: station\nlabel: A\nmoved-from: ../gauge/a.yml\n"
        );
        assert_eq!(
            std::fs::read_to_string(corpus.join("station/b.yml")).unwrap(),
            "class: station\nmoved-from: ../gauge/b.yml\nlabel: B\n"
        );
        assert_eq!(
            std::fs::read_to_string(corpus.join("concept/c.yml")).unwrap(),
            "class: concept\n",
            "an instance that did not move records nothing"
        );
        let placed: Vec<_> = r
            .moved_from
            .iter()
            .map(|e| (e.file.as_str(), e.line, e.from.as_str()))
            .collect();
        assert_eq!(
            placed,
            [
                (".yidam/corpus/station/a.yml", 3, ""),
                (".yidam/corpus/station/b.yml", 2, "../concept/b.yml"),
            ]
        );
        assert!(render_migrate(&r).contains("station/a.yml:3  moved-from: ../gauge/a.yml"));
    }

    /// A CRLF instance is written back CRLF, the `moved-from:` line with it (#1614). Its one
    /// edit used to rewrite every line of it to LF.
    #[test]
    fn a_class_rename_keeps_a_crlf_instances_line_endings() {
        let (_t, root, corpus) = corpus();
        std::fs::write(corpus.join("gauge/a.yml"), "class: gauge\r\nlabel: A\r\n").unwrap();
        let op = class_rename("gauge", "station");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();
        assert_eq!(
            std::fs::read_to_string(corpus.join("station/a.yml")).unwrap(),
            "class: station\r\nlabel: A\r\nmoved-from: ../gauge/a.yml\r\n"
        );
    }

    /// An edit the apply cannot place blocks the migration with nothing written — no file,
    /// no move, no record — rather than being counted in the record and the commit subject
    /// over a file that does not have it (#1614). The plan and the apply are two reads; this
    /// changes the file between them.
    #[test]
    fn an_edit_the_apply_cannot_place_blocks_the_migration() {
        let (_t, root, corpus) = corpus();
        std::fs::write(corpus.join("gauge/a.yml"), "class: gauge\nlabel: A\n").unwrap();
        let op = class_rename("gauge", "station");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        let changed = "label: A\nclass: gauge\n";
        std::fs::write(corpus.join("gauge/a.yml"), changed).unwrap();
        apply(&root, &corpus, &op, &mut r).unwrap();
        assert!(!r.applied);
        assert!(
            r.blocked
                .iter()
                .any(|b| b.starts_with(".yidam/corpus/gauge/a.yml:1: `gauge`")),
            "{:?}",
            r.blocked
        );
        assert_eq!(
            std::fs::read_to_string(corpus.join("gauge/a.yml")).unwrap(),
            changed
        );
        assert!(!corpus.join("station").exists());
        assert!(!root.join(".yidam/migrations").exists());
        assert!(render_migrate(&r).starts_with("Cannot migrate"));
    }

    /// A class rename reads links with `rename`'s reader, so a flow mapping and a quoted key are
    /// rewritten, and a link it cannot place refuses the whole migration by line.
    #[test]
    fn a_class_rename_rewrites_a_flow_link_and_refuses_one_it_cannot_place() {
        let (_t, root, corpus) = corpus();
        std::fs::write(corpus.join("gauge/a.yml"), "class: gauge\n").unwrap();
        let citing = corpus.join("concept/b.yml");
        let text = "class: concept\nlinks:\n  - {relationship: x, target: ../gauge/a.yml}\n  - \"target\": ../gauge/a.yml\n    relationship: y\n";
        std::fs::write(&citing, text).unwrap();
        let op = class_rename("gauge", "station");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();
        assert!(r.applied, "{:?}", r.blocked);
        assert_eq!(
            std::fs::read_to_string(&citing).unwrap(),
            text.replace("../gauge/", "../station/")
        );

        let split = "class: concept\nlinks:\n  - target: >-\n      ../station/a.yml\n";
        std::fs::write(&citing, split).unwrap();
        let r = plan(&root, &corpus, &class_rename("station", "gauge"));
        assert_eq!(r.blocked.len(), 1, "{:?}", r.blocked);
        assert!(r.blocked[0].starts_with(".yidam/corpus/concept/b.yml:4: "));
        assert!(r.edits.is_empty() && r.moves.is_empty() && r.moved_from.is_empty());
    }

    /// The line is the one the history fold reads. Rename the class of an uncited open
    /// question, commit it, and both of its ages are still the ones it had.
    #[test]
    fn a_class_rename_keeps_each_instances_ages() {
        use crate::cmd::lint::history::{open_question_age, uncited_age};
        use crate::git::fixture::{commit_at, init};

        let (_t, root, corpus) = corpus();
        init(&root);
        std::fs::write(
            corpus.join("gauge/g.yml"),
            "class: gauge\nlabel: G\ndescription: it is `[open]`\n",
        )
        .unwrap();
        commit_at(&root, "open: g", "2026-01-01T00:00:00Z");
        std::fs::write(corpus.join("concept/c.yml"), "class: concept\n").unwrap();
        commit_at(&root, "establish: c", "2026-01-05T00:00:00Z");

        let op = class_rename("gauge", "station");
        let mut r = plan(&root, &corpus, &op);
        apply(&root, &corpus, &op, &mut r).unwrap();
        commit_at(&root, &r.commit_subject, "2026-01-09T00:00:00Z");

        let key = ".yidam/corpus/station/g.yml";
        assert_eq!(uncited_age(&root).get(key).map(|a| a.commits), Some(3));
        assert_eq!(
            open_question_age(&root).get(key).map(|a| a.commits),
            Some(3)
        );
    }

    fn yaml(text: &str) -> yidam_core::yaml::Value {
        yidam_core::yaml::from_str(text).unwrap()
    }

    /// The conversion, or the clause explaining why there is none. `Nothing` reads as an empty
    /// clause so one assertion covers all three outcomes.
    fn tried(new_type: &str, written: &str) -> Result<String, String> {
        match requote(new_type, &yaml(written), written) {
            Requote::Write(to) => Ok(to),
            Requote::Refused(why) => Err(why),
            Requote::Nothing => Err(String::new()),
        }
    }

    /// The split that made a requote expressible. A rename wants the value inside the quotes
    /// and a requote wants the quotes themselves, and one reader with the stripping pulled out
    /// is how the two cannot come to disagree about where a value starts.
    #[test]
    fn the_two_readings_of_one_line_differ_only_in_the_quotes() {
        let line = "  length_km: \"24\"";
        let (start, end, raw) = raw_scalar_on(line, "length_km").unwrap();
        assert_eq!(raw, "\"24\"");
        assert_eq!(&line[start..end], "\"24\"");
        let (start, end, inner) = scalar_on(line, "length_km").unwrap();
        assert_eq!(inner, "24");
        assert_eq!(&line[start..end], "24");
    }

    /// The two spellings of a `values:` list read the same item to the same token: as written,
    /// quotes included, so a rename replaces the whole of it and never half a quoted value.
    #[test]
    fn a_values_item_is_located_in_either_list_spelling() {
        let flow = "    values: [extant, \"in operation\", ruin]  # closed";
        let (s, e) = values_item_on(flow, "in operation").unwrap();
        assert_eq!(&flow[s..e], "\"in operation\"");
        let (s, e) = values_item_on(flow, "ruin").unwrap();
        assert_eq!(&flow[s..e], "ruin");
        assert_eq!(values_item_on(flow, "extan"), None);
        assert_eq!(values_item_on(flow, "operation"), None);
        // A comma inside quotes does not split the item.
        let quoted = "    values: [\"a, b\", c]";
        let (s, e) = values_item_on(quoted, "a, b").unwrap();
        assert_eq!(&quoted[s..e], "\"a, b\"");

        let block = "      - 'in operation'  # the quoted one";
        let (s, e) = list_item_on(block, "in operation").unwrap();
        assert_eq!(&block[s..e], "'in operation'");
        assert_eq!(list_item_on("      - extant", "extant"), Some((8, 14)));
        assert_eq!(list_item_on("  - name: extant", "extant"), None);
    }

    /// The new spelling follows the old one, and a bare token is bare only where YAML reads it
    /// back as the same string: `true` renamed in bare would leave the set, not join it.
    #[test]
    fn a_renamed_value_keeps_its_quoting_and_stays_a_string() {
        assert_eq!(written_like("extant", "standing"), "standing");
        assert_eq!(
            written_like("\"in operation\"", "operating"),
            "\"operating\""
        );
        assert_eq!(written_like("'ruin'", "in ruins"), "'in ruins'");
        assert_eq!(written_like("extant", "in operation"), "in operation");
        assert_eq!(written_like("extant", "true"), "\"true\"");
        assert_eq!(written_like("extant", "24"), "\"24\"");
        assert_eq!(written_like("extant", "a, b"), "\"a, b\"");
        assert_eq!(written_like("extant", "say \"so\""), "'say \"so\"'");
        assert_eq!(written_like("extant", "yes"), "\"yes\"");
        // Quoted since #2703, as every other writer quotes a `:` wherever it stands.
        assert_eq!(written_like("extant", r"C:\temp"), r#""C:\\temp""#);
        assert_eq!(written_like("'ruin'", r"a\q: b"), r"'a\q: b'");
    }

    /// Text YAML would read as something else in one quoting or another (#2870).
    const AWKWARD: [&str; 27] = [
        r"a\q: b",
        r"C:\temp: x",
        r"C:\temp",
        r"ends in \",
        "say \"so\"",
        "it's",
        "it's \"so\"",
        "a: b",
        "a:",
        "one\ntwo",
        "\"one\"\ntwo",
        "it's\ntwo",
        "a\tb",
        " led",
        "trailed ",
        " ",
        "yes",
        "Off",
        "1.0",
        "null",
        "~",
        "true",
        "a #b",
        "a, b",
        "- a",
        "\u{85}\u{2028}\u{feff}",
        "\u{1f600}",
    ];

    /// #2870: whatever the old spelling was, the new one reads back as the text asked for, on its
    /// own and in both spellings of a `values:` list, and is found there again.
    #[test]
    fn a_written_value_reads_back_as_itself() {
        for to in AWKWARD {
            for was in ["old", "\"old\"", "'old'"] {
                let token = written_like(was, to);
                assert!(!token.contains('\n'), "{to:?} over {was} took two lines");
                let flow = format!("values: [a, {token}, z]");
                for text in [
                    flow.clone(),
                    format!("values:\n  - a\n  - {token}\n  - z\n"),
                ] {
                    let read = yaml(&text);
                    let set: Vec<_> = read["values"].as_sequence().unwrap().iter().collect();
                    let set: Vec<_> = set.iter().map(|v| v.as_str()).collect();
                    assert_eq!(set, [Some("a"), Some(to), Some("z")], "{text}");
                }
                if !to.contains(" #") {
                    let (s, e) = values_item_on(&flow, to).unwrap_or_else(|| panic!("{flow}"));
                    assert_eq!(&flow[s..e], token);
                }
            }
        }
    }

    /// Only the value's own text is the value: replacing an anchor, a tag or a comment with it
    /// would delete them, and an alias to that anchor would no longer parse.
    #[test]
    fn a_token_that_is_more_than_the_value_is_not_the_value() {
        for written in ["old", "\"old\"", "'old'", "\"\\x6fld\""] {
            assert!(spells(written, "old"), "{written}");
        }
        for written in ["&a old", "&a \"old\"", "!!str old"] {
            assert!(!spells(written, "old"), "{written}");
            assert_eq!(
                list_item_on(&format!("  - {written}"), "old"),
                None,
                "{written}"
            );
            assert_eq!(
                values_item_on(&format!("values: [{written}, b]"), "old"),
                None,
                "{written}"
            );
        }
        // #3094: a comment is not in the item, after a blank or a tab, and a `#` in quotes is
        // not a comment. The range is the value's own, so the comment stays where it was.
        for (written, value, len) in [
            ("old\t# note", "old", 3),
            ("\"old\"\t# \"note\"", "old", 5),
            ("'old' # 'note'", "old", 5),
            ("\"ft #3\" # the old unit", "ft #3", 7),
            ("'ft #3'", "ft #3", 7),
        ] {
            assert!(!spells(written, value) || written.len() == len, "{written}");
            assert_eq!(
                list_item_on(&format!("  - {written}"), value),
                Some((4, 4 + len)),
                "{written}"
            );
        }
        assert_eq!(list_item_on("  - # old", "old"), None);
        assert_eq!(list_item_on("  - \"old", "\"old"), None);
    }

    /// A lone quote both opens and closes.
    #[test]
    fn a_one_character_value_is_not_a_quoted_one() {
        assert_eq!(unquoted("\""), None);
        assert_eq!(unquoted("'"), None);
        assert_eq!(unquoted("\"\""), Some(""));
        assert_eq!(unquoted("24"), None);
    }

    /// The finding in #1044: `property-type` says *unquote it*, and this carries that out.
    #[test]
    fn a_quoted_number_unquotes() {
        assert_eq!(tried("number", "\"24\""), Ok("24".to_string()));
        assert_eq!(tried("number", "'24.5'"), Ok("24.5".to_string()));
        assert_eq!(tried("number", "\"-1e3\""), Ok("-1e3".to_string()));
    }

    /// The mirror the issue left to decide. `property-type`'s `string` arm says *quote it*, so
    /// a retype that left the values bare would put the corpus in the same
    /// one-violation-per-instance state from the other side.
    #[test]
    fn a_bare_value_a_type_wants_as_text_is_quoted() {
        assert_eq!(tried("string", "24"), Ok("\"24\"".to_string()));
        assert_eq!(tried("text", "true"), Ok("\"true\"".to_string()));
        // A `date` refuses a bare year for the reason a `string` refuses a bare number, and
        // 71 instances in one derived corpus write one.
        assert_eq!(tried("date", "1985"), Ok("\"1985\"".to_string()));
        // Byte for byte: the YAML reader reads `0x1A` as 26, and the corpus wrote the hex.
        assert_eq!(tried("string", "0x1A"), Ok("\"0x1A\"".to_string()));
    }

    /// What stays a refusal. There is no number in `about 24` to unquote, and the tilde was
    /// carrying a meaning the number cannot.
    #[test]
    fn prose_that_mentions_a_number_is_not_one() {
        for written in ["\"about 24\"", "\"~24\"", "\"24 km\"", "\"\""] {
            assert!(
                tried("number", written).is_err(),
                "{written} was converted to a number"
            );
        }
    }

    /// A bare string is already text. Quoting it changes nothing, and the quotes were never
    /// what the `date` arm was complaining about — so this is `Nothing`, not a clause claiming
    /// something was attempted.
    #[test]
    fn a_bare_string_the_new_type_rejects_has_nothing_to_try() {
        assert_eq!(tried("date", "cubic feet per second"), Err(String::new()));
    }

    /// The first guard, and the reason it is a parse rather than an argument: dropping the
    /// quotes is not the same thing as producing a number. `00060` is text to the YAML reader, so
    /// unquoting it would leave `property-type` reporting the instance it reported before.
    #[test]
    fn an_unquoted_candidate_that_is_still_not_a_number_is_refused() {
        assert_eq!(
            tried("number", "\"00060\""),
            Err("unquoting it gives `00060`, which `number` does not accept either".to_string())
        );
        // `1__0` likewise, and `.inf` is a number the YAML reader reads and the gate will not admit.
        assert!(tried("number", "\"1__0\"").is_err());
        assert!(tried("number", "\".inf\"").is_err());
    }

    /// The second guard. The YAML reader reads bases the gate's own parser does not, so unquoting
    /// `"0x1A"` produces a valid number that is not the value the corpus wrote.
    #[test]
    fn an_unquoted_candidate_that_changes_the_value_is_refused() {
        let why = tried("number", "\"0x1A\"").unwrap_err();
        assert!(why.contains("reads as `26`"), "{why}");
        assert!(tried("number", "\"0b101\"").is_err());
    }

    /// The line has to be the value's own. A key repeated deeper in the document offers bytes
    /// that say something else, and rewriting those would corrupt a file the retype never named.
    #[test]
    fn a_line_that_does_not_read_back_as_the_value_is_refused() {
        assert!(matches!(
            requote("number", &yaml("\"24\""), "\"6\""),
            Requote::Nothing
        ));
        // A block scalar keeps its value on the lines after this one.
        assert!(matches!(
            requote("string", &yaml("24"), "|"),
            Requote::Nothing
        ));
    }

    #[test]
    fn the_value_line_is_the_one_under_properties() {
        let text = "class: reach\nproperties:\n  length_km: 24\n  regulated: \"yes\"\nlinks:\n  - target: ../x.yml\n    length_km: 9\n";
        assert_eq!(
            property_value_line(text, "length_km"),
            Some((3, "24".to_string()))
        );
        assert_eq!(property_value_line(text, "nonesuch"), None);
    }

    /// A property's name under `links:` and nowhere else is not a property value.
    #[test]
    fn a_key_outside_the_properties_block_is_not_read() {
        let text = "class: reach\nlinks:\n  - target: ../x.yml\n    length_km: 9\n";
        assert_eq!(property_value_line(text, "length_km"), None);
    }

    // ── metrics (RFC-0071 §6) ────────────────────────────────────────────────────────

    /// A `gauge` declaring `amount` and `region`, and two metrics over them. The second
    /// metric's name spells a property name nothing declares, which §3 permits.
    const METERED: &str = "class: gauge\nproperties:\n  - name: amount\n    type: number\n  \
                           - name: region\n    type: string\nmetrics:\n  - name: total\n    \
                           aggregate: sum\n    over: amount\n    by: region\n  - name: flow\n    \
                           aggregate: max\n    over: amount\n";

    fn metered() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let (t, root, corpus) = corpus();
        std::fs::write(corpus.join("gauge.ont.yml"), METERED).unwrap();
        std::fs::write(
            corpus.join("gauge/a.yml"),
            "class: gauge\nproperties:\n  amount: 4\n  region: north\n",
        )
        .unwrap();
        (t, root, corpus)
    }

    fn property_rename(old: &str, new: &str) -> Operation {
        Operation::PropertyRename {
            class: "gauge".into(),
            old: old.into(),
            new: new.into(),
        }
    }

    fn property_retype(property: &str, new_type: &str) -> Operation {
        Operation::PropertyRetype {
            class: "gauge".into(),
            property: property.into(),
            new_type: new_type.into(),
        }
    }

    #[test]
    fn the_blocks_of_a_class_file_are_its_top_level_keys() {
        let text = "class: gauge\nmetrics:\n- name: total\n# a note\n\n  over: amount\nedges:\n";
        assert_eq!(
            top_level_blocks(text),
            ["class", "metrics", "metrics", "metrics", "metrics", "metrics", "edges"]
        );
    }

    #[test]
    fn a_property_rename_rewrites_each_metric_naming_it_and_no_metric_name() {
        let (_t, root, corpus) = metered();
        let op = property_rename("amount", "flow_cfs");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();
        let ont = std::fs::read_to_string(corpus.join("gauge.ont.yml")).unwrap();
        assert_eq!(ont, METERED.replace("amount", "flow_cfs"));

        let op = property_rename("region", "basin");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();
        let ont = std::fs::read_to_string(corpus.join("gauge.ont.yml")).unwrap();
        assert!(ont.contains("    by: basin\n"), "{ont}");
        assert!(ont.contains("  - name: basin\n"), "{ont}");
    }

    /// A metric whose name spells the renamed property is a metric, not the property. (§3
    /// forbids the pair; the rename does not make it worse by renaming the metric with it.)
    #[test]
    fn a_property_rename_leaves_a_metric_of_the_same_name_alone() {
        let (_t, root, corpus) = metered();
        let clash = METERED.replace("name: flow", "name: amount");
        std::fs::write(corpus.join("gauge.ont.yml"), &clash).unwrap();
        let op = property_rename("amount", "flow_cfs");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();
        let ont = std::fs::read_to_string(corpus.join("gauge.ont.yml")).unwrap();
        assert!(ont.contains("  - name: amount\n    aggregate: max\n    over: flow_cfs\n"));
        assert!(
            ont.contains("  - name: flow_cfs\n    type: number\n"),
            "{ont}"
        );
    }

    #[test]
    fn a_quoted_top_level_key_names_its_block() {
        let text = "\"metrics\":\n  - over: amount\n'edges':\n";
        assert_eq!(top_level_blocks(text), ["metrics", "metrics", "edges"]);
    }

    /// `"metrics":` is the metrics block: its `over:` is rewritten and its metric's `name:`
    /// is not read as a property's.
    #[test]
    fn a_property_rename_reads_a_quoted_metrics_key() {
        let (_t, root, corpus) = metered();
        let quoted = METERED
            .replace("metrics:", "\"metrics\":")
            .replace("name: flow", "name: amount");
        std::fs::write(corpus.join("gauge.ont.yml"), &quoted).unwrap();
        let op = property_rename("amount", "flow_cfs");
        let mut r = plan(&root, &corpus, &op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, &op, &mut r).unwrap();
        let ont = std::fs::read_to_string(corpus.join("gauge.ont.yml")).unwrap();
        assert!(ont.contains("  - name: amount\n    aggregate: max\n    over: flow_cfs\n"));
        assert!(
            ont.contains("    aggregate: sum\n    over: flow_cfs\n"),
            "{ont}"
        );
    }

    /// A flow-style metric has no line the rewrite can reach, so the rename is refused with
    /// nothing written rather than leaving the metric naming a property that is gone.
    #[test]
    fn a_property_rename_under_a_flow_style_metric_is_refused() {
        let (_t, root, corpus) = metered();
        let flow = METERED.replace(
            "  - name: flow\n    aggregate: max\n    over: amount\n",
            "  - {name: flow, aggregate: max, over: amount}\n",
        );
        assert_ne!(flow, METERED);
        std::fs::write(corpus.join("gauge.ont.yml"), &flow).unwrap();
        let r = plan(&root, &corpus, &property_rename("amount", "flow_cfs"));
        assert!(
            r.blocked
                .iter()
                .any(|b| b.contains("`flow`") && b.contains("cannot rewrite")),
            "{:?}",
            r.blocked
        );
        assert!(r.edits.is_empty());

        // A flow sequence under the key is refused the same way.
        let inline = "class: gauge\nproperties:\n  - name: amount\n    type: number\n\
                      metrics: [{name: flow, aggregate: max, over: amount}]\n";
        std::fs::write(corpus.join("gauge.ont.yml"), inline).unwrap();
        let r = plan(&root, &corpus, &property_rename("amount", "flow_cfs"));
        assert!(!r.blocked.is_empty());
        assert!(r.edits.is_empty());
    }

    #[test]
    fn a_property_rename_onto_a_metric_name_is_refused() {
        let (_t, root, corpus) = metered();
        let r = plan(&root, &corpus, &property_rename("amount", "total"));
        assert!(
            r.blocked
                .iter()
                .any(|b| b.contains("declares a metric `total`")),
            "{:?}",
            r.blocked
        );
        assert!(r.edits.is_empty());
    }

    #[test]
    fn a_retype_off_number_under_an_over_is_refused_by_metric_name() {
        let (_t, root, corpus) = metered();
        let r = plan(&root, &corpus, &property_retype("amount", "string"));
        for metric in ["total", "flow"] {
            assert!(
                r.blocked
                    .iter()
                    .any(|b| b.contains(&format!("metric `{metric}` names `amount` in `over:`"))),
                "{:?}",
                r.blocked
            );
        }
        assert!(r.edits.is_empty());
    }

    #[test]
    fn a_retype_off_string_under_a_by_is_refused_by_metric_name() {
        let (_t, root, corpus) = metered();
        let r = plan(&root, &corpus, &property_retype("region", "date"));
        assert!(
            r.blocked
                .iter()
                .any(|b| b.contains("metric `total` names `region` in `by:`")),
            "{:?}",
            r.blocked
        );
        assert!(r.edits.is_empty());
    }

    /// The guard is on the metrics that name the property, not on every retype of a class
    /// that declares metrics.
    #[test]
    fn a_retype_no_metric_names_is_not_held_by_the_metrics() {
        let (_t, root, corpus) = metered();
        let ont = METERED.replace("metrics:", "  - name: note\n    type: number\nmetrics:");
        std::fs::write(corpus.join("gauge.ont.yml"), ont).unwrap();
        let r = plan(&root, &corpus, &property_retype("note", "string"));
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        assert_eq!(r.edits.len(), 1);
    }

    // ── nested fields (#2031) ────────────────────────────────────────────────────────

    /// A `place` declaring `city`, and a `list` property `stops` whose record also has a
    /// `city` field (RFC-0050). The two share a name and nothing else.
    const PLACE: &str = "class: place\nproperties:\n  - name: city\n    type: string\n  \
                         - name: stops\n    type: list\n    fields:\n      - name: order\n        \
                         type: number\n      - name: city\n        type: string\n";

    /// `PLACE` and its instances, written as given, ready for `place.city` to be renamed.
    fn placed(ont: &str, instances: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let (t, root, corpus) = corpus();
        std::fs::create_dir_all(corpus.join("place")).unwrap();
        std::fs::write(corpus.join("place.ont.yml"), ont).unwrap();
        for (name, text) in instances {
            std::fs::write(corpus.join("place").join(name), text).unwrap();
        }
        (t, root, corpus)
    }

    fn city_to_town() -> Operation {
        Operation::PropertyRename {
            class: "place".into(),
            old: "city".into(),
            new: "town".into(),
        }
    }

    /// Rename `place.city` to `town`, and read back each file the rename was handed.
    fn renamed(ont: &str, instances: &[(&str, &str)]) -> (String, Vec<String>) {
        migrated(&city_to_town(), ont, instances)
    }

    /// Plan and apply `op` over a `place` corpus, and read back each file it was handed.
    fn migrated(op: &Operation, ont: &str, instances: &[(&str, &str)]) -> (String, Vec<String>) {
        let (_t, root, corpus) = placed(ont, instances);
        let mut r = plan(&root, &corpus, op);
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        apply(&root, &corpus, op, &mut r).unwrap();
        assert!(r.blocked.is_empty(), "{:?}", r.blocked);
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap();
        (
            read(corpus.join("place.ont.yml")),
            instances
                .iter()
                .map(|(name, _)| read(corpus.join("place").join(name)))
                .collect(),
        )
    }

    /// The top-level property is renamed and the list's field of the same name is not, on
    /// either side — including an item whose first key is the field (`- city: …`), which
    /// the old scan skipped while renaming its sibling items.
    #[test]
    fn a_property_rename_leaves_a_list_field_of_the_same_name_alone() {
        let first_key =
            "class: place\nproperties:\n  stops:\n    - city: Cusco\n      order: 1\n    \
                         - city: Puno\n      order: 2\n  city: Lima\n";
        let second_key =
            "class: place\nproperties:\n  city: Lima\n  stops:\n    - order: 1\n      \
                          city: Cusco\n";
        let (ont, insts) = renamed(PLACE, &[("a.yml", second_key), ("b.yml", first_key)]);
        assert_eq!(
            ont,
            PLACE.replacen("  - name: city\n", "  - name: town\n", 1),
            "{ont}"
        );
        assert_eq!(insts[0], second_key.replace("  city: Lima", "  town: Lima"));
        assert_eq!(insts[1], first_key.replace("  city: Lima", "  town: Lima"));
    }

    /// The first level is read off the file, not assumed to be two spaces: a list at column
    /// 0 under `properties:`, a nested sequence at its key's own column, and an instance
    /// indented by four.
    #[test]
    fn a_property_rename_reads_the_level_from_the_indentation_written() {
        let ont = "class: place\nproperties:\n- name: stops\n  type: list\n  fields:\n  \
                   - name: city\n    type: string\n- name: city\n  type: string\n";
        let inst = "class: place\nproperties:\n    stops:\n    - city: Cusco\n    \
                    city: Lima  # the capital\n";
        let (out, insts) = renamed(ont, &[("a.yml", inst)]);
        assert_eq!(
            out,
            ont.replace("\n- name: city", "\n- name: town"),
            "{out}"
        );
        assert_eq!(insts[0], inst.replace("    city: Lima", "    town: Lima"));
    }

    /// A `city` key under `links:` or inside a value's own mapping is not the property.
    #[test]
    fn a_property_rename_leaves_a_key_outside_the_property_mapping_alone() {
        let inst = "class: place\nproperties:\n  city: Lima\n  seat:\n    city: Cusco\n\
                    links:\n  - target: ../x.yml\n    city: Puno\n";
        let (_, insts) = renamed(PLACE, &[("a.yml", inst)]);
        assert_eq!(insts[0], inst.replace("  city: Lima", "  town: Lima"));
    }

    /// The parse reads a property the line scan cannot reach — a flow mapping on either
    /// side — and the rename is refused with nothing written rather than done by halves.
    #[test]
    fn a_property_rename_the_scan_cannot_place_is_refused() {
        let flow_class = PLACE.replace(
            "  - name: city\n    type: string\n  - name: stops",
            "  - {name: city, type: string}\n  - name: stops",
        );
        assert_ne!(flow_class, PLACE);
        let (_t, root, corpus) = placed(&flow_class, &[]);
        let r = plan(&root, &corpus, &city_to_town());
        assert!(
            r.blocked.iter().any(|b| b.contains("cannot rewrite")),
            "{:?}",
            r.blocked
        );
        assert!(r.edits.is_empty(), "{:?}", r.edits);

        let flow_inst = "class: place\nproperties: {city: Lima}\n";
        let (_t, root, corpus) = placed(PLACE, &[("a.yml", flow_inst)]);
        let r = plan(&root, &corpus, &city_to_town());
        assert!(
            r.blocked
                .iter()
                .any(|b| b.contains("place/a.yml") && b.contains("cannot rewrite")),
            "{:?}",
            r.blocked
        );
        assert!(r.edits.is_empty(), "{:?}", r.edits);
    }

    // ── nested fields, value rename and retype (#2036) ──────────────────────────────

    fn lima_to_callao() -> Operation {
        Operation::ValueRename {
            class: "place".into(),
            property: "city".into(),
            from: "lima".into(),
            to: "callao".into(),
        }
    }

    fn city_to_number() -> Operation {
        Operation::PropertyRetype {
            class: "place".into(),
            property: "city".into(),
            new_type: "number".into(),
        }
    }

    /// The `stops` list, whose `city` field shares the top-level property's name, its type,
    /// and the value `lima`. The field's set is a block list, the top-level's a flow one.
    const STOPS: &str =
        "  - name: stops\n    type: list\n    fields:\n      - name: order\n        \
                         type: number\n      - name: city\n        type: string\n        \
                         values:\n          - lima\n          - puno\n";

    /// `place.ont.yml` with the top-level `city` written as `city`, before and after `stops`,
    /// and once with its `name:` as the item's last key rather than its first.
    fn place_classes(city: &str) -> Vec<String> {
        let last = city.replacen("  - name: city\n    ", "  - ", 1) + "    name: city\n";
        vec![
            format!("class: place\nproperties:\n{city}{STOPS}"),
            format!("class: place\nproperties:\n{STOPS}{city}"),
            format!("class: place\nproperties:\n{STOPS}{last}"),
        ]
    }

    /// An instance with the list first and an item that starts with its `city`, and one with
    /// the top-level `city` first; each holds `value` both at the top level and in the list.
    fn place_instances(value: &str) -> [(&'static str, String); 2] {
        [
            (
                "a.yml",
                format!(
                    "class: place\nproperties:\n  stops:\n    - city: {value}\n      order: 1\n  \
                     city: {value}\n"
                ),
            ),
            (
                "b.yml",
                format!(
                    "class: place\nproperties:\n  city: {value}\n  stops:\n    - order: 1\n      \
                     city: {value}\n"
                ),
            ),
        ]
    }

    /// Only the top-level `city`'s set and the top-level values are renamed: the list's field
    /// keeps `lima` in its own set and in every item, wherever `stops` is declared or written.
    #[test]
    fn a_value_rename_leaves_a_list_field_of_the_same_name_alone() {
        let flow = "  - name: city\n    type: string\n    values: [lima, cusco]\n";
        let block = "  - name: city\n    type: string\n    values:\n      - lima\n      - cusco\n";
        let spellings = [
            (flow, "[lima, cusco]", "[callao, cusco]"),
            (block, "\n      - lima\n", "\n      - callao\n"),
        ];
        for ((_, set, renamed), ont) in spellings
            .into_iter()
            .flat_map(|s| place_classes(s.0).into_iter().map(move |ont| (s, ont)))
        {
            let insts = place_instances("lima");
            let given: Vec<(&str, &str)> = insts.iter().map(|(n, t)| (*n, t.as_str())).collect();
            let (out, got) = migrated(&lima_to_callao(), &ont, &given);
            assert_eq!(out, ont.replacen(set, renamed, 1), "{ont}");
            for ((_, before), after) in insts.iter().zip(&got) {
                assert_eq!(
                    *after,
                    before.replace("\n  city: lima\n", "\n  city: callao\n"),
                    "{ont}"
                );
            }
        }
    }

    /// Only the top-level `city`'s `type:` changes, and only the top-level value is unquoted:
    /// the list's field keeps its type, and its items keep `"24"` as written.
    #[test]
    fn a_retype_leaves_a_list_field_of_the_same_name_alone() {
        let city = "  - name: city\n    type: string\n";
        for ont in place_classes(city) {
            let insts = place_instances("\"24\"");
            let given: Vec<(&str, &str)> = insts.iter().map(|(n, t)| (*n, t.as_str())).collect();
            let (out, got) = migrated(&city_to_number(), &ont, &given);
            let retyped = city.replace("type: string", "type: number");
            let expected = ont.replacen(city, &retyped, 1).replacen(
                "  - type: string\n",
                "  - type: number\n",
                1,
            );
            assert_ne!(expected, ont);
            assert_eq!(out, expected, "{ont}");
            for ((_, before), after) in insts.iter().zip(&got) {
                assert_eq!(
                    *after,
                    before.replace("\n  city: \"24\"\n", "\n  city: 24\n"),
                    "{ont}"
                );
            }
        }
    }

    /// A top-level `city` written as a flow item, which the scan cannot rewrite, is refused
    /// by both operations with nothing planned, rather than the list's field of the same name
    /// being edited in its place.
    #[test]
    fn a_value_rename_or_retype_the_scan_cannot_place_is_refused() {
        let flow = "  - {name: city, type: string, values: [lima, cusco]}\n";
        for ont in [
            format!("class: place\nproperties:\n{flow}{STOPS}"),
            format!("class: place\nproperties:\n{STOPS}{flow}"),
        ] {
            for op in [lima_to_callao(), city_to_number()] {
                let (_t, root, corpus) = placed(&ont, &[]);
                let r = plan(&root, &corpus, &op);
                assert!(
                    r.blocked.iter().any(|b| b.contains("cannot rewrite")),
                    "{ont}{:?}",
                    r.blocked
                );
                assert!(r.edits.is_empty(), "{ont}{:?}", r.edits);
            }
        }

        // An instance whose value the parse reads and the scan cannot place is refused too,
        // rather than left holding a value the renamed set no longer has.
        let city = "  - name: city\n    type: string\n    values: [lima, cusco]\n";
        let ont = format!("class: place\nproperties:\n{city}{STOPS}");
        let (_t, root, corpus) = placed(
            &ont,
            &[("a.yml", "class: place\nproperties: {city: lima}\n")],
        );
        let r = plan(&root, &corpus, &lima_to_callao());
        assert!(
            r.blocked
                .iter()
                .any(|b| b.contains("place/a.yml") && b.contains("cannot rewrite")),
            "{:?}",
            r.blocked
        );
        assert!(r.edits.is_empty(), "{:?}", r.edits);
    }
}
