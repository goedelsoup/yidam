//! The order the root README is read in (#2272, #2268, #2097; all part of #2267).
//!
//! A README is read from the top by someone who has not decided to stay. For most of this
//! repository's life the file opened with the model, reached its first command at line 76,
//! named seven borrowed terms 150 lines before the table that says what they mean, and never
//! named `yidam init`, the one start an installed binary can make without a checkout of the
//! template. Each of those was a true page in the wrong order, and nothing that reads prose
//! for accuracy notices an order.
//!
//! Three orders are held here, one per issue:
//!
//! - the first command comes before the model (#2272);
//! - the corpus `yidam init` makes comes before the clone of the template, in the README and
//!   in the quickstart (#2268);
//! - no term of the Naming table is used above the table (#2097).
//!
//! What the README *shows* is held where it is produced: the two lines the gate prints by
//! `journey_smoke_the_first_corpus_the_readme_prints_passes_its_gate`, the agent session by the
//! journey the README's marker names, and the plugin's install lines by `claude_plugin.rs`.
//! Those run the binary, so they are in the suite and not here.

use crate::common::repo_root;

const README: &str = "README.md";
const QUICKSTART: &str = "docs/quickstart.md";

/// The latest line the README's first `sh` block may open on.
///
/// It opens on line 10: the title, the one sentence that says what yidam is, the
/// `Getting started` heading and one line of lead-in, with the blank lines between them. The
/// bound is fifteen, not ten, so that sentence can grow by a line or gain a second one without
/// a gate being edited. Fifteen is still short of anything that is a section: a heading, a
/// paragraph under it and the blank lines around both do not fit in the five lines left, and
/// a section ahead of the install line is what #2272 was filed about.
const FIRST_COMMAND_BY: usize = 15;

/// The first row of the table that maps git onto the graph. `docs_site.rs` requires the table
/// in the README word for word, so it is the one line a rewrite cannot move out from under this
/// gate, and the section it sits in is the first that defines a term of the model.
const MODEL_TABLE: &str = "| In Git | In the knowledge graph |";

/// The clone of the template, however the line around it is written.
const TEMPLATE_CLONE: &str = "git clone https://github.com/goedelsoup/yidam";

fn read(rel: &str) -> String {
    let p = repo_root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} is unreadable ({e})", p.display()))
}

/// The 1-based number of the first line at or after `from` that `is` accepts.
fn line_from(text: &str, from: usize, is: impl Fn(&str) -> bool) -> Option<usize> {
    text.lines()
        .enumerate()
        .skip(from.saturating_sub(1))
        .find(|(_, l)| is(l))
        .map(|(i, _)| i + 1)
}

/// The four-command path, as the lines a reader would copy: where each of `git init`,
/// `yidam init` and the gate first appears, each looked for after the one before it.
fn init_path(rel: &str, text: &str) -> [usize; 3] {
    let step = |from: usize, what: &str, is: &dyn Fn(&str) -> bool| {
        line_from(text, from, |l| is(l.trim())).unwrap_or_else(|| {
            panic!(
                "{rel} has no line that runs `{what}` after line {from}. The path an installed \
                 binary can take on its own is `git init`, `yidam init`, then \
                 `yidam graph-check && yidam lint`, in that order (#2268)."
            )
        })
    };
    let git_init = step(1, "git init", &|l| l.starts_with("git init"));
    let init = step(git_init, "yidam init", &|l| {
        l == "yidam init" || l.starts_with("yidam init ")
    });
    let gate = step(init, "yidam graph-check && yidam lint", &|l| {
        l.starts_with("yidam graph-check && yidam lint")
    });
    [git_init, init, gate]
}

/// The heading of the section a line sits in: the last `## ` line at or above it.
fn section_of(text: &str, line: usize) -> (usize, &str) {
    text.lines()
        .enumerate()
        .take(line)
        .filter(|(_, l)| l.starts_with("## "))
        .last()
        .map(|(i, l)| (i + 1, l))
        .unwrap_or_else(|| panic!("line {line} of {README} is under no `## ` heading"))
}

#[test]
fn the_first_command_comes_before_the_model() {
    let text = read(README);
    let first = line_from(&text, 1, |l| l.trim() == "```sh")
        .unwrap_or_else(|| panic!("{README} has no ```sh block at all"));
    let table = line_from(&text, 1, |l| l.trim() == MODEL_TABLE).unwrap_or_else(|| {
        panic!(
            "{README} has no `{MODEL_TABLE}` row, which `docs_site.rs` requires of it; this \
             gate finds the model's section by that row"
        )
    });
    let (model, heading) = section_of(&text, table);

    assert!(
        first <= FIRST_COMMAND_BY,
        "{README}'s first ```sh block opens on line {first}, past line {FIRST_COMMAND_BY}. \
         Something has been placed ahead of the install line. A reader weighs the model after \
         running a command, not before (#2272)."
    );
    assert!(
        first < model,
        "{README}'s first ```sh block (line {first}) is below `{heading}` (line {model}), the \
         section that defines the model"
    );
    let [_, _, gate] = init_path(README, &text);
    assert!(
        gate < model,
        "{README} runs the gate on line {gate}, below `{heading}` (line {model}). #2272 asks \
         for the install line and one gated result above the model, so the commit kinds can \
         point back at something the reader has run."
    );
}

#[test]
fn the_corpus_an_installed_binary_makes_comes_before_the_template_clone() {
    for rel in [README, QUICKSTART] {
        let text = read(rel);
        let [git_init, init, gate] = init_path(rel, &text);
        // Without a clone in the file the comparison below would hold of anything.
        let clone = line_from(&text, 1, |l| l.contains(TEMPLATE_CLONE)).unwrap_or_else(|| {
            panic!(
                "{rel} no longer writes `{TEMPLATE_CLONE}`. If the template route has left \
                 this file, take the file out of this gate on purpose; if the line was \
                 reworded, this gate has stopped comparing anything."
            )
        });
        assert!(
            gate < clone,
            "{rel} clones the template on line {clone}, before it has finished the path that \
             needs no clone (`git init` on line {git_init}, `yidam init` on {init}, the gate \
             on {gate}). The shortest route to a passing gate is the one an installed binary \
             takes alone, and it goes first (#2268)."
        );
    }
}

/// The terms the Naming table glosses, with the line its header is on.
fn naming_table(text: &str) -> (usize, Vec<String>) {
    let header = line_from(text, 1, |l| l.trim_start().starts_with("| Term |"))
        .unwrap_or_else(|| panic!("{README} has no table whose first column is `Term`"));
    let terms = text
        .lines()
        .skip(header + 1)
        .take_while(|l| l.starts_with('|'))
        .filter_map(|row| {
            let cell = row.trim_start_matches('|').split('|').next()?.trim();
            Some(cell.strip_prefix("**")?.strip_suffix("**")?.to_lowercase())
        })
        .collect();
    (header, terms)
}

/// Whether `term` occurs in `line` as a word: not inside a longer run of letters or digits.
fn uses(line: &str, term: &str) -> bool {
    let line = line.to_lowercase();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(term).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + term.len()..].chars().next();
        !before.is_some_and(word) && !after.is_some_and(word)
    })
}

#[test]
fn no_borrowed_term_is_used_above_the_table_that_glosses_it() {
    let text = read(README);
    let (header, terms) = naming_table(&text);
    // Seven terms when #2097 was filed, and `kuten`, which the CLI used and the table lacked.
    // A parse that stops reading rows would otherwise pass with nothing to look for.
    assert!(
        terms.len() >= 8 && terms.iter().any(|t| t == "kuten"),
        "the Naming table in {README} parsed as {terms:?}: fewer than the eight terms it held \
         when this gate was written, or without `kuten`"
    );
    assert!(
        uses("drop files into `samudaya/` first", "samudaya")
            && uses("the branch `ma/<name>`", "ma")
            && !uses("the main branch, in markdown format", "ma"),
        "`uses` no longer tells a term from the letters of a longer word"
    );

    let mut early = Vec::new();
    for (i, line) in text.lines().take(header - 1).enumerate() {
        // `yidam` is the project's own name and the file's first word.
        for term in terms.iter().filter(|t| *t != "yidam") {
            if uses(line, term) {
                early.push(format!("  {README}:{}: `{term}` — {}", i + 1, line.trim()));
            }
        }
    }
    assert!(
        early.is_empty(),
        "{README} uses a borrowed term above the Naming table (line {header}), which is the \
         only place the file says what it means (#2097). Say it in plain words there, or move \
         the sentence below the table:\n{}",
        early.join("\n")
    );
}
