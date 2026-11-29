//! No component and no exported page reads a primitive colour (#1804).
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
//! `yidam/design/components/` and `yidam/cli/assets/web/`, with comments blanked. A name is
//! matched whole, so `--ink-50` does not fire on `--ink-500`, and wherever it appears, not
//! only inside `var(…)`, so `getPropertyValue('--gold-500')` counts.
//!
//! A read that is right in both sets goes in [`EXCEPTIONS`] with the reason. An entry that
//! matches no read fails too: an exception outliving the code it excused would otherwise
//! excuse the next thing that reads the same token.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::design_tokens::{css_code_only, declarations};
use crate::common;

/// Where a primitive may not be read.
const SCANNED: &[&str] = &["yidam/design/components", "yidam/cli/assets/web"];

const EXTENSIONS: &[&str] = &["js", "jsx", "ts", "tsx", "css", "html"];

/// `(file, token, reason)`: a primitive read that is right in the light and the dark set.
///
/// Empty on purpose. The two always-fixed values the components have, the dialog's scrim and
/// the switch's thumb, are not primitive tokens, and say why beside the value.
const EXCEPTIONS: &[(&str, &str, &str)] = &[];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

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

/// Each read of a primitive in `text`, as `(line, token)`. Comments are blanked first.
fn primitive_reads(text: &str, primitives: &BTreeSet<String>) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in css_code_only(text).lines().enumerate() {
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
                out.push((i + 1, name));
            }
        }
    }
    out
}

/// `(relative path, text)` for every scanned file.
fn scanned_files() -> Vec<(String, String)> {
    let root = repo_root();
    let mut out = Vec::new();
    for dir in SCANNED {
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
    assert!(
        out.len() > 25,
        "only {} files under {SCANNED:?}; the walk is looking at the wrong tree",
        out.len()
    );
    out
}

#[test]
fn no_component_or_exported_page_reads_a_primitive_colour() {
    let prims = primitives();
    let mut offenders = Vec::new();
    let mut used: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (rel, text) in scanned_files() {
        for (line, name) in primitive_reads(&text, &prims) {
            if let Some((f, t, _)) = EXCEPTIONS.iter().find(|(f, t, _)| *f == rel && *t == name) {
                *used.entry((f, t)).or_default() += 1;
            } else {
                offenders.push(format!("  {rel}:{line}: {name}"));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these read a primitive colour, which has the same value in the light and the dark \
         set, so beside a semantic token it keeps its light value on a dark ground. Read the \
         role instead (`--surface-*`, `--text-*`, `--border-*`, `--action-*`, `--status-*`, \
         `--tone-*`), or add one to `tokens/semantic.css` with a value in both sets. If the \
         primitive is right in both, add it to EXCEPTIONS with the reason:\n{}",
        offenders.join("\n")
    );
    let stale: Vec<String> = EXCEPTIONS
        .iter()
        .filter(|(f, t, _)| !used.contains_key(&(*f, *t)))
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
