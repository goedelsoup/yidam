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

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::{
    binding_file, binding_path, check_layer, evaluate_checked, locked_seat, maps,
    require_installed, require_pinned_layer, role_in, shape, Failure, FileRow, Gap, LayerDecl,
    NormRow, Opened, ParameterRow, QuantityRow, Role, Shape, SummaryRow, VerdictRow,
};

// ── the file ──────────────────────────────────────────────────────────────────

/// `.yidam/intersections/<name>.toml`, written as a collation.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CollationFile {
    template: TemplateDecl,
    #[serde(default)]
    seats: Vec<SeatDecl>,
}

/// The role every seat is read against, and the corpus that carries it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateDecl {
    /// `.` for the host, or a dependency's name.
    corpus: String,
    role: String,
}

/// One seat: a corpus that fills the role, and its maps. The three maps are a layer's, read
/// the way [`LayerDecl`] reads them, since `flatten` and `deny_unknown_fields` do not mix.
#[derive(Debug, Deserialize)]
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
struct Collation {
    name: String,
    file: String,
    decl: CollationFile,
}

impl Collation {
    fn read(root: &Path, name: &str) -> Result<Self> {
        let file = binding_file(name);
        let text = match std::fs::read_to_string(binding_path(root, name)) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let known = super::collation_names(root)?;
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
        Self::parse(name, &text)
    }

    fn parse(name: &str, text: &str) -> Result<Self> {
        let file = binding_file(name);
        if shape(&file, text)? == Some(Shape::Binding) {
            bail!(
                "{file} is a binding, `[subject]` and `[[layers]]`, and not a collation; read it \
                 with `yidam intersect run {name}`"
            );
        }
        let decl: CollationFile =
            toml::from_str(text).with_context(|| format!("{file} does not load"))?;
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
            decl,
        })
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
#[derive(Debug, Serialize)]
pub struct SeatRow {
    pub seat: String,
    pub corpus: String,
    /// The seat's own pin, with RFC-0079's three spellings. Absent where its corpus could not
    /// be opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// `read` or `failed`.
    pub status: &'static str,
}

/// The counts an evaluated cell holds, beside the names they count.
#[derive(Debug, Serialize)]
pub struct Counts {
    pub applies: usize,
    /// Where the norm has a `judges` module that obeyed the law.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub satisfied: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub violated: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undetermined: Option<usize>,
}

/// What one norm says of one seat: `intersect run`'s norm row with `seat` in place of `layer`
/// and `counts` added, or a cell withheld (RFC-0086 §6, §8).
#[derive(Debug, Serialize)]
pub struct Cell {
    pub seat: String,
    /// `seat` where the seat could not be read, `rule` where the norm could not be evaluated
    /// for it. A failure names it. Absent on a cell that was evaluated or not asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub withheld: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alignment: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unasked: Vec<String>,
    /// Absent on an `unaligned` cell: a norm not asked is never a zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counts: Option<Counts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applies_to: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<ParameterRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdicts: Option<Vec<VerdictRow>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantities: Option<Vec<QuantityRow>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub summary: Vec<SummaryRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declined: Option<String>,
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
#[derive(Debug, Serialize)]
pub struct SeatGap {
    pub seat: String,
    pub kind: &'static str,
    pub term: Option<String>,
    pub subject_class: Option<String>,
    pub norms: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
}

impl SeatGap {
    fn of(seat: &str, gap: Gap) -> Self {
        Self {
            seat: seat.to_string(),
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
#[derive(Debug, Serialize)]
pub struct SeatFailure {
    pub seat: String,
    /// The norm whose cell is withheld. Absent where the whole seat was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub norm: Option<String>,
    /// As `intersect run`'s failure: the `selects` refused, or the rule file's path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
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
}

// ── evaluation ────────────────────────────────────────────────────────────────

/// What one seat yields: its own evaluation's rows, or why it could not be read.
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

/// Read `name`, evaluate its template once per seat, and collate the columns.
pub(super) fn evaluate(root: &Path, name: &str) -> Result<CollateReport> {
    let collation = Collation::read(root, name)?;
    let file = &collation.file;
    let template = &collation.decl.template;

    // The template stops the run if it does not load: no seat is read through it.
    let rules = match template.corpus.as_str() {
        "." => Opened::host(root),
        dep => {
            let locked = require_pinned_layer(root, dep, &template.role)?;
            Opened::dependency(root, dep, locked.as_ref())?
        }
    };
    let role: Role = role_in(file, &rules, &template.role)?;

    // Each corpus is opened once, however many seats read it, and a corpus that does not
    // open fails every seat that names it and no other.
    let mut opened: BTreeMap<&str, std::result::Result<Opened, String>> = BTreeMap::new();
    for seat in &collation.decl.seats {
        opened
            .entry(seat.corpus.as_str())
            .or_insert_with(|| open_seat(root, &seat.corpus).map_err(|e| format!("{e:#}")));
    }

    let columns: Vec<Column> = collation
        .decl
        .seats
        .iter()
        .map(|seat| match &opened[seat.corpus.as_str()] {
            Err(message) => Column::NotRead {
                pin: None,
                message: message.clone(),
            },
            Ok(subject) => match check_layer(seat.layer(template), &role, subject, file) {
                Err(e) => Column::NotRead {
                    pin: Some(subject.pin.clone()),
                    message: format!("{e:#}"),
                },
                Ok(layer) => {
                    let outcome = evaluate_checked(&role, &layer, subject, &rules);
                    Column::Read {
                        pin: subject.pin.clone(),
                        norms: outcome.norms,
                        gaps: outcome.gaps,
                        failures: outcome.failures,
                    }
                }
            },
        })
        .collect();

    let mut seats = Vec::new();
    let mut gaps = Vec::new();
    let mut failures = Vec::new();
    let mut by_norm: BTreeMap<String, Vec<Cell>> = BTreeMap::new();
    for (seat, column) in collation.decl.seats.iter().zip(columns) {
        let key = seat.name();
        match column {
            Column::NotRead { pin, message } => {
                seats.push(SeatRow {
                    seat: key.to_string(),
                    corpus: seat.corpus.clone(),
                    pin,
                    status: "failed",
                });
                for norm in &role.norms {
                    by_norm
                        .entry(norm.id.clone())
                        .or_default()
                        .push(Cell::withheld(key, "seat"));
                }
                failures.push(SeatFailure::not_read(key, message));
            }
            Column::Read {
                pin,
                norms,
                gaps: seat_gaps,
                failures: seat_failures,
            } => {
                seats.push(SeatRow {
                    seat: key.to_string(),
                    corpus: seat.corpus.clone(),
                    pin: Some(pin),
                    status: "read",
                });
                let failed: BTreeSet<&str> =
                    seat_failures.iter().map(|f| f.norm.as_str()).collect();
                let mut rows: BTreeMap<String, NormRow> =
                    norms.into_iter().map(|r| (r.norm.clone(), r)).collect();
                for norm in &role.norms {
                    let cell = match (failed.contains(norm.id.as_str()), rows.remove(&norm.id)) {
                        (false, Some(row)) => Cell::of(key, row),
                        // A rule that failed on this seat answers for none of its nodes.
                        _ => Cell::withheld(key, "rule"),
                    };
                    by_norm.entry(norm.id.clone()).or_default().push(cell);
                }
                gaps.extend(seat_gaps.into_iter().map(|g| SeatGap::of(key, g)));
                failures.extend(seat_failures.into_iter().map(|f| SeatFailure::of(key, f)));
            }
        }
    }
    let norms = role
        .norms
        .iter()
        .map(|n| CollatedNorm {
            norm: n.id.clone(),
            cells: by_norm.remove(&n.id).unwrap_or_default(),
        })
        .collect();

    Ok(CollateReport {
        collation: collation.name,
        template: TemplateRow {
            corpus: template.corpus.clone(),
            role: role.name.clone(),
            pin: rules.pin.clone(),
            files: role.files(false),
        },
        seats,
        norms,
        gaps,
        failures,
    })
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
            if let Some(term) = &gap.term {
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
