//! `yidam catalog profile <entry>` — read a dataset's table whole and print a draft of its
//! declaration (RFC-0073, #1908).
//!
//! RFC-0059 lets a `dataset` entry declare its table's `columns:` and `key:`, and nothing drafted
//! one. This reads the tracked TSV or CSV the entry's `file` location names, every row of it, and
//! prints a YAML fragment a person checks and pastes into the entry. It writes nothing, and it is
//! not `propose`: whether a column's thirteen values are a closed set or this year's values is a
//! person's call, not a reading of the data.
//!
//! **One reader.** The file is read by [`table::read`]. A cell's type is judged by the
//! [`table::cell_departure`] `shape` uses, a `ref` cell by the resolution `table-ref-unresolved`
//! makes, and a key cell is compared as [`table::cell_text`] reads it. So a type or a key drafted
//! here is one `lint` reads the same way.
//!
//! **Never a draft `lint` rejects.** Before anything is printed, the fragment is read back
//! through the catalog frontmatter path into [`table::declaration`], and the rows are held to
//! that declaration by [`table::shape`] and its `ref` cells resolved. Any departure is a refusal.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::cmd::lint::tables::{held, resolves, tracked};
use crate::corpus::{parse_source, Corpus, Source};
use crate::table::{self, Column, Declaration, Format, Rows};

/// A `key:` is drafted only on a table of at least this many rows.
const KEY_MIN_ROWS: usize = 10;
/// A `values:` list is drafted for a column of at most this many distinct values.
const VALUES_MAX: usize = 10;
/// The pair search is skipped on a table wider than this.
const PAIR_MAX_COLUMNS: usize = 40;
/// How many values a near-miss note names, and how many pairs a key comment lists.
const NAMED: usize = 3;
/// How many departures a failed self-check prints.
const SHOWN: usize = 10;

/// `yidam catalog profile`'s arguments.
#[derive(clap::Args, Debug)]
pub struct CatalogProfileArgs {
    /// The `dataset` entry: its stem, as a node links to it, or its repository-relative path.
    entry: String,
}

impl CatalogProfileArgs {
    /// Run `yidam catalog profile` as these arguments ask.
    pub fn run(self) -> Result<()> {
        let root = crate::paths::working_corpus()?;
        print!("{}", profile(&root, &self.entry)?.text);
        Ok(())
    }
}

/// What `catalog-profile` prints, and the parts of it a test holds.
#[derive(Debug)]
pub(crate) struct Draft {
    /// Everything printed: the header comments, then the fragment.
    pub(crate) text: String,
    /// The `key:` and `columns:` lines a person pastes into the entry. Read by the tests, which
    /// hold the printed fragment to the declaration it parsed back into.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fragment: String,
    /// The fragment as the frontmatter path read it back.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) declaration: Declaration,
}

/// The entry the repository at `root` names `entry`, profiled.
pub(crate) fn profile(root: &Path, entry: &str) -> Result<Draft> {
    let corpus = Corpus::open(root);
    let source = resolve(corpus.sources(), entry)?;
    if let Some(why) = &source.malformed {
        bail!("`{}`'s frontmatter does not parse: {why}", source.rel);
    }
    if source.r#type.as_deref() != Some("dataset") {
        bail!(
            "`{}` is `type: {}`, and RFC-0059 reads `columns:` only on a `dataset` entry",
            source.rel,
            source.r#type.as_deref().unwrap_or("(none)")
        );
    }
    let (file, format) = table_file(root, source)?;
    let bytes = std::fs::read(root.join(&file)).with_context(|| format!("reading `{file}`"))?;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        bail!("`{file}` is not UTF-8, and a table is read as UTF-8 text");
    };
    let rows = table::read(text, format)
        .map_err(|e| anyhow::anyhow!("`{file}` is not readable as {}: {e}", format.name()))?;
    // The corpus is loaded only if a column could be a `ref`: a table of numbers and dates
    // never reads a node.
    let index = OnceCell::new();
    let nodes = || index.get_or_init(|| Index::of(held(corpus.nodes())));
    let meta = Meta {
        rel: &source.rel,
        file: &file,
        declares: source.columns.is_some(),
    };
    draft(&meta, &rows, &nodes)
}

/// The entry `want` names among `sources`: by stem, or by its repository-relative path.
fn resolve<'s>(sources: &'s [Source], want: &str) -> Result<&'s Source> {
    let want = want.trim();
    let want = want.strip_prefix("./").unwrap_or(want);
    let hits: Vec<&Source> = if want.contains('/') {
        sources.iter().filter(|s| s.rel == want).collect()
    } else {
        let stem = want.strip_suffix(".md").unwrap_or(want);
        sources.iter().filter(|s| stem_of(&s.rel) == stem).collect()
    };
    match hits.as_slice() {
        [one] => Ok(one),
        [] => bail!(
            "no catalog entry named `{want}`. Name one by its stem or its path under \
             `.yidam/catalog/`; `yidam catalog audit` lists what this corpus holds."
        ),
        many => bail!(
            "{} catalog entries have the stem `{want}`: {}. Name one by its path.",
            many.len(),
            many.iter()
                .map(|s| format!("`{}`", s.rel))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn stem_of(rel: &str) -> &str {
    let base = rel.rsplit('/').next().unwrap_or(rel);
    base.strip_suffix(".md").unwrap_or(base)
}

/// The one tracked TSV or CSV the entry's `file` location names, or why there is none.
fn table_file(root: &Path, source: &Source) -> Result<(String, Format)> {
    let rule = "RFC-0059 declares only a tracked `.tsv` or `.csv` named by one `file` location";
    let files: Vec<&str> = source
        .locations
        .iter()
        .filter(|l| l.kind.as_deref() == Some("file"))
        .filter_map(|l| l.value.as_deref())
        .collect();
    let one = match files.as_slice() {
        [one] => *one,
        [] if !source.artifacts.is_empty() => bail!(
            "`{}` has no `file` location: its bytes are held in a vault, and {rule}",
            source.rel
        ),
        [] => bail!("`{}` has no `file` location, and {rule}", source.rel),
        many => bail!(
            "`{}` has {} `file` locations, and {rule}",
            source.rel,
            many.len()
        ),
    };
    let Some(file) = table::canonical(one) else {
        bail!(
            "`{}` is not a path inside the repository, and {rule}",
            one.trim()
        );
    };
    let Some(format) = Format::of(&file) else {
        bail!("`{file}` is not a `.tsv` or a `.csv`, and {rule}");
    };
    if !root.join(&file).is_file() {
        bail!("`{file}` does not exist, and {rule}");
    }
    if tracked(root).is_some_and(|t| !t.contains(&file)) {
        bail!("`{file}` is not tracked by git, and {rule}");
    }
    Ok((file, format))
}

/// The corpus's nodes, as a `ref` cell resolves against them and by bare name.
pub(crate) struct Index {
    /// Every node id, as `table-ref-unresolved` holds them: [`held`].
    held: HashSet<String>,
    /// Each `<name>` of a `<class>/<name>` id, and the classes that hold a node of that name.
    bare: HashMap<String, Vec<String>>,
}

impl Index {
    /// The index over `held`, the ids [`held`] reads off the corpus loader's nodes. Only a
    /// two-segment id is a bare name's target, because only `<class>/<name>` is a `ref` cell.
    pub(crate) fn of(held: HashSet<String>) -> Self {
        let mut bare: HashMap<String, Vec<String>> = HashMap::new();
        for id in &held {
            if let Some((class, name)) = id.split_once('/') {
                if !name.contains('/') {
                    bare.entry(name.to_string())
                        .or_default()
                        .push(class.to_string());
                }
            }
        }
        for classes in bare.values_mut() {
            classes.sort();
        }
        Self { held, bare }
    }

    /// Whether `cell` names a node, as `table-ref-unresolved` reads it.
    fn resolves(&self, cell: &str) -> bool {
        resolves(&self.held, cell)
    }

    /// The classes holding a node whose bare name is `cell`.
    fn classes(&self, cell: &str) -> &[String] {
        self.bare.get(cell).map_or(&[], Vec::as_slice)
    }
}

/// What the draft says about where it came from.
struct Meta<'a> {
    /// The entry's repository-relative path.
    rel: &'a str,
    /// The table file, repository-relative.
    file: &'a str,
    /// Whether the entry already declares `columns:`.
    declares: bool,
}

/// One column, counted over every row.
struct Profile<'a> {
    name: String,
    rows: usize,
    empty: usize,
    /// Each distinct non-empty value, as [`table::cell_text`] reads it, and how many cells hold it.
    counts: HashMap<&'a str, usize>,
    /// Non-empty cells that read as a number, as a date, and as another form of date.
    numbers: usize,
    dates: usize,
    other_dates: usize,
    /// Non-empty cells that name a corpus node. Counted only on a column that is neither a
    /// number nor a date, because only there can it decide the type.
    refs: usize,
    /// Non-empty cells that are a node's bare name, and those naming a node of one class only.
    /// Counted where `refs` is, and only ever a note: a ref cell is written `<class>/<name>`.
    bare: usize,
    bare_unique: usize,
    /// The most held value that is one node's bare name, and the `ref` that writes it.
    bare_example: Option<(&'a str, String)>,
}

fn probe(ty: &str) -> Column {
    Column {
        name: String::new(),
        r#type: ty.to_string(),
        required: false,
        unit: None,
        values: None,
    }
}

impl<'a> Profile<'a> {
    fn of<'i>(rows: &'a Rows, i: usize, nodes: &dyn Fn() -> &'i Index) -> Self {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut empty = 0;
        for row in &rows.rows {
            let v = row.cells.get(i).map_or("", |c| table::cell_text(c));
            if v.is_empty() {
                empty += 1;
            } else {
                *counts.entry(v).or_default() += 1;
            }
        }
        let (number, date) = (probe("number"), probe("date"));
        let tally = |test: &dyn Fn(&str) -> bool| -> usize {
            counts.iter().filter(|(v, _)| test(v)).map(|(_, n)| n).sum()
        };
        let numbers = tally(&|v| table::cell_departure(&number, v).is_none());
        let dates = tally(&|v| table::cell_departure(&date, v).is_none());
        let other_dates = tally(&other_date);
        let nonempty = rows.rows.len() - empty;
        let (mut refs, mut bare, mut bare_unique, mut bare_example) = (0, 0, 0, None);
        if nonempty > 0 && numbers < nonempty && dates < nonempty {
            let index = nodes();
            refs = tally(&|v| index.resolves(v));
            bare = tally(&|v| !index.classes(v).is_empty());
            bare_unique = tally(&|v| index.classes(v).len() == 1);
            bare_example = counts
                .iter()
                .filter_map(|(v, n)| match index.classes(v) {
                    [class] => Some((*v, *n, format!("{class}/{v}"))),
                    _ => None,
                })
                .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
                .map(|(v, _, r)| (v, r));
        }
        Self {
            name: rows
                .header
                .get(i)
                .map_or("", |h| table::cell_text(h))
                .to_string(),
            rows: rows.rows.len(),
            empty,
            counts,
            numbers,
            dates,
            other_dates,
            refs,
            bare,
            bare_unique,
            bare_example,
        }
    }

    fn nonempty(&self) -> usize {
        self.rows - self.empty
    }

    /// Number, then date, then ref, then string. A number wins over a date, so a year is a
    /// number with a note.
    fn ty(&self) -> &'static str {
        let n = self.nonempty();
        if n == 0 {
            "string"
        } else if self.numbers == n {
            "number"
        } else if self.dates == n {
            "date"
        } else if self.refs == n {
            "ref"
        } else {
            "string"
        }
    }

    fn required(&self) -> bool {
        self.rows > 0 && self.empty == 0
    }

    /// The closed set, sorted, on a string column of few values each held more than once on
    /// average.
    fn values(&self) -> Option<Vec<String>> {
        let distinct = self.counts.len();
        if self.ty() != "string"
            || distinct == 0
            || distinct > VALUES_MAX
            || self.rows < 2 * distinct
        {
            return None;
        }
        let mut vs: Vec<String> = self.counts.keys().map(|v| v.to_string()).collect();
        vs.sort();
        Some(vs)
    }

    fn column(&self) -> Column {
        Column {
            name: self.name.clone(),
            r#type: self.ty().to_string(),
            required: self.required(),
            unit: None,
            values: self.values(),
        }
    }

    /// The values that are not numbers, most held first, and how many cells hold them.
    fn not_numbers(&self) -> (usize, Vec<&'a str>) {
        let number = probe("number");
        let mut off: Vec<(&str, usize)> = self
            .counts
            .iter()
            .filter(|(v, _)| table::cell_departure(&number, v).is_some())
            .map(|(v, n)| (*v, *n))
            .collect();
        off.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let cells = off.iter().map(|(_, n)| n).sum();
        (cells, off.into_iter().map(|(v, _)| v).take(NAMED).collect())
    }

    /// The most held value in another form of date, for the note to show.
    fn other_date_example(&self) -> Option<&'a str> {
        self.counts
            .iter()
            .filter(|(v, _)| other_date(v))
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|(v, _)| *v)
    }

    /// One near-miss note, where one applies.
    fn note(&self) -> Option<String> {
        let n = self.nonempty();
        if self.rows == 0 {
            return None;
        }
        if n == 0 {
            return Some("every cell empty".to_string());
        }
        match self.ty() {
            "number" if self.dates == n => {
                return Some("every non-empty cell also reads as a date".to_string())
            }
            "string" => {}
            _ => return None,
        }
        if self.numbers > 0 && 2 * self.numbers > n {
            let (cells, named) = self.not_numbers();
            return Some(format!(
                "numeric but for {} cells: {}",
                thousands(cells),
                named
                    .iter()
                    .map(|v| format!("`{}`", comment_text(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if 3 * self.other_dates >= 2 * n {
            let e = self.other_date_example().unwrap_or_default();
            return Some(format!(
                "{} of {} non-empty cells read as dates in a form a date cell does not take, \
                 such as `{}`",
                thousands(self.other_dates),
                thousands(n),
                comment_text(e)
            ));
        }
        if self.refs > 0 {
            return Some(format!(
                "{} of {} non-empty cells name a corpus node",
                thousands(self.refs),
                thousands(n)
            ));
        }
        if let (true, Some((v, r))) = (self.bare_unique == n, &self.bare_example) {
            return Some(format!(
                "every non-empty cell names one node by its bare name, and a ref cell is \
                 written `<class>/<name>`, as `{}` is `{}`",
                comment_text(v),
                comment_text(r)
            ));
        }
        if self.bare > 0 {
            return Some(format!(
                "{} of {} non-empty cells name a node by bare name",
                thousands(self.bare),
                thousands(n)
            ));
        }
        None
    }

    fn evidence(&self) -> String {
        let mut e = format!(
            "{} rows, {} distinct, {} empty",
            thousands(self.rows),
            thousands(self.counts.len()),
            thousands(self.empty)
        );
        if let Some(note) = self.note() {
            let _ = write!(e, "; {note}");
        }
        e
    }
}

/// Whether `v` is a date in a form a date cell does not take: `M/D/YYYY` and its kin,
/// `YYYY/MM/DD`, or an ISO date followed by a time.
fn other_date(v: &str) -> bool {
    let digits =
        |p: &str, lens: &[usize]| lens.contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit());
    let parts: Vec<&str> = v.split('/').collect();
    if let [a, b, c] = parts.as_slice() {
        return (digits(a, &[1, 2]) && digits(b, &[1, 2]) && digits(c, &[2, 4]))
            || (digits(a, &[4]) && digits(b, &[1, 2]) && digits(c, &[1, 2]));
    }
    match (v.get(..10), v.get(10..11), v.get(11..12)) {
        (Some(day), Some("T" | " "), Some(h)) => {
            day.len() == 10
                && crate::corpus::value::iso_date_parts(day).is_some_and(|p| p.len() == 3)
                && h.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

/// The drafted key, or the comment saying why there is none.
struct Key {
    names: Vec<String>,
    comment: String,
}

fn key(profiles: &[Profile], rows: &Rows) -> Key {
    let r = rows.rows.len();
    let none = |comment: String| Key {
        names: Vec::new(),
        comment,
    };
    if r < KEY_MIN_ROWS {
        return none(format!(
            "no key drafted: {} rows, and a key is drafted on a table of {KEY_MIN_ROWS} rows or \
             more",
            thousands(r)
        ));
    }
    let unique: Vec<&Profile> = profiles
        .iter()
        .filter(|p| p.empty == 0 && p.counts.len() == r)
        .collect();
    match unique.as_slice() {
        [one] => {
            return Key {
                names: vec![one.name.clone()],
                comment: format!("the one column unique over all {} rows", thousands(r)),
            }
        }
        [] => {}
        many => {
            return none(format!(
                "{} columns are unique over all {} rows: {} — declare one",
                many.len(),
                thousands(r),
                many.iter()
                    .map(|p| comment_text(&p.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
    }
    if profiles.len() > PAIR_MAX_COLUMNS {
        return none(format!(
            "no column is unique over all {} rows, and pairs are not searched on a table wider \
             than {PAIR_MAX_COLUMNS} columns",
            thousands(r)
        ));
    }
    let full: Vec<usize> = (0..profiles.len())
        .filter(|&i| profiles[i].empty == 0)
        .collect();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (n, &a) in full.iter().enumerate() {
        for &b in &full[n + 1..] {
            if pair_unique(rows, a, b) {
                pairs.push((a, b));
            }
        }
    }
    let pair = |&(a, b): &(usize, usize)| {
        format!(
            "[{}, {}]",
            comment_text(&profiles[a].name),
            comment_text(&profiles[b].name)
        )
    };
    match pairs.as_slice() {
        [(a, b)] => Key {
            names: vec![profiles[*a].name.clone(), profiles[*b].name.clone()],
            comment: format!("the one column pair unique over all {} rows", thousands(r)),
        },
        [] => none(format!(
            "no column or column pair is unique over all {} rows",
            thousands(r)
        )),
        many => none(format!(
            "{} column pairs are unique over all {} rows, among them {} — declare one",
            many.len(),
            thousands(r),
            many.iter()
                .take(NAMED)
                .map(pair)
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

/// Whether no two rows hold the same cells in columns `a` and `b`, compared as `shape` compares
/// a key.
fn pair_unique(rows: &Rows, a: usize, b: usize) -> bool {
    let mut seen: HashSet<(&str, &str)> = HashSet::with_capacity(rows.rows.len());
    rows.rows.iter().all(|row| {
        let cell = |i: usize| row.cells.get(i).map_or("", |c| table::cell_text(c));
        seen.insert((cell(a), cell(b)))
    })
}

/// Profile `rows`, render the draft, and hold it to the rows before it is returned.
fn draft<'i>(meta: &Meta, rows: &Rows, nodes: &dyn Fn() -> &'i Index) -> Result<Draft> {
    let profiles: Vec<Profile> = (0..rows.header.len())
        .map(|i| Profile::of(rows, i, nodes))
        .collect();
    let key = key(&profiles, rows);

    let mut lines: Vec<(String, Option<String>)> = Vec::new();
    match key.names.as_slice() {
        [] => lines.push((format!("# {}", comment_text(&key.comment)), None)),
        [one] => lines.push((format!("key: {}", scalar(one)), Some(key.comment.clone()))),
        many => lines.push((
            format!(
                "key: [{}]",
                many.iter()
                    .map(|k| scalar(k))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Some(key.comment.clone()),
        )),
    }
    lines.push(("columns:".to_string(), None));
    for p in &profiles {
        lines.push((column_line(&p.column()), Some(p.evidence())));
    }
    let width = lines
        .iter()
        .filter(|(_, c)| c.is_some())
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0);
    let mut fragment = String::new();
    for (line, comment) in &lines {
        match comment {
            Some(c) => {
                let pad = width - line.chars().count();
                let _ = writeln!(
                    fragment,
                    "{line}{:pad$}   # {}",
                    "",
                    comment_text(c),
                    pad = pad
                );
            }
            None => {
                let _ = writeln!(fragment, "{line}");
            }
        }
    }

    let declaration = self_check(meta, rows, &fragment, nodes)?;

    let mut text = format!(
        "# yidam catalog profile {} — {}\n# {} rows read, whole file. A draft: check each line, \
         then paste it into the entry.\n",
        comment_text(stem_of(meta.rel)),
        comment_text(meta.file),
        thousands(rows.rows.len())
    );
    if rows.header_line > 1 {
        let above = rows.header_line - 1;
        let _ = writeln!(
            text,
            "# The header is line {}. The {} above it {} a `#` prelude, which every reader skips.",
            rows.header_line,
            if above == 1 {
                "line".to_string()
            } else {
                format!("{above} lines")
            },
            if above == 1 { "is" } else { "are" }
        );
    }
    if meta.declares {
        text.push_str(
            "# The entry already declares `columns:`. `lint` holds the file to that \
             declaration, not to this draft.\n",
        );
    }
    text.push_str(&fragment);
    Ok(Draft {
        text,
        fragment,
        declaration,
    })
}

/// The fragment read back through the frontmatter path, and `rows` held to it. `Err` when the
/// declaration is refused or a row departs from it: a draft `lint` would reject is not printed.
fn self_check<'i>(
    meta: &Meta,
    rows: &Rows,
    fragment: &str,
    nodes: &dyn Fn() -> &'i Index,
) -> Result<Declaration> {
    let entry = format!(
        "---\ntype: dataset\nlocation:\n  - kind: file\n    value: {}\n{fragment}---\n",
        scalar(meta.file)
    );
    let source = parse_source(meta.rel.to_string(), PathBuf::from(meta.rel), entry);
    let refused = |why: Vec<String>| -> anyhow::Error {
        anyhow::anyhow!(
            "the draft for `{}` is one `lint` would reject, so it is not printed:\n{}",
            meta.file,
            why.iter()
                .take(SHOWN)
                .map(|w| format!("  {w}"))
                .collect::<Vec<_>>()
                .join("\n")
                + &match why.len().saturating_sub(SHOWN) {
                    0 => String::new(),
                    more => format!("\n  and {more} more"),
                }
        )
    };
    if let Some(why) = source.malformed {
        return Err(refused(vec![why]));
    }
    let declaration = match table::declaration(&source) {
        Some(Ok(d)) => d,
        Some(Err(why)) => return Err(refused(why)),
        None => return Err(refused(vec!["declares no table".to_string()])),
    };
    let mut why: Vec<String> = table::shape(&declaration, rows)
        .iter()
        .map(ToString::to_string)
        .collect();
    for (line, column, cell) in table::refs(&declaration, rows) {
        if !nodes().resolves(cell) {
            why.push(format!(
                "line {line}, column `{column}`: `{cell}` names no node in this corpus"
            ));
        }
    }
    if !why.is_empty() {
        return Err(refused(why));
    }
    Ok(declaration)
}

/// One column as a flow mapping on one line.
fn column_line(c: &Column) -> String {
    let mut s = format!("  - {{ name: {}, type: {}", scalar(&c.name), c.r#type);
    if c.required {
        s.push_str(", required: true");
    }
    if let Some(vs) = &c.values {
        let _ = write!(
            s,
            ", values: [{}]",
            vs.iter().map(|v| scalar(v)).collect::<Vec<_>>().join(", ")
        );
    }
    s.push_str(" }");
    s
}

/// `s` as a YAML scalar that reads back as the string `s` inside a flow collection: plain where
/// that is unambiguous, double-quoted otherwise.
fn scalar(s: &str) -> String {
    let plain = s
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
        && !s.ends_with(' ')
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ' '))
        && matches!(
            yidam_core::yaml::from_str::<yidam_core::yaml::Value>(&format!("[{s}]")),
            Ok(yidam_core::yaml::Value::Sequence(v)) if v.len() == 1 && v[0].as_str() == Some(s)
        );
    if plain {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `s` safe to sit in a YAML comment: one line, its control characters escaped.
fn comment_text(s: &str) -> String {
    s.chars()
        .flat_map(|c| -> Box<dyn Iterator<Item = char>> {
            if c.is_control() {
                Box::new(c.escape_default())
            } else {
                Box::new(std::iter::once(c))
            }
        })
        .collect()
}

/// `n` with a comma between each group of three digits.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const META: Meta<'static> = Meta {
        rel: ".yidam/catalog/t.md",
        file: "data/t.tsv",
        declares: false,
    };

    /// Nodes as the corpus loader would hold them. `lima` is the bare name of one node, and
    /// `ann` of two, in two classes.
    fn index() -> Index {
        Index::of(
            [
                "committee/alpha",
                "committee/beta",
                "person/ann",
                "place/lima",
                "place/ann",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
        )
    }

    fn run(text: &str, format: Format) -> Result<Draft> {
        let rows = table::read(text, format).unwrap();
        let ix = index();
        draft(&META, &rows, &|| &ix)
    }

    fn tsv(text: &str) -> Draft {
        run(text, Format::Tsv).unwrap()
    }

    /// A TSV of `header` and `n` rows, each made by `row(i)`.
    fn table_of(header: &str, n: usize, row: impl Fn(usize) -> String) -> String {
        let mut t = format!("{header}\n");
        for i in 0..n {
            t.push_str(&row(i));
            t.push('\n');
        }
        t
    }

    fn col<'d>(d: &'d Draft, name: &str) -> &'d Column {
        d.declaration
            .columns
            .iter()
            .find(|c| c.name == name)
            .unwrap()
    }

    fn line_of<'d>(d: &'d Draft, name: &str) -> &'d str {
        let want = format!("name: {name},");
        d.fragment.lines().find(|l| l.contains(&want)).unwrap()
    }

    #[test]
    fn types_are_number_then_date_then_ref_then_string() {
        let d = tsv("n\tyear\td\tr\ts\n\
                     1.5\t2024\t2024-03\tcommittee/alpha\tx\n\
                     -2\t2025\t2024\tperson/ann\t3\n\
                     \t\t2024-03-01\t\t\n");
        let ty = |n: &str| col(&d, n).r#type.as_str();
        assert_eq!(ty("n"), "number");
        assert_eq!(ty("year"), "number", "a number wins over a date");
        assert_eq!(ty("d"), "date");
        assert_eq!(ty("r"), "ref");
        assert_eq!(ty("s"), "string");
        assert!(line_of(&d, "year").contains("every non-empty cell also reads as a date"));
    }

    #[test]
    fn a_partial_ref_stays_a_string_with_a_note() {
        let d = tsv("who\ncommittee/alpha\ncommittee/nobody\nperson/ann\n");
        assert_eq!(col(&d, "who").r#type, "string");
        assert!(
            line_of(&d, "who").contains("2 of 3 non-empty cells name a corpus node"),
            "{}",
            d.fragment
        );
    }

    #[test]
    fn a_column_of_bare_node_names_stays_a_string_with_the_ref_spelled() {
        let d = tsv("place\nlima\nlima\n");
        assert_eq!(col(&d, "place").r#type, "string");
        assert!(
            line_of(&d, "place").contains(
                "every non-empty cell names one node by its bare name, and a ref cell is \
                 written `<class>/<name>`, as `lima` is `place/lima`"
            ),
            "{}",
            d.fragment
        );
    }

    #[test]
    fn bare_names_some_cells_or_of_several_classes_are_counted() {
        // `ann` is a person and a place: no one ref writes it.
        let d = tsv("who\nann\nlima\nlima\n");
        assert!(
            line_of(&d, "who").contains("3 of 3 non-empty cells name a node by bare name"),
            "{}",
            d.fragment
        );
        // Only some cells are a node's name.
        let d = tsv("who\nlima\nnowhere\nlima\n");
        assert_eq!(col(&d, "who").r#type, "string");
        assert!(
            line_of(&d, "who").contains("2 of 3 non-empty cells name a node by bare name"),
            "{}",
            d.fragment
        );
    }

    #[test]
    fn required_only_where_no_cell_is_empty() {
        let d = tsv("a\tb\n1\t\n2\tx\n");
        assert!(col(&d, "a").required);
        assert!(!col(&d, "b").required);
        assert!(!line_of(&d, "b").contains("required"));
        let empty = tsv("a\tb\n");
        assert!(
            !col(&empty, "a").required,
            "no rows is not a required column"
        );
    }

    #[test]
    fn values_at_ten_distinct_and_at_twice_the_rows() {
        // Ten distinct values over twenty rows: drafted.
        let t = table_of("v", 20, |i| format!("v{}", i % 10));
        let d = tsv(&t);
        assert_eq!(col(&d, "v").values.as_ref().unwrap().len(), 10);
        assert_eq!(col(&d, "v").values.as_ref().unwrap()[0], "v0");
        // Eleven distinct: not.
        let t = table_of("v", 22, |i| format!("v{}", i % 11));
        assert!(col(&tsv(&t), "v").values.is_none());
        // Ten distinct over nineteen rows: fewer than twice, not.
        let t = table_of("v", 19, |i| format!("v{}", i % 10));
        assert!(col(&tsv(&t), "v").values.is_none());
        // Sorted, and only on a string column.
        let d = tsv("v\tn\nb\t1\na\t2\nb\t1\na\t2\n");
        assert_eq!(col(&d, "v").values, Some(vec!["a".into(), "b".into()]));
        assert!(col(&d, "n").values.is_none());
    }

    #[test]
    fn one_unique_column_is_the_key() {
        let t = table_of("id\tkind", 12, |i| format!("r{i}\t{}", i % 2));
        let d = tsv(&t);
        assert_eq!(d.declaration.key, vec!["id"]);
        let first = d.fragment.lines().next().unwrap();
        assert!(first.starts_with("key: id "), "{first}");
        assert!(
            first.ends_with("   # the one column unique over all 12 rows"),
            "{first}"
        );
    }

    #[test]
    fn several_unique_columns_are_listed_and_none_is_chosen() {
        let t = table_of("id\trank\tkind", 12, |i| format!("r{i}\t{i}\t{}", i % 2));
        let d = tsv(&t);
        assert!(d.declaration.key.is_empty());
        assert!(
            d.fragment
                .starts_with("# 2 columns are unique over all 12 rows: id, rank — declare one"),
            "{}",
            d.fragment
        );
    }

    #[test]
    fn a_unique_pair_is_the_key_when_no_column_is() {
        let t = table_of("filing\tline\tkind", 12, |i| {
            format!("f{}\t{}\tcash", i / 3, i % 3)
        });
        let d = tsv(&t);
        assert_eq!(d.declaration.key, vec!["filing", "line"]);
        assert!(d.fragment.starts_with("key: [filing, line]"));

        let t = table_of("a\tb\tc", 12, |i| {
            format!("{}\t{}\t{}", i / 4, i % 4, i % 3)
        });
        let d = tsv(&t);
        assert!(d.declaration.key.is_empty());
        assert!(
            d.fragment
                .starts_with("# 2 column pairs are unique over all 12 rows"),
            "{}",
            d.fragment
        );

        let t = table_of("a\tb", 12, |i| format!("{}\tx", i % 2));
        assert!(tsv(&t)
            .fragment
            .starts_with("# no column or column pair is unique over all 12 rows"));
    }

    #[test]
    fn no_key_under_ten_rows() {
        let t = table_of("id", 9, |i| format!("r{i}"));
        let d = tsv(&t);
        assert!(d.declaration.key.is_empty());
        assert!(d.fragment.starts_with("# no key drafted: 9 rows"));
    }

    #[test]
    fn a_key_is_compared_trimmed() {
        // `r1` and `r1 ` are one key to `shape`, so neither column is unique.
        let t = table_of("id\tx", 12, |i| match i {
            11 => "r1 \tq".to_string(),
            i => format!("r{i}\tq"),
        });
        assert!(tsv(&t).declaration.key.is_empty());
    }

    #[test]
    fn the_pair_search_is_skipped_past_forty_columns() {
        let header: Vec<String> = (0..41).map(|i| format!("c{i}")).collect();
        let t = table_of(&header.join("\t"), 10, |i| {
            (0..41)
                .map(|c| {
                    if c == 0 {
                        (i / 2).to_string()
                    } else {
                        "x".into()
                    }
                })
                .collect::<Vec<_>>()
                .join("\t")
        });
        assert!(tsv(&t).fragment.contains("pairs are not searched"));
    }

    #[test]
    fn each_near_miss_note() {
        let d = tsv("amt\twhen\tempty\tother\n\
                     1\t03/14/2025\t\tz\n\
                     2\t3/1/2025\t\tz\n\
                     NA\t2025-03-01T10:00\t\tz\n\
                     Exempt\tsoon\t\tz\n\
                     5\t12/31/24\t\tz\n");
        assert!(
            line_of(&d, "amt").contains("numeric but for 2 cells: `Exempt`, `NA`"),
            "{}",
            d.fragment
        );
        assert!(
            line_of(&d, "when").contains("4 of 5 non-empty cells read as dates in a form"),
            "{}",
            d.fragment
        );
        assert!(line_of(&d, "empty").contains("every cell empty"));
        assert_eq!(col(&d, "empty").r#type, "string");
        assert!(!line_of(&d, "other").contains(';'), "{}", d.fragment);
    }

    #[test]
    fn a_quoted_csv_comma_and_awkward_values_round_trip() {
        let d = run(
            "name,\"amount, usd\",flag\n\"Smith, J\",1,yes\n\"Doe: A\",2,no\nX #1,3,yes\n\
             \"q\"\"t\",4,null\nb,5,no\nc,6,null\n",
            Format::Csv,
        )
        .unwrap();
        assert_eq!(col(&d, "amount, usd").r#type, "number");
        assert_eq!(
            col(&d, "flag").values,
            Some(vec!["no".into(), "null".into(), "yes".into()])
        );
        assert!(
            d.fragment.contains("name: \"amount, usd\""),
            "{}",
            d.fragment
        );
    }

    #[test]
    fn the_printed_fragment_pasted_into_an_entry_declares_the_table() {
        let text = table_of("filing\tline\tamount\tkind\twho", 12, |i| {
            format!(
                "f{}\t{}\t{}.5\t{}\tcommittee/{}",
                i / 3,
                i % 3,
                i % 2,
                ["cash", "in kind"][i % 2],
                ["alpha", "beta"][i % 2]
            )
        });
        let d = tsv(&text);
        let entry = format!(
            "---\nname: t\ndescription: A table.\ntype: dataset\nobtained: true\nlocation:\n  \
             - kind: file\n    value: data/t.tsv\n{}---\n\n# T\n",
            d.text
        );
        let source = parse_source(META.rel.into(), PathBuf::from(META.rel), entry);
        assert!(source.malformed.is_none());
        let pasted = table::declaration(&source).unwrap().unwrap();
        assert_eq!(pasted, d.declaration);
        assert_eq!(pasted.key, vec!["filing", "line"]);
        assert_eq!(col(&d, "who").r#type, "ref");
        let rows = table::read(&text, Format::Tsv).unwrap();
        assert!(table::shape(&pasted, &rows).is_empty());
    }

    #[test]
    fn a_draft_lint_would_reject_is_refused() {
        // Two columns of one name: `shape` reads the header as matching, the declaration does not.
        let e = run("a\ta\n1\t2\n", Format::Tsv).unwrap_err().to_string();
        assert!(e.contains("declares the column `a` twice"), "{e}");
        // A row of the wrong width.
        let e = run("a\tb\n1\t2\n3\n", Format::Tsv).unwrap_err().to_string();
        assert!(e.contains("line 3: has 1 cells"), "{e}");
        // An empty file has no header to declare.
        assert!(run("", Format::Tsv).is_err());
    }

    #[test]
    fn scalars_read_back_as_themselves() {
        for s in [
            "plain",
            "two words",
            "a, b",
            "x: y",
            "#1",
            "yes",
            "null",
            "1",
            "1.0",
            "-",
            "a #b",
            "[x]",
            "{x}",
            "q\"t",
            "back\\slash",
            "tab\there",
            "~",
            "",
            " lead",
            "trail ",
        ] {
            let yaml = format!("[{}]", scalar(s));
            let v: yidam_core::yaml::Value = yidam_core::yaml::from_str(&yaml).unwrap();
            assert_eq!(v[0].as_str(), Some(s), "{yaml}");
        }
        assert_eq!(scalar("filing_id"), "filing_id");
        assert_eq!(thousands(74988), "74,988");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }

    fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let at = dir.path().join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        dir
    }

    fn entry(ty: &str, location: &str) -> String {
        format!("---\nname: t\ndescription: d\ntype: {ty}\nlocation:\n{location}---\n\n# T\n")
    }

    const FILE: &str = "  - kind: file\n    value: data/t.tsv\n";

    #[test]
    fn each_refusal_names_its_reason() {
        let table = ("data/t.tsv", "a\tb\n1\t2\n");
        for (files, want) in [
            (vec![], "no catalog entry named `t`"),
            (
                vec![(".yidam/catalog/t.md", entry("api", FILE))],
                "only on a `dataset`",
            ),
            (
                vec![(".yidam/catalog/t.md", entry("dataset", ""))],
                "has no `file` location",
            ),
            (
                vec![(
                    ".yidam/catalog/t.md",
                    entry(
                        "dataset",
                        "  - kind: url\n    value: https://example.org/t\n",
                    )
                    .replace(
                        "---\n\n",
                        "artifacts:\n  - sha256: 0000000000000000000000000000000000000000000000000000000000000000\n---\n\n",
                    ),
                )],
                "held in a vault",
            ),
            (
                vec![(".yidam/catalog/t.md", entry("dataset", &FILE.repeat(2)))],
                "has 2 `file` locations",
            ),
            (
                vec![(
                    ".yidam/catalog/t.md",
                    entry("dataset", "  - kind: file\n    value: data/t.parquet\n"),
                )],
                "is not a `.tsv` or a `.csv`",
            ),
            (
                vec![(".yidam/catalog/t.md", entry("dataset", FILE))],
                "does not exist",
            ),
        ] {
            let files: Vec<(&str, &str)> =
                files.iter().map(|(p, t)| (*p, t.as_str())).collect();
            let dir = repo(&files);
            let e = profile(dir.path(), "t").unwrap_err().to_string();
            assert!(e.contains(want), "{want}: {e}");
            let _ = table;
        }
        // Outside a git repository `tracked` cannot say, and the file is read as lint reads it.
        let dir = repo(&[(".yidam/catalog/t.md", &entry("dataset", FILE)), table]);
        let d = profile(dir.path(), ".yidam/catalog/t.md").unwrap();
        assert!(d
            .text
            .starts_with("# yidam catalog profile t — data/t.tsv\n# 1 rows read"));
    }

    /// A file that opens with a `#` prelude is profiled from the header after it (#2033), and
    /// the draft says which line that is, so a commented-out header can be found and uncommented.
    #[test]
    fn a_prelude_is_skipped_and_the_header_s_line_is_named() {
        let text = "# Receipts, as the state files them.\n#filing\tamount\n\n\
                    filing\tamount\nf1\t1.5\nf2\t2\n";
        let dir = repo(&[
            (".yidam/catalog/t.md", &entry("dataset", FILE)),
            ("data/t.tsv", text),
        ]);
        let d = profile(dir.path(), "t").unwrap();
        let names: Vec<&str> = d
            .declaration
            .columns
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, vec!["filing", "amount"]);
        assert_eq!(col(&d, "amount").r#type, "number");
        assert!(
            d.text.contains(
                "\n# The header is line 4. The 3 lines above it are a `#` prelude, which every \
                 reader skips.\n"
            ),
            "{}",
            d.text
        );
        let rows = table::read(text, Format::Tsv).unwrap();
        assert!(table::shape(&d.declaration, &rows).is_empty());

        let one = profile_text("# one note\na\n1\n");
        assert!(
            one.contains("# The header is line 2. The line above it is a `#` prelude"),
            "{one}"
        );
        assert!(!profile_text("a\n1\n").contains("The header is line"));
    }

    /// What `catalog-profile` prints for a TSV of `text`.
    fn profile_text(text: &str) -> String {
        let dir = repo(&[
            (".yidam/catalog/t.md", &entry("dataset", FILE)),
            ("data/t.tsv", text),
        ]);
        profile(dir.path(), "t").unwrap().text
    }

    #[test]
    fn an_untracked_table_is_refused() {
        let dir = repo(&[
            (".yidam/catalog/t.md", &entry("dataset", FILE)),
            ("data/t.tsv", "a\tb\n1\t2\n"),
        ]);
        let root = dir.path();
        crate::git::fixture::init(root);
        let e = profile(root, "t").unwrap_err().to_string();
        assert!(e.contains("is not tracked by git"), "{e}");
    }
}
