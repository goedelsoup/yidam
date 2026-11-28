//! A bibliography read into records, for `source import` (#1675).
//!
//! Two formats, read into one [`Record`] shape so they draft the same catalog entry: BibTeX,
//! through the hand-written [`super::bibtex`], and CSL-JSON, through serde_json. A record keeps
//! what an entry is written from and nothing else: its key, its type, its title, its authors'
//! family names, its date, where it appeared, its DOI and its URL.
//!
//! What a record *means* for the catalog, and whether it may be written at all, is decided by
//! the command. This module only reads, and says which catalog `type:` a record's own type is.

use serde::Serialize;
use serde_json::Value;

use super::bibtex;

/// The two formats `source import` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    /// `.bib`, as BibTeX and BibLaTeX write it.
    Bibtex,
    /// A CSL-JSON array, as Zotero and pandoc write it.
    CslJson,
}

impl Format {
    /// By extension, `.bib` or `.json`; otherwise by the first character, `[` for CSL-JSON.
    pub fn detect(path: &std::path::Path, text: &str) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("bib" | "bibtex") => Self::Bibtex,
            Some("json") => Self::CslJson,
            _ if text.trim_start().starts_with('[') => Self::CslJson,
            _ => Self::Bibtex,
        }
    }
}

/// One bibliography record, in the terms a catalog entry is written in.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    /// The BibTeX citation key, or the CSL-JSON `id`.
    pub key: String,
    /// The line the record starts on. BibTeX only: serde_json does not say.
    pub line: Option<usize>,
    /// The record's own type, lowercased, as the file spells it.
    pub kind: String,
    pub title: Option<String>,
    /// Family names, in order.
    pub authors: Vec<String>,
    /// `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
    pub date: Option<String>,
    /// The journal, proceedings, or publisher it appeared in.
    pub container: Option<String>,
    /// The DOI with any `https://doi.org/` or `doi:` prefix removed.
    pub doi: Option<String>,
    pub url: Option<String>,
}

/// Every record in `text`. `Err` is a file that cannot be read at all.
pub fn read(format: Format, text: &str) -> Result<Vec<Record>, String> {
    match format {
        Format::Bibtex => Ok(bibtex::parse(text)
            .map_err(|e| e.to_string())?
            .iter()
            .map(from_bibtex)
            .collect()),
        Format::CslJson => {
            let v: Value = serde_json::from_str(text).map_err(|e| format!("not CSL-JSON: {e}"))?;
            let Value::Array(items) = v else {
                return Err("a CSL-JSON file is an array of items, and this is not one".into());
            };
            Ok(items.iter().map(from_csl).collect())
        }
    }
}

fn nonempty(s: String) -> Option<String> {
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn from_bibtex(e: &bibtex::Entry) -> Record {
    let text = |name: &str| e.field(name).map(bibtex::plain).and_then(nonempty);
    let authors = e
        .field("author")
        .or_else(|| e.field("editor"))
        .map(bibtex::family_names)
        .unwrap_or_default();
    let date = text("date").and_then(|d| iso_date(&d)).or_else(|| {
        let year = text("year")?;
        let month = text("month").and_then(|m| month(&m));
        iso_date(&match month {
            Some(m) => format!("{}-{m:02}", year.trim()),
            None => year,
        })
    });
    let container = [
        "journal",
        "journaltitle",
        "booktitle",
        "publisher",
        "institution",
        "school",
        "organization",
    ]
    .iter()
    .find_map(|f| text(f));
    let url = text("url");
    let doi = text("doi")
        .map(|d| normalize_doi(&d))
        .or_else(|| url.as_deref().and_then(doi_of_url));
    Record {
        key: e.key.trim().to_string(),
        line: Some(e.line),
        kind: e.kind.clone(),
        title: text("title"),
        authors,
        date,
        container,
        doi,
        url,
    }
}

fn from_csl(item: &Value) -> Record {
    let s = |name: &str| match item.get(name) {
        Some(Value::String(s)) => nonempty(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        // `container-title` is an array in some exports.
        Some(Value::Array(a)) => a.first().and_then(Value::as_str).map(str::to_string),
        _ => None,
    };
    let names = |field: &str| -> Vec<String> {
        item.get(field)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|n| {
                        n.get("family")
                            .or_else(|| n.get("literal"))
                            .and_then(Value::as_str)
                            .map(str::to_string)
                            .and_then(nonempty)
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut authors = names("author");
    if authors.is_empty() {
        authors = names("editor");
    }
    let url = s("URL");
    let doi = s("DOI")
        .map(|d| normalize_doi(&d))
        .or_else(|| url.as_deref().and_then(doi_of_url));
    Record {
        key: s("id").unwrap_or_default(),
        line: None,
        kind: s("type").unwrap_or_default().to_ascii_lowercase(),
        title: s("title"),
        authors,
        date: item.get("issued").and_then(csl_date),
        container: s("container-title").or_else(|| s("publisher")),
        doi,
        url,
    }
}

/// `issued` as `date-parts`, or as a `raw` or `literal` string that starts with a date.
fn csl_date(v: &Value) -> Option<String> {
    if let Some(parts) = v
        .get("date-parts")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_array)
    {
        let n: Vec<u64> = parts
            .iter()
            .map_while(|p| {
                p.as_u64()
                    .or_else(|| p.as_str().and_then(|s| s.trim().parse().ok()))
            })
            .collect();
        return match n.as_slice() {
            [] => None,
            [y] => Some(format!("{y:04}")),
            [y, m] => Some(format!("{y:04}-{m:02}")),
            [y, m, d, ..] => Some(format!("{y:04}-{m:02}-{d:02}")),
        }
        .and_then(|d| iso_date(&d));
    }
    ["raw", "literal"]
        .iter()
        .find_map(|k| v.get(*k).and_then(Value::as_str).and_then(iso_date))
}

/// The leading `YYYY[-MM[-DD]]` of `s`, each part in range, or nothing.
fn iso_date(s: &str) -> Option<String> {
    let s = s.trim();
    let mut parts = s.splitn(3, '-');
    let year = parts.next()?;
    if year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let digits = |p: Option<&str>, max: u32| -> Option<u32> {
        let p: String = p?.chars().take_while(char::is_ascii_digit).collect();
        p.parse().ok().filter(|n| (1..=max).contains(n))
    };
    let Some(m) = digits(parts.next(), 12) else {
        return Some(year.to_string());
    };
    match digits(parts.next(), 31) {
        Some(d) => Some(format!("{year}-{m:02}-{d:02}")),
        None => Some(format!("{year}-{m:02}")),
    }
}

/// A month as a number, from `5`, `May`, or `may`.
fn month(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Ok(n) = s.parse::<u32>() {
        return (1..=12).contains(&n).then_some(n);
    }
    let three = s.get(..3)?.to_ascii_lowercase();
    [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .position(|m| *m == three)
    .map(|n| n as u32 + 1)
}

/// A DOI as the `doi` scheme takes it: no resolver address, no `doi:` prefix.
pub fn normalize_doi(raw: &str) -> String {
    let mut d = raw.trim();
    for prefix in [
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
        "doi.org/",
        "doi:",
    ] {
        if d.len() >= prefix.len() && d[..prefix.len()].eq_ignore_ascii_case(prefix) {
            d = d[prefix.len()..].trim_start();
            break;
        }
    }
    d.to_string()
}

/// The DOI in a `https://doi.org/…` address, when the URL is one.
fn doi_of_url(url: &str) -> Option<String> {
    let d = normalize_doi(url);
    (d != url.trim() && d.starts_with("10.")).then_some(d)
}

/// Every type [`catalog_type`] maps, in `format`'s spelling: what a refusal lists.
pub fn known_types(format: Format) -> &'static [(&'static str, &'static str)] {
    match format {
        Format::Bibtex => &[
            ("article", "paper"),
            ("inproceedings", "paper"),
            ("conference", "paper"),
            ("incollection", "paper"),
            ("unpublished", "paper"),
            ("techreport", "report"),
            ("report", "report"),
            ("dataset", "dataset"),
            ("standard", "standard"),
            ("legislation", "statute"),
            ("book", "document"),
            ("inbook", "document"),
            ("booklet", "document"),
            ("manual", "document"),
            ("phdthesis", "document"),
            ("mastersthesis", "document"),
            ("thesis", "document"),
            ("online", "document"),
            ("misc", "other"),
            ("software", "other"),
        ],
        Format::CslJson => &[
            ("article-journal", "paper"),
            ("article", "paper"),
            ("paper-conference", "paper"),
            ("chapter", "paper"),
            ("report", "report"),
            ("dataset", "dataset"),
            ("standard", "standard"),
            ("legislation", "statute"),
            ("bill", "statute"),
            ("book", "document"),
            ("thesis", "document"),
            ("manuscript", "document"),
            ("webpage", "document"),
            ("article-magazine", "document"),
            ("article-newspaper", "document"),
            ("document", "other"),
            ("software", "other"),
        ],
    }
}

/// The catalog `type:` a record of `kind` is written with, or nothing for a type not mapped.
pub fn catalog_type(format: Format, kind: &str) -> Option<&'static str> {
    known_types(format)
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, t)| *t)
}

/// The entry's `description:`: who, where, when. `Okafor and Lind. Journal of Tests, 2019.`
pub fn description(r: &Record) -> String {
    let who = match r.authors.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [a, b] => Some(format!("{a} and {b}")),
        [a, ..] => Some(format!("{a} et al.")),
    };
    let year = r.date.as_deref().map(|d| &d[..4]);
    let place = match (r.container.as_deref(), year) {
        (Some(c), Some(y)) => Some(format!("{c}, {y}.")),
        (Some(c), None) => Some(format!("{c}.")),
        (None, Some(y)) => Some(format!("{y}.")),
        (None, None) => None,
    };
    match (who, place) {
        (Some(w), Some(p)) => format!("{}. {p}", w.trim_end_matches('.')),
        (Some(w), None) => format!("{}.", w.trim_end_matches('.')),
        (None, Some(p)) => p,
        (None, None) => format!("The bibliography record `{}`.", r.key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIB: &str = r#"
@article{okafor2019,
  author  = {Okafor, Ada and Lind, Berit},
  title   = {Caf{\'e} {Networks} and Their Readers},
  journal = {Journal of Invented Results},
  year    = {2019},
  month   = may,
  doi     = {https://doi.org/10.5555/jir.2019.014},
}
@misc{site, title = "A Page", url = {https://example.org/page}, date = {2021-03-04}}
"#;

    const CSL: &str = r#"[
  {"id": "okafor2019", "type": "article-journal",
   "author": [{"family": "Okafor", "given": "Ada"}, {"family": "Lind", "given": "Berit"}],
   "title": "Café Networks and Their Readers",
   "container-title": "Journal of Invented Results",
   "issued": {"date-parts": [[2019, 5]]},
   "DOI": "10.5555/jir.2019.014"},
  {"id": "site", "type": "webpage", "title": "A Page", "URL": "https://example.org/page",
   "issued": {"raw": "2021-03-04"}}
]"#;

    #[test]
    fn both_formats_read_into_the_same_fields() {
        let bib = read(Format::Bibtex, BIB).unwrap();
        let csl = read(Format::CslJson, CSL).unwrap();
        assert_eq!(bib.len(), 2);
        for (b, c) in bib.iter().zip(&csl) {
            assert_eq!(b.key, c.key);
            assert_eq!(b.title, c.title);
            assert_eq!(b.authors, c.authors);
            assert_eq!(b.date, c.date);
            assert_eq!(b.container, c.container);
            assert_eq!(b.doi, c.doi);
            assert_eq!(b.url, c.url);
            assert_eq!(description(b), description(c));
        }
        assert_eq!(bib[0].doi.as_deref(), Some("10.5555/jir.2019.014"));
        assert_eq!(bib[0].date.as_deref(), Some("2019-05"));
        assert_eq!(bib[1].date.as_deref(), Some("2021-03-04"));
        assert_eq!(bib[0].line, Some(2));
        assert_eq!(
            description(&bib[0]),
            "Okafor and Lind. Journal of Invented Results, 2019."
        );
    }

    #[test]
    fn types_map_to_catalog_types_and_an_unknown_one_maps_to_nothing() {
        assert_eq!(catalog_type(Format::Bibtex, "article"), Some("paper"));
        assert_eq!(
            catalog_type(Format::CslJson, "article-journal"),
            Some("paper")
        );
        assert_eq!(catalog_type(Format::Bibtex, "techreport"), Some("report"));
        assert_eq!(catalog_type(Format::Bibtex, "patent"), None);
        for format in [Format::Bibtex, Format::CslJson] {
            for (_, t) in known_types(format) {
                assert!(crate::parse::CATALOG_TYPES.contains(t), "{t}");
            }
        }
    }

    #[test]
    fn a_doi_loses_its_resolver_prefix_and_a_doi_url_is_a_doi() {
        assert_eq!(normalize_doi(" doi:10.1/x "), "10.1/x");
        assert_eq!(normalize_doi("HTTPS://DOI.ORG/10.1/x"), "10.1/x");
        assert_eq!(normalize_doi("10.1/x"), "10.1/x");
        assert_eq!(
            doi_of_url("https://dx.doi.org/10.1/x").as_deref(),
            Some("10.1/x")
        );
        assert_eq!(doi_of_url("https://example.org/10.1/x"), None);
    }

    #[test]
    fn dates_keep_only_what_is_in_range() {
        assert_eq!(iso_date("2019").as_deref(), Some("2019"));
        assert_eq!(iso_date("2019-13").as_deref(), Some("2019"));
        assert_eq!(iso_date("2019-02-03T00:00").as_deref(), Some("2019-02-03"));
        assert_eq!(iso_date("circa 2019"), None);
        assert_eq!(month("Sept."), Some(9));
        assert_eq!(month("13"), None);
    }

    #[test]
    fn a_csl_file_that_is_not_an_array_is_refused_whole() {
        assert!(read(Format::CslJson, "{}").unwrap_err().contains("array"));
        assert!(read(Format::CslJson, "[")
            .unwrap_err()
            .contains("not CSL-JSON"));
    }

    #[test]
    fn the_description_says_who_where_and_when_with_what_it_has() {
        let mut r = Record {
            key: "k".into(),
            authors: vec!["A".into(), "B".into(), "C".into()],
            ..Record::default()
        };
        assert_eq!(description(&r), "A et al.");
        r.authors.clear();
        assert_eq!(description(&r), "The bibliography record `k`.");
        r.date = Some("2020-01".into());
        assert_eq!(description(&r), "2020.");
    }

    #[test]
    fn format_is_read_off_the_extension_then_the_text() {
        use std::path::Path;
        assert_eq!(Format::detect(Path::new("a.BIB"), "["), Format::Bibtex);
        assert_eq!(Format::detect(Path::new("a.json"), "@"), Format::CslJson);
        assert_eq!(Format::detect(Path::new("a"), " [ ]"), Format::CslJson);
        assert_eq!(
            Format::detect(Path::new("a.txt"), "@article{"),
            Format::Bibtex
        );
    }
}
