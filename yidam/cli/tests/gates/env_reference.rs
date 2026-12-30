//! `docs/configuration.md`'s "Environment variables" section names every variable this
//! repository reads, and nothing else (#2238).
//!
//! The section had been the nearest thing to a reference for a long time without being one: the
//! step and elector contracts, the vault cache, the install fallbacks and every test knob were
//! missing, and nothing compared it with the code. So both sides are discovered here, and a
//! roster in this file would only stop covering the next variable without going red.
//!
//! - **The code side** is the CLI's registry, `yidam::env::REGISTRY`, with the credential
//!   families built from `CREDENTIAL_PREFIXES` and `CREDENTIAL_SUFFIXES`; and, everywhere else
//!   in the tracked tree, the reads a scan can see: `env::var`, `var_os` and `.env("…")` in
//!   Rust, a `const` holding a `YIDAM_` name, `process.env` in JavaScript and TypeScript,
//!   `os.environ` and `os.getenv` in Python, and `$NAME` or `${NAME` in shell scripts and mise
//!   files.
//! - **The doc side** is the section's tables: the backticked names in each row's first cell.
//!
//! Every registered name and every `YIDAM_` name the scan finds must have a row, and every row
//! must name something the code reads. A registered row's type, default and empty rule are held
//! to the registry too, since those columns are what the page adds over a list of names.
//! Comment lines are skipped, so a comment about a variable cannot answer for a read of it.

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use yidam::env::{
    Empty, Kind, Type, Var, CREDENTIAL_SUFFIXES, INDEX_PREFIX, REGISTRY, TONPA_TOKEN_PREFIX,
    VAULT_PREFIX,
};

use crate::common::{repo_root, tracked_under};

const DOC: &str = "docs/configuration.md";

/// This file, which quotes the spellings it scans for in its own test. Named rather than
/// matched, so a rename makes the scan read its own examples and fail on them.
const SELF: &str = "yidam/cli/tests/gates/env_reference.rs";

/// The subsections, in order. A registered variable's kind decides which one it sits in.
const SECTIONS: [&str; 5] = [
    "Corpus and runtime",
    "Credentials",
    "Step and elector contract",
    "Install and tooling",
    "Contributor and test knobs",
];

/// Documented names nothing in this repository reads, because a dependency reads them.
/// `(name, who reads it)`.
const READ_BY_A_DEPENDENCY: &[(&str, &str)] = &[
    ("HF_ENDPOINT", "hf-hub, under fastembed, for a mirror"),
    ("HF_TOKEN", "hf-hub, under fastembed, for a gated model"),
];

/// One table row of the section.
#[derive(Debug)]
struct Row {
    section: String,
    names: Vec<String>,
    ty: String,
    default: String,
    empty: String,
}

fn rows() -> Vec<Row> {
    let path = repo_root().join(DOC);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()));
    let section = text
        .split_once("\n## Environment variables\n")
        .map(|(_, rest)| rest)
        .expect("docs/configuration.md has no `## Environment variables` section");
    let section = section.split("\n## ").next().unwrap_or(section);
    let name = Regex::new(r"`([A-Z][A-Z0-9_]*(?:<NAME>[A-Z0-9_]*)?)`").expect("valid regex");

    let mut out = Vec::new();
    let mut heading = String::new();
    for line in section.lines() {
        if let Some(h) = line.strip_prefix("### ") {
            heading = h.trim().to_string();
            continue;
        }
        if !line.starts_with("| `") {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        assert_eq!(
            cells.len(),
            6,
            "{DOC}: a row has {} cells, not Variable | Type | Default | Empty | Read by | \
             Effect:\n  {line}",
            cells.len()
        );
        let names: Vec<String> = name
            .captures_iter(cells[0])
            .map(|c| c[1].to_string())
            .collect();
        out.push(Row {
            section: heading.clone(),
            names,
            ty: cells[1].to_string(),
            default: cells[2].to_string(),
            empty: cells[3].to_string(),
        });
    }
    out
}

/// Every name the tables document, with the subsection it is in.
pub(crate) fn documented() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut twice = Vec::new();
    for row in rows() {
        for n in &row.names {
            if out.insert(n.clone(), row.section.clone()).is_some() {
                twice.push(n.clone());
            }
        }
    }
    assert!(twice.is_empty(), "{DOC} documents these twice: {twice:?}");
    assert!(
        out.len() >= 60,
        "only {} names in {DOC}'s tables; the parse is reading the wrong section",
        out.len()
    );
    out
}

pub(crate) fn registered() -> BTreeMap<&'static str, &'static Var> {
    let out: BTreeMap<&str, &Var> = REGISTRY.iter().map(|v| (v.name, *v)).collect();
    assert!(out.len() >= 30, "the registry lists only {}", out.len());
    out
}

/// The credential families the CLI builds names in, in the form the page writes them.
/// `AWS_` is not here: each of its names is registered on its own. The last is one
/// dependency's own tonpa token, which has no suffix.
fn families() -> BTreeSet<String> {
    CREDENTIAL_SUFFIXES
        .iter()
        .flat_map(|s| {
            [
                format!("{VAULT_PREFIX}<NAME>_{s}"),
                format!("{INDEX_PREFIX}{s}"),
            ]
        })
        .chain([format!("{TONPA_TOKEN_PREFIX}<NAME>")])
        .collect()
}

/// A name read in code, as the page writes it: a vault's own credential becomes its family.
fn as_documented(name: &str) -> String {
    if let Some(rest) = name.strip_prefix(VAULT_PREFIX) {
        for s in CREDENTIAL_SUFFIXES {
            if let Some(vault) = rest.strip_suffix(&format!("_{s}")) {
                if !vault.is_empty() {
                    return format!("{VAULT_PREFIX}<NAME>_{s}");
                }
            }
        }
    }
    name.to_string()
}

/// The language a file is scanned as, from its name.
fn language(path: &str) -> Option<&'static str> {
    let file = path.rsplit('/').next().unwrap_or(path);
    let ext = file.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    match ext {
        "rs" => Some("rust"),
        "sh" => Some("shell"),
        "toml" if file.starts_with("mise") => Some("shell"),
        "js" | "mjs" | "cjs" | "ts" | "astro" => Some("js"),
        "py" => Some("python"),
        _ => None,
    }
}

struct Scans {
    rust: Vec<Regex>,
    shell: Vec<Regex>,
    js: Vec<Regex>,
    python: Vec<Regex>,
}

impl Scans {
    fn new() -> Self {
        let r = |p: &str| Regex::new(p).expect("valid regex");
        const N: &str = "([A-Z][A-Z0-9_]*[A-Z0-9])";
        Self {
            rust: vec![
                r(&format!(r#"env::var(?:_os)?\(\s*"{N}""#)),
                r(&format!(r#"\.env\(\s*"{N}""#)),
                r(r#"const [A-Z][A-Z0-9_]*: &(?:'static )?str = "(YIDAM_[A-Z0-9_]*[A-Z0-9])""#),
            ],
            shell: vec![r(&format!(r"\$\{{?{N}"))],
            js: vec![
                r(&format!(r"process\.env\.{N}")),
                r(&format!(r#"process\.env\[\s*['"]{N}['"]\s*\]"#)),
            ],
            python: vec![
                r(&format!(r#"os\.environ(?:\.get\(|\[)\s*['"]{N}['"]"#)),
                r(&format!(r#"os\.getenv\(\s*['"]{N}['"]"#)),
            ],
        }
    }

    /// The names one line reads, or none if it is a comment.
    fn reads(&self, language: &str, line: &str) -> Vec<String> {
        let t = line.trim_start();
        let comment = match language {
            "shell" | "python" => t.starts_with('#'),
            _ => t.starts_with("//") || t.starts_with("/*") || t.starts_with('*'),
        };
        if comment {
            return Vec::new();
        }
        let scans = match language {
            "rust" => &self.rust,
            "shell" => &self.shell,
            "js" => &self.js,
            _ => &self.python,
        };
        scans
            .iter()
            .flat_map(|re| re.captures_iter(line).map(|c| c[1].to_string()))
            .collect()
    }
}

/// One read the scan saw.
pub(crate) struct Read {
    pub file: String,
    pub line: usize,
    pub language: &'static str,
    pub name: String,
}

/// Every read in the tracked tree, in file order.
pub(crate) fn all_reads() -> Vec<Read> {
    let root = repo_root();
    let scans = Scans::new();
    let mut out = Vec::new();
    for file in tracked_under(&root, ".") {
        if file == SELF || file.starts_with("docs/") || file.starts_with(".changes/") {
            continue;
        }
        let Some(lang) = language(&file) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            for name in scans.reads(lang, line) {
                out.push(Read {
                    file: file.clone(),
                    line: i + 1,
                    language: lang,
                    name,
                });
            }
        }
    }
    out
}

/// Every name a tracked file reads, with the first place it does.
pub(crate) fn read_in_code() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for r in all_reads() {
        out.entry(r.name)
            .or_insert_with(|| format!("{}:{}", r.file, r.line));
    }
    let ours = out.keys().filter(|n| n.starts_with("YIDAM_")).count();
    assert!(
        ours >= 20,
        "the scan found only {ours} `YIDAM_` reads in the tracked tree; it is looking at the \
         wrong files and every assertion below would be vacuous"
    );
    out
}

#[test]
fn every_variable_the_code_reads_has_a_row() {
    let documented = documented();
    let mut wanted: BTreeMap<String, String> = registered()
        .keys()
        .map(|n| (n.to_string(), "yidam/cli/src/env.rs".to_string()))
        .collect();
    for f in families() {
        wanted.insert(f, "the credential families in yidam/cli/src/env.rs".into());
    }
    for (name, site) in read_in_code() {
        if name.starts_with("YIDAM_") {
            wanted.entry(as_documented(&name)).or_insert(site);
        }
    }
    let missing: Vec<String> = wanted
        .iter()
        .filter(|(n, _)| !documented.contains_key(*n))
        .map(|(n, site)| format!("{n} (read at {site})"))
        .collect();
    assert!(
        missing.is_empty(),
        "{DOC}'s Environment variables tables have no row for:\n  {}\n\
         Add one, in the subsection it belongs to, with its type, default and empty rule.",
        missing.join("\n  ")
    );
}

#[test]
fn every_row_names_a_variable_something_reads() {
    let registered = registered();
    let families = families();
    let read = read_in_code();
    let by_dependency: BTreeSet<&str> = READ_BY_A_DEPENDENCY.iter().map(|(n, _)| *n).collect();
    let stale: Vec<String> = documented()
        .into_keys()
        .filter(|n| {
            !registered.contains_key(n.as_str())
                && !families.contains(n)
                && !read.contains_key(n)
                && !by_dependency.contains(n.as_str())
        })
        .collect();
    assert!(
        stale.is_empty(),
        "{DOC} documents these, and nothing in the tracked tree reads them: {stale:?}\n\
         Remove the row, or, if a dependency reads it, list it in READ_BY_A_DEPENDENCY with \
         who does."
    );
}

#[test]
fn an_exception_for_a_dependency_is_documented_and_not_read_here() {
    let documented = documented();
    let read = read_in_code();
    for (name, who) in READ_BY_A_DEPENDENCY {
        assert!(
            documented.contains_key(*name),
            "READ_BY_A_DEPENDENCY lists {name} ({who}), and {DOC} no longer documents it"
        );
        assert!(
            !read.contains_key(*name),
            "{name} is read at {}, so it needs no exception",
            read[*name]
        );
    }
}

fn type_word(ty: Type) -> &'static str {
    match ty {
        Type::String => "string",
        Type::Path => "path",
        Type::Secs => "secs",
        Type::Flag => "flag",
        Type::Count => "count",
    }
}

fn sections_for(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Input => &["Corpus and runtime"],
        Kind::Credential => &["Credentials"],
        Kind::ChildContract => &["Step and elector contract"],
        Kind::Build => &["Install and tooling"],
        Kind::ThirdParty => &["Corpus and runtime", "Credentials"],
    }
}

#[test]
fn a_registered_row_states_what_the_registry_holds() {
    let registered = registered();
    let mut wrong = Vec::new();
    for row in rows() {
        for name in &row.names {
            let Some(var) = registered.get(name.as_str()) else {
                continue;
            };
            let ty = type_word(var.ty);
            if row.ty != ty {
                wrong.push(format!(
                    "{name}: type `{}`, the registry says `{ty}`",
                    row.ty
                ));
            }
            let empty = match var.empty {
                Empty::Unset => "unset",
                Empty::Refused => "refused",
            };
            if row.empty != empty {
                wrong.push(format!(
                    "{name}: empty `{}`, the registry says `{empty}`",
                    row.empty
                ));
            }
            if let Some(d) = var.default {
                if row.default != format!("`{d}`") {
                    wrong.push(format!(
                        "{name}: default `{}`, the registry says `{d}`",
                        row.default
                    ));
                }
            }
            if !sections_for(var.kind).contains(&row.section.as_str()) {
                wrong.push(format!(
                    "{name}: under `{}`, and a {:?} belongs under {:?}",
                    row.section,
                    var.kind,
                    sections_for(var.kind)
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{DOC} disagrees with yidam/cli/src/env.rs:\n  {}",
        wrong.join("\n  ")
    );
}

#[test]
fn the_section_has_its_five_subsections_and_every_row_says_what_empty_means() {
    let rows = rows();
    let seen: Vec<&str> = rows
        .iter()
        .map(|r| r.section.as_str())
        .fold(Vec::new(), |mut acc, s| {
            if acc.last() != Some(&s) {
                acc.push(s);
            }
            acc
        });
    assert_eq!(seen, SECTIONS, "{DOC}'s Environment variables subsections");
    for row in &rows {
        assert!(
            !row.names.is_empty(),
            "{DOC}: a row names no variable: {row:?}"
        );
        assert!(
            ["unset", "refused", "set"].contains(&row.empty.as_str()),
            "{DOC}: {:?} says empty is `{}`; write `unset`, `refused` or `set`",
            row.names,
            row.empty
        );
        assert!(
            !row.ty.is_empty() && !row.default.is_empty(),
            "{DOC}: {:?} leaves its type or default blank; write `—` for no default",
            row.names
        );
    }
}

/// Each scan sees the spellings it is for, and none sees a comment or a neighbour.
#[test]
fn the_scans_see_each_spelling_and_skip_comments() {
    let scans = Scans::new();
    for (lang, line, want) in [
        (
            "rust",
            r#"std::env::var("YIDAM_TEST_S3").is_err()"#,
            &["YIDAM_TEST_S3"][..],
        ),
        (
            "rust",
            r#"std::env::var_os("YIDAM_PREVIOUS_BIN")"#,
            &["YIDAM_PREVIOUS_BIN"],
        ),
        ("rust", r#"cmd.env("YIDAM_ROOT", root)"#, &["YIDAM_ROOT"]),
        ("rust", r#"pub const IN: &str = "YIDAM_IN";"#, &["YIDAM_IN"]),
        ("rust", r#"// set by std::env::var("YIDAM_GONE")"#, &[]),
        ("rust", r#"let x = "YIDAM_FIXTURE";"#, &[]),
        ("shell", r#"bin=${YIDAM_BIN:-}"#, &["YIDAM_BIN"]),
        ("shell", r#"if [ -n "$YIDAM_ROOT" ]; then"#, &["YIDAM_ROOT"]),
        (
            "shell",
            r#"# set YIDAM_E2E_KEEP=1, or $YIDAM_E2E_KEEP"#,
            &[],
        ),
        ("shell", r#"cat <<YIDAM_EOF"#, &[]),
        (
            "js",
            r#"const keep = process.env.YIDAM_PACK_OUT"#,
            &["YIDAM_PACK_OUT"],
        ),
        (
            "js",
            r#"process.env['YIDAM_EMBED_PARITY'] === '1'"#,
            &["YIDAM_EMBED_PARITY"],
        ),
        ("js", r#" * reads process.env.YIDAM_GONE"#, &[]),
        ("python", r#"os.environ["YIDAM_IN"]"#, &["YIDAM_IN"]),
        (
            "python",
            r#"os.environ.get("YIDAM_GRAPH", "")"#,
            &["YIDAM_GRAPH"],
        ),
        ("python", r#"os.getenv('YIDAM_TABLES')"#, &["YIDAM_TABLES"]),
        ("python", r#"# os.environ["YIDAM_GONE"]"#, &[]),
    ] {
        assert_eq!(scans.reads(lang, line), want, "{lang}: {line}");
    }
    assert_eq!(language("mise.yidam.toml"), Some("shell"));
    assert_eq!(language("yidam/cli/Cargo.toml"), None);
    assert_eq!(
        as_documented("YIDAM_VAULT_LICENSED_SOURCES_ACCESS_KEY_ID"),
        "YIDAM_VAULT_<NAME>_ACCESS_KEY_ID"
    );
    assert_eq!(as_documented("YIDAM_CACHE_DIR"), "YIDAM_CACHE_DIR");
    assert_eq!(
        as_documented("YIDAM_INDEX_ROLE_ARN"),
        "YIDAM_INDEX_ROLE_ARN"
    );
}
