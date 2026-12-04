//! A catalog entry: one `catalog/*.md` file's frontmatter, parsed once.

use std::path::PathBuf;

/// A catalog entry parsed once.
pub struct Source {
    pub rel: String,
    /// Absolute path on disk. A citation is a link that resolves to *this file*, which is
    /// what replaced the slug this struct used to carry — the slug existed only to be
    /// searched for in a node's bytes, and nothing else ever needed it.
    pub path: PathBuf,
    pub obtained: bool,
    /// The declared `type:`, verbatim. See [`crate::parse::CATALOG_TYPES`].
    pub r#type: Option<String>,
    /// The declared list, or `None` where the key is absent. Not flattened to a `Vec`:
    /// `used-by: []` is a declared key, and `catalog-used-by-declared` reports it as one.
    pub used_by: Option<Vec<String>>,
    pub locations: Vec<crate::parse::CatalogLocation>,
    /// When the entry says it was last fetched, verbatim. See [`crate::cmd::lint::ttl`].
    pub retrieved: Option<String>,
    /// The entry's own TTL, which beats the corpus default.
    pub ttl_days: Option<u32>,
    /// What this entry says it has obtained, by content address.
    ///
    /// Empty on every entry written before RFC-0023, and the checks that read it are written
    /// so that an empty list is silent. A corpus adopting the field opts into the checks; a
    /// corpus that has not adopted it sees no new findings at all.
    pub artifacts: Vec<crate::parse::CatalogArtifact>,
    /// The declared `columns:`, uninterpreted. See [`crate::table::declaration`].
    pub columns: Option<yidam_core::yaml::Value>,
    /// The declared `key:`, uninterpreted.
    pub key: Option<yidam_core::yaml::Value>,
    /// The file's bytes, as they were read.
    ///
    /// Kept for the reason [`super::Node::text`] is: `load_sources` had this string in hand and
    /// threw it away, and a check wanting it read the file again from disk — which is the wrong
    /// answer under an [`crate::overlay::Overlay`], where the bytes being linted are an unsaved
    /// buffer and the file on disk is the last thing saved. The first caller is
    /// [`crate::cmd::lint::checks::findings_malformed`]: findings are recorded on catalog
    /// entries as well as on instances, so a check over them needs the entry's text and the
    /// parsed frontmatter does not carry the block.
    pub text: String,
    /// Why the frontmatter did not parse, when it did not. See
    /// [`crate::parse::parse_frontmatter_reporting`].
    ///
    /// Carried for the reason [`super::Node::malformed`] is: every field above is `Option` or
    /// a `Vec`, so an unreadable header is indistinguishable from an entry that declares
    /// nothing — and the checks reading those fields are then describing a file nobody read.
    pub malformed: Option<String>,
}
