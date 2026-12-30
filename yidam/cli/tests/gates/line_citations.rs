//! This repository's citations of its own source, held to the two forms that cannot rot
//! (#2693).
//!
//! `docs/` used to cite the repository by line number against today's tree. A line number is
//! true for one commit, so any edit above a cited passage moved the citation off it, and the
//! gates here went red on changes that touched nothing the citation was about. A citation is
//! now written in one of two forms, chosen by what it is for:
//!
//! - **A symbol citation** names a file and a symbol: `[label](../path/file.rs#symbol)`. The
//!   docs site resolves the symbol to its lines when it is built (`symbol-citations.ts`), so
//!   the rendered link lands on the code as it is now. It fails here only when the symbol
//!   cannot be found.
//! - **A pinned citation** is a permalink at a commit:
//!   `https://github.com/goedelsoup/yidam/blob/<commit>/<path>#L12-L19`. It shows the code as
//!   it was, and stays true. It fails here only when the commit is not in history or the
//!   range is not inside the file there. Pins are for an RFC, which records what was true
//!   when it was written, and are refused anywhere else.
//!
//! The third form, a relative link with a `#L` fragment, is the positional one and is refused.
//!
//! # What a symbol is
//!
//! [`resolve`] decides it per language, by the file's extension. The same rule is written
//! twice, here and in `yidam/web/docs/src/content/symbol-citations.ts`, and both read one
//! table of cases, `yidam/web/docs/test/symbol-citations.json`.
//!
//! - **Rust**: an item (`fn`, `struct`, `enum`, `union`, `trait`, `type`, `const`, `static`,
//!   `mod`, `macro_rules!`). `Type::member` is a method, variant or field of `Type`.
//! - **TypeScript and JavaScript**: a declaration (`function`, `class`, `interface`, `type`,
//!   `enum`, `namespace`, `const`, `let`, `var`). `Class.member` is a member.
//! - **Shell**: a function.
//! - **TOML**: a table, or `table.key`.
//! - **YAML**: a key path, `jobs.build.steps`.
//! - **Markdown**: a heading, by the anchor GitHub gives it. Nothing is resolved at build.
//!
//! Any other file has no symbol to name. A living document cites such a file whole, and an
//! RFC pins it.
//!
//! The lines a symbol resolves to run from the comments and attributes written directly above
//! its definition to the line that closes it.
//!
//! Where a name is defined more than once, the shallowest definition is the one meant, and
//! the first of those. So a second definition added below, or nested deeper, cannot take a
//! citation or fail one. A symbol that moves within its file is followed. One that moves to
//! another file is not found, and the finding names the citation and the file.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::common::{git, repo_root, tracked_under};
use crate::prelude_rules_and_evidence::headings;

/// The repository's address on its host. A pinned citation starts with it.
const HOST: &str = "https://github.com/goedelsoup/yidam";

/// The directories whose Markdown is read.
const SCANNED: [&str; 2] = ["docs/", "yidam/prelude/"];

/// Where a pinned citation may be written.
const PINS_ALLOWED_UNDER: &str = "docs/rfcs/";

/// The cases both implementations of [`resolve`] are held to.
const CASES: &str = "yidam/web/docs/test/symbol-citations.json";

// ── Resolving a symbol ───────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lang {
    Rust,
    Script,
    Shell,
    Toml,
    Yaml,
}

fn lang_of(path: &str) -> Option<Lang> {
    let ext = path.rsplit('.').next()?;
    match ext {
        "rs" => Some(Lang::Rust),
        "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => Some(Lang::Script),
        "sh" | "bash" => Some(Lang::Shell),
        "toml" => Some(Lang::Toml),
        "yml" | "yaml" => Some(Lang::Yaml),
        _ => None,
    }
}

static RUST_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"^(?:pub(?:\([^)]*\))?\s+)?(?:(?:default|async|const|unsafe|extern(?:\s+"[^"]*")?)\s+)*(fn|struct|enum|union|trait|type|const|static|mod|macro_rules!)\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)"#,
    )
    .expect("the Rust item pattern")
});

static RUST_IMPL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:unsafe\s+)?impl\b(?:<.*?>)?\s+(?:.*\s+for\s+)?(?:[A-Za-z_][A-Za-z0-9_]*::)*([A-Za-z_][A-Za-z0-9_]*)")
        .expect("the Rust impl pattern")
});

static SCRIPT_ITEM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(function\*?|class|interface|type|enum|namespace|const|let|var)\s+([A-Za-z_$][A-Za-z0-9_$]*)",
    )
    .expect("the script declaration pattern")
});

static SHELL_FN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:function\s+([A-Za-z_][A-Za-z0-9_-]*)|([A-Za-z_][A-Za-z0-9_-]*)\s*\(\))")
        .expect("the shell function pattern")
});

/// Words that may stand before a member's name.
const MEMBER_MODIFIERS: [&str; 12] = [
    "pub",
    "public",
    "private",
    "protected",
    "static",
    "async",
    "readonly",
    "get",
    "set",
    "declare",
    "abstract",
    "override",
];

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// The name a line declares, and whether the declaration can hold members.
fn declared(lang: Lang, trimmed: &str) -> Option<(&str, bool)> {
    match lang {
        Lang::Rust => {
            if let Some(c) = RUST_ITEM.captures(trimmed) {
                let kind = c.get(1)?.as_str();
                let scope = matches!(kind, "struct" | "enum" | "union" | "trait" | "mod");
                return Some((c.get(2)?.as_str(), scope));
            }
            None
        }
        Lang::Script => {
            let c = SCRIPT_ITEM.captures(trimmed)?;
            Some((c.get(2)?.as_str(), true))
        }
        Lang::Shell => {
            let c = SHELL_FN.captures(trimmed)?;
            Some((c.get(1).or_else(|| c.get(2))?.as_str(), false))
        }
        Lang::Toml | Lang::Yaml => None,
    }
}

/// Whether a line inside a scope is the member `name`: a variant, a field or a method.
fn is_member(trimmed: &str, name: &str) -> bool {
    let mut rest = trimmed;
    loop {
        if let Some(after) = rest.strip_prefix("pub(") {
            match after.find(')') {
                Some(i) => rest = after[i + 1..].trim_start(),
                None => return false,
            }
            continue;
        }
        let word_end = rest.find(|c: char| !is_ident(c)).unwrap_or(rest.len());
        let word = &rest[..word_end];
        let after = &rest[word_end..];
        if MEMBER_MODIFIERS.contains(&word) && after.starts_with(' ') && word != name {
            rest = after.trim_start();
            continue;
        }
        return word == name;
    }
}

/// The last line of the item that opens on line `i`, both 0-based.
///
/// An item on one line ends there. Otherwise it runs to the closing bracket at its own
/// indentation, which is where `rustfmt` and every formatter here puts it. A line at the
/// item's indentation that neither closes nor continues it ends it on the line before.
fn extent(lines: &[&str], i: usize) -> usize {
    let at = indent(lines[i]);
    let t = lines[i].trim();
    if t.ends_with(';') || t.ends_with('}') || t.ends_with(',') {
        return i;
    }
    let mut last = i;
    for (j, line) in lines.iter().enumerate().skip(i + 1) {
        let tt = line.trim();
        if tt.is_empty() {
            continue;
        }
        let ind = indent(line);
        if ind > at {
            last = j;
            continue;
        }
        if ind < at {
            break;
        }
        let first = tt.chars().next().unwrap_or(' ');
        if matches!(first, '}' | ')' | ']') {
            last = j;
            if tt.ends_with('{') || tt.ends_with('(') || tt.ends_with('[') {
                continue;
            }
            break;
        }
        if first == '{' || tt.starts_with("where") {
            last = j;
            continue;
        }
        break;
    }
    last
}

/// The first line of the comments and attributes written directly above line `i`, or `i`.
///
/// A doc comment is part of what a citation of an item is about, and it is often the passage
/// the sentence quotes.
fn lead(lang: Lang, lines: &[&str], i: usize) -> usize {
    let marks: &[&str] = match lang {
        Lang::Rust => &["//", "#["],
        Lang::Script => &["//", "/*", "*", "@"],
        Lang::Shell | Lang::Toml | Lang::Yaml => &["#"],
    };
    let mut at = i;
    while at > 0 {
        let t = lines[at - 1].trim();
        if !marks.iter().any(|m| t.starts_with(m)) || t.starts_with("#!") {
            break;
        }
        at -= 1;
    }
    at
}

/// The shallowest of `found`, and the first of those.
fn shallowest(lines: &[&str], found: impl IntoIterator<Item = usize>) -> Option<usize> {
    found.into_iter().min_by_key(|&i| (indent(lines[i]), i))
}

/// A Rust path, a script member path or a shell function, as 0-based inclusive lines.
fn resolve_code(lang: Lang, path: &str, lines: &[&str], symbol: &str) -> Option<(usize, usize)> {
    let sep = match lang {
        Lang::Rust => "::",
        _ => ".",
    };
    let mut segments: Vec<&str> = match lang {
        Lang::Shell => vec![symbol],
        _ => symbol.split(sep).collect(),
    };
    if lang == Lang::Rust {
        // `crate::`, and the file's own module name, say where the file is and name nothing in it.
        let stem = Path::new(path).file_stem()?.to_str()?;
        let module = match stem {
            "mod" | "lib" | "main" => Path::new(path)
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or(stem),
            _ => stem,
        };
        while segments.len() > 1
            && (matches!(segments[0], "crate" | "self" | "super") || segments[0] == module)
        {
            segments.remove(0);
        }
    }
    if segments.iter().any(|s| s.is_empty()) || lines.is_empty() {
        return None;
    }
    let mut ranges: Vec<(usize, usize)> = vec![(0, lines.len() - 1)];
    let (last, scopes) = segments.split_last()?;
    for seg in scopes {
        let mut next = Vec::new();
        for &(lo, hi) in &ranges {
            for i in lo..=hi {
                let t = lines[i].trim();
                let opens = match declared(lang, t) {
                    Some((name, scope)) => scope && name == *seg,
                    None => {
                        lang == Lang::Rust
                            && RUST_IMPL
                                .captures(t)
                                .and_then(|c| c.get(1))
                                .is_some_and(|m| m.as_str() == *seg)
                    }
                };
                if opens {
                    next.push((i, extent(lines, i)));
                }
            }
        }
        if next.is_empty() {
            return None;
        }
        ranges = next;
    }
    let scoped = !scopes.is_empty();
    let mut items = Vec::new();
    let mut members = Vec::new();
    for &(lo, hi) in &ranges {
        // A scope's own opening line is not inside it.
        let from = if scoped { lo + 1 } else { lo };
        for (i, line) in lines.iter().enumerate().take(hi + 1).skip(from) {
            let t = line.trim();
            if declared(lang, t).is_some_and(|(name, _)| name == *last) {
                items.push(i);
            } else if scoped && is_member(t, last) {
                members.push(i);
            }
        }
    }
    let at = shallowest(lines, items).or_else(|| shallowest(lines, members))?;
    Some((at, extent(lines, at)))
}

/// A line that says nothing in TOML or YAML.
fn is_quiet(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with('#')
}

/// The last line before `end` that says something, not before `from`.
fn last_loud(lines: &[&str], from: usize, end: usize) -> usize {
    (from..end)
        .rev()
        .find(|&j| !is_quiet(lines[j]))
        .unwrap_or(from)
}

/// The name in a `[table]` or `[[table]]` header.
fn toml_header(line: &str) -> Option<&str> {
    // A header is not indented. An indented `[` continues an array.
    if !line.starts_with('[') || !line.trim_end().ends_with(']') {
        return None;
    }
    let t = line.trim();
    let inner = t
        .strip_prefix("[[")
        .and_then(|r| r.split_once("]]"))
        .or_else(|| t.strip_prefix('[').and_then(|r| r.split_once(']')))?;
    Some(inner.0.trim())
}

/// A TOML table, or a key in one.
fn resolve_toml(lines: &[&str], symbol: &str) -> Option<(usize, usize)> {
    let headers: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| toml_header(l).map(|h| (i, h)))
        .collect();
    let body_end = |i: usize| {
        let next = headers
            .iter()
            .map(|&(j, _)| j)
            .find(|&j| j > i)
            .unwrap_or(lines.len());
        last_loud(lines, i, next)
    };
    if let Some(&(i, _)) = headers.iter().find(|(_, h)| *h == symbol) {
        return Some((i, body_end(i)));
    }
    // The longest table first, so `a.b.key` reads `key` of `[a.b]` before `b.key` of `[a]`.
    let mut cuts: Vec<usize> = symbol.match_indices('.').map(|(i, _)| i).collect();
    cuts.reverse();
    let mut tries: Vec<(&str, &str)> = cuts
        .iter()
        .map(|&i| (&symbol[..i], &symbol[i + 1..]))
        .collect();
    tries.push(("", symbol));
    for (table, key) in tries {
        let (lo, hi) = match table {
            "" => (0, headers.first().map_or(lines.len(), |&(j, _)| j)),
            _ => match headers.iter().find(|(_, h)| *h == table) {
                Some(&(i, _)) => (i + 1, body_end(i) + 1),
                None => continue,
            },
        };
        for i in lo..hi.min(lines.len()) {
            let t = lines[i].trim_start();
            let Some(rest) = t.strip_prefix(key) else {
                continue;
            };
            if rest.trim_start().starts_with('=') {
                let opens = t.trim_end().ends_with('[') || t.trim_end().ends_with('{');
                return Some((i, if opens { extent(lines, i) } else { i }));
            }
        }
    }
    None
}

/// The key a YAML line sets, with a list marker and quotes dropped.
fn yaml_key(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let t = t.strip_prefix("- ").unwrap_or(t).trim_start();
    let (key, rest) = t.split_once(':')?;
    if !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    Some(key.trim().trim_matches(|c| c == '"' || c == '\''))
}

/// A YAML key path: each segment a key nested under the one before.
fn resolve_yaml(lines: &[&str], symbol: &str) -> Option<(usize, usize)> {
    let (mut lo, mut hi) = (0, lines.len().checked_sub(1)?);
    let mut found = None;
    for seg in symbol.split('.') {
        if lo > hi {
            return None;
        }
        let hits = (lo..=hi).filter(|&i| !is_quiet(lines[i]) && yaml_key(lines[i]) == Some(seg));
        let at = shallowest(lines, hits)?;
        let own = indent(lines[at]);
        let listed = lines[at].trim_start().starts_with("- ");
        let mut end = hi + 1;
        for (j, line) in lines.iter().enumerate().take(hi + 1).skip(at + 1) {
            if is_quiet(line) {
                continue;
            }
            let ind = indent(line);
            let item = ind == own && !listed && line.trim_start().starts_with("- ");
            if ind <= own && !item {
                end = j;
                break;
            }
        }
        let last = last_loud(lines, at, end);
        found = Some((at, last));
        (lo, hi) = (at + 1, last);
    }
    found
}

/// The lines `symbol` names in the file at `path`, 1-based and inclusive, or `None` when the
/// file's language has it nowhere.
///
/// `Err` is a file in which no symbol can be named at all.
fn resolve(path: &str, text: &str, symbol: &str) -> Result<Option<(usize, usize)>, ()> {
    let lang = lang_of(path).ok_or(())?;
    let lines: Vec<&str> = text.lines().collect();
    let found = match lang {
        Lang::Toml => resolve_toml(&lines, symbol),
        Lang::Yaml => resolve_yaml(&lines, symbol),
        _ => resolve_code(lang, path, &lines, symbol),
    };
    Ok(found.map(|(a, b)| (lead(lang, &lines, a) + 1, b + 1)))
}

// ── Reading the documents ────────────────────────────────────────────────────

/// `line` with every code span blanked, byte for byte, so a link shown as an example is not
/// read as one. A label's own code span is blanked too, and its brackets are left.
fn mask_code(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = bytes.to_vec();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'`' {
            i += 1;
            continue;
        }
        let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
        let mut j = i + run;
        let mut close = None;
        while j < bytes.len() {
            if bytes[j] == b'`' {
                let r = bytes[j..].iter().take_while(|&&b| b == b'`').count();
                if r == run {
                    close = Some(j);
                    break;
                }
                j += r;
            } else {
                j += 1;
            }
        }
        match close {
            Some(c) => {
                for b in &mut out[i..c + run] {
                    if b.is_ascii() {
                        *b = b' ';
                    }
                }
                i = c + run;
            }
            None => i += run,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One citation of source, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    /// A relative link with a `#L` fragment.
    Positional,
    /// A relative link to a file, with a fragment that names something in it.
    Symbol { path: String, symbol: String },
    /// A permalink on this repository's host, at a commit, with a `#L` fragment.
    Pinned {
        commit: String,
        path: String,
        start: usize,
        end: usize,
    },
}

#[derive(Debug, Clone)]
struct Citation {
    /// The citing file, repo-relative, and the line the link is on.
    file: String,
    line: usize,
    /// The link's target exactly as written.
    written: String,
    kind: Kind,
}

static LINE_FRAGMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^L(\d+)(?:-L?(\d+))?$").expect("the line fragment pattern"));

static PERMALINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"{}/blob/([0-9A-Za-z._-]+)/([^\s)#>]+)#L(\d+)(?:-L?(\d+))?",
        regex::escape(HOST)
    ))
    .expect("the permalink pattern")
});

static LINK_TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\]\(<?([^)\s>]+)").expect("the link target pattern"));

/// `dir/../x` folded, `/`-separated, or `None` when it leaves the repository.
fn normalise(path: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            p => out.push(p),
        }
    }
    Some(out.join("/"))
}

/// Every citation of source in `text`, the Markdown of `file`.
fn citations_in(file: &str, text: &str) -> Vec<Citation> {
    let dir = file.rsplit_once('/').map_or("", |(d, _)| d);
    let mut out = Vec::new();
    let mut fence: Option<&str> = None;
    for (n, raw) in text.lines().enumerate() {
        let t = raw.trim_start();
        let mark = ["```", "~~~"].into_iter().find(|m| t.starts_with(m));
        match (fence, mark) {
            (None, Some(m)) => {
                fence = Some(m);
                continue;
            }
            (Some(open), Some(m)) if open == m => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            (None, None) => {}
        }
        let line = mask_code(raw);
        let cite = |written: &str, kind: Kind| Citation {
            file: file.to_string(),
            line: n + 1,
            written: written.to_string(),
            kind,
        };
        for c in PERMALINK.captures_iter(&line) {
            let start: usize = c[3].parse().unwrap_or(0);
            let end = c.get(4).map_or(start, |m| m.as_str().parse().unwrap_or(0));
            out.push(cite(
                &c[0],
                Kind::Pinned {
                    commit: c[1].to_string(),
                    path: c[2].to_string(),
                    start,
                    end,
                },
            ));
        }
        for c in LINK_TARGET.captures_iter(&line) {
            let target = &c[1];
            if target.contains("://") || target.starts_with('/') || target.starts_with("mailto:") {
                continue;
            }
            let Some((path, fragment)) = target.split_once('#') else {
                continue;
            };
            if path.is_empty() || fragment.is_empty() {
                continue;
            }
            if LINE_FRAGMENT.is_match(fragment) {
                out.push(cite(target, Kind::Positional));
                continue;
            }
            let Some(resolved) = normalise(&format!("{dir}/{path}")) else {
                continue;
            };
            out.push(cite(
                target,
                Kind::Symbol {
                    path: resolved,
                    symbol: fragment.to_string(),
                },
            ));
        }
    }
    out
}

/// Every citation of source in the scanned directories, read once.
fn citations() -> &'static [Citation] {
    static ALL: LazyLock<Vec<Citation>> = LazyLock::new(|| {
        let root = repo_root();
        let mut out = Vec::new();
        for prefix in SCANNED {
            for file in tracked_under(&root, prefix) {
                if !file.ends_with(".md") {
                    continue;
                }
                let text = std::fs::read_to_string(root.join(&file))
                    .unwrap_or_else(|e| panic!("{file} is unreadable: {e}"));
                out.extend(citations_in(&file, &text));
            }
        }
        out
    });
    &ALL
}

fn list(findings: &[String]) -> String {
    findings
        .iter()
        .map(|f| format!("  {f}"))
        .collect::<Vec<_>>()
        .join("\n")
}

// ── The gates ────────────────────────────────────────────────────────────────

/// A scan that sees nothing passes every assertion below. Both forms are in use here, so
/// either count at zero means the scan broke.
#[test]
fn the_scan_sees_both_forms() {
    let all = citations();
    let symbols = all
        .iter()
        .filter(|c| matches!(c.kind, Kind::Symbol { .. }))
        .count();
    let pins = all
        .iter()
        .filter(|c| matches!(c.kind, Kind::Pinned { .. }))
        .count();
    assert!(
        symbols > 0,
        "no symbol citation found: the scan is looking at nothing"
    );
    assert!(
        pins > 0,
        "no pinned citation found: the scan is looking at nothing"
    );
}

#[test]
fn no_citation_is_positional() {
    let found: Vec<String> = citations()
        .iter()
        .filter(|c| c.kind == Kind::Positional)
        .map(|c| format!("{}:{} — `{}`", c.file, c.line, c.written))
        .collect();
    assert!(
        found.is_empty(),
        "{} citation(s) name a line of today's tree, which the next edit above it moves:\n{}\n\
         Name the symbol instead, as `file.rs#symbol`: the site resolves it to its lines when \
         it is built. In an RFC that records what was true when it was written, pin the link \
         to a commit: `{HOST}/blob/<commit>/<path>#L<n>`.",
        found.len(),
        list(&found)
    );
}

/// The one way a symbol citation fails: the symbol is not in the file.
#[test]
fn every_cited_symbol_is_in_its_file() {
    let root = repo_root();
    let mut texts: BTreeMap<&str, Option<String>> = BTreeMap::new();
    let mut slugs: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut findings = Vec::new();
    let mut resolved = 0;
    for c in citations() {
        let Kind::Symbol { path, symbol } = &c.kind else {
            continue;
        };
        let text = texts
            .entry(path)
            .or_insert_with(|| std::fs::read_to_string(root.join(path)).ok());
        // A link to no file is the docs build's finding, and a page's own headings are
        // checked on the built site.
        let Some(text) = text else { continue };
        if path.starts_with("docs/") && path.ends_with(".md") {
            continue;
        }
        let at = format!("{}:{} — `{}`", c.file, c.line, c.written);
        if path.ends_with(".md") {
            let known = slugs.entry(path).or_insert_with(|| {
                headings(text)
                    .into_iter()
                    .map(|(_, _, slug)| slug)
                    .collect()
            });
            match known.iter().any(|s| s == symbol) {
                true => resolved += 1,
                false => findings.push(format!("{at}: {path} has no heading `#{symbol}`")),
            }
            continue;
        }
        match resolve(path, text, symbol) {
            Ok(Some(_)) => resolved += 1,
            Ok(None) => findings.push(format!("{at}: {path} defines no `{symbol}`")),
            Err(()) => findings.push(format!(
                "{at}: no symbol can be named in {path}. Cite the file without a fragment, or \
                 pin the link to a commit in an RFC"
            )),
        }
    }
    assert!(
        resolved > 0,
        "no symbol citation resolved: the scan is looking at nothing"
    );
    assert!(
        findings.is_empty(),
        "{} citation(s) name a symbol that is not in the file they cite. It was renamed, \
         removed or moved to another file: name it as it is now, and where it is now.\n{}",
        findings.len(),
        list(&findings)
    );
}

/// A pinned citation is true for as long as its commit is in history, so that is what is
/// held: the commit is an ancestor of this one, the file is in it, and the range is inside
/// the file there.
#[test]
fn every_pinned_citation_names_lines_that_exist_at_its_commit() {
    let root = repo_root();
    let mut in_history: BTreeMap<&str, bool> = BTreeMap::new();
    let mut lengths: BTreeMap<(&str, &str), Option<usize>> = BTreeMap::new();
    let mut findings = Vec::new();
    for c in citations() {
        let Kind::Pinned {
            commit,
            path,
            start,
            end,
        } = &c.kind
        else {
            continue;
        };
        let at = format!("{}:{} — `{}`", c.file, c.line, c.written);
        if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
            findings.push(format!(
                "{at}: `{commit}` is not a full commit id. A branch moves, and a short id can \
                 come to name two commits"
            ));
            continue;
        }
        let known = *in_history.entry(commit).or_insert_with(|| {
            git::succeeded(&root, &["merge-base", "--is-ancestor", commit, "HEAD"])
        });
        if !known {
            findings.push(format!("{at}: commit {commit} is not in this history"));
            continue;
        }
        let lines = *lengths.entry((commit, path)).or_insert_with(|| {
            let out = git::raw(&root, &["cat-file", "blob", &format!("{commit}:{path}")]);
            out.status
                .success()
                .then(|| String::from_utf8_lossy(&out.stdout).lines().count())
        });
        let Some(lines) = lines else {
            findings.push(format!("{at}: {path} is not a file at {}", &commit[..8]));
            continue;
        };
        if *start == 0 || end < start || *end > lines {
            findings.push(format!(
                "{at}: {path} has {lines} lines at {}",
                &commit[..8]
            ));
        }
    }
    assert!(
        findings.is_empty(),
        "{} pinned citation(s) name lines that are not there at the commit they pin:\n{}",
        findings.len(),
        list(&findings)
    );
}

/// A pin shows the code as it was, which is right for a record and wrong for a page a
/// reader takes as current.
#[test]
fn only_an_rfc_pins_a_citation() {
    let found: Vec<String> = citations()
        .iter()
        .filter(|c| matches!(c.kind, Kind::Pinned { .. }))
        .filter(|c| !c.file.starts_with(PINS_ALLOWED_UNDER))
        .map(|c| format!("{}:{} — `{}`", c.file, c.line, c.written))
        .collect();
    assert!(
        found.is_empty(),
        "{} citation(s) outside {PINS_ALLOWED_UNDER} are pinned to a commit. A page that \
         describes the code as it is names the symbol, as `file.rs#symbol`:\n{}",
        found.len(),
        list(&found)
    );
}

// ── The resolver, and the scan ───────────────────────────────────────────────

#[derive(serde::Deserialize)]
struct CaseFile {
    file: String,
    text: Vec<String>,
    cases: Vec<Case>,
}

#[derive(serde::Deserialize)]
struct Case {
    symbol: String,
    range: Option<(usize, usize)>,
}

/// The table `symbol-citations.ts` is held to as well, by `test/symbol-citations.mjs`. One
/// table read twice is what keeps the gate and the site from disagreeing about a symbol.
#[test]
fn the_resolver_agrees_with_the_shared_cases() {
    let path = repo_root().join(CASES);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} is unreadable: {e}", path.display()));
    let files: Vec<CaseFile> = serde_json::from_str(&raw).expect("the shared cases parse");
    let mut wrong = Vec::new();
    let mut checked = 0;
    for f in &files {
        let text = f.text.join("\n");
        for c in &f.cases {
            checked += 1;
            let got = resolve(&f.file, &text, &c.symbol).unwrap_or(None);
            if got != c.range {
                wrong.push(format!(
                    "{}#{}: expected {:?}, resolved {:?}",
                    f.file, c.symbol, c.range, got
                ));
            }
        }
    }
    assert!(checked > 30, "only {checked} shared cases were read");
    assert!(wrong.is_empty(), "{}", list(&wrong));
}

#[test]
fn a_file_with_no_resolver_has_no_symbol() {
    assert_eq!(resolve("a/b.json", "{}", "key"), Err(()));
    assert_eq!(resolve("a/b.rs", "fn key() {}", "key"), Ok(Some((1, 1))));
}

fn kinds(file: &str, text: &str) -> Vec<Kind> {
    citations_in(file, text)
        .into_iter()
        .map(|c| c.kind)
        .collect()
}

fn host(rest: &str) -> String {
    format!("{HOST}{rest}")
}

#[test]
fn each_written_form_is_read_as_what_it_is() {
    let sym = |path: &str, symbol: &str| Kind::Symbol {
        path: path.to_string(),
        symbol: symbol.to_string(),
    };
    assert_eq!(
        kinds("docs/rfcs/a.md", "See [`f`](../../src/x.rs#L12-L19)."),
        vec![Kind::Positional]
    );
    assert_eq!(
        kinds("docs/rfcs/a.md", "See [`f`](../../src/x.rs#Type::f)."),
        vec![sym("src/x.rs", "Type::f")]
    );
    assert_eq!(
        kinds(
            "docs/a.md",
            "See [the rule](../yidam/prelude/GRAPH.md#edges)."
        ),
        vec![sym("yidam/prelude/GRAPH.md", "edges")]
    );
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let pinned = format!(
        "See [`x.rs:3-4`]({}).",
        host(&format!("/blob/{sha}/src/x.rs#L3-L4"))
    );
    assert_eq!(
        kinds("docs/rfcs/a.md", &pinned),
        vec![Kind::Pinned {
            commit: sha.to_string(),
            path: "src/x.rs".to_string(),
            start: 3,
            end: 4
        }]
    );
    // A branch is read as a pin, so that the pin gate can refuse it.
    let branch = format!("See [x]({}).", host("/blob/main/src/x.rs#L3"));
    assert!(matches!(
        kinds("docs/rfcs/a.md", &branch)[..],
        [Kind::Pinned { ref commit, .. }] if commit == "main"
    ));
}

#[test]
fn a_link_shown_as_an_example_is_not_a_citation() {
    assert!(kinds("docs/a.md", "Write ``[`f`](../x.rs#L12)`` and not more.").is_empty());
    assert!(kinds("docs/a.md", "```markdown\n[`f`](../x.rs#L12)\n```\n").is_empty());
    assert!(kinds("docs/a.md", "A page link, [here](other.md), cites nothing.").is_empty());
    assert!(kinds("docs/a.md", "So does [this](#a-heading-on-this-page).").is_empty());
}
