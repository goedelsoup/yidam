//! What one `yidam migrate` operation is: the name its report carries, and the questions every
//! operation answers (#2702).
//!
//! `migrate` grew to twenty operations behind one enum, read by matches spread over a file. Three
//! of those had a fallthrough: an operation nobody named there got the generic count, the generic
//! writer or the generic rendering, and each of the three was wrong for an operation that is not a
//! run of `(file, line, from, to)` edits. Here every operation is a type, and each of those
//! answers is an item the type has to supply.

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
