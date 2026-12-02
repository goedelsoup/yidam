//! No component and no exported page reads a primitive colour (#1804), and the docs site's
//! stylesheet reads one only where it gives a theme its values.
//!
//! The dark set (#1683) redefines the semantic tokens and leaves the primitives alone, so a
//! primitive means one colour in both sets. A component that paints `--ink-100` under
//! `--text-secondary` keeps its light ground in dark and gets light text on it. Eight
//! components and the exported page's minimap did exactly that, and nothing said so: the
//! token resolves, the page renders, and `no_surface_declares_a_raw_colour` only reads hex.
//!
//! A primitive here is a token `tokens/colors.css` declares with a colour *literal*. That is
//! derived from the file rather than listed, so the next family added there is covered the
//! moment it lands, and so are the claim-triad roots (`--verified-bg`, `--open-fg-dark`)
//! that look like roles and carry one value each. The roles that do have a dark value are
//! `--status-*`, `--tone-*` and the rest of `semantic.css`.
//!
//! Scanned: every `.js`, `.jsx`, `.ts`, `.tsx`, `.css` and `.html` file under
//! `yidam/design/components/`, `yidam/cli/assets/web/` and `yidam/web/docs/src/styles/`,
//! with comments blanked. A name is matched whole, so `--ink-50` does not fire on
//! `--ink-500`, and wherever it appears, not only inside `var(…)`, so
//! `getPropertyValue('--gold-500')` counts. The guideline previews
//! (`yidam/design/guidelines/*.card.html`) are not scanned: most of their reads are swatches
//! that exist to show a primitive.
//!
//! The docs stylesheet sets its dark theme in one block and its light theme in another, and
//! inside those a primitive is the right thing to name: that is where a role gets its value
//! for each ground. So under [`THEMED`], and only there, a read directly inside a theme block
//! is allowed. A theme block is a top-level rule whose whole selector list is drawn from one
//! entry of [`THEME_SELECTORS`]: `:root` and `::backdrop` for dark, `[data-theme='light']`
//! for light, compared after whitespace is collapsed. A list that mixes the two themes, or
//! names anything else (`:root .x`, `:root:not(…)`, `[data-theme="light"]` with double
//! quotes), is not a theme block. A read in a block nested anywhere (`@media`, `@supports`,
//! a nested rule inside a theme block) is reported, even when the nested block's selector is
//! a theme selector: a theme set under a condition is a third set, and widening the rule to
//! it is a decision for whoever adds one. Braces inside strings are not parsed as strings;
//! the stylesheet has none.
//!
//! A read that is right in both sets goes in [`EXCEPTIONS`] with the reason. An entry that
//! matches no read fails too: an exception outliving the code it excused would otherwise
//! excuse the next thing that reads the same token.

use std::collections::{BTreeMap, BTreeSet};

use super::design_tokens::{css_code_only, declarations};
use crate::common;
use crate::common::repo_root;

/// Where a primitive may not be read.
const SCANNED: &[&str] = &["yidam/design/components", "yidam/cli/assets/web"];

/// Where a primitive may be read only directly inside a theme block.
const THEMED: &[&str] = &["yidam/web/docs/src/styles"];

/// The stylesheet under [`THEMED`] that sets the docs site's two themes.
const DOCS_STYLESHEET: &str = "yidam/web/docs/src/styles/custom.css";

/// `(theme, selectors)`: a top-level rule whose selector list is drawn wholly from one entry
/// is that theme's block. Starlight's dark theme is its default, on `:root` and `::backdrop`;
/// its light theme is on `[data-theme='light']`.
const THEME_SELECTORS: &[(&str, &[&str])] = &[
    ("dark", &[":root", "::backdrop"]),
    ("light", &["[data-theme='light']"]),
];

const EXTENSIONS: &[&str] = &["js", "jsx", "ts", "tsx", "css", "html"];

/// `(file, token, reason)`: a primitive read that is right in the light and the dark set.
///
/// Empty on purpose. The two always-fixed values the components have, the dialog's scrim and
/// the switch's thumb, are not primitive tokens, and say why beside the value.
const EXCEPTIONS: &[(&str, &str, &str)] = &[];

fn is_colour_literal(value: &str) -> bool {
    ["#", "oklch(", "rgb(", "rgba(", "hsl(", "hsla("]
        .iter()
        .any(|p| value.starts_with(p))
}

/// Every token `colors.css` gives a colour literal.
fn primitives() -> BTreeSet<String> {
    let path = repo_root().join("yidam/design/tokens/colors.css");
    let css = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let found: BTreeSet<String> = declarations(&css)
        .into_iter()
        .filter(|(_, v)| is_colour_literal(v))
        .map(|(k, _)| k)
        .collect();
    assert!(
        found.len() > 80 && found.contains("--ink-900") && found.contains("--gold-500"),
        "only {} primitive colours parsed from colors.css; the scan below would be vacuous",
        found.len()
    );
    found
}

/// Each read of a primitive in `code`, as `(line, byte offset, token)`. `code` has its
/// comments blanked already.
fn primitive_reads_in_code(
    code: &str,
    primitives: &BTreeSet<String>,
) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut line_start = 0;
    for (i, line) in code.split('\n').enumerate() {
        let mut from = 0;
        while let Some(at) = line[from..].find("--") {
            let start = from + at;
            let name: String = line[start..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            from = start + name.len().max(2);
            // A longer name sharing a prefix is a different token: `--ink-500` is not `--ink-50`.
            if primitives.contains(&name) {
                out.push((i + 1, line_start + start, name));
            }
        }
        line_start += line.len() + 1;
    }
    out
}

/// Each read of a primitive in `text`, as `(line, token)`. Comments are blanked first.
fn primitive_reads(text: &str, primitives: &BTreeSet<String>) -> Vec<(usize, String)> {
    primitive_reads_in_code(&css_code_only(text), primitives)
        .into_iter()
        .map(|(line, _, name)| (line, name))
        .collect()
}

/// The theme a top-level selector list belongs to, if it is drawn wholly from one entry of
/// [`THEME_SELECTORS`].
fn theme_of(selector_list: &str) -> Option<&'static str> {
    let items: Vec<String> = selector_list
        .split(',')
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    if items.iter().any(String::is_empty) {
        return None;
    }
    THEME_SELECTORS
        .iter()
        .find(|(_, allowed)| items.iter().all(|i| allowed.contains(&i.as_str())))
        .map(|(theme, _)| *theme)
}

/// For each byte of `code`, the theme whose block it sits directly inside, if any. A byte
/// inside a block nested in a theme block, or inside any block under an at-rule, has none.
fn theme_at_each_byte(code: &str) -> Vec<Option<&'static str>> {
    let mut out = Vec::with_capacity(code.len());
    // One entry per open block: the theme it gives its declarations, if it is a theme block.
    let mut open: Vec<Option<&'static str>> = Vec::new();
    // The top-level prelude read since the last `}` or `;` at depth 0.
    let mut prelude = String::new();
    for c in code.chars() {
        let here = match open.as_slice() {
            [only] => *only,
            _ => None,
        };
        match c {
            '{' => {
                let theme = if open.is_empty() {
                    theme_of(prelude.trim())
                } else {
                    None
                };
                prelude.clear();
                open.push(theme);
            }
            '}' => {
                open.pop();
                prelude.clear();
            }
            ';' if open.is_empty() => prelude.clear(),
            _ if open.is_empty() => prelude.push(c),
            _ => {}
        }
        out.extend(std::iter::repeat_n(here, c.len_utf8()));
    }
    out
}

/// What a scan of a themed stylesheet found.
#[derive(Debug, Default, PartialEq)]
struct ThemedScan {
    /// `(line, token)` for each read outside a theme block.
    outside: Vec<(usize, String)>,
    /// How many reads sat inside each theme's block.
    inside: BTreeMap<&'static str, usize>,
}

/// The primitive reads in `text`, split by whether a theme block holds them.
fn themed_reads(text: &str, primitives: &BTreeSet<String>) -> ThemedScan {
    let code = css_code_only(text);
    let themes = theme_at_each_byte(&code);
    let mut scan = ThemedScan::default();
    for (line, at, name) in primitive_reads_in_code(&code, primitives) {
        match themes.get(at).copied().flatten() {
            Some(theme) => *scan.inside.entry(theme).or_default() += 1,
            None => scan.outside.push((line, name)),
        }
    }
    scan
}

/// `(relative path, text)` for every file with a scanned extension under `dirs`.
fn files_under(dirs: &[&str]) -> Vec<(String, String)> {
    let root = repo_root();
    let mut out = Vec::new();
    for dir in dirs {
        for entry in common::repo_walk(&root.join(dir)) {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if !entry.file_type().is_file() || !EXTENSIONS.contains(&ext) {
                continue;
            }
            let rel = path
                .strip_prefix(&root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            let text = std::fs::read_to_string(path).unwrap_or_default();
            out.push((rel, text));
        }
    }
    out.sort();
    out
}

/// `(relative path, text)` for every file under [`SCANNED`].
fn scanned_files() -> Vec<(String, String)> {
    let out = files_under(SCANNED);
    assert!(
        out.len() > 25,
        "only {} files under {SCANNED:?}; the walk is looking at the wrong tree",
        out.len()
    );
    out
}

/// `(relative path, text)` for every file under [`THEMED`].
fn themed_files() -> Vec<(String, String)> {
    let out = files_under(THEMED);
    assert!(
        out.iter().any(|(rel, _)| rel == DOCS_STYLESHEET),
        "{DOCS_STYLESHEET} is not among the {} files under {THEMED:?}; the walk is looking at \
         the wrong tree, or the stylesheet moved and this gate must follow it",
        out.len()
    );
    out
}

/// `(file, line, token)`: one primitive read, where it is.
type FileRead = (String, usize, String);

/// Each read under [`SCANNED`].
fn scanned_reads(prims: &BTreeSet<String>) -> Vec<FileRead> {
    let mut out = Vec::new();
    for (rel, text) in scanned_files() {
        for (line, name) in primitive_reads(&text, prims) {
            out.push((rel.clone(), line, name));
        }
    }
    out
}

/// `(file, line, token)` for each read under [`THEMED`] that no theme block holds, and how
/// many reads each theme's blocks hold.
fn themed_reads_outside(
    prims: &BTreeSet<String>,
) -> (Vec<FileRead>, BTreeMap<&'static str, usize>) {
    let mut out = Vec::new();
    let mut inside = BTreeMap::new();
    for (rel, text) in themed_files() {
        // Only a stylesheet has theme blocks; anything else here gets no allowance.
        let scan = if rel.ends_with(".css") {
            themed_reads(&text, prims)
        } else {
            ThemedScan {
                outside: primitive_reads(&text, prims),
                ..ThemedScan::default()
            }
        };
        for (theme, n) in scan.inside {
            *inside.entry(theme).or_default() += n;
        }
        for (line, name) in scan.outside {
            out.push((rel.clone(), line, name));
        }
    }
    (out, inside)
}

/// The reads no exception covers, formatted, and the exceptions that covered one.
fn unexcused(reads: &[FileRead]) -> (Vec<String>, BTreeSet<(&str, &str)>) {
    let mut offenders = Vec::new();
    let mut used = BTreeSet::new();
    for (rel, line, name) in reads {
        if let Some((f, t, _)) = EXCEPTIONS.iter().find(|(f, t, _)| f == rel && t == name) {
            used.insert((*f, *t));
        } else {
            offenders.push(format!("  {rel}:{line}: {name}"));
        }
    }
    (offenders, used)
}

#[test]
fn no_component_or_exported_page_reads_a_primitive_colour() {
    let (offenders, _) = unexcused(&scanned_reads(&primitives()));
    assert!(
        offenders.is_empty(),
        "these read a primitive colour, which has the same value in the light and the dark \
         set, so beside a semantic token it keeps its light value on a dark ground. Read the \
         role instead (`--surface-*`, `--text-*`, `--border-*`, `--action-*`, `--status-*`, \
         `--tone-*`), or add one to `tokens/semantic.css` with a value in both sets. If the \
         primitive is right in both, add it to EXCEPTIONS with the reason:\n{}",
        offenders.join("\n")
    );
}

#[test]
fn the_docs_stylesheet_reads_a_primitive_colour_only_in_a_theme_block() {
    let (outside, inside) = themed_reads_outside(&primitives());
    let (offenders, _) = unexcused(&outside);
    assert!(
        offenders.is_empty(),
        "these read a primitive colour outside the docs site's two theme blocks (top-level \
         `:root`/`::backdrop` for dark, `[data-theme='light']` for light), so they paint one \
         colour on both grounds. Name a role here instead and give it a value inside each \
         theme block. If the primitive is right in both, add it to EXCEPTIONS with the \
         reason:\n{}",
        offenders.join("\n")
    );
    // Not vacuous: each theme's block was recognised and holds the reads that set its roles.
    for (theme, _) in THEME_SELECTORS {
        assert!(
            inside.get(theme).copied().unwrap_or(0) > 10,
            "primitive reads inside the theme blocks of {DOCS_STYLESHEET}: {inside:?}. Its \
             {theme} block was not recognised; its selector may have changed, and \
             THEME_SELECTORS with it"
        );
    }
    assert!(
        inside.values().sum::<usize>() > 30,
        "only {inside:?} primitive reads inside the theme blocks of {DOCS_STYLESHEET}; the \
         block parse is reading the wrong thing"
    );
}

#[test]
fn every_exception_matches_a_read() {
    let prims = primitives();
    let mut reads = scanned_reads(&prims);
    reads.extend(themed_reads_outside(&prims).0);
    let (_, used) = unexcused(&reads);
    let stale: Vec<String> = EXCEPTIONS
        .iter()
        .filter(|(f, t, _)| !used.contains(&(*f, *t)))
        .map(|(f, t, why)| format!("  {f}: {t} ({why})"))
        .collect();
    assert!(
        stale.is_empty(),
        "these exceptions match no read, so they excuse nothing today and would excuse the \
         next thing that reads the token. Delete them:\n{}",
        stale.join("\n")
    );
}

#[test]
fn every_exception_says_why() {
    for (file, token, reason) in EXCEPTIONS {
        assert!(
            reason.split_whitespace().count() >= 5,
            "the exception for {token} in {file} needs a reason, not a label"
        );
    }
}

#[test]
fn the_scan_reads_whole_names_outside_comments() {
    let prims: BTreeSet<String> = ["--ink-50", "--gold-500"].map(String::from).into();
    let text = "\
// --gold-500 in a comment is history
const a = 'var(--ink-500)';
const b = getComputedStyle(el).getPropertyValue('--gold-500');
const c = { background: 'var(--ink-50)' };
";
    assert_eq!(
        primitive_reads(text, &prims),
        vec![(3, "--gold-500".to_string()), (4, "--ink-50".to_string())]
    );
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|n| n.to_string()).collect()
}

#[test]
fn a_read_inside_either_theme_block_is_allowed() {
    let text = "\
:root,
::backdrop {
  --role: var(--ink-700);
}
[data-theme='light'] {
  --role: var(--ink-200);
  --other: var(--gold-500);
}
:root { --font: serif; }
";
    let scan = themed_reads(text, &names(&["--ink-700", "--ink-200", "--gold-500"]));
    assert_eq!(scan.outside, vec![]);
    assert_eq!(scan.inside, BTreeMap::from([("dark", 1), ("light", 2)]));
}

#[test]
fn a_read_after_the_block_closes_is_reported_on_its_line() {
    let text = "\
@import \"tokens.css\";
[data-theme='light'] { --role: var(--ink-200); }
.x { color: var(--ink-200); }
.y {
  border: 1px solid var(--gold-500);
}
";
    let scan = themed_reads(text, &names(&["--ink-200", "--gold-500"]));
    assert_eq!(
        scan.outside,
        vec![(3, "--ink-200".to_string()), (5, "--gold-500".to_string())]
    );
    assert_eq!(scan.inside, BTreeMap::from([("light", 1)]));
}

#[test]
fn a_selector_that_only_contains_a_theme_selector_is_not_a_theme_block() {
    let text = "\
:root .x { color: var(--ink-200); }
:root:not([data-theme]) { --a: var(--ink-200); }
:root, .x { --a: var(--ink-200); }
:root, [data-theme='light'] { --a: var(--ink-200); }
[data-theme=\"light\"] { --a: var(--ink-200); }
";
    let scan = themed_reads(text, &names(&["--ink-200"]));
    let lines: Vec<usize> = scan.outside.iter().map(|(l, _)| *l).collect();
    assert_eq!(lines, vec![1, 2, 3, 4, 5]);
    assert!(scan.inside.is_empty());
}

#[test]
fn a_comment_with_braces_or_a_primitive_does_not_move_the_blocks() {
    let text = "\
/* --ink-200 } { :root { */
:root {
  /* a } here would close the block if comments were read */
  --a: var(--ink-700);
}
/* [data-theme='light'] { */
.x { color: var(--ink-200); }
";
    let scan = themed_reads(text, &names(&["--ink-200", "--ink-700"]));
    assert_eq!(scan.outside, vec![(7, "--ink-200".to_string())]);
    assert_eq!(scan.inside, BTreeMap::from([("dark", 1)]));
}

#[test]
fn a_read_in_a_nested_block_is_reported() {
    let text = "\
@media (prefers-color-scheme: dark) {
  :root { --a: var(--ink-700); }
}
:root {
  --a: var(--ink-700);
  & .x { color: var(--ink-200); }
  --b: var(--ink-200);
}
";
    let scan = themed_reads(text, &names(&["--ink-200", "--ink-700"]));
    assert_eq!(
        scan.outside,
        vec![(2, "--ink-700".to_string()), (6, "--ink-200".to_string())]
    );
    assert_eq!(scan.inside, BTreeMap::from([("dark", 2)]));
}
