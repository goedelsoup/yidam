//! Which commands, and which corpus features, the suite drives over each shipped example
//! (#2139).
//!
//! Two tables, written to `tests/goldens/coverage-matrix.md` and compared against it, and
//! written again as `tests/goldens/coverage-matrix.json` from the same value, which is the
//! form the quality report carries to the docs site's `/quality/tests/` page (#2151):
//! **command × example**, with the commands read from the built binary's own `--help-all`
//! ([`common::commands_from_help`]) and the examples from git ([`common::examples`]); and
//! **feature × example**, with the features read from what each example carries at the top
//! of its `.yidam/`. Nothing in either axis is listed here, so a new command, a new example or
//! a new kind of thing under `.yidam/` is a new row or column the next run shows.
//!
//! # What "covered" means
//!
//! Covered is read out of the tests' own source, not kept beside them. The scanner reads every
//! file under `tests/suite/` that `main.rs` declares as a `mod`, so a file left out of the
//! binary covers nothing, and not this one. It blanks comments, and treats each function and each
//! `const`/`static` item as a unit. A `#[test]` function reaches itself and, transitively,
//! every unit of the same file whose name it mentions — a helper it calls, the `const` naming
//! its example, the roster of invocations it loops over. What a test reaches is credited to it:
//!
//! - **A command** is the first string in an array literal that names a command
//!   (`&["graph-check"]`, `["lint", "--format", "json"]`), or the first string of each tuple in
//!   one (`[("cohort", &[..]), ..]`), or every string of an array that names nothing but
//!   commands. An array passed to a git helper is not a command (`git(&dir, &["init"])`,
//!   `j.git(&["commit", ..])`), nor one in a statement that builds some other program's
//!   `Command`. `.arg("lint")` on the binary counts the same as `.args(["lint"])`.
//! - **An example** is a string that is its name (`"streamflow"`), or a path into it
//!   (`"examples/streamflow/…"`); a test that calls `examples()` reaches all of them.
//! - **A feature**, for the second table, is an entry directly under some example's `.yidam/`
//!   (`corpus`, `warehouse`, `capabilities.toml`), named as one segment of a string's path
//!   (`".yidam/warehouse"`, `.join("corpus")`).
//!
//! A cell of the first table is covered when one test reaches both the command and the example.
//! A cell of the second is covered when a test that reaches the example and runs at least one
//! command names the feature; a feature the example carries that no such test names is `o`,
//! and one it does not carry is `-`.
//!
//! # What it cannot see
//!
//! This is a reading of source, so it is a lower bound in some places and generous in others,
//! and it is the same reading every run, which is what a ratchet needs:
//!
//! - **Helpers in another file are not followed.** A command run by a `common` helper on the
//!   test's behalf is credited only if the test itself spells the arguments. Journeys spell
//!   theirs, which is part of why they exist.
//! - **Commands built at run time are unseen**: the ones `walkthrough_transcripts` reads out of
//!   the docs, or an argument vector assembled with `format!`.
//! - **A test that reaches an example and a command is credited with the pair even if it never
//!   runs them together**, such as one that loops every example for a file check and then runs
//!   `lint` on a fixture.
//! - **`#[ignore]`d tests cover nothing**: CI does not run them.
//!
//! # The ratchet
//!
//! The comparison is the ordinary golden one ([`common::golden`]): any difference fails, and
//! `UPDATE_GOLDENS=1` rewrites the file for review. Before the diff, a failure names every cell
//! that was covered in the committed file and is not now, because that is the drift this exists
//! to stop: a test deleted, renamed out of `#[test]`, or rewritten so it no longer runs a
//! command over an example, with every other gate still green. A gain fails too, so the file
//! never trails the suite and a later loss of the gained cell is still seen.

use crate::common::{self, golden, repo_root, tracked_under};

use ci_report::matrix::{Matrix, Row, Table, BLANK, CARRIED, COVERED};

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::PathBuf;

/// The committed matrix, relative to the CLI crate.
const GOLDEN: &str = "tests/goldens/coverage-matrix.md";

/// The same cells as JSON, which the quality report's merge reads (#2151).
const GOLDEN_JSON: &str = "tests/goldens/coverage-matrix.json";

/// The tests read for coverage, relative to the repository root.
const SUITE: &str = "yidam/cli/tests/suite/";

/// This file, which describes in code and prose what it looks for and so is not read.
const THIS: &str = "yidam/cli/tests/suite/coverage_matrix.rs";

/// The modules `tests/suite/main.rs` declares, one `mod name;` line each. A tracked file that
/// is not among them is not compiled into the suite, so none of its tests run and it covers
/// nothing, however much it names.
fn linked_modules() -> BTreeSet<String> {
    let main = std::fs::read_to_string(repo_root().join(SUITE).join("main.rs"))
        .unwrap_or_else(|e| panic!("{SUITE}main.rs is unreadable: {e}"));
    main.lines()
        .filter_map(|line| line.trim().strip_prefix("mod ")?.strip_suffix(';'))
        .map(str::to_owned)
        .collect()
}

const COMMANDS_HEADING: &str = "## Command × example";
const FEATURES_HEADING: &str = "## Feature × example";

#[test]
fn the_coverage_matrix_matches_the_suite() {
    let commands = common::commands_from_help();
    let examples = common::examples();
    let linked = linked_modules();
    let sources: Vec<(String, String)> = tracked_under(&repo_root(), SUITE)
        .into_iter()
        .filter(|p| p != THIS)
        .filter(|p| {
            p.strip_prefix(SUITE)
                .and_then(|f| f.strip_suffix(".rs"))
                .is_some_and(|stem| linked.contains(stem))
        })
        .map(|p| {
            let text = std::fs::read_to_string(repo_root().join(&p))
                .unwrap_or_else(|e| panic!("{p} is tracked and unreadable: {e}"));
            (p, text)
        })
        .collect();
    assert!(
        sources.len() > 100,
        "only {} suite sources were read; the matrix would be measuring the wrong directory",
        sources.len()
    );

    let features = features_of(&examples);
    let mut tests = Vec::new();
    for (_, text) in &sources {
        tests.extend(scan(text, &commands, &examples));
    }
    let matrix = matrix(&commands, &examples, &features, &tests);
    let produced = render(&matrix);

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let update = golden::updating();
    if !update {
        if let Ok(committed) = std::fs::read_to_string(&path) {
            let lost: Vec<String> = covered_cells(&committed)
                .difference(&covered_cells(&produced))
                .map(|(table, row, column)| format!("{table}: {row} × {column}"))
                .collect();
            assert!(
                lost.is_empty(),
                "{} cell(s) of {GOLDEN} were covered and are not now:\n  {}\n\nA test that ran \
                 one of these over its example was deleted, stopped being a #[test], or no \
                 longer spells the command or the example where this scanner reads it (see the \
                 module comment of tests/suite/coverage_matrix.rs). If the loss is intended, \
                 re-run with UPDATE_GOLDENS=1 and say why in the commit.",
                lost.len(),
                lost.join("\n  ")
            );
        }
    }
    if let Err(failure) = golden::compare(&path, &produced, update) {
        panic!("\n{failure}");
    }

    // The same value a second time, for a reader that is a program. Written after the
    // markdown so a failure names the form a person reads first.
    let json = serde_json::to_string_pretty(&matrix).expect("the matrix serializes") + "\n";
    Matrix::parse(&json).expect("what this writes is what the quality report will accept");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_JSON);
    if let Err(failure) = golden::compare(&path, &json, update) {
        panic!("\n{failure}");
    }
}

/// The scanner, on text whose answer is known. Without it, a scanner that credited nothing
/// would write an empty matrix, and the first `UPDATE_GOLDENS=1` would commit that as the
/// baseline.
#[test]
fn the_scanner_credits_what_it_claims_to() {
    let commands: BTreeSet<String> = ["graph-check", "lint", "rename", "status", "init", "run"]
        .map(String::from)
        .into();
    let examples: Vec<String> = vec!["incidents".into(), "streamflow".into()];
    let sample = r##"
        const STREAMFLOW: &str = "streamflow";
        const ROSTER: &[(&str, &[&str])] = &[("status", &[]), ("lint", &["--warn"])];

        fn over(root: &Path) { common::run(root, &["graph-check"]); }

        /// Runs `rename` over "incidents", in prose only.
        #[test]
        fn named_by_const() {
            let root = Example::materialize(STREAMFLOW);
            over(&root);
            // run(&root, &["rename", "a", "b"]);
            git(&root, &["init", "-q"]);
            j.git(&["run"]);
            let s = format!("{}", '"');
            let x = v[0];
        }

        #[test]
        fn loops_a_roster() {
            let root = Example::materialize("examples/incidents/.yidam/warehouse");
            for (command, _) in ROSTER { let _ = command; }
        }

        #[test]
        #[ignore = "slow"]
        fn ignored() { run(Example::materialize("incidents"), &["init"]); }

        #[test]
        fn every_example() {
            for e in common::examples() { cleared("npm").args(["run", "build"]); }
            let r = yidam().arg("init").output();
        }
    "##;
    let found: BTreeMap<String, Covered> = scan(sample, &commands, &examples)
        .into_iter()
        .map(|c| (c.test.clone(), c))
        .collect();
    let names: BTreeSet<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        BTreeSet::from(["every_example", "loops_a_roster", "named_by_const"]),
        "an #[ignore]d test covers nothing, and every other #[test] is one entry"
    );

    let by_const = &found["named_by_const"];
    assert_eq!(
        by_const.commands,
        BTreeSet::from(["graph-check".to_string()]),
        "a helper's command is credited, one in a comment or a git call is not"
    );
    assert_eq!(
        by_const.examples,
        BTreeSet::from(["streamflow".to_string()])
    );

    let roster = &found["loops_a_roster"];
    assert_eq!(
        roster.commands,
        BTreeSet::from(["lint".to_string(), "status".to_string()]),
        "each tuple of a referenced roster is credited"
    );
    assert_eq!(roster.examples, BTreeSet::from(["incidents".to_string()]));
    assert!(
        roster.names.contains("warehouse"),
        "a path segment names a feature"
    );

    let every = &found["every_example"];
    assert_eq!(
        every.commands,
        BTreeSet::from(["init".to_string()]),
        "another program's arguments are not the binary's; .arg on the binary is"
    );
    assert_eq!(every.examples.len(), 2, "examples() reaches every example");
}

/// What one `#[test]` reaches.
#[derive(Debug)]
struct Covered {
    test: String,
    commands: BTreeSet<String>,
    examples: BTreeSet<String>,
    /// Every path segment of every string it reaches, for the feature table.
    names: BTreeSet<String>,
}

/// The entries directly under each example's `.yidam/`, as git tracks them.
fn features_of(examples: &[String]) -> BTreeMap<String, BTreeSet<String>> {
    let mut carried: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for example in examples {
        let prefix = format!("examples/{example}/.yidam/");
        for path in tracked_under(&repo_root(), &prefix) {
            if let Some(entry) = path
                .strip_prefix(&prefix)
                .and_then(|rest| rest.split('/').next())
            {
                carried
                    .entry(entry.to_string())
                    .or_default()
                    .insert(example.clone());
            }
        }
    }
    carried
}

/// The cells, as the value both committed forms are written from.
fn matrix(
    commands: &BTreeSet<String>,
    examples: &[String],
    features: &BTreeMap<String, BTreeSet<String>>,
    tests: &[Covered],
) -> Matrix {
    let mut pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    let mut named: BTreeSet<(&str, &str)> = BTreeSet::new();
    for t in tests {
        if t.commands.is_empty() {
            continue;
        }
        for e in &t.examples {
            for c in &t.commands {
                pairs.insert((c, e));
            }
            for n in &t.names {
                named.insert((n, e));
            }
        }
    }

    let command_rows = commands
        .iter()
        .map(|c| Row {
            name: c.clone(),
            cells: examples
                .iter()
                .map(|e| {
                    if pairs.contains(&(c.as_str(), e.as_str())) {
                        COVERED
                    } else {
                        BLANK
                    }
                })
                .collect(),
        })
        .collect();
    let feature_rows = features
        .iter()
        .map(|(feature, holders)| Row {
            name: feature.clone(),
            cells: examples
                .iter()
                .map(|e| {
                    if !holders.contains(e) {
                        BLANK
                    } else if named.contains(&(feature.as_str(), e.as_str())) {
                        COVERED
                    } else {
                        CARRIED
                    }
                })
                .collect(),
        })
        .collect();

    Matrix {
        examples: examples.to_vec(),
        commands: Table::of_rows(command_rows, false),
        features: Table::of_rows(feature_rows, true),
    }
}

/// The markdown form of a [`Matrix`], and nothing the matrix does not say.
fn render(matrix: &Matrix) -> String {
    let mut out = String::from(
        "# Coverage matrix\n\nGenerated by `tests/suite/coverage_matrix.rs` from the suite's own \
         source, and compared against on every run; rewrite it with `UPDATE_GOLDENS=1`. What \
         counts as covered is the module comment of that file. `x` is covered and `-` is not; \
         in the feature table `o` is a feature the example carries that no test names, and `-` \
         one it does not carry.\n",
    );
    let table = |out: &mut String, first: &str, table: &Table| {
        let _ = writeln!(out, "\n| {first} | {} |", matrix.examples.join(" | "));
        let _ = writeln!(out, "|---|{}", "---|".repeat(matrix.examples.len()));
        for row in &table.rows {
            let cells: Vec<String> = row.cells.chars().map(String::from).collect();
            let _ = writeln!(out, "| {} | {} |", row.name, cells.join(" | "));
        }
    };

    let _ = writeln!(
        out,
        "\n{COMMANDS_HEADING}\n\n{} of {} cells covered.",
        matrix.commands.covered, matrix.commands.of
    );
    table(&mut out, "command", &matrix.commands);
    let _ = writeln!(
        out,
        "\n{FEATURES_HEADING}\n\n{} of {} carried features covered.",
        matrix.features.covered, matrix.features.of
    );
    table(&mut out, "feature", &matrix.features);
    out
}

/// The `x` cells of a rendered matrix, as (table, row, column).
fn covered_cells(text: &str) -> BTreeSet<(String, String, String)> {
    let mut cells = BTreeSet::new();
    let mut table = String::new();
    let mut columns: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            table = heading.to_string();
            columns.clear();
            continue;
        }
        let Some(inner) = line.strip_prefix('|').and_then(|l| l.strip_suffix('|')) else {
            continue;
        };
        let parts: Vec<&str> = inner.split('|').map(str::trim).collect();
        if parts.first().is_some_and(|p| p.starts_with("---")) {
            continue;
        }
        if columns.is_empty() {
            columns = parts.iter().skip(1).map(|s| s.to_string()).collect();
            continue;
        }
        for (column, cell) in columns.iter().zip(parts.iter().skip(1)) {
            if *cell == "x" {
                cells.insert((table.clone(), parts[0].to_string(), column.clone()));
            }
        }
    }
    cells
}

// ---------------------------------------------------------------------------------------------
// The scanner.

/// A source as the scanner reads it: comments, string literals and char literals blanked to
/// spaces (newlines kept), with each string's opening quote left as `"` so the string can be
/// found, and its value held in `strings` under that index.
struct Lexed {
    skel: Vec<char>,
    strings: HashMap<usize, String>,
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn lex(text: &str) -> Lexed {
    let src: Vec<char> = text.chars().collect();
    let n = src.len();
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut skel = Vec::with_capacity(n);
    let mut strings = HashMap::new();
    let mut i = 0;
    while i < n {
        let c = src[i];
        let next = src.get(i + 1).copied();
        let after_ident = i > 0 && is_ident(src[i - 1]);
        if c == '/' && next == Some('/') {
            while i < n && src[i] != '\n' {
                skel.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0usize;
            while i < n {
                if src[i] == '/' && src.get(i + 1) == Some(&'*') {
                    depth += 1;
                    skel.extend([' ', ' ']);
                    i += 2;
                } else if src[i] == '*' && src.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    skel.extend([' ', ' ']);
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    skel.push(blank(src[i]));
                    i += 1;
                }
            }
        } else if !after_ident && (c == 'r' || (c == 'b' && next == Some('r'))) {
            let mut quote = i + if c == 'b' { 2 } else { 1 };
            let mut hashes = 0;
            while src.get(quote) == Some(&'#') {
                hashes += 1;
                quote += 1;
            }
            if src.get(quote) != Some(&'"') {
                skel.push(c);
                i += 1;
                continue;
            }
            let mut k = quote + 1;
            while k < n && !(src[k] == '"' && (1..=hashes).all(|h| src.get(k + h) == Some(&'#'))) {
                k += 1;
            }
            strings.insert(quote, src[quote + 1..k.min(n)].iter().collect());
            let end = (k + 1 + hashes).min(n);
            for (at, &ch) in src.iter().enumerate().take(end).skip(i) {
                skel.push(if at == quote { '"' } else { blank(ch) });
            }
            i = end;
        } else if c == '"' {
            let mut k = i + 1;
            let mut value = String::new();
            while k < n && src[k] != '"' {
                if src[k] == '\\' {
                    k += 1;
                    if let Some(&escaped) = src.get(k) {
                        value.push(match escaped {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                    }
                } else {
                    value.push(src[k]);
                }
                k += 1;
            }
            let end = (k + 1).min(n);
            skel.push('"');
            skel.extend(src[i + 1..end].iter().map(|&ch| blank(ch)));
            strings.insert(i, value);
            i = end;
        } else if c == '\'' {
            // A char literal, or a lifetime or label, which is left alone.
            let end = if next == Some('\\') {
                (i + 3..n).find(|&k| src[k] == '\'').map(|k| k + 1)
            } else if src.get(i + 2) == Some(&'\'') {
                Some(i + 3)
            } else {
                None
            };
            match end {
                Some(end) => {
                    skel.extend(src[i..end].iter().map(|&ch| blank(ch)));
                    i = end;
                }
                None => {
                    skel.push(c);
                    i += 1;
                }
            }
        } else {
            skel.push(c);
            i += 1;
        }
    }
    Lexed { skel, strings }
}

/// A function or a `const`/`static` item, by name and extent in the skeleton.
struct Unit {
    name: String,
    start: usize,
    end: usize,
    /// Run by CI: a `#[test]` function without `#[ignore]`.
    test: bool,
}

/// The identifier starting at `at`, if one does.
fn word_at(skel: &[char], at: usize) -> Option<String> {
    if at >= skel.len() || !is_ident(skel[at]) || skel[at].is_ascii_digit() {
        return None;
    }
    let end = (at..skel.len())
        .find(|&k| !is_ident(skel[k]))
        .unwrap_or(skel.len());
    Some(skel[at..end].iter().collect())
}

/// The keyword `word` stands at `at`, delimited on both sides.
fn keyword_at(skel: &[char], at: usize, word: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    skel.get(at..at + w.len()) == Some(&w[..])
        && (at == 0 || !is_ident(skel[at - 1]))
        && skel.get(at + w.len()).is_some_and(|c| c.is_whitespace())
}

fn skip_space(skel: &[char], mut at: usize) -> usize {
    while at < skel.len() && skel[at].is_whitespace() {
        at += 1;
    }
    at
}

/// The index just past the bracket that closes the one at `open`, counting all three kinds.
fn close_of(skel: &[char], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (k, &c) in skel.iter().enumerate().skip(open) {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(k + 1);
                }
            }
            _ => {}
        }
    }
    None
}

fn units(skel: &[char]) -> Vec<Unit> {
    let mut found = Vec::new();
    for at in 0..skel.len() {
        if keyword_at(skel, at, "fn") {
            let name_at = skip_space(skel, at + 2);
            let Some(name) = word_at(skel, name_at) else {
                continue;
            };
            let Some(open) = (name_at..skel.len()).find(|&k| matches!(skel[k], '{' | ';')) else {
                continue;
            };
            if skel[open] == ';' {
                continue;
            }
            let Some(end) = close_of(skel, open) else {
                continue;
            };
            let attrs_from = (0..at)
                .rev()
                .find(|&k| matches!(skel[k], '}' | ';' | '{'))
                .map_or(0, |k| k + 1);
            let attrs: String = skel[attrs_from..at].iter().collect();
            let test = (attrs.contains("#[test]") || attrs.contains("::test]"))
                && !attrs.contains("#[ignore");
            found.push(Unit {
                name,
                start: at,
                end,
                test,
            });
        } else if keyword_at(skel, at, "const") || keyword_at(skel, at, "static") {
            let name_at = skip_space(skel, at + if skel[at] == 'c' { 5 } else { 6 });
            let Some(name) = word_at(skel, name_at) else {
                continue;
            };
            if name == "fn" || name == "mut" {
                continue;
            }
            let mut depth = 0isize;
            let mut end = None;
            for (k, &c) in skel.iter().enumerate().skip(name_at) {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    ';' if depth == 0 => {
                        end = Some(k + 1);
                        break;
                    }
                    _ => {}
                }
                if depth < 0 {
                    break;
                }
            }
            if let Some(end) = end {
                found.push(Unit {
                    name,
                    start: at,
                    end,
                    test: false,
                });
            }
        }
    }
    found
}

/// Every identifier in `skel[start..end]`.
fn idents(skel: &[char], start: usize, end: usize) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut k = start;
    while k < end {
        if (k == 0 || !is_ident(skel[k - 1])) && !skel[k].is_ascii_digit() && is_ident(skel[k]) {
            if let Some(w) = word_at(skel, k) {
                k += w.len();
                out.insert(w);
                continue;
            }
        }
        k += 1;
    }
    out
}

/// The non-space character before `at`, and its index.
fn before(skel: &[char], at: usize) -> Option<(usize, char)> {
    (0..at)
        .rev()
        .find(|&k| !skel[k].is_whitespace())
        .map(|k| (k, skel[k]))
}

/// The identifier ending at `last`, inclusive.
fn word_ending(skel: &[char], last: usize) -> String {
    let start = (0..=last)
        .rev()
        .find(|&k| !is_ident(skel[k]))
        .map_or(0, |k| k + 1);
    skel[start..=last].iter().collect()
}

/// The callee whose parentheses directly hold `at`, as its path segments
/// (`git::raw_at` → `["git", "raw_at"]`), or nothing when `at` is in a block or a bracket first.
fn callee_of(skel: &[char], at: usize) -> Vec<String> {
    let mut depth = 0usize;
    for k in (0..at).rev() {
        match skel[k] {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' if depth > 0 => depth -= 1,
            '(' => {
                let mut segments = Vec::new();
                let mut end = k;
                while let Some((last, c)) = before(skel, end) {
                    if !is_ident(c) {
                        break;
                    }
                    let word = word_ending(skel, last);
                    let word_start = last + 1 - word.chars().count();
                    segments.push(word);
                    if word_start >= 2 && skel[word_start - 1] == ':' && skel[word_start - 2] == ':'
                    {
                        end = word_start - 2;
                    } else {
                        break;
                    }
                }
                segments.reverse();
                return segments;
            }
            '[' | '{' => return Vec::new(),
            _ => {}
        }
    }
    Vec::new()
}

/// The text of the statement `at` is in, from the previous `;`, `{` or `}`.
fn statement_of(skel: &[char], at: usize) -> String {
    let from = (0..at)
        .rev()
        .find(|&k| matches!(skel[k], ';' | '{' | '}'))
        .map_or(0, |k| k + 1);
    skel[from..at].iter().collect()
}

/// The suite's git fixture module. Every git helper's name starts with this module's name
/// (`git`, `git_at`, `git_out`, `j.git_in`, `git::raw_at`), so that name is read from this
/// path and not spelled out: `git_spawns.rs` allows the program's name as a literal in
/// three files, and this file reads source without running anything.
const GIT_FIXTURES: &str = "tests/common/git.rs";

/// Whether `at` is an argument to a git fixture helper (`git`, `git_at`, `j.git_in`,
/// `git::raw_at`, …), whose arguments are git's and not the binary's.
fn in_git_call(skel: &[char], at: usize) -> bool {
    let helper = std::path::Path::new(GIT_FIXTURES)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(GIT_FIXTURES);
    let callee = callee_of(skel, at);
    let last = callee.last().map(String::as_str).unwrap_or_default();
    last.starts_with(helper) || callee.len() >= 2 && callee[callee.len() - 2].starts_with(helper)
}

/// Whether the statement `at` is in builds a `Command` for some program other than the binary.
fn in_other_program(skel: &[char], at: usize) -> bool {
    let statement = statement_of(skel, at);
    (statement.contains("Command::new(") || statement.contains("cleared("))
        && !statement.contains("yidam")
}

/// Whether the `[` at `at` opens an array literal rather than an index or an attribute.
fn opens_array(skel: &[char], at: usize) -> bool {
    match before(skel, at) {
        None => true,
        Some((k, c)) if is_ident(c) => matches!(
            word_ending(skel, k).as_str(),
            "in" | "return" | "break" | "else" | "match"
        ),
        Some((_, c)) => !matches!(c, ')' | ']' | '#' | '?'),
    }
}

/// The commands the arrays and `.arg(..)` calls in `skel[start..end]` name.
fn commands_in(lx: &Lexed, start: usize, end: usize, known: &BTreeSet<String>) -> BTreeSet<String> {
    let skel = &lx.skel;
    let string_at = |k: usize| -> Option<&String> { lx.strings.get(&k) };
    let mut out = BTreeSet::new();
    for at in start..end {
        if skel[at] == '"' && callee_of(skel, at).last().is_some_and(|c| c == "arg") {
            let statement = statement_of(skel, at);
            if statement.contains("yidam") && !in_other_program(skel, at) {
                if let Some(s) = string_at(at).filter(|s| known.contains(*s)) {
                    out.insert(s.clone());
                }
            }
            continue;
        }
        if skel[at] != '[' || !opens_array(skel, at) {
            continue;
        }
        let Some(close) = close_of(skel, at).filter(|&c| c <= end) else {
            continue;
        };
        if in_git_call(skel, at) || in_other_program(skel, at) {
            continue;
        }
        // The top-level elements, as (first character index) of each.
        let mut elements = Vec::new();
        let mut depth = 0usize;
        let mut element_start = at + 1;
        for k in at + 1..close - 1 {
            match skel[k] {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    elements.push(skip_space(skel, element_start));
                    element_start = k + 1;
                }
                _ => {}
            }
        }
        let last = skip_space(skel, element_start);
        if last < close - 1 {
            elements.push(last);
        }

        let mut plain = Vec::new();
        let mut all_plain = !elements.is_empty();
        for &e in &elements {
            match skel.get(e) {
                Some('"') => plain.push(string_at(e)),
                Some('(') => {
                    all_plain = false;
                    let first = skip_space(skel, e + 1);
                    if let Some(s) = string_at(first).filter(|s| known.contains(*s)) {
                        out.insert(s.clone());
                    }
                }
                _ => all_plain = false,
            }
        }
        let names: Vec<&String> = plain.iter().flatten().copied().collect();
        if all_plain && names.len() >= 2 && names.iter().all(|s| known.contains(*s)) {
            out.extend(names.into_iter().cloned());
        } else if let Some(first) = names.into_iter().find(|s| known.contains(*s)) {
            out.insert(first.clone());
        }
    }
    out
}

/// What each `#[test]` in `text` reaches.
fn scan(text: &str, commands: &BTreeSet<String>, examples: &[String]) -> Vec<Covered> {
    let lx = lex(text);
    let skel = &lx.skel;
    let units = units(skel);
    let mut by_name: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, u) in units.iter().enumerate() {
        by_name.entry(u.name.as_str()).or_default().push(i);
    }

    // What each unit holds by itself.
    struct Own {
        refs: Vec<usize>,
        commands: BTreeSet<String>,
        examples: BTreeSet<String>,
        every_example: bool,
        names: BTreeSet<String>,
    }
    let own: Vec<Own> = units
        .iter()
        .map(|u| {
            let words = idents(skel, u.start, u.end);
            let refs = words
                .iter()
                .filter_map(|w| by_name.get(w.as_str()))
                .flatten()
                .copied()
                .collect();
            let mut found_examples = BTreeSet::new();
            let mut names = BTreeSet::new();
            for (_, value) in lx
                .strings
                .iter()
                .filter(|(at, _)| (u.start..u.end).contains(*at))
            {
                for e in examples {
                    let path = format!("examples/{e}");
                    let into = value.match_indices(&path).any(|(k, _)| {
                        value[k + path.len()..]
                            .chars()
                            .next()
                            .is_none_or(|c| c == '/')
                    });
                    if value == e || into {
                        found_examples.insert(e.clone());
                    }
                }
                names.extend(value.split('/').map(str::to_string));
            }
            let every_example = (u.start..u.end).any(|k| {
                ["examples", "examples_on_disk"].iter().any(|w| {
                    word_at(skel, k).as_deref() == Some(*w)
                        && (k == 0 || !is_ident(skel[k - 1]))
                        && skel.get(skip_space(skel, k + w.len())) == Some(&'(')
                        && !before(skel, k)
                            .is_some_and(|(p, c)| c == 'n' && word_ending(skel, p) == "fn")
                })
            });
            Own {
                refs,
                commands: commands_in(&lx, u.start, u.end, commands),
                examples: found_examples,
                every_example,
                names,
            }
        })
        .collect();

    let mut covered = Vec::new();
    for (i, u) in units.iter().enumerate() {
        if !u.test {
            continue;
        }
        let mut seen = BTreeSet::from([i]);
        let mut queue = vec![i];
        let mut c = Covered {
            test: u.name.clone(),
            commands: BTreeSet::new(),
            examples: BTreeSet::new(),
            names: BTreeSet::new(),
        };
        let mut every = false;
        while let Some(at) = queue.pop() {
            let o = &own[at];
            c.commands.extend(o.commands.iter().cloned());
            c.examples.extend(o.examples.iter().cloned());
            c.names.extend(o.names.iter().cloned());
            every |= o.every_example;
            for &r in &o.refs {
                if seen.insert(r) {
                    queue.push(r);
                }
            }
        }
        if every {
            c.examples.extend(examples.iter().cloned());
        }
        covered.push(c);
    }
    covered
}
