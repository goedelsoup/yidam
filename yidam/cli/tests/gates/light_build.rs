//! What "the light build" is, said once.
//!
//! `reports` is a feature name with a description that reads like a build instruction — the
//! four reports plus every pure-Rust command, no C library, no ML runtime — and
//! the build it invites, `--no-default-features --features reports`, fails seven of its own
//! tests. The light build is the **default set**, and the difference had no home: it was
//! recorded in a comment on an unrelated mise task, which is where #482 eventually found it.
//!
//! Two failures follow from having no home, and this file guards against both.
//!
//! **The set gets restated and the restatements go stale.** `install.sh` and `mise.toml` both
//! glossed the light build as "(`reports` + `tonpa`)". That was right until `vault-s3` joined
//! `default`; then it was two wrong sentences, and nothing went red, because nothing was
//! looking. `install_channels.rs` had already reached the rule this enforces — *"the default
//! IS the light set, and spelling it in either place makes a second definition for the two to
//! drift apart on"* — for the one file it could see.
//!
//! **The report's list stops keeping up.** `report_goldens.rs` used to assert that the light
//! build names exactly one feature. It stayed true by retreating: when `tonpa` joined the
//! default set it was added to a `cfg(not(any(…)))` so the test would stop running, rather
//! than to the expectation. When `vault-s3` joined, nobody added it — and the test went on
//! passing in builds no CI compiles. The assertion here does not retreat, because it is
//! derived from `[features]` rather than written down beside it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::common;
use crate::common::repo_root;

fn manifest() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} unreadable: {e}", p.display()))
}

/// Names that stand for other features rather than for a capability.
///
/// A report listing `full` would tell a consumer nothing it can act on — `full` is not a
/// thing the binary can or cannot do — so `report.rs` names the constituents instead, and
/// this file must not require it to name the aggregates.
const AGGREGATE: &[&str] = &["default", "full"];

/// Every key in `[features]`, as written.
fn declared_features() -> BTreeSet<String> {
    let toml = manifest();
    let head = "\n[features]\n";
    let start = toml
        .find(head)
        .expect("yidam/cli/Cargo.toml has no [features] table");
    let rest = &toml[start + head.len()..];
    let end = rest.find("\n[").unwrap_or(rest.len());
    let mut names = BTreeSet::new();
    for line in rest[..end].lines() {
        let line = line.trim_start();
        if line.starts_with('#') {
            continue;
        }
        if let Some((key, _)) = line.split_once(" = ") {
            if is_feature_shaped(key) {
                names.insert(key.to_string());
            }
        }
    }
    assert!(
        names.len() >= 5,
        "only {} features parsed out of [features]; the parser is reading the wrong thing \
         and every assertion built on it is vacuous: {names:?}",
        names.len()
    );
    names
}

/// The feature names in one `[features]` entry's list body.
fn feature_body(name: &str) -> BTreeSet<String> {
    let toml = manifest();
    let key = format!("\n{name} = [");
    let start = toml
        .find(&key)
        .unwrap_or_else(|| panic!("no `{name}` feature in Cargo.toml"));
    let rest = &toml[start + key.len()..];
    let end = rest.find(']').expect("unterminated feature list");
    quoted(&rest[..end])
}

/// The shape of a feature a user can ask for: lowercase, digits, dashes.
///
/// A leading underscore marks an internal one, such as `_outbound`, which names a set of crates
/// other features imply. It is not a capability, so no table and no report lists it.
fn is_feature_shaped(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Every `"…"` literal in a fragment.
fn quoted(s: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = s;
    while let Some(open) = rest.find('"') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('"') else { break };
        out.insert(rest[..close].to_string());
        rest = &rest[close + 1..];
    }
    out
}

/// Source with `//`-comments removed, so prose about a feature cannot answer for code.
fn code_only(src: &str) -> String {
    src.lines()
        .map(|l| l.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

// ── the default set is the light build ────────────────────────────────────────

/// The light build is `default`, and `default` is what the binary is actually built from.
///
/// Not a restatement of the manifest: it asserts that the two features whose absence makes
/// `--features reports` fail are the ones `default` carries, which is the claim the note on
/// `reports` in Cargo.toml makes to a reader who is deciding how to build.
#[test]
fn the_default_set_carries_what_the_light_build_promises() {
    let default = feature_body("default");
    for required in ["reports", "tonpa", "vault-s3"] {
        assert!(
            default.contains(required),
            "`{required}` left the default set. If that is deliberate, the note on the \
             `reports` feature in Cargo.toml is now wrong, and so is every place that calls \
             the default build the light one: {default:?}"
        );
    }
}

/// `reports` gates nothing, which is the load-bearing half of the note in Cargo.toml.
///
/// If a `#[cfg(feature = "reports")]` ever appears, naming the feature starts to change what
/// compiles — and then `report.rs` listing it unconditionally becomes a lie about the build,
/// and `--no-default-features` becomes a fourth thing a reader can mean by "light".
#[test]
fn naming_reports_changes_nothing_that_compiles() {
    assert!(
        manifest().contains("\nreports = []\n"),
        "`reports` now enables something; it is documented as a name for the base build"
    );

    let src = repo_root().join("yidam/cli/src");
    let mut gated = Vec::new();
    let mut scanned = 0;
    for entry in common::repo_walk(&src) {
        if !entry.file_type().is_file() || entry.path().extension() != Some("rs".as_ref()) {
            continue;
        }
        scanned += 1;
        let text = std::fs::read_to_string(entry.path()).expect("source is readable");
        for (i, line) in code_only(&text).lines().enumerate() {
            if line.contains("feature = \"reports\"") {
                let rel = entry
                    .path()
                    .strip_prefix(&src)
                    .unwrap()
                    .display()
                    .to_string();
                gated.push(format!("  src/{rel}:{}", i + 1));
            }
        }
    }
    assert!(
        scanned > 40,
        "only {scanned} source files scanned; this test is looking at the wrong tree"
    );
    assert!(
        gated.is_empty(),
        "`reports` is documented as gating nothing, and now gates code:\n{}",
        gated.join("\n")
    );
}

// ── the report names the build ────────────────────────────────────────────────

/// `YidamBlock::current`'s body, so the scan sees the list and not the whole module.
fn current_body() -> String {
    let p = repo_root().join("yidam/cli/src/report.rs");
    let src =
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} unreadable: {e}", p.display()));
    let src = code_only(&src);
    let open = "pub fn current() -> Self {";
    let start = src
        .find(open)
        .expect("report.rs no longer has `pub fn current() -> Self` — this scan reads nothing");
    let rest = &src[start + open.len()..];
    let end = rest
        .find("\n    }")
        .expect("could not find the end of `current`'s body");
    rest[..end].to_string()
}

/// Every feature the binary can be built with is a feature its report can name.
///
/// This is the hole `vault-s3` went through in `report_goldens.rs` and nearly went through
/// here: a new feature is added, `report.rs` is not told, and the binary silently under-claims
/// to every consumer that reads the block to tell "this build cannot do that" from "that
/// failed". Derived from `[features]`, so adding a feature is what fails it.
#[test]
fn the_report_can_name_every_feature_and_no_others() {
    let declared: BTreeSet<String> = declared_features()
        .into_iter()
        .filter(|f| !AGGREGATE.contains(&f.as_str()))
        .collect();
    let named: BTreeSet<String> = quoted(&current_body())
        .into_iter()
        .filter(|s| is_feature_shaped(s))
        .collect();

    let unnameable: Vec<_> = declared.difference(&named).collect();
    assert!(
        unnameable.is_empty(),
        "these features exist and `YidamBlock::current` never names them, so a build \
         carrying one reports less than it has: {unnameable:?}"
    );
    let invented: Vec<_> = named.difference(&declared).collect();
    assert!(
        invented.is_empty(),
        "`YidamBlock::current` names features Cargo.toml does not declare — a renamed or \
         mistyped feature reports as permanently absent: {invented:?}"
    );
}

// ── nothing restates the set ──────────────────────────────────────────────────

/// The feature names in each parenthetical that glosses the default set.
///
/// Deliberately narrow: a parenthetical containing two or more backticked names, *all* of
/// which are features of this crate, introduced within the preceding stretch of text by the
/// word "default". That is the exact shape both stale glosses had, and each of the three
/// conditions is what keeps it from fighting ordinary prose. This repository backticks names
/// constantly — `reqwest` and `aws-lc-sys` in one dependency note, `http` and `time` in the
/// regorus one — and a rule that graded every enumeration would be a rule that has to be
/// argued with. Each condition is pinned by a fixture below.
///
/// The scan reads the whole text rather than a line at a time. Comment leaders are left
/// alone: a `#` or `//!` inside a parenthetical disturbs neither the backtick scan nor the
/// lookbehind, and stripping them was code with nothing depending on it.
fn glosses_of_the_default_set(text: &str, declared: &BTreeSet<String>) -> Vec<BTreeSet<String>> {
    let mut found = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '(' {
            i += 1;
            continue;
        }
        let Some(close) = chars[i..].iter().position(|c| *c == ')') else {
            break;
        };
        let inside: String = chars[i + 1..i + close].iter().collect();
        let lead_from = i.saturating_sub(60);
        let lead: String = chars[lead_from..i].iter().collect();

        let names: BTreeSet<String> = ticked(&inside)
            .into_iter()
            .filter(|n| declared.contains(n))
            .collect();
        let all_ticked_are_features = ticked(&inside).len() == names.len();

        if names.len() >= 2 && all_ticked_are_features && lead.to_lowercase().contains("default") {
            found.push(names);
        }
        i += close + 1;
    }
    found
}

/// Every `` `…` `` token in a fragment.
fn ticked(s: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = s;
    while let Some(open) = rest.find('`') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('`') else { break };
        out.insert(rest[..close].to_string());
        rest = &rest[close + 1..];
    }
    out
}

/// The detector fires on the sentence that was wrong for a release cycle.
///
/// Without this the scan below could be looking at nothing and would still pass — which is
/// how the two glosses survived in the first place.
#[test]
fn the_detector_sees_the_gloss_that_went_stale() {
    let declared = declared_features();
    let historical = "# Downloads the light default build (`reports` + `tonpa`) for this\n\
                      # platform from the latest `cli/v*` release.";
    let found = glosses_of_the_default_set(historical, &declared);
    assert_eq!(
        found.len(),
        1,
        "the detector no longer sees the gloss it exists for: {found:?}"
    );
    assert_ne!(
        found[0],
        feature_body("default"),
        "this fixture is the *stale* gloss; if it now equals the default set the fixture \
         has to be replaced with one that is actually wrong"
    );

    // A parenthetical that spans lines. This is the case a line-at-a-time scan cannot see,
    // and the reason the scan runs over the whole text.
    let wrapped = "# The light default set is\n# (`reports`, `tonpa`\n#  and `vault-s3`)\n";
    assert_eq!(
        glosses_of_the_default_set(wrapped, &declared).len(),
        1,
        "a gloss whose parenthetical wraps must still be seen"
    );

    // Prose that names things which are not features of this crate is not a gloss, however
    // close to the word "default" it sits. Without this the note on `regorus` in Cargo.toml
    // would be graded as a claim about the light build.
    let innocent = "# `default-features = false` is load-bearing: the default set is \
                    `full-opa`, which enables the (`http` and `time`) builtins.";
    assert!(
        glosses_of_the_default_set(innocent, &declared).is_empty(),
        "the detector is firing on names that are not features of this crate"
    );

    // And an enumeration of real features that is not introduced as the default set is not a
    // gloss either — otherwise every sentence listing two features would be required to list
    // all three of them.
    let unrelated = "The two export formats (`export-sqlite` and `export-graph`) are \
                     source builds.";
    assert!(
        glosses_of_the_default_set(unrelated, &declared).is_empty(),
        "the detector is grading enumerations that make no claim about the default set"
    );
}

/// No file in the repository glosses the default set except the manifest that defines it.
#[test]
fn nothing_restates_what_the_default_set_is() {
    let declared = declared_features();
    let default = feature_body("default");
    let root = repo_root().canonicalize().expect("repo root is readable");

    let mut offenders = Vec::new();
    let mut scanned = 0;
    for entry in
        common::repo_walk_keeping(&root, |e| !e.file_name().to_string_lossy().starts_with('.'))
            .filter(|e| e.file_type().is_file())
    {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !["md", "mdx", "sh", "toml", "yml", "yaml", "rs"]
            .iter()
            .any(|ext| name.ends_with(&format!(".{ext}")))
        {
            continue;
        }
        // This file carries the stale gloss as a fixture, on purpose.
        if name == "light_build.rs" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        scanned += 1;
        let rel = entry
            .path()
            .strip_prefix(&root)
            .unwrap()
            .display()
            .to_string();
        for gloss in glosses_of_the_default_set(&text, &declared) {
            if gloss != default {
                offenders.push(format!(
                    "  {rel} — says {gloss:?}, `default` is {default:?}"
                ));
            }
        }
    }

    assert!(
        scanned > 100,
        "only {scanned} files scanned; the walk is not reaching the repository"
    );
    assert!(
        offenders.is_empty(),
        "these restate the default feature set, and one of them will be wrong the next time \
         it changes — say `the default set` and let Cargo.toml define it:\n{}",
        offenders.join("\n")
    );
}

// ── the per-row `*(default)*` markers (#532) ─────────────────────────────────
//
// `nothing_restates_what_the_default_set_is` catches a *gloss* — prose naming the set. It
// does not catch a feature table that marks its rows one at a time, and both
// `docs/installation.md` and `README.md` do. Both were wrong: `vault-s3` joined `default` and
// appeared in neither table, so a reader saw a light build of `reports + tonpa` and had done
// since #482. Exactly the drift `light_build.rs`'s own header describes, in the one shape its
// detector was not looking for.
//
// Both sides discovered: the marked rows come from walking the documents, the truth from the
// manifest. Neither is a list in this file.

/// A feature table row: the feature it names, and whether it is marked as default.
fn marked_rows(text: &str) -> Vec<(String, bool)> {
    text.lines()
        .filter(|l| l.trim_start().starts_with('|'))
        .filter_map(|l| {
            let first = l.trim_start().trim_start_matches('|').split('|').next()?;
            let name = first.split('`').nth(1)?.trim().to_string();
            Some((name, first.contains("*(default)*")))
        })
        .collect()
}

/// The canonical feature table is complete, and no table anywhere mismarks a default.
///
/// Two claims, because the documents make two different promises. `docs/installation.md` is the
/// one table that claims to be the whole set — a reader choosing a build reads it and expects
/// every feature to be there — so it is held to completeness in both directions. Every other
/// table is partial on purpose: `docs/cli-reference.md` names `index` per command, and the
/// tables in RFC-0003 and RFC-0023 record a set as it stood when the decision was taken.
/// Holding those to completeness would make the check a nuisance that gets relaxed, so they are
/// held to the one thing that is wrong in any document — a row marked `*(default)*` for a
/// feature the manifest does not put in `default`.
///
/// A row is recognised by a backticked feature name in its first cell, and `index` names both a
/// feature and a command, so outside the canonical page a matched row may not be about features
/// at all. That ambiguity is survivable in the direction this checks — nobody writes
/// `*(default)*` beside a command — and is the second reason completeness is asked of one page
/// rather than of every table that happens to mention a feature.
///
/// The second claim is why the scan is a walk rather than a roster. Until #947 the README
/// carried a second complete table, and by then it had drifted: `vector-read` had no row at
/// all, and the capability that feature adds was credited to `index`. That table is gone, but
/// the next one will not be added to a list this test names, and a roster cannot go red for a
/// document nobody told it about.
#[test]
fn a_feature_table_marks_exactly_the_default_features() {
    /// The document that claims to name every feature. The others are partial by design.
    const CANONICAL: &str = "docs/installation.md";

    let default = feature_body("default");
    let declared = declared_features();
    let complete: BTreeSet<&String> = declared
        .iter()
        .filter(|f| !AGGREGATE.contains(&f.as_str()))
        .collect();
    let mut problems: Vec<String> = Vec::new();
    let mut scanned: Vec<String> = Vec::new();
    let mut canonical_rows = 0usize;
    // The walk yields paths as it was given the root — `yidam/cli/../../docs/…` — so a
    // document is recognised by its trailing components rather than by a string compare
    // against a spelling of the root. `ends_with` on a `Path` is component-wise.
    let root = repo_root();
    let root_canon = root.canonicalize().unwrap_or_else(|_| root.clone());

    for entry in common::repo_walk(&root) {
        if entry.file_type().is_dir() || entry.path().extension().is_none_or(|e| e != "md") {
            continue;
        }
        let path = entry.path();
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let doc = canon
            .strip_prefix(&root_canon)
            .unwrap_or(&canon)
            .to_string_lossy()
            .to_string();
        let rows: Vec<(String, bool)> = marked_rows(&text)
            .into_iter()
            .filter(|(name, _)| declared.contains(name))
            .collect();
        // A document with no feature rows is not a document this test is about.
        if rows.is_empty() {
            continue;
        }
        scanned.push(doc.clone());
        if path.ends_with(CANONICAL) {
            canonical_rows = rows.len();
        }

        // Wrong in any document: the mark is a claim about the manifest, and a reader who
        // trusts it builds something other than what they were told.
        for (name, marked) in &rows {
            if *marked && !default.contains(name) {
                problems.push(format!(
                    "  {doc}: `{name}` is marked *(default)* and is not in the default set"
                ));
            }
        }

        if !path.ends_with(CANONICAL) {
            continue;
        }

        for (name, marked) in &rows {
            if default.contains(name) && !marked {
                problems.push(format!(
                    "  {doc}: `{name}` is in the default set and its row is not marked \
                     *(default)*"
                ));
            }
        }
        // And the other direction: a feature with no row at all is how `vault-s3` went missing
        // from one table and `vector-read` from another. A table cannot mark a row it lacks.
        let listed: BTreeSet<&String> = rows.iter().map(|(n, _)| n).collect();
        for f in &complete {
            if !listed.contains(*f) {
                problems.push(format!(
                    "  {doc}: `{f}` is declared in Cargo.toml and the table has no row for it"
                ));
            }
        }
    }

    // Per document, never a count: `scanned.len() >= 2` was cleared by two partial tables
    // while the canonical one had stopped parsing.
    assert!(
        canonical_rows > 0,
        "{CANONICAL} yielded no feature rows, so the completeness half of this test ran against \
         nothing. Documents that did yield rows: {scanned:?}"
    );
    assert!(
        problems.is_empty(),
        "{} feature table row(s) disagree with `[features]`:\n{}\n\n\
         The default set is what `cargo install yidam` resolves and what the release ships. \
         A table that names a different one sends a reader to build something else.",
        problems.len(),
        problems.join("\n")
    );
}

// ── the recorded `--version` line (#817 tranche) ──────────────────────────────
//
// A third shape of the same claim, and the one neither check above can see. A gloss is prose
// in a parenthetical; a marked row is a table cell; this is a transcript — `yidam <version>
// (<commit>) [reports export-graph tonpa …]` inside a ```console fence, which a reader takes
// as what their own install prints.
//
// `docs/installation.md` carried `[reports index export-sqlite export-graph tonpa]` under the
// heading "Verify the install", two paragraphs below "Released artifacts — the script, the
// tap, binstall — carry the **default** set". Two of those five features are not default and
// three that are were missing, so the block told a reader to expect `index-build` from a
// released binary and not to expect `vault`, `serve --http` or `catalog-fetch`. The same
// block's version had also read `0.5.0 (78544f8)` since that release.

/// The feature names inside `yidam … (…) [a b c]`, for each such line in `text`.
fn recorded_version_features(text: &str) -> Vec<BTreeSet<String>> {
    text.lines()
        .filter(|l| l.starts_with("yidam "))
        .filter_map(|l| {
            let open = l.find('[')?;
            let close = l[open..].find(']')? + open;
            // `(…)` before the bracket is what makes it a `--version` line rather than a
            // markdown link or a shell snippet that happens to hold a bracket.
            l[..open].contains('(').then(|| {
                l[open + 1..close]
                    .split_whitespace()
                    .map(str::to_string)
                    .collect()
            })
        })
        .collect()
}

/// Every recorded `--version` in the repository: the file it is on, and the features it shows.
///
/// Discovered by walking the markdown, so the two rules below are both written against the
/// set of transcripts that exists rather than one named here. The `>= 2` floor is theirs
/// jointly: a walk that reaches nothing satisfies a subset rule and an existence rule alike.
fn recorded_versions_in_the_repository() -> Vec<(String, BTreeSet<String>)> {
    let declared = declared_features();
    let root = repo_root().canonicalize().expect("repo root is readable");

    let mut found: Vec<(String, BTreeSet<String>)> = Vec::new();
    for entry in
        common::repo_walk_keeping(&root, |e| !e.file_name().to_string_lossy().starts_with('.'))
            .filter(|e| e.file_type().is_file())
    {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".md") && !name.ends_with(".mdx") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let rel = entry
            .path()
            .strip_prefix(&root)
            .unwrap()
            .display()
            .to_string();

        for shown in recorded_version_features(&text) {
            // A bracket holding no feature name at all is some other transcript.
            if !shown.iter().any(|f| declared.contains(f)) {
                continue;
            }
            found.push((rel.clone(), shown));
        }
    }

    // #672: a walk that finds no transcripts passes.
    assert!(
        found.len() >= 2,
        "{} recorded `--version` line(s) found; the scan is not reaching them",
        found.len()
    );
    found
}

/// The features a default binary *reports*: `[features] default`, plus `index` when it holds
/// `vector-read`.
///
/// The two lists differ by that one name. `index` is a Cargo alias that enables `vector-read`,
/// and `report.rs` lists it as a capability beside `vector-read` in every build that has it —
/// `feature_split.rs` holds that pairing. So once `vector-read` joined `default`, a released
/// binary prints `index` though `default` never spells it, and a transcript must show both.
fn reported_default() -> BTreeSet<String> {
    let mut set = feature_body("default");
    if set.contains("vector-read") {
        set.insert("index".to_string());
    }
    set
}

/// **A recorded `--version` names no feature outside the default set.**
///
/// Subset, not equality, and the asymmetry is the point. Every released artifact carries
/// exactly `default`, so a transcript naming something outside it describes a binary nobody
/// can install from a release — which is what the installation page was doing. A *shorter*
/// list is a legitimate illustration: `docs/troubleshooting.md` shows `[reports tonpa]`
/// precisely to explain why `index-build` reports `unrecognized subcommand` on a build
/// without it, and a rule of equality would have to argue with that page.
///
/// The other direction is [`a_recorded_version_somewhere_shows_the_whole_default_set`].
#[test]
fn a_recorded_version_names_no_feature_outside_the_default_set() {
    let default = reported_default();

    let offenders: Vec<String> = recorded_versions_in_the_repository()
        .into_iter()
        .filter_map(|(rel, shown)| {
            let extra: Vec<String> = shown.difference(&default).cloned().collect();
            (!extra.is_empty())
                .then(|| format!("  {rel} — shows {extra:?}, which no released binary carries"))
        })
        .collect();

    assert!(
        offenders.is_empty(),
        "{} recorded `--version` line(s) name features outside `[features] default`:\n{}\n\n\
         A reader takes a `$ yidam --version` transcript as what their own install prints. \
         Show the default set, or say in the prose beside it which lighter build it is.",
        offenders.len(),
        offenders.join("\n")
    );
}

/// **Some recorded `--version` shows the default set entire.**
///
/// The converse of the test above, and the direction #917 went through. Subset is the rule
/// there because a short bracket is a legitimate illustration — `docs/troubleshooting.md`
/// shows `[reports tonpa]` to explain an `unrecognized subcommand`. But *every* bracket being
/// short passes that rule, and a feature joining `default` makes every bracket short at once.
/// That is how `vault-s3` went unrecorded for a release cycle, and how `docs/quickstart.md`
/// came to tell a reader that a released binary answers `[reports tonpa]` — five features
/// short, in a sentence that said "for a released binary".
///
/// So one recording has to be the complete one. Which page carries it is not asserted: the
/// canonical block is `docs/installation.md`'s under "Verify the install", and pinning that
/// name here would be the guard-list shape this file argues against everywhere else. What is
/// asserted is that the complete list exists somewhere a reader can reach, which is the part
/// that stops being true the day `default` grows.
#[test]
fn a_recorded_version_somewhere_shows_the_whole_default_set() {
    let default = reported_default();
    let recorded = recorded_versions_in_the_repository();

    let complete: Vec<&String> = recorded
        .iter()
        .filter(|(_, shown)| *shown == default)
        .map(|(rel, _)| rel)
        .collect();

    assert!(
        !complete.is_empty(),
        "no recorded `yidam --version` in this repository shows `[features] default` \
         entire — {default:?}. Every one of them is short:\n{}\n\n\
         A released artifact carries exactly that set, so with no complete recording a \
         reader has no page that tells them what their own install answers. Update the \
         block under \"Verify the install\" in docs/installation.md.",
        recorded
            .iter()
            .map(|(rel, shown)| format!("  {rel} — {:?}", shown.iter().collect::<Vec<_>>()))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// ── the runtime is compiled for exactly the features that pull tokio ──────────

/// Whether a feature enables `tokio`, directly or through a feature it names.
///
/// `dep:tokio` is the direct form; `tokio/net` is the other — Cargo reads `dep/feat` as
/// enabling the optional dependency too, which is what the note on `serve-http` relies on.
fn pulls_tokio(name: &str, declared: &BTreeSet<String>) -> bool {
    feature_body(name).iter().any(|entry| {
        entry == "dep:tokio"
            || entry.starts_with("tokio/")
            || (declared.contains(entry) && pulls_tokio(entry, declared))
    })
}

/// `crate::runtime` (#930) is behind a `cfg(any(…))` listing the features that pull tokio,
/// because a feature that does not pull it has nothing to build the runtime from. That list
/// is written by hand in `lib.rs`, so a new feature that links tokio would leave the module
/// out of its own build — a hole no PR compiles, since every PR builds the default set. This
/// derives the set from `[features]` and holds the attribute to it, in both directions.
#[test]
fn the_runtime_is_gated_on_exactly_the_features_that_pull_tokio() {
    let declared = declared_features();
    let expected: BTreeSet<String> = declared
        .iter()
        .filter(|f| !AGGREGATE.contains(&f.as_str()) && pulls_tokio(f, &declared))
        .cloned()
        .collect();
    assert!(
        expected.len() >= 3,
        "fewer than three features pull tokio; the body parser is reading the wrong thing: \
         {expected:?}"
    );

    let lib =
        code_only(&std::fs::read_to_string(repo_root().join("yidam/cli/src/lib.rs")).unwrap());
    let anchor = "pub mod runtime;";
    let end = lib
        .find(anchor)
        .expect("lib.rs no longer declares `pub mod runtime` — this test reads nothing");
    let before = &lib[..end];
    let start = before
        .rfind("#[cfg(any(")
        .expect("`pub mod runtime` is not behind a `#[cfg(any(…))]`");
    let gated = quoted(&before[start..]);
    assert_eq!(
        gated, expected,
        "the `cfg` on `pub mod runtime` in lib.rs names {gated:?}; the features that pull \
         tokio in Cargo.toml are {expected:?}. A feature that links tokio without the runtime \
         module has nothing to block on; one in the list that does not link it fails to \
         compile alone."
    );
}

// ── the outbound crates are listed once (#2699) ───────────────────────────────

/// Each crate `_outbound` holds is enabled by no other feature.
///
/// Six features each listed these by hand, and an entry missed in one broke only the build with
/// that feature alone. A feature that opens a connection names `_outbound` instead.
#[test]
fn only_the_internal_feature_lists_the_outbound_crates() {
    let shared = feature_body("_outbound");
    assert!(
        shared.contains("dep:reqwest"),
        "`_outbound` no longer holds the HTTP client: {shared:?}"
    );

    let mut restated = Vec::new();
    let mut implied = 0;
    for name in declared_features() {
        let body = feature_body(&name);
        implied += usize::from(body.contains("_outbound"));
        restated.extend(
            body.intersection(&shared)
                .map(|dep| format!("  `{name}` lists `{dep}`")),
        );
    }
    assert!(implied > 0, "no feature implies `_outbound`");
    assert!(
        restated.is_empty(),
        "these belong to `_outbound` in Cargo.toml; name that feature instead:\n{}",
        restated.join("\n")
    );
}
