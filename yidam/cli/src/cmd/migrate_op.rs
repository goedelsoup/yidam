//! What one `yidam migrate` operation is: the name its report carries, and the questions every
//! operation answers (#2702).
//!
//! `migrate` grew to twenty operations behind one enum, read by matches spread over a file. Three
//! of those had a fallthrough: an operation nobody named there got the generic count, the generic
//! writer or the generic rendering, and each of the three was wrong for an operation that is not a
//! run of `(file, line, from, to)` edits. Here every operation is a type, and each of those
//! answers is an item the type has to supply.

use std::collections::BTreeSet;
use std::path::Path;

use super::migrate::MigrateReport;
use super::migrate_lifts::Lift;
use super::rename_filters::Change;

/// Which operation a report is of.
///
/// One variant per operation. `render_migrate` matches on it with no fallthrough, so an operation
/// that has no rendering does not compile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    ClassRename,
    PropertyRename,
    PropertyRetype,
    ValueRename,
    EdgeRetarget,
    Promote,
    MoveProperty,
    MoveEdge,
    RemoveProperty,
    RemoveEdge,
    Split,
    Merge,
    Retire,
    References,
    Findings,
    Routes,
    Scaffold,
    Locations,
    Pins,
    UsedBy,
}

impl Kind {
    /// The first operation, for a test that visits each by [`Self::after`].
    #[cfg(test)]
    pub(crate) const FIRST: Self = Self::ClassRename;

    /// The operation after this one, and `None` after the last. Every variant is named, so a
    /// test that walks them cannot miss a new one.
    #[cfg(test)]
    pub(crate) fn after(self) -> Option<Self> {
        Some(match self {
            Self::ClassRename => Self::PropertyRename,
            Self::PropertyRename => Self::PropertyRetype,
            Self::PropertyRetype => Self::ValueRename,
            Self::ValueRename => Self::EdgeRetarget,
            Self::EdgeRetarget => Self::Promote,
            Self::Promote => Self::MoveProperty,
            Self::MoveProperty => Self::MoveEdge,
            Self::MoveEdge => Self::RemoveProperty,
            Self::RemoveProperty => Self::RemoveEdge,
            Self::RemoveEdge => Self::Split,
            Self::Split => Self::Merge,
            Self::Merge => Self::Retire,
            Self::Retire => Self::References,
            Self::References => Self::Findings,
            Self::Findings => Self::Routes,
            Self::Routes => Self::Scaffold,
            Self::Scaffold => Self::Locations,
            Self::Locations => Self::Pins,
            Self::Pins => Self::UsedBy,
            Self::UsedBy => return None,
        })
    }

    /// The name the report, the migration record and the record's file carry.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClassRename => "class-rename",
            Self::PropertyRename => "property-rename",
            Self::PropertyRetype => "property-retype",
            Self::ValueRename => "value-rename",
            Self::EdgeRetarget => "edge-retarget",
            Self::Promote => "promote",
            Self::MoveProperty => "move-property",
            Self::MoveEdge => "move-edge",
            Self::RemoveProperty => "remove-property",
            Self::RemoveEdge => "remove-edge",
            Self::Split => "split",
            Self::Merge => "merge",
            Self::Retire => "retire",
            Self::References => "references",
            Self::Findings => "findings",
            Self::Routes => "routes",
            Self::Scaffold => "scaffold",
            Self::Locations => "locations",
            Self::Pins => "pins",
            Self::UsedBy => "used-by",
        }
    }

    /// Whether the summary alone does not say what was done, so the name goes in front of it:
    /// "`stage` from `gage`" is what a removal and a move would both leave.
    ///
    /// Every variant is named, so a new operation cannot be added without answering.
    pub(super) fn leads_its_summary(self) -> bool {
        match self {
            Self::RemoveProperty | Self::RemoveEdge | Self::Retire => true,
            Self::ClassRename
            | Self::PropertyRename
            | Self::PropertyRetype
            | Self::ValueRename
            | Self::EdgeRetarget
            | Self::Promote
            | Self::MoveProperty
            | Self::MoveEdge
            | Self::Split
            | Self::Merge
            | Self::References
            | Self::Findings
            | Self::Routes
            | Self::Scaffold
            | Self::Locations
            | Self::Pins
            | Self::UsedBy => false,
        }
    }
}

/// As a test hands one to the writer: by the operation it planned.
impl From<&super::migrate::Operation> for Kind {
    fn from(op: &super::migrate::Operation) -> Self {
        op.kind()
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for Kind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// Where a migration runs: the repository root, and the corpus directory under it.
#[derive(Clone, Copy)]
pub(crate) struct Site<'a> {
    pub(crate) root: &'a Path,
    pub(crate) corpus: &'a Path,
}

/// One `yidam migrate` operation. `'a` is how long its arguments live: what it says a goal's
/// query may name borrows from them.
///
/// Every item is required, and none has a default that does the common thing. The common thing
/// was wrong for each operation that is not a run of line edits, and it was wrong silently.
pub(crate) trait Migration<'a> {
    /// The name the report and the migration record carry.
    fn kind(&self) -> Kind;

    /// One line, for the commit subject and the record's summary.
    fn summary(&self) -> String;

    /// Whether this changes a class definition, and so belongs to a decision record.
    fn changes_a_class(&self) -> bool;

    /// The one-time lifts this carries, each with the release that introduced it. Empty for a
    /// permanent operation. A lift is removed [`super::migrate_lifts::WINDOW`] minor releases
    /// after that one, and a gate fails while it is still here.
    ///
    /// Read by that gate, which is a test, and by nothing that ships.
    #[cfg_attr(not(test), allow(dead_code))]
    fn lifts(&self) -> &'static [&'static Lift];

    /// Whether the plan holds whole files. A bench set this edits is then written with them.
    fn restructures(&self) -> bool;

    /// Read the corpus and fill `report` with what this would do. Every refusal goes in
    /// `blocked`. Writes nothing: `--dry-run` is this and no more.
    fn plan(&self, at: Site<'_>, report: &mut MigrateReport);

    /// What this changes that a goal's query may name. Empty for one that changes nothing a
    /// query can ask for.
    fn goal_changes(&self, at: Site<'_>, report: &MigrateReport) -> Vec<Change<'a>>;

    /// The class this renames, as `(old, new)`, or `None`. A goal's query can name a class that
    /// has no instance, so the bench sets are read for it even where no node moves.
    fn renames_class(&self) -> Option<(&'a str, &'a str)>;

    /// What the commit subject counts. An operation whose unit of work is not an edit says what
    /// it is: counting edits would report a third of a reference lift, and nothing of a
    /// findings lift.
    fn counted(&self, report: &MigrateReport) -> Counted;

    /// Write what was planned, and the record of it. `blocked` is filled, and nothing written,
    /// where a file is no longer what the plan read. A plan with nothing to do writes no
    /// record: run twice, the second run is no event.
    ///
    /// Every filesystem write goes here and none in [`Self::plan`], which is what makes
    /// `--dry-run` hold.
    fn apply(&self, at: Site<'_>, report: &mut MigrateReport) -> anyhow::Result<()>;

    /// The report as prose: the plan, the refusal, or what was written. It reads the report
    /// and not the operation, so a report can be rendered by whoever holds one.
    fn render(report: &MigrateReport) -> String
    where
        Self: Sized;
}

/// What a migration did, as its commit subject says it: `3 location(s) across 2 file(s)`.
pub(crate) struct Counted {
    pub(crate) count: usize,
    pub(crate) unit: &'static str,
    pub(crate) files: usize,
}

impl Counted {
    /// One per line edit, across the files they are in.
    pub(crate) fn edits(report: &MigrateReport) -> Self {
        Self {
            count: report.edits.len(),
            unit: "edit",
            files: edited_files(report),
        }
    }

    /// What a restructuring says it counts, across the files it writes: its edits are several
    /// to each. Its edits where it says nothing.
    pub(crate) fn units(report: &MigrateReport) -> Self {
        match report.units {
            Some((count, unit)) => Self {
                count,
                unit,
                files: report.changes.len(),
            },
            None => Self::edits(report),
        }
    }
}

/// How many files the planned edits are in.
pub(crate) fn edited_files(report: &MigrateReport) -> usize {
    let files: BTreeSet<&str> = report.edits.iter().map(|e| e.file.as_str()).collect();
    files.len()
}
