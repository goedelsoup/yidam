//! `yidam intersect collate`: one role read against many seats, collated into one table
//! (RFC-0086, Phase 4: #2353).
//!
//! A **collation**, `.yidam/intersections/<name>.toml` with `[template]` and `[[seats]]`, names
//! one role in one corpus and the corpora that fill it, each with its own maps. A collation is
//! defined as its seats' evaluations placed side by side (§4): each seat is evaluated exactly
//! as `intersect run` evaluates a binding whose subject is the seat and whose one layer is the
//! template with the seat's maps, through [`evaluate_checked`]. No evaluation holds two
//! subjects, and a seat's name is the key on its rows and nothing else: it reaches no reduct.
//!
//! A seat whose maps leave a term unbound shows that as a gap in its own column. A seat that
//! cannot be read (its corpus does not open, or its maps do not check) has every cell withheld
//! and a failure naming it, and the other seats are reported as if it were not listed (§5). A
//! template that does not load stops the run before any seat is read.
//!
//! A seat's column is a [`SeatColumn`], and the table is its columns collated by [`assemble`].
//! `intersect collate` builds every column in one process. A cluster builds each in its own
//! pod and collates them in another (RFC-0086, the Phase 6 amendment): the independence
//! clause is what makes the two tables one.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::newer::PinAt;

use super::binding::{check_layer, Seats};
use super::decl::{binding_file, binding_path, read_toml, shape, LayerDecl, Shape};
use super::evaluate::evaluate_checked;
use super::maps;
use super::opened::Opened;
use super::pins::{locked_seat, require_installed, require_pinned_layer};
use super::report::{
    report_word, Failure, FileRow, Gap, NormRow, ParameterRow, QuantityRow, SummaryRow, VerdictRow,
    Word, GAP_KINDS,
};
use super::role::{role_in, Role};

// ── the file ──────────────────────────────────────────────────────────────────

/// `.yidam/intersections/<name>.toml`, written as a collation.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(super) struct CollationFile {
    template: TemplateDecl,
    #[serde(default)]
    seats: Vec<SeatDecl>,
}

/// The role every seat is read against, and the corpus that carries it.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct TemplateDecl {
    /// `.` for the host, or a dependency's name.
    corpus: String,
    role: String,
}

/// One seat: a corpus that fills the role, and its maps. The three maps are a layer's, read
/// the way [`LayerDecl`] reads them, since `flatten` and `deny_unknown_fields` do not mix.
#[derive(Debug, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct SeatDecl {
    /// The seat's key in every row of the report. Defaults to `corpus`.
    #[serde(default)]
    name: Option<String>,
    /// `.` for the host, or a dependency's name.
    corpus: String,
    /// Role class → the seat's classes under it.
    #[serde(default)]
    classes: maps::ClassMap,
    /// Role class → seat class → role property → seat property.
    #[serde(default)]
    properties: maps::PropertyMap,
    /// Role relationship → the seat's relationship, and which way it is written.
    #[serde(default)]
    relationships: maps::RelationshipMap,
}

impl SeatDecl {
    fn name(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.corpus)
    }

    /// The seat as the one layer of its own binding: the template's corpus and role, read
    /// through the seat's maps.
    fn layer(&self, template: &TemplateDecl) -> LayerDecl {
        LayerDecl {
            name: Some(self.name().to_string()),
            corpus: template.corpus.clone(),
            role: template.role.clone(),
            classes: self.classes.clone(),
            properties: self.properties.clone(),
            relationships: self.relationships.clone(),
        }
    }
}

/// A collation file, read and held to what can be checked of it alone (RFC-0086 §3): a seat
/// at least, each named once, none reading the template's own corpus, and each with a class
/// bound.
pub(super) struct Collation {
    name: String,
    file: String,
    /// The bytes as read, which a landed record hashes.
    text: String,
    decl: CollationFile,
}

impl Collation {
    pub(super) fn read(root: &Path, name: &str) -> Result<Self> {
        let file = binding_file(name);
        let text = match std::fs::read_to_string(binding_path(root, name)) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let known = super::decl::collation_names(root)?;
                bail!(
                    "no collation `{name}`: {file} does not exist{}",
                    match known.is_empty() {
                        true => String::from(", and this repository authors none"),
                        false => format!(" (this repository authors {})", known.join(", ")),
                    }
                )
            }
            Err(e) => return Err(e).with_context(|| format!("reading {file}")),
        };
        Self::parse(name, &text, &PinAt::Disk(root.to_path_buf()))
    }

    pub(super) fn parse(name: &str, text: &str, pin: &PinAt) -> Result<Self> {
        let file = binding_file(name);
        if shape(&file, text)? == Some(Shape::Binding) {
            bail!(
                "{file} is a binding, `[subject]` and `[[layers]]`, and not a collation; read it \
                 with `yidam intersect run {name}`"
            );
        }
        let decl: CollationFile = read_toml(&file, text, pin)?;
        crate::tiers::warn_keys(crate::tiers::Kind::Collation, text);
        if decl.seats.is_empty() {
            bail!("{file} names no seat");
        }
        let mut names = BTreeSet::new();
        for seat in &decl.seats {
            let named = seat.name();
            if named.is_empty() {
                bail!("{file}: a seat's name is not empty");
            }
            if !names.insert(named) {
                bail!(
                    "{file}: two seats are named `{named}`; a seat is named by its corpus unless \
                     it gives a `name`, so two seats reading one corpus need a `name` each"
                );
            }
            if seat.corpus == decl.template.corpus {
                bail!(
                    "{file}: the seat `{named}` and the template are both `{}`; a role is read \
                     against another corpus",
                    seat.corpus
                );
            }
            if seat.classes.is_empty() {
                bail!(
                    "{file}: the seat `{named}` binds no class, so nothing could be asked of it; \
                     give it `[seats.classes]`"
                );
            }
        }
        Ok(Self {
            name: name.to_string(),
            file,
            text: text.to_string(),
            decl,
        })
    }

    /// The corpora it names, read without evaluating it: what a landing holds to `HEAD` and
    /// what a cluster pod installs (RFC-0086, Phase 6).
    pub(super) fn seats(&self) -> Seats {
        let TemplateDecl { corpus, role } = &self.decl.template;
        let seats = &self.decl.seats;
        Seats {
            subjects: seats.iter().map(|s| s.corpus.clone()).collect(),
            layers: vec![(corpus.clone(), role.clone())],
            seat_names: seats.iter().map(|s| s.name().to_string()).collect(),
        }
    }

    /// Refuse a seat whose maps contradict each other. [`Collation::parse`] does not: the seat
    /// is withheld by name and the others are read (RFC-0086 §5).
    pub(super) fn refuse_contradictions(&self) -> Result<()> {
        for seat in &self.decl.seats {
            seat.layer(&self.decl.template)
                .refuse_contradiction(&self.file)
                .with_context(|| format!("the seat `{}` cannot be read", seat.name()))?;
        }
        Ok(())
    }
}

// ── the report ────────────────────────────────────────────────────────────────

/// The role every seat was read against, read once.
#[derive(Debug, Serialize)]
pub struct TemplateRow {
    pub corpus: String,
    pub role: String,
    pub pin: String,
    pub files: Vec<FileRow>,
}

/// One seat, and whether it was read.
#[derive(Debug, Serialize, Deserialize)]
pub struct SeatRow {
    pub seat: String,
    pub corpus: String,
    /// The seat's own pin, with RFC-0079's three spellings. Absent where its corpus could not
    /// be opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// `read` or `failed`.
    #[serde(deserialize_with = "status_word")]
    pub status: Word,
}

fn status_word<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<&'static str, D::Error> {
    report_word(d, &["read", "failed"])
}

/// The counts an evaluated cell holds, beside the names they count.
#[derive(Debug, Serialize, Deserialize)]
pub struct Counts {
    pub applies: usize,
    /// Where the norm has a `judges` module that obeyed the law.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub satisfied: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub violated: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undetermined: Option<usize>,
}

/// What one norm says of one seat: `intersect run`'s norm row with `seat` in place of `layer`
/// and `counts` added, or a cell withheld (RFC-0086 §6, §8).
#[derive(Debug, Serialize, Deserialize)]
pub struct Cell {
    pub seat: String,
    /// `seat` where the seat could not be read, `rule` where the norm could not be evaluated
    /// for it. A failure names it. Absent on a cell that was evaluated or not asked.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "withheld_word"
    )]
    pub withheld: Option<Word>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "alignment_word"
    )]
    pub alignment: Option<Word>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unasked: Vec<String>,
    /// Absent on an `unaligned` cell: a norm not asked is never a zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<Counts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applies_to: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<VerdictRow>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantities: Option<Vec<QuantityRow>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<SummaryRow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declined: Option<String>,
}

fn withheld_word<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<&'static str>, D::Error> {
    report_word(d, &["seat", "rule"]).map(Some)
}

fn alignment_word<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<&'static str>, D::Error> {
    report_word(d, &["aligned", "partial", "unaligned"]).map(Some)
}

impl Cell {
    /// The seat's key and nothing else.
    fn bare(seat: &str) -> Self {
        Self {
            seat: seat.to_string(),
            withheld: None,
            alignment: None,
            unasked: Vec::new(),
            counts: None,
            applies_to: None,
            parameters: Vec::new(),
            verdicts: None,
            quantities: None,
            summary: Vec::new(),
            declined: None,
        }
    }

    fn withheld(seat: &str, why: &'static str) -> Self {
        Self {
            withheld: Some(why),
            ..Self::bare(seat)
        }
    }

    /// A norm row of the seat's own evaluation, keyed by the seat.
    fn of(seat: &str, row: NormRow) -> Self {
        if row.alignment == "unaligned" {
            return Self {
                alignment: Some(row.alignment),
                ..Self::bare(seat)
            };
        }
        let count = |verdict: &str| {
            row.verdicts
                .as_ref()
                .map(|v| v.iter().filter(|r| r.verdict == verdict).count())
        };
        let counts = Counts {
            applies: row.applies_to.len(),
            satisfied: count("satisfied"),
            violated: count("violated"),
            undetermined: count("undetermined"),
        };
        Self {
            seat: seat.to_string(),
            withheld: None,
            alignment: Some(row.alignment),
            unasked: row.unasked,
            counts: Some(counts),
            applies_to: Some(row.applies_to),
            parameters: row.parameters,
            verdicts: row.verdicts,
            quantities: row.quantities,
            summary: row.summary,
            declined: row.declined,
        }
    }
}

/// One norm of the template, with a cell for every seat in the file's order.
#[derive(Debug, Serialize)]
pub struct CollatedNorm {
    pub norm: String,
    pub cells: Vec<Cell>,
}

/// RFC-0079's gap, with `seat` where that one has `layer`.
#[derive(Debug, Serialize, Deserialize)]
pub struct SeatGap {
    pub seat: String,
    #[serde(deserialize_with = "gap_kind")]
    pub kind: Word,
    pub term: Option<String>,
    pub subject_class: Option<String>,
    pub norms: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// [`Gap::text_term`], which the text prints in place of `term`. Not in the JSON.
    #[serde(skip)]
    text_term: Option<String>,
}

fn gap_kind<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<&'static str, D::Error> {
    report_word(d, &GAP_KINDS)
}

impl SeatGap {
    fn of(seat: &str, gap: Gap) -> Self {
        Self {
            seat: seat.to_string(),
            text_term: gap.text_term().map(str::to_string),
            kind: gap.kind,
            term: gap.term,
            subject_class: gap.subject_class,
            norms: gap.norms,
            nodes: gap.nodes,
        }
    }
}

/// The code of a seat that could not be read.
pub const SEAT_NOT_READ: &str = "seat-not-read";

/// A seat that could not be read, or a norm that could not be evaluated for one seat.
#[derive(Debug, Serialize, Deserialize)]
pub struct SeatFailure {
    pub seat: String,
    /// The norm whose cell is withheld. Absent where the whole seat was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub norm: Option<String>,
    /// As `intersect run`'s failure: the `selects` refused, or the rule file's path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<String>,
}

impl SeatFailure {
    fn not_read(seat: &str, message: String) -> Self {
        Self {
            seat: seat.to_string(),
            norm: None,
            query: None,
            code: SEAT_NOT_READ.to_string(),
            message,
            rule: None,
            variation: None,
            row: None,
        }
    }

    fn of(seat: &str, failure: Failure) -> Self {
        Self {
            seat: seat.to_string(),
            norm: Some(failure.norm),
            query: Some(failure.query),
            code: failure.code,
            message: failure.message,
            rule: failure.rule,
            variation: failure.variation,
            row: failure.row,
        }
    }
}

/// `intersect collate --format json` (RFC-0086 §8).
#[derive(Debug, Serialize)]
pub struct CollateReport {
    pub collation: String,
    pub template: TemplateRow,
    pub seats: Vec<SeatRow>,
    pub norms: Vec<CollatedNorm>,
    pub gaps: Vec<SeatGap>,
    pub failures: Vec<SeatFailure>,
    /// The record `--land` committed. Absent from a collation that was not asked to land.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landed: Option<super::land::Landed>,
}

/// What one seat yields: its row, a cell per norm of the template, and its gaps and failures.
/// It names its own seat and nothing of the collation's others, so a seat read at one pin
/// through one set of maps gives the same column in any collation (RFC-0086 §7).
///
/// A cluster's seat pod writes it to the vault as JSON, and the pod that collates reads it
/// back (RFC-0086, the Phase 6 amendment).
#[derive(Debug, Serialize, Deserialize)]
pub struct SeatColumn {
    pub seat: SeatRow,
    /// Each norm of the template, by id, and the seat's cell for it.
    pub cells: BTreeMap<String, Cell>,
    pub gaps: Vec<SeatGap>,
    pub failures: Vec<SeatFailure>,
}

impl SeatColumn {
    /// The column as the bytes a seat pod puts in the vault.
    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = serde_json::to_vec_pretty(self).context("writing a column as JSON")?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(bytes).context("a column is not the JSON a seat pod writes")
    }

    /// The column as it reads after a trip through its bytes. A landing collates columns as
    /// a cluster would, read back from JSON, so a number the trip could move by a bit moves
    /// the same way on both paths, and the two records are one.
    pub(crate) fn round_trip(self) -> Result<Self> {
        Self::from_bytes(&self.to_bytes()?)
    }
}

// ── evaluation ────────────────────────────────────────────────────────────────

/// What one seat's evaluation gave, or why it could not be read.
enum Column {
    Read {
        pin: String,
        norms: Vec<NormRow>,
        gaps: Vec<Gap>,
        failures: Vec<Failure>,
    },
    NotRead {
        pin: Option<String>,
        message: String,
    },
}

/// Open the seat corpus `name`, held to its pin as a subject is (RFC-0079 §11).
fn open_seat(root: &Path, name: &str) -> Result<Opened> {
    if name == "." {
        return Ok(Opened::host(root));
    }
    let locked = locked_seat(root, "seat", name)?;
    if let Some(locked) = &locked {
        require_installed(root, "seat", name, locked)?;
    }
    Opened::dependency(root, name, locked.as_ref())
}

/// A collation read, its template's corpus opened and its role loaded: what every seat is read
/// through. A template that does not load stops here, before any seat is read.
pub(crate) struct Template {
    collation: Collation,
    rules: Opened,
    role: Role,
}

impl Template {
    pub(crate) fn load(root: &Path, name: &str) -> Result<Self> {
        let collation = Collation::read(root, name)?;
        let template = &collation.decl.template;
        let rules = match template.corpus.as_str() {
            "." => Opened::host(root),
            dep => {
                let locked = require_pinned_layer(root, dep, &template.role)?;
                Opened::dependency(root, dep, locked.as_ref())?
            }
        };
        let role = role_in(&collation.file, &rules, &template.role)?;
        Ok(Self {
            collation,
            rules,
            role,
        })
    }

    /// The collation file, from the host's root, and the bytes it was read as.
    pub(crate) fn file(&self) -> (&str, &str) {
        (&self.collation.file, &self.collation.text)
    }

    /// The template's corpus and role.
    pub(crate) fn corpus_and_role(&self) -> (&str, &str) {
        let t = &self.collation.decl.template;
        (&t.corpus, &t.role)
    }

    /// The template corpus's pin, with RFC-0079's three spellings.
    pub(crate) fn pin(&self) -> &str {
        &self.rules.pin
    }

    /// The role's `role.toml`, from the template corpus's root.
    pub(crate) fn role_file(&self) -> FileRow {
        FileRow {
            path: self.role.toml_rel.clone(),
            sha256: self.role.toml_sha256.clone(),
        }
    }

    /// The files norm `id` used, or `None` for a norm the role does not hold.
    pub(crate) fn norm_files(&self, id: &str) -> Option<Vec<FileRow>> {
        self.role
            .norms
            .iter()
            .find(|n| n.id == id)
            .map(super::role::Norm::files)
    }

    /// Every seat's name and corpus, in the file's order.
    pub(crate) fn seats(&self) -> impl Iterator<Item = (&str, &str)> {
        self.collation
            .decl
            .seats
            .iter()
            .map(|s| (s.name(), s.corpus.as_str()))
    }

    /// Each seat's column, in the file's order, or only the seat `only`. Each corpus is opened
    /// once, however many seats read it, and a corpus that does not open fails every seat
    /// that names it and no other.
    pub(crate) fn columns(&self, root: &Path, only: Option<&str>) -> Result<Vec<SeatColumn>> {
        let seats: Vec<&SeatDecl> = self
            .collation
            .decl
            .seats
            .iter()
            .filter(|s| only.is_none_or(|o| s.name() == o))
            .collect();
        if let Some(o) = only {
            if seats.is_empty() {
                bail!(
                    "{} names no seat `{o}` (it names {})",
                    self.collation.file,
                    self.seats().map(|(n, _)| n).collect::<Vec<_>>().join(", ")
                );
            }
        }
        let mut opened: BTreeMap<&str, std::result::Result<Opened, String>> = BTreeMap::new();
        for seat in &seats {
            opened
                .entry(seat.corpus.as_str())
                .or_insert_with(|| open_seat(root, &seat.corpus).map_err(|e| format!("{e:#}")));
        }
        Ok(seats
            .into_iter()
            .map(|seat| self.column(seat, &opened[seat.corpus.as_str()]))
            .collect())
    }

    /// One seat, evaluated as the one layer of its own binding (RFC-0086 §4).
    fn column(&self, seat: &SeatDecl, opened: &std::result::Result<Opened, String>) -> SeatColumn {
        let file = &self.collation.file;
        let template = &self.collation.decl.template;
        let column = match opened {
            Err(message) => Column::NotRead {
                pin: None,
                message: message.clone(),
            },
            Ok(subject) => match check_layer(seat.layer(template), &self.role, subject, file) {
                Err(e) => Column::NotRead {
                    pin: Some(subject.pin.clone()),
                    message: format!("{e:#}"),
                },
                Ok(layer) => {
                    let outcome = evaluate_checked(&self.role, &layer, subject, &self.rules);
                    Column::Read {
                        pin: subject.pin.clone(),
                        norms: outcome.norms,
                        gaps: outcome.gaps,
                        failures: outcome.failures,
                    }
                }
            },
        };
        let key = seat.name();
        match column {
            Column::NotRead { pin, message } => SeatColumn {
                seat: SeatRow {
                    seat: key.to_string(),
                    corpus: seat.corpus.clone(),
                    pin,
                    status: "failed",
                },
                cells: self
                    .role
                    .norms
                    .iter()
                    .map(|n| (n.id.clone(), Cell::withheld(key, "seat")))
                    .collect(),
                gaps: Vec::new(),
                failures: vec![SeatFailure::not_read(key, message)],
            },
            Column::Read {
                pin,
                norms,
                gaps,
                failures,
            } => {
                let failed: BTreeSet<&str> = failures.iter().map(|f| f.norm.as_str()).collect();
                let mut rows: BTreeMap<String, NormRow> =
                    norms.into_iter().map(|r| (r.norm.clone(), r)).collect();
                let cells = self
                    .role
                    .norms
                    .iter()
                    .map(|norm| {
                        let cell = match (failed.contains(norm.id.as_str()), rows.remove(&norm.id))
                        {
                            (false, Some(row)) => Cell::of(key, row),
                            // A rule that failed on this seat answers for none of its nodes.
                            _ => Cell::withheld(key, "rule"),
                        };
                        (norm.id.clone(), cell)
                    })
                    .collect();
                SeatColumn {
                    seat: SeatRow {
                        seat: key.to_string(),
                        corpus: seat.corpus.clone(),
                        pin: Some(pin),
                        status: "read",
                    },
                    cells,
                    gaps: gaps.into_iter().map(|g| SeatGap::of(key, g)).collect(),
                    failures: failures
                        .into_iter()
                        .map(|f| SeatFailure::of(key, f))
                        .collect(),
                }
            }
        }
    }

    /// The table, from one column per seat in the file's order.
    fn assemble(&self, columns: Vec<SeatColumn>) -> CollateReport {
        let mut seats = Vec::new();
        let mut gaps = Vec::new();
        let mut failures = Vec::new();
        let mut by_norm: BTreeMap<String, Vec<Cell>> = BTreeMap::new();
        for column in columns {
            let mut cells = column.cells;
            for norm in &self.role.norms {
                if let Some(cell) = cells.remove(&norm.id) {
                    by_norm.entry(norm.id.clone()).or_default().push(cell);
                }
            }
            seats.push(column.seat);
            gaps.extend(column.gaps);
            failures.extend(column.failures);
        }
        let norms = self
            .role
            .norms
            .iter()
            .map(|n| CollatedNorm {
                norm: n.id.clone(),
                cells: by_norm.remove(&n.id).unwrap_or_default(),
            })
            .collect();
        let template = &self.collation.decl.template;
        CollateReport {
            collation: self.collation.name.clone(),
            template: TemplateRow {
                corpus: template.corpus.clone(),
                role: self.role.name.clone(),
                pin: self.rules.pin.clone(),
                files: self.role.files(false),
            },
            seats,
            norms,
            gaps,
            failures,
            landed: None,
        }
    }

    /// The table, from columns built elsewhere: one per seat the file lists, in any order,
    /// each with a cell for every norm of the template. Anything else is refused by name, so
    /// a column cannot go missing, be counted twice, or stand for a seat it is not.
    pub(crate) fn collate(&self, columns: Vec<SeatColumn>) -> Result<CollateReport> {
        let file = &self.collation.file;
        let mut by_seat: BTreeMap<String, SeatColumn> = BTreeMap::new();
        for column in columns {
            let seat = column.seat.seat.clone();
            let Some((_, corpus)) = self.seats().find(|(n, _)| *n == seat) else {
                bail!("a column is for the seat `{seat}`, and {file} names no such seat");
            };
            if column.seat.corpus != corpus {
                bail!(
                    "the column for `{seat}` read `{}`, and {file} seats `{corpus}` there",
                    column.seat.corpus
                );
            }
            if let Some(norm) = self
                .role
                .norms
                .iter()
                .find(|n| !column.cells.contains_key(&n.id))
            {
                bail!(
                    "the column for `{seat}` has no cell for `{}`, which the template holds",
                    norm.id
                );
            }
            if let Some(extra) = column
                .cells
                .keys()
                .find(|k| !self.role.norms.iter().any(|n| &n.id == *k))
            {
                bail!("the column for `{seat}` has a cell for `{extra}`, which the template does not hold");
            }
            if by_seat.insert(seat.clone(), column).is_some() {
                bail!("two columns are for the seat `{seat}`");
            }
        }
        let mut ordered = Vec::new();
        for (seat, _) in self.seats() {
            let Some(column) = by_seat.remove(seat) else {
                bail!("the seat `{seat}` has no column, so the table would be missing it");
            };
            ordered.push(column);
        }
        Ok(self.assemble(ordered))
    }
}

/// Read `name`, evaluate its template once per seat, and collate the columns.
pub(super) fn evaluate(root: &Path, name: &str) -> Result<CollateReport> {
    let template = Template::load(root, name)?;
    let columns = template.columns(root, None)?;
    Ok(template.assemble(columns))
}

// ── text ──────────────────────────────────────────────────────────────────────

/// A cell as the table writes it. A `partial` cell's count is never printed without the word
/// beside it, and the terms it could not ask (RFC-0086, open question 6): the count has no
/// denominator, since the combinations that needed an unbound property were not run.
fn cell_text(cell: &Cell) -> String {
    match (cell.withheld, cell.alignment, &cell.counts) {
        (Some(why), _, _) => format!("withheld ({why})"),
        (None, Some("unaligned"), _) => "not asked".to_string(),
        (None, _, Some(counts)) => {
            let mut text = match counts.satisfied {
                Some(satisfied) => {
                    let mut t = format!("{satisfied} of {} satisfied", counts.applies);
                    for (n, word) in [
                        (counts.violated, "violated"),
                        (counts.undetermined, "undetermined"),
                    ] {
                        if let Some(n) = n.filter(|n| *n > 0) {
                            let _ = write!(t, ", {n} {word}");
                        }
                    }
                    t
                }
                None => format!("applies to {}", counts.applies),
            };
            if cell.alignment == Some("partial") {
                let _ = write!(text, ", partial (unasked: {})", cell.unasked.join(", "));
            }
            if cell.declined.is_some() {
                text.push_str(", measure declined");
            }
            text
        }
        (None, _, None) => String::new(),
    }
}

/// The table of §6, then the gaps and the failures by seat.
pub(super) fn print(report: &CollateReport) {
    let t = &report.template;
    println!(
        "{}: template `{}` role `{}` ({})",
        report.collation, t.corpus, t.role, t.pin
    );
    for seat in &report.seats {
        let named = match seat.seat == seat.corpus {
            true => format!("`{}`", seat.corpus),
            false => format!("`{}` (`{}`)", seat.seat, seat.corpus),
        };
        let pin = seat
            .pin
            .as_deref()
            .map(|p| format!(" ({p})"))
            .unwrap_or_default();
        println!("  seat {named}{pin}  {}", seat.status);
    }

    let header: Vec<String> = std::iter::once("norm".to_string())
        .chain(report.seats.iter().map(|s| s.seat.clone()))
        .collect();
    let rows: Vec<Vec<String>> = report
        .norms
        .iter()
        .map(|n| {
            std::iter::once(n.norm.clone())
                .chain(n.cells.iter().map(cell_text))
                .collect()
        })
        .collect();
    let widths: Vec<usize> = (0..header.len())
        .map(|i| {
            std::iter::once(&header)
                .chain(&rows)
                .map(|r| r.get(i).map_or(0, |c| c.chars().count()))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |row: &[String]| {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        println!("  {}", cells.join("  ").trim_end());
    };
    println!();
    line(&header);
    for row in &rows {
        line(row);
    }

    for seat in &report.seats {
        let gaps: Vec<&SeatGap> = report.gaps.iter().filter(|g| g.seat == seat.seat).collect();
        let failures: Vec<&SeatFailure> = report
            .failures
            .iter()
            .filter(|f| f.seat == seat.seat)
            .collect();
        if gaps.is_empty() && failures.is_empty() {
            continue;
        }
        println!();
        println!("  {}:", seat.seat);
        for gap in gaps {
            let mut line = format!("    {}", gap.kind);
            if let Some(term) = gap.text_term.as_ref().or(gap.term.as_ref()) {
                let _ = write!(line, "  {term}");
            }
            if let Some(sc) = &gap.subject_class {
                let _ = write!(line, "  on {sc}");
            }
            if !gap.nodes.is_empty() {
                let _ = write!(line, "  at {}", gap.nodes.join(", "));
            }
            if !gap.norms.is_empty() {
                let _ = write!(line, "  ({})", gap.norms.join(", "));
            }
            println!("{line}");
        }
        for f in failures {
            match (&f.norm, &f.query) {
                (Some(norm), Some(query)) => println!(
                    "    failed: {norm}: `{query}` refused ({}): {}",
                    f.code, f.message
                ),
                _ => println!("    failed ({}): {}", f.code, f.message),
            }
        }
    }
}
