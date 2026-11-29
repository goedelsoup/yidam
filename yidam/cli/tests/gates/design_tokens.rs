//! One palette, and every surface reads it rather than a copy of it.
//!
//! `yidam/design/tokens/*.css` had two consumers and neither imported it (#465). The docs
//! site retyped the hex values into Starlight's variable slots with the token name in a
//! trailing comment; the CLI's web agent retyped a subset into a `:root` block whose own
//! first line called it a subset. Three copies, kept in step by nothing.
//!
//! They had not stayed in step. Ten of the CLI copy's twenty-four values no longer matched
//! the source, and `--inference-*` and `--open-*` had **swapped colour families**: an
//! exported corpus showed inference in blue and open questions in amber while every other
//! surface said the reverse. The web agent's own `DESIGN.md` had specified
//! `--status-{verified,inference,open}-*` from the start. Nothing made it so.
//!
//! What this file checks is that the collapse holds. The lint that reads JSX is a separate
//! job — oxlint parses JavaScript and the two drifted consumers are CSS, which it cannot
//! read at all, so the CSS side is guarded here instead.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::common;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = repo_root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} unreadable: {e}", p.display()))
}

const DESIGN: &str = "yidam/design";

/// CSS with `/* … */` blocks blanked, line structure preserved.
///
/// Necessary, and found the way these are found: the first version of this file scanned raw
/// text and failed on its own prose. `#465` in a header comment read as a colour, and a
/// `var(--…)` in a sentence explaining the rule read as a dangling token. A guard that
/// grades comments is the mirror of #461's guard that was *satisfied* by one — the same
/// mistake seen from the other side.
///
/// Newlines survive so reported line numbers stay true.
pub(super) fn css_code_only(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut chars = css.char_indices().peekable();
    let mut in_comment = false;
    let mut in_line_comment = false;
    while let Some((i, c)) = chars.next() {
        if in_line_comment {
            if c == '\n' {
                in_line_comment = false;
                out.push('\n');
            }
            continue;
        }
        if !in_comment && c == '/' && css[i..].starts_with("/*") {
            in_comment = true;
            chars.next();
            continue;
        }
        // `//` too: the scanned set is no longer only CSS, and `.astro` frontmatter and
        // `.jsx` both comment with it. The `:` guard keeps `https://` out of it — a comment
        // stripper that ate the rest of a line after a url would blank real declarations.
        if !in_comment && c == '/' && css[i..].starts_with("//") && !out.ends_with(':') {
            in_line_comment = true;
            chars.next();
            continue;
        }
        if in_comment {
            if c == '*' && css[i..].starts_with("*/") {
                in_comment = false;
                chars.next();
            } else if c == '\n' {
                out.push('\n');
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// `--name: value` declarations in a stylesheet, first definition winning.
pub(super) fn declarations(css: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in css_code_only(css).lines() {
        let line = line.trim();
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if !name.starts_with("--") {
            continue;
        }
        out.entry(name.to_string())
            .or_insert_with(|| value.trim().trim_end_matches(';').trim().to_string());
    }
    out
}

/// Every token the design system declares.
fn source_tokens() -> BTreeMap<String, String> {
    let dir = repo_root().join(DESIGN).join("tokens");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("yidam/design/tokens is readable")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "css"))
        .collect();
    files.sort();
    let mut out = BTreeMap::new();
    for f in files {
        for (k, v) in declarations(&std::fs::read_to_string(&f).expect("token file")) {
            out.entry(k).or_insert(v);
        }
    }
    assert!(
        out.len() > 100,
        "only {} tokens parsed from yidam/design/tokens; every assertion below would be \
         vacuous",
        out.len()
    );
    out
}

/// File types that can hold a token reference and are worth reading for one.
///
/// `.css` was the whole list, and the comment below it said P6's quality pages would be
/// "covered the moment they use the palette". They were not: those pages are `.astro` and the
/// components they render are `.jsx`, and neither was ever opened here. The adherence lint
/// reads the JSX — but only for a raw hex, never for a token that does not exist, since the
/// roster it once used for that was the fourth copy of the palette and #465 deleted it. So a
/// `var(--ink-90)` in a component resolved to nothing, rendered unstyled, and passed both
/// gates. A discovered set that discovers the wrong file types is a roster with extra steps.
///
/// `ts` and `tsx` arrived with #611, before anything stood in the hole they left. A React
/// island written in TypeScript could spell a colour freely and nothing here opened it — and
/// the web editor's islands were `.jsx` *because two of their own comments said this list read
/// `jsx` and not `tsx`*. That is the roster again wearing a convention: the constraint lived in
/// prose, enforced by whoever remembered it, and the extension of the next island is not
/// something this gate should have an opinion about. Both comments now say so.
///
/// `ts` as well as `tsx`, because CSS does not need JSX around it. The extension's webview
/// stylesheet is a template literal in `yidam/editors/vscode/src/neighborhood.ts` spending
/// twenty token references, nine of them the palette's, and no gate in this repository had
/// ever read it. See [`HOST_PREFIXES`] for what reading it costs.
const CONSUMER_EXTENSIONS: &[&str] = &["astro", "css", "jsx", "ts", "tsx"];

/// Token families the *host* declares, which a consumer may reference and this repository
/// cannot.
///
/// One family, and it arrived with `ts` in [`CONSUMER_EXTENSIONS`]. A webview is loaded by VS
/// Code, which injects a custom property per theme colour into the document it serves, so
/// `neighborhood.ts` legitimately spends `--space-4` from the palette and
/// `--vscode-editor-background` from the editor. Eleven of the latter. Without this the
/// dangling check would be right about the mechanism — nothing here declares them — and wrong
/// about the failure, since they resolve at run time in the only place that file is ever
/// loaded.
///
/// A prefix rather than a roster of names, because the set is VS Code's and moves with their
/// releases. It stays one narrow prefix because the exemption is the dangerous kind: every
/// `--vscode-…` is now unread here, a typo inside that family resolves to nothing in silence,
/// and a token *this* repository declares must never be given a host's prefix. #591 owns the
/// larger question of whether that surface should be spending the palette at all.
const HOST_PREFIXES: &[&str] = &["--vscode-"];

/// Surfaces outside the design system that consume its tokens — discovered, not listed.
///
/// A consumer is any file of a [`CONSUMER_EXTENSIONS`] type outside `yidam/design/` that
/// references a token the system declares. The next UI kit is covered the moment it uses the
/// palette, which is the point: a roster here would stop covering whatever came next.
///
/// The test used to be `--ink-` or `--gold-`, and that is a roster too — of two families out
/// of nine. `semantic.css` exists precisely so a surface says `--text-primary` rather than
/// naming an ink, and the design system's own guidance is to use it; so the recommended way
/// to consume the palette was the way that made a file invisible here. Every quality page
/// #467 added was a consumer this function did not return.
fn consumer_stylesheets() -> Vec<(String, String)> {
    let declared = source_tokens();
    let mut out = Vec::new();
    for entry in common::repo_walk(&repo_root()) {
        let path = entry.path();
        let is_consumer_type = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| CONSUMER_EXTENSIONS.contains(&e));
        if !entry.file_type().is_file() || !is_consumer_type {
            continue;
        }
        let rel = path
            .strip_prefix(repo_root())
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if rel.starts_with(DESIGN) {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if references(&text).any(|name| declared.contains_key(&name)) {
            out.push((rel, text));
        }
    }
    out.sort();
    out
}

/// Every `var(--name)` in a file, comments included — detection is deliberately broad, and
/// the assertions below strip comments before grading anything.
fn references(text: &str) -> impl Iterator<Item = String> + '_ {
    let mut rest = text;
    std::iter::from_fn(move || loop {
        let at = rest.find("var(--")?;
        let after = &rest[at + 4..];
        let name: String = after
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '-')
            .collect();
        rest = &after[name.len()..];
        if !name.is_empty() {
            return Some(name);
        }
    })
}

/// No surface spells a colour, inside the design system or outside it.
///
/// This is the copy-prevention, and it is deliberately about *hex* rather than about every
/// literal: a stylesheet may reasonably say `3px` or `50%`, and may not reasonably decide
/// what colour gold is. Every copy this phase collapsed was a colour copy.
///
/// It covered only the consumers until #512, and the system's own components held twenty
/// hand-spelled colours — eleven copies of one red. The exclusion that let them through was
/// right for `tokens/`, which legitimately holds values, and wrong for everything else in
/// the directory; `system_surfaces()` already draws that line for the dangling check, so
/// this uses the same set rather than a second opinion about where the palette lives.
///
/// The comment stripping is load-bearing here in a way it was not before. `#464` and `#467`
/// are issue numbers, this repository's prose is full of them, and one sits in a
/// `CoverageBar.jsx` comment. A scan that read them would report four false colours in the
/// files it was newly pointed at, and a check whose first run is mostly noise is a check
/// somebody turns off.
#[test]
fn no_surface_declares_a_raw_colour() {
    let mut surfaces = consumer_stylesheets();
    assert!(
        !surfaces.is_empty(),
        "no stylesheet outside yidam/design references the palette. Either both consumers \
         stopped using the design system, or this test is looking at the wrong tree — and \
         either way it is now asserting nothing."
    );
    surfaces.extend(system_surfaces());

    let mut offenders = Vec::new();
    for (rel, text) in &surfaces {
        // Comments may name a colour — this file's own header does. Declarations may not.
        let stripped = css_code_only(text);
        for (i, code) in stripped.lines().enumerate() {
            if !code.contains(':') {
                continue;
            }
            for (idx, c) in code.char_indices() {
                if c != '#' {
                    continue;
                }
                let hex: String = code[idx + 1..]
                    .chars()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .collect();
                if (3..=8).contains(&hex.len()) {
                    offenders.push(format!("  {rel}:{}: #{hex}", i + 1));
                }
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "these declare a colour instead of referencing one. That is how the palette came to \
         have three copies, how two evidence-tag colour families ended up transposed between \
         them, and how the design system's own danger red came to be spelled eleven times by \
         hand:\n{}\n\nIf the value is genuinely new, it belongs in `tokens/colors.css` as a \
         family and in `tokens/semantic.css` as a role — which is what a component then asks \
         for by name.",
        offenders.join("\n")
    );
}

/// The design system's own surfaces, which the consumer scan deliberately excludes.
///
/// `consumer_stylesheets` skips `yidam/design/` because the token files legitimately *hold*
/// colour values and the copy checks would grade the source as a copy of itself. The dangling
/// check has no such reason, and skipping these left the system's own components unguarded: a
/// `var(--run-pased-fill)` in a component under `components/` rendered unstyled and passed
/// every gate, which is the same failure as a consumer's dangling token seen from inside.
///
/// Components and `styles.css` only. The `.card.html` previews and the two interface
/// prototypes beside them are design-tool output rather than shipped surfaces, and a roster
/// of dangling references in a prototype is noise this check would then be read past.
fn system_surfaces() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let root = repo_root().join(DESIGN);
    for entry in common::repo_walk(&root) {
        let path = entry.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !entry.file_type().is_file() || !CONSUMER_EXTENSIONS.contains(&ext) {
            continue;
        }
        let rel = path
            .strip_prefix(repo_root())
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let inside = rel
            .strip_prefix(DESIGN)
            .unwrap_or("")
            .trim_start_matches('/');
        if !(inside.starts_with("components/") || inside == "styles.css") {
            continue;
        }
        out.push((rel, std::fs::read_to_string(path).unwrap_or_default()));
    }
    assert!(
        out.len() > 15,
        "only {} design-system surfaces found; the walk is looking at the wrong tree",
        out.len()
    );
    out.sort();
    out
}

/// Every token a consumer references exists at the source.
///
/// The other direction, and the one that fails on a rename: `var(--ink-900)` against a
/// palette that no longer declares `--ink-900` resolves to nothing, and CSS says nothing
/// about it. The page renders unstyled and the build stays green.
///
/// Two exemptions, and they are not the same kind. A *local* declaration is checked in the
/// file that makes it, so nothing is taken on trust. A [`HOST_PREFIXES`] family is taken
/// entirely on trust — the declaration is somewhere this repository cannot read — which is
/// why that list is one prefix long and why adding to it is a decision rather than a fix.
#[test]
fn every_token_a_consumer_uses_is_declared_at_the_source() {
    let source = source_tokens();
    let mut dangling = Vec::new();
    let mut surfaces = consumer_stylesheets();
    surfaces.extend(system_surfaces());
    for (rel, text) in surfaces {
        let stripped = css_code_only(&text);
        for (i, line) in stripped.lines().enumerate() {
            let mut rest = line;
            while let Some(at) = rest.find("var(--") {
                let after = &rest[at + 4..];
                let name: String = after
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '-')
                    .collect();
                // A consumer may define and use its own local variables (Starlight's `--sl-*`).
                let local = declarations(&text).contains_key(&name);
                let host = HOST_PREFIXES.iter().any(|p| name.starts_with(p));
                if !local && !host && !source.contains_key(&name) {
                    dangling.push(format!("  {rel}:{}: var({name})", i + 1));
                }
                rest = &after[name.len()..];
            }
        }
    }
    assert!(
        dangling.is_empty(),
        "these reference tokens the design system does not declare; each resolves to nothing \
         and renders as an unstyled element under a green build:\n{}",
        dangling.join("\n")
    );
}

/// The bundle imports what the manifest declares, in the order it declares.
///
/// `_ds_manifest.json` has listed the token files since the system was synced and nothing
/// read the list. Order is load-bearing — `semantic.css` resolves `var(--ink-…)` from the
/// files above it — so an entry point that reordered them would produce a stylesheet whose
/// variables silently resolve to nothing.
#[test]
fn the_entry_point_imports_the_manifests_files_in_order() {
    let manifest: serde_json::Value =
        serde_json::from_str(&read(&format!("{DESIGN}/_ds_manifest.json")))
            .expect("_ds_manifest.json parses");
    let declared: Vec<String> = manifest["globalCssPaths"]
        .as_array()
        .expect("globalCssPaths is an array")
        .iter()
        .map(|v| v.as_str().expect("a string").to_string())
        .collect();
    assert!(!declared.is_empty(), "the manifest names no CSS");

    let entry = read(&format!("{DESIGN}/tokens.css"));
    let imported: Vec<String> = entry
        .lines()
        .filter_map(|l| l.trim().strip_prefix("@import \"./"))
        .filter_map(|r| r.split('"').next())
        .map(str::to_string)
        .collect();

    assert_eq!(
        imported, declared,
        "yidam/design/tokens.css and _ds_manifest.json disagree about what the system is or \
         in what order it loads"
    );
}

/// The binary embeds the same set, and by reading the manifest rather than a list of its own.
#[test]
fn the_web_exporter_embeds_the_design_system() {
    let build_rs = read("yidam/cli/build.rs");
    assert!(
        build_rs.contains("_ds_manifest.json") && build_rs.contains("globalCssPaths"),
        "build.rs no longer reads the manifest; the exporter's token set is a second opinion \
         about what the design system contains"
    );
    let export = read("yidam/cli/src/cmd/export_web.rs");
    assert!(
        export.contains("DESIGN_TOKENS"),
        "the web exporter no longer embeds the design bundle — an exported page would carry \
         `var(--…)` references and nothing to resolve them"
    );
    let main_css = read("yidam/cli/assets/web/main.css");
    let declared: BTreeSet<String> = declarations(&main_css).into_keys().collect();
    assert!(
        declared.is_empty(),
        "assets/web/main.css declares {} token(s) of its own again; that is the copy #465 \
         removed, and the copy had transposed two colour families: {declared:?}",
        declared.len()
    );
}

/// Changing a token at the source moves every surface. The deliverable, stated as a test.
///
/// Not a simulation: it reads the real token values and the real consumers, and asserts that
/// no consumer holds a literal copy of one. A surface holding a copy would be unaffected by a
/// change at the source — which is exactly the state #465 found, in which ten of the CLI
/// copy's twenty-four values no longer matched and two colour families had swapped.
///
/// Every colour-valued token, not a probe. The probe was `--gold-400`, and no consumer
/// referenced it: the assertion beside it passed on an `|| contains("var(--ink-")` fallback,
/// so the named token was checking nothing. A derived set cannot go quietly vacuous that way.
#[test]
fn one_change_at_the_source_reaches_every_surface() {
    let source = source_tokens();
    let literals: BTreeMap<&String, &String> = source
        .iter()
        .filter(|(_, v)| v.starts_with('#') || v.starts_with("oklch("))
        .collect();
    assert!(
        literals.len() > 50,
        "only {} tokens hold a literal colour; the palette is not where this thinks it is",
        literals.len()
    );

    let consumers = consumer_stylesheets();
    assert!(
        !consumers.is_empty(),
        "nothing outside the design system reads a token"
    );

    let mut copies = Vec::new();
    let mut referenced = 0usize;
    for (rel, text) in &consumers {
        let code = css_code_only(text);
        for (name, value) in &literals {
            if code.contains(value.as_str()) {
                copies.push(format!("  {rel}: holds the value of {name} ({value})"));
            }
        }
        referenced += references(&code).filter(|n| source.contains_key(n)).count();
    }

    assert!(
        copies.is_empty(),
        "these hold a colour instead of referencing it. A change at the source would leave \
         them behind, silently, which is how the CLI's copy came to disagree with the \
         palette in ten places:\n{}",
        copies.join("\n")
    );
    assert!(
        referenced > 0,
        "no consumer references a declared token outside a comment, so every assertion here \
         is about files that no longer read the design system"
    );
}

/// Every token a theme declares, the default also declares.
///
/// `semantic.css` is a `:root` block and four `[data-theme="…"]` blocks. A token that appears
/// only in a theme resolves to nothing for every reader who has not chosen that theme — the
/// component renders unstyled, CSS says nothing about it, and the build is green. That is the
/// dangling-reference failure with the reference intact and the *declaration* conditional.
///
/// The near-miss that prompted it is one step sideways: #512 replaced a hand-spelled `#fff`
/// in `Toast` with `var(--action-fg)`, on the reasoning that it is the token for text on a
/// saturated surface. It is not — it is the text on the action *button*, and under the
/// default `sid` theme that button is light gold, so `--action-fg` is near-black ink. The
/// substitution would have put black text on a dark green toast in the default theme and
/// white text in two of the other three. No guard can catch a token whose value is wrong for
/// a use; this catches the neighbouring case, where the value is absent entirely.
#[test]
fn every_themed_token_is_also_declared_by_the_default_theme() {
    let css = css_code_only(&read(&format!("{DESIGN}/tokens/semantic.css")));
    let blocks = css_blocks(&css);

    let names = |body: &str| -> BTreeSet<String> {
        body.lines()
            .filter_map(|l| l.trim().split_once(':'))
            .map(|(n, _)| n.trim().to_string())
            .filter(|n| n.starts_with("--"))
            .collect()
    };

    let root: BTreeSet<String> = blocks
        .iter()
        .filter(|(sel, _)| sel == ":root")
        .flat_map(|(_, body)| names(body))
        .collect();
    assert!(
        root.len() > 40,
        "only {} tokens parsed from the :root block; the scan has lost the file's shape and \
         everything below is vacuous",
        root.len()
    );

    let themes: Vec<&(String, String)> = blocks
        .iter()
        .filter(|(sel, _)| sel.starts_with("[data-theme"))
        .collect();
    assert!(
        themes.len() >= 3,
        "found {} [data-theme] blocks; semantic.css declares four themes",
        themes.len()
    );

    let mut orphans = Vec::new();
    for (sel, body) in themes {
        for name in names(body).difference(&root) {
            orphans.push(format!("  {sel} declares {name}, and :root does not"));
        }
    }
    assert!(
        orphans.is_empty(),
        "a token only a theme declares is undefined for every reader who has not chosen that \
         theme. The component referencing it renders unstyled and nothing goes red:\n{}\n\n\
         Declare it at :root with the default's value, then override it per theme.",
        orphans.join("\n")
    );
}

/// Top-level blocks of comment-stripped CSS, by selector, bodies unparsed.
///
/// A brace-depth scan rather than a regex: the values contain parentheses and commas, and a
/// line-based split would lose a nested `oklch(…)`. An `@media` block comes back whole, so
/// calling this again on its body yields the rules inside it.
fn css_blocks(css: &str) -> Vec<(String, String)> {
    let mut blocks: Vec<(String, String)> = Vec::new();
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let selector = rest[..open].trim().rsplit('}').next().unwrap_or("").trim();
        let mut depth = 0usize;
        let mut end = None;
        for (i, c) in rest[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(open + i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(close) = end else { break };
        blocks.push((selector.to_string(), rest[open + 1..close].to_string()));
        rest = &rest[close + 1..];
    }
    blocks
}

/// The body of the one block with this selector, or a panic naming the file.
fn block<'a>(blocks: &'a [(String, String)], selector: &str, file: &str) -> &'a str {
    let found: Vec<&'a (String, String)> =
        blocks.iter().filter(|(sel, _)| sel == selector).collect();
    assert_eq!(
        found.len(),
        1,
        "{file} has {} blocks whose selector is `{selector}`; expected exactly one",
        found.len()
    );
    &found[0].1
}

/// A block's declarations, in order, whitespace collapsed — custom properties and plain
/// ones alike, so a `color-scheme` dropped from one copy is a difference.
fn declaration_list(body: &str) -> Vec<String> {
    body.split(';')
        .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|d| !d.is_empty())
        .collect()
}

/// Whether a token's value is a colour, following `var()` through the source.
fn is_colour(value: &str, source: &BTreeMap<String, String>) -> bool {
    let mut value = value.trim().to_string();
    for _ in 0..10 {
        if value.starts_with('#')
            || value.starts_with("oklch(")
            || value.starts_with("rgb")
            || value == "transparent"
        {
            return true;
        }
        let Some(name) = value
            .strip_prefix("var(")
            .and_then(|v| v.strip_suffix(')'))
            .map(str::trim)
        else {
            return false;
        };
        match source.get(name) {
            Some(next) => value = next.clone(),
            None => return false,
        }
    }
    false
}

/// The dark set is one set, written twice, and it re-colours every colour role (#1683).
///
/// It has to be written twice. `@media (prefers-color-scheme: dark)` follows the reader's
/// system; `[data-theme="dark"]` is how a page that has its own toggle — Starlight's docs
/// site sets the attribute on `<html>` — asks for it regardless. CSS has no way to say "this
/// block, under either condition" without nesting the selector inside the media query, which
/// would make the forced copy depend on the reader's system after all. So two copies, and two
/// copies drift, which is what this file exists to prevent: the first difference between them
/// is a page that looks one way when the reader's machine is dark and another when the site's
/// toggle is, and nobody looks at both.
///
/// The coverage half is the dark mirror of the theme check above. A colour role the dark set
/// does not name keeps its light value on a dark ground — the token resolves, so nothing is
/// unstyled, and the failure is near-black text on near-black. That is the shape a new token
/// added to `:root` takes if nobody remembers this block exists.
#[test]
fn the_dark_set_is_spelled_identically_twice_and_recolours_every_role() {
    let source = source_tokens();
    for file in ["semantic.css", "borders.css"] {
        let rel = format!("{DESIGN}/tokens/{file}");
        let css = css_code_only(&read(&rel));
        let blocks = css_blocks(&css);

        let media = block(&blocks, "@media (prefers-color-scheme: dark)", &rel);
        let inner = css_blocks(media);
        let followed = declaration_list(block(&inner, ":root:not([data-theme])", &rel));
        let forced = declaration_list(block(&blocks, "[data-theme=\"dark\"]", &rel));
        assert_eq!(
            followed, forced,
            "{rel}: the dark set under `prefers-color-scheme` and the one under \
             `[data-theme=\"dark\"]` differ. They are one set spelled twice; edit both."
        );

        let dark: BTreeMap<String, String> = declarations(&format!("{}\n", forced.join(";\n")));
        let root = declarations(block(&blocks, ":root", &rel));
        let colour_roles: Vec<&String> = root
            .iter()
            .filter(|(_, v)| is_colour(v, &source))
            .map(|(k, _)| k)
            .collect();
        assert!(
            colour_roles.len() >= 5,
            "{rel}: only {} colour-valued tokens at :root; the scan has lost the file",
            colour_roles.len()
        );
        let uncovered: Vec<&&String> = colour_roles
            .iter()
            .filter(|k| !dark.contains_key(k.as_str()))
            .collect();
        assert!(
            uncovered.is_empty(),
            "{rel}: these colour roles have no dark value, so a dark page keeps their light \
             one on a dark ground: {uncovered:?}"
        );

        let dangling: Vec<String> = dark
            .values()
            .flat_map(|v| references(v).collect::<Vec<_>>())
            .filter(|n| !source.contains_key(n))
            .collect();
        assert!(
            dangling.is_empty(),
            "{rel}: the dark set references tokens the source does not declare: {dangling:?}"
        );
    }
}

/// Under `prefers-reduced-motion: reduce`, every duration is zero (#1683).
///
/// The durations are the only lever. The compound `--transition-*` tokens are spelled from
/// them, and every component transition asks for one of the two, so zeroing the durations
/// stills the system without editing a component. A duration this block forgets is motion
/// the reader asked not to see, and a new duration added at `:root` is exactly that until
/// somebody remembers this block — so the set is derived from `:root`, not listed.
#[test]
fn reduced_motion_zeroes_every_duration() {
    let rel = format!("{DESIGN}/tokens/motion.css");
    let css = css_code_only(&read(&rel));
    let blocks = css_blocks(&css);
    let durations: BTreeSet<String> = declarations(block(&blocks, ":root", &rel))
        .into_keys()
        .filter(|k| k.starts_with("--duration-"))
        .collect();
    assert!(
        durations.len() >= 3,
        "only {} durations at :root in {rel}; the scan has lost the file",
        durations.len()
    );

    let media = block(&blocks, "@media (prefers-reduced-motion: reduce)", &rel);
    let reduced = declarations(block(&css_blocks(media), ":root", &rel));
    let mut wrong = Vec::new();
    for d in &durations {
        match reduced.get(d) {
            None => wrong.push(format!("  {d} is not reset")),
            Some(v) if !matches!(v.as_str(), "0" | "0ms" | "0s") => {
                wrong.push(format!("  {d} is reset to {v}, not zero"));
            }
            Some(_) => {}
        }
    }
    assert!(
        wrong.is_empty(),
        "{rel}: under prefers-reduced-motion every duration must be zero:\n{}",
        wrong.join("\n")
    );
}

/// No component spells a duration by hand (#1683).
///
/// The reduced-motion block can only reach a duration that asks for a token. `Tag` spelled
/// `background 120ms` — the value of `--duration-fast`, typed out — and so it kept animating
/// for a reader who had asked it not to. This is the hex rule for time.
#[test]
fn no_component_spells_a_duration() {
    let mut found = Vec::new();
    for (rel, text) in system_surfaces() {
        for (n, line) in css_code_only(&text).lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            if !(lower.contains("transition") || lower.contains("animation")) {
                continue;
            }
            let bytes = lower.as_bytes();
            for (i, b) in bytes.iter().enumerate() {
                let starts_number =
                    b.is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric());
                if !starts_number {
                    continue;
                }
                let tail: String = lower[i..]
                    .chars()
                    .skip_while(|c| c.is_ascii_digit() || *c == '.')
                    .take(3)
                    .collect();
                let unit = tail.starts_with("ms") || tail.starts_with('s');
                let unit_ends = !tail
                    .trim_start_matches("ms")
                    .trim_start_matches('s')
                    .starts_with(|c: char| c.is_ascii_alphanumeric());
                if unit && unit_ends {
                    found.push(format!("  {rel}:{}: {}", n + 1, line.trim()));
                    break;
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "these spell a duration instead of asking for `--duration-*` or `--transition-*`, so \
         `prefers-reduced-motion` cannot reach them:\n{}",
        found.join("\n")
    );
}
