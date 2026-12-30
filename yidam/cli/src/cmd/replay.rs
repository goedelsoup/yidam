//! `yidam replay` — corpus health, reconstructed across the repository's whole history.
//!
//! Every gate in this repository answers about *now*. The harness scores the genesis commit
//! and `lint` scores the working tree, so the question a maintainer actually asks — *is this
//! corpus getting better or worse?* — had no answer that was not assembled by hand.
//!
//! It was assembled by hand once, and the assembling is what found the thing worth finding:
//! one derived repository's orphan rate climbing 22% → 36% across its life while another
//! held zero, and then, on decomposition, that almost all of the gap was ontology shape and
//! the real signal was twelve `recording` nodes arriving in a single sweep. None of that is
//! visible in a snapshot. All of it is visible in a series.
//!
//! The series is a fold over [`super::lint::history::replay`] — the same walk that dates
//! `orphan-in` findings — so a row here and a finding there cannot disagree about what the
//! graph looked like on a given day.

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::cmd::lint::history::Expectation;

/// One class's standing at one commit, against what the class declares.
#[derive(Debug, serde::Serialize, Clone, Default)]
pub struct ClassRow {
    pub nodes: usize,
    /// Nodes nothing points at *and* that `orphan-in` reports — zero for a source class,
    /// whose instances are exempt.
    pub orphans: usize,
    /// Nodes nothing points at, counted for every class including the exempt ones.
    ///
    /// The number `orphans` cannot carry: a source class reads `0 of 12` there, when what
    /// is true is that all twelve are uncited and that is what the class is *for*. Saying
    /// so is the difference between a report that hides the exemption and one that shows
    /// the model holding.
    pub uncited: usize,
    /// `uncited`, `cited`, or `unstated` — what the class declares about being pointed at.
    pub expectation: &'static str,
    /// Whether the class is behaving as it declared.
    ///
    /// `None` when it declared nothing: there is no expectation to meet, and scoring a
    /// class against one it never stated is how a corpus with an unfilled ontology gets
    /// reported as failing.
    pub meets_expectation: Option<bool>,
}

/// The corpus at one commit that touched it.
#[derive(serde::Serialize)]
pub struct ReplayRow {
    pub commit: String,
    pub date: String,
    pub nodes: usize,
    /// Nodes nothing points at, source classes excluded — the same population `orphan-in`
    /// reports, counted as of this commit.
    pub orphans: usize,
    /// Per class. The corpus-wide number is the one that misleads: it sums classes nothing
    /// is meant to point at with classes whose other instances are cited, and only the
    /// second is a finding.
    pub by_class: BTreeMap<String, ClassRow>,
}

#[derive(serde::Serialize)]
struct ReplayReport<'a> {
    replay: &'a [ReplayRow],
}

/// Reconstruct the series, or say why git could not read it. One row per commit that touched
/// the corpus.
pub(crate) fn collect(root: &std::path::Path) -> Result<Vec<ReplayRow>> {
    let mut rows = Vec::new();
    super::lint::history::replay(root, |f| {
        let mut by_class: BTreeMap<String, ClassRow> = BTreeMap::new();
        let cited = f.cited;
        for node in f.out.keys() {
            let row = by_class
                .entry(super::lint::history::class_of(node))
                .or_default();
            row.nodes += 1;
            if !cited.contains_key(node) {
                row.uncited += 1;
            }
        }
        let mut orphans = 0;
        for node in f.orphans() {
            orphans += 1;
            by_class
                .entry(super::lint::history::class_of(node))
                .or_default()
                .orphans += 1;
        }
        for (name, row) in by_class.iter_mut() {
            let declared = f.expectations.get(name).copied();
            row.expectation = declared
                .map(|e| e.as_str())
                .unwrap_or(Expectation::Unstated.as_str());
            // Met, per what was declared: a source class expects every instance uncited, a
            // class declaring an inbound edge expects none. A class that declared nothing
            // is scored against nothing.
            row.meets_expectation = declared.map(|e| match e {
                Expectation::Uncited => row.uncited == row.nodes,
                Expectation::Cited => row.uncited == 0,
                Expectation::Unstated => true,
            });
        }
        let iso = crate::cmd::export::unix_to_iso(f.ts.max(0) as u64);
        rows.push(ReplayRow {
            commit: f.sha.chars().take(7).collect(),
            date: iso.split('T').next().unwrap_or(&iso).to_string(),
            nodes: f.out.len(),
            orphans,
            by_class,
        });
    })?;
    Ok(rows)
}

/// Keep `n` rows, evenly spaced, always including the first and last.
///
/// A repository with 200 corpus commits prints 200 rows, which is a series nobody reads. The
/// sample is of the *rendering* and not of the walk: every commit is still replayed, so a
/// sampled row carries the true state at that commit rather than an interpolation.
///
/// One row is the last, the state at `HEAD`, which is the row every larger `n` also ends on.
fn sample(rows: &[ReplayRow], n: usize) -> Vec<&ReplayRow> {
    if n == 0 || rows.len() <= n {
        return rows.iter().collect();
    }
    let last = rows.len() - 1;
    if n == 1 {
        return vec![&rows[last]];
    }
    (0..n)
        .map(|i| &rows[i * last / (n - 1)])
        .collect::<Vec<_>>()
}

pub(crate) fn render(rows: &[ReplayRow], every: usize) -> String {
    if rows.is_empty() {
        return "No corpus history (no commits touching .yidam/corpus/).".to_string();
    }
    let shown = sample(rows, every);
    // `Uncited%` and not `Share`: a share of what was the whole ambiguity. This column is
    // the *corrected* series — source classes are excluded from `orphans`, so it is the
    // 7% → 18% figure the measurement document ended up quoting rather than the 22% → 36%
    // it opens with. Naming it is what keeps a reader from re-deriving the reading that
    // document spends a section undoing.
    let mut out = String::from("Date         Commit    Nodes   Uncited   Uncited%\n");
    out.push_str("──────────   ───────   ─────   ───────   ────────\n");
    for r in &shown {
        let pct = if r.nodes == 0 {
            0
        } else {
            r.orphans * 100 / r.nodes
        };
        let _ = writeln!(
            out,
            "{:<10}   {:<7}   {:>5}   {:>7}   {:>7}%",
            r.date, r.commit, r.nodes, r.orphans, pct
        );
    }
    // The two counts here are different populations and both are called "uncited", so the
    // difference is stated rather than left to be inferred. The series counts what
    // `orphan-in` would report; the breakdown counts every uncited node, because a source
    // class reading `0` there would hide the exemption instead of showing it working.
    out.push_str(
        "\nSeries excludes source classes — the classes whose instances nothing is meant to\n\
         point at. The breakdown below counts every uncited node, those included.\n",
    );
    if shown.len() < rows.len() {
        let _ = write!(
            out,
            "\n{} of {} commits shown. --every 0 for all; --format json carries every row and \
             the per-class breakdown.\n",
            shown.len(),
            rows.len()
        );
    }

    // A corpus-wide number cannot say whether a class is behaving as its ontology declared,
    // and that — not the level — is the question. So the breakdown is printed beside the
    // series rather than left to the JSON, and each class is read against what it declared
    // rather than against a corpus average that sums classes with different expectations.
    if let Some(head) = rows.last() {
        let mut named: Vec<(&String, &ClassRow)> = head
            .by_class
            .iter()
            .filter(|(_, c)| c.uncited > 0)
            .collect();
        if !named.is_empty() {
            named.sort_by(|a, b| b.1.uncited.cmp(&a.1.uncited).then(a.0.cmp(b.0)));
            out.push_str("\nUncited at HEAD, by class, against what the class declares\n");
            for (name, c) in named {
                let _ = writeln!(
                    out,
                    "  {:<24} {:>3} of {:<3}  {}",
                    name,
                    c.uncited,
                    c.nodes,
                    verdict(c)
                );
            }
        }
    }
    out
}

/// How one class reads against its own declaration.
///
/// The three phrasings are deliberately not gradations of the same thing. A source class at
/// 12 of 12 is the model *working*; a class expecting citation with 13 of 20 is the only
/// one of the three that is a finding; and a class that declared nothing is not being
/// scored at all — saying "no expectation declared" rather than nothing keeps the reader
/// from reading silence as a pass.
fn verdict(c: &ClassRow) -> String {
    match (c.expectation, c.meets_expectation) {
        ("uncited", Some(true)) => "uncited by design — the ontology holding".to_string(),
        ("uncited", _) => format!(
            "declared a source class, and {} of its instances are cited",
            c.nodes - c.uncited
        ),
        ("cited", _) => "declared cited — this is the asymmetry worth reading".to_string(),
        _ => "the class declares no edges, so no expectation to read against".to_string(),
    }
}

pub fn replay(
    root: Option<&std::path::Path>,
    format: crate::report::Format,
    every: usize,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let rows = collect(&root).context("git could not be asked for the corpus's history")?;
    crate::report::finish(&root, format, ReplayReport { replay: &rows }, |r| {
        print!("{}", render(r.replay, every))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(date: &str, nodes: usize, orphans: usize) -> ReplayRow {
        ReplayRow {
            commit: "abc1234".into(),
            date: date.into(),
            nodes,
            orphans,
            by_class: BTreeMap::new(),
        }
    }

    #[test]
    fn an_empty_history_says_so() {
        assert!(render(&[], 8).contains("No corpus history"));
    }

    /// The ends are what a trend is read from, so neither is ever the row dropped.
    #[test]
    fn sampling_keeps_the_first_and_last() {
        let rows: Vec<ReplayRow> = (0..50)
            .map(|i| row(&format!("2026-01-{i:02}"), i, 0))
            .collect();
        let s = sample(&rows, 5);
        assert_eq!(s.len(), 5);
        assert_eq!(s[0].date, rows[0].date);
        assert_eq!(s[4].date, rows[49].date);
    }

    fn series(len: usize) -> Vec<ReplayRow> {
        (0..len).map(|i| row("2026-01-01", i, 0)).collect()
    }

    /// `--every 1` is the state at `HEAD`: the last row, whatever the length.
    #[test]
    fn one_row_over_one_row_is_that_row() {
        let rows = series(1);
        let s = sample(&rows, 1);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].nodes, 0);
    }

    #[test]
    fn one_row_over_two_rows_is_the_last() {
        let rows = series(2);
        let s = sample(&rows, 1);
        assert_eq!(s.iter().map(|r| r.nodes).collect::<Vec<_>>(), vec![1]);
    }

    #[test]
    fn one_row_over_many_rows_is_the_last() {
        let rows = series(50);
        let s = sample(&rows, 1);
        assert_eq!(s.iter().map(|r| r.nodes).collect::<Vec<_>>(), vec![49]);
    }

    #[test]
    fn two_rows_are_the_first_and_the_last() {
        let rows = series(9);
        let s = sample(&rows, 2);
        assert_eq!(s.iter().map(|r| r.nodes).collect::<Vec<_>>(), vec![0, 8]);
    }

    #[test]
    fn as_many_rows_as_there_are_or_more_is_every_row_once() {
        let rows = series(4);
        for n in [4, 5, 100] {
            let s = sample(&rows, n);
            assert_eq!(
                s.iter().map(|r| r.nodes).collect::<Vec<_>>(),
                vec![0, 1, 2, 3],
                "n of {n}"
            );
        }
    }

    #[test]
    fn zero_is_every_row_once() {
        let rows = series(4);
        let s = sample(&rows, 0);
        assert_eq!(
            s.iter().map(|r| r.nodes).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
    }

    #[test]
    fn a_short_series_is_not_sampled() {
        let rows: Vec<ReplayRow> = (0..3).map(|i| row("2026-01-01", i, 0)).collect();
        assert_eq!(sample(&rows, 8).len(), 3);
        assert_eq!(sample(&rows, 0).len(), 3, "0 means every row");
    }

    /// Dropping rows silently would make a truncated series read as a complete one.
    #[test]
    fn a_sampled_render_says_what_it_dropped() {
        let rows: Vec<ReplayRow> = (0..40).map(|i| row("2026-01-01", i, 0)).collect();
        let text = render(&rows, 5);
        assert!(text.contains("5 of 40 commits shown"), "{text}");
        assert!(
            !render(&rows, 0).contains("commits shown"),
            "nothing dropped"
        );
    }

    #[test]
    fn the_share_is_orphans_over_nodes() {
        let text = render(&[row("2026-01-01", 96, 18)], 0);
        assert!(text.contains("18"), "{text}");
        assert!(text.contains("18%"), "18 of 96 is 18%: {text}");
    }

    fn class_row(nodes: usize, uncited: usize, expectation: &'static str) -> ClassRow {
        ClassRow {
            nodes,
            orphans: if expectation == "uncited" { 0 } else { uncited },
            uncited,
            expectation,
            meets_expectation: match expectation {
                "uncited" => Some(uncited == nodes),
                "cited" => Some(uncited == 0),
                _ => None,
            },
        }
    }

    fn head_with(classes: &[(&str, ClassRow)]) -> ReplayRow {
        let mut r = row("2026-01-01", 0, 0);
        for (name, c) in classes {
            r.nodes += c.nodes;
            r.orphans += c.orphans;
            r.by_class.insert(name.to_string(), c.clone());
        }
        r
    }

    /// The whole point of the breakdown. Three classes, three readings, and a corpus-wide
    /// number would have summed them into one that means none of them.
    #[test]
    fn each_class_is_read_against_what_it_declared() {
        let head = head_with(&[
            ("person", class_row(3, 3, "uncited")),
            ("band", class_row(2, 1, "cited")),
            ("note", class_row(2, 1, "unstated")),
        ]);
        let out = render(&[head], 0);

        assert!(out.contains("person"), "{out}");
        assert!(
            out.contains("uncited by design — the ontology holding"),
            "a source class at 100% is the model working, not a finding:\n{out}"
        );
        assert!(
            out.contains("this is the asymmetry worth reading"),
            "a class declaring citation with an uncited instance is the finding:\n{out}"
        );
        assert!(
            out.contains("no expectation to read against"),
            "silence must read as silence, not as a pass:\n{out}"
        );
    }

    /// A source class whose instances ARE cited is the ontology being wrong about itself —
    /// the opposite finding, and one no corpus-wide rate can express.
    #[test]
    fn a_source_class_that_is_cited_is_reported_as_such() {
        let head = head_with(&[("person", class_row(4, 3, "uncited"))]);
        let out = render(&[head], 0);
        assert!(
            out.contains("declared a source class, and 1 of its instances are cited"),
            "{out}"
        );
    }

    /// The column reads `Uncited%` because a share of *what* was the ambiguity, and the two
    /// populations on this report are different: the series excludes source classes, the
    /// breakdown does not. A reader must not have to infer that.
    #[test]
    fn the_report_states_which_population_each_count_is_over() {
        let head = head_with(&[("person", class_row(3, 3, "uncited"))]);
        let out = render(&[head], 0);
        assert!(out.contains("Uncited%"), "{out}");
        assert!(out.contains("Series excludes source classes"), "{out}");
        assert!(
            out.contains("counts every uncited node, those included"),
            "{out}"
        );
    }

    /// The series column is the corrected figure: source classes are excluded from
    /// `orphans`, so a corpus that is *entirely* source classes reads 0% rather than 100%.
    /// That is the 22% → 7% correction the measurement document ended up making to itself.
    #[test]
    fn the_series_excludes_source_classes_from_its_percentage() {
        let head = head_with(&[("person", class_row(10, 10, "uncited"))]);
        let out = render(&[head], 0);
        let series = out.lines().nth(2).unwrap();
        assert!(
            series.contains("0%"),
            "every node is uncited by design; the series must not read 100%: {series}"
        );
        // …and the breakdown still says all ten are uncited, so the exemption is visible
        // rather than hidden.
        assert!(out.contains("10 of 10"), "{out}");
    }

    /// A class with nothing uncited is not listed: the breakdown is the exceptions, and a
    /// healthy class in it is a line nobody reads past.
    #[test]
    fn a_class_with_nothing_uncited_is_not_listed() {
        let head = head_with(&[
            ("band", class_row(3, 0, "cited")),
            ("note", class_row(2, 1, "unstated")),
        ]);
        let out = render(&[head], 0);
        assert!(!out.contains("band"), "{out}");
        assert!(out.contains("note"), "{out}");
    }

    /// The contract's `null`, end to end through `collect` — the field itself rather than
    /// the frame it is derived from.
    ///
    /// `gauge` declares `target: concept, direction: in`, which says instances of a concept
    /// point at a gauge. It NAMES `concept` and asserts nothing about anything pointing at
    /// one, so a `concept` carrying no `edges:` has declared nothing and must be scored
    /// against nothing. It was scored against `uncited == 0` instead, because the reading
    /// here was direction-blind (#659) — and the instance below is uncited, so the row said
    /// `false`: a class reported as failing an expectation it never stated, which is the one
    /// thing the contract says this field must never do.
    #[test]
    fn a_class_the_ontology_only_names_is_scored_against_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        let git = |args: &[&str]| crate::git::fixture::git(root, args);
        let write = |rel: &str, body: &str| {
            let p = root.join(".yidam/corpus").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        };
        crate::git::fixture::init(root);

        write(
            "gauge.ont.yml",
            "class: gauge\nedges:\n  - relationship: measured-by\n    target: concept\n    direction: in\n",
        );
        write("concept.ont.yml", "class: concept\n");
        write("concept/a.yml", "class: concept\nlinks: []\n");
        write("gauge/g.yml", "class: gauge\nlinks: []\n");
        git(&["add", "-A"]);
        git(&[
            "commit",
            "-q",
            "-m",
            "establish: concept, named from the gauge's end",
        ]);

        let rows = collect(root).unwrap();
        let by_class = &rows.last().expect("one commit touched the corpus").by_class;
        let concept = &by_class["concept"];
        assert_eq!(concept.uncited, 1, "the premise: nothing points at it");
        assert_eq!(concept.expectation, "unstated", "{by_class:?}");
        assert_eq!(concept.meets_expectation, None, "{by_class:?}");
        // And the class that did declare is still scored, so this is not a blanket `null`.
        assert_eq!(by_class["gauge"].meets_expectation, Some(false));
    }
}

/// `yidam replay`'s arguments (#1629).
///
/// `--format` is declared here rather than flattened from [`crate::cmd::FormatArg`], because
/// its help says what `json` carries that the prose does not.
#[derive(clap::Args, Debug)]
pub struct ReplayArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Rows to print. 0 prints every commit that touched the corpus. Ignored by
    /// `--format json`, which always carries the whole series.
    #[arg(long, default_value_t = 12)]
    every: usize,
    /// Output format. `json` carries every row and the per-class breakdown.
    #[arg(long, value_enum, default_value_t = crate::report::Format::Text)]
    format: crate::report::Format,
}

impl ReplayArgs {
    /// Run `yidam replay` as these arguments ask.
    pub fn run(self) -> Result<()> {
        replay(self.root.as_deref(), self.format, self.every)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::ReplayArgs;

    #[derive(Parser)]
    struct ReplayArgsHarness {
        #[command(flatten)]
        args: ReplayArgs,
    }

    fn replay_args(argv: &[&str]) -> Result<ReplayArgs, clap::Error> {
        ReplayArgsHarness::try_parse_from(std::iter::once("replay").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn replay_declares_root_every_and_its_own_format() {
        assert_eq!(
            crate::cmd::args::declared::<ReplayArgsHarness>(),
            [
                crate::cmd::args::ROOT_DECLARED,
                "--every <EVERY> [default: 12] — Rows to print. 0 prints every commit that \
                 touched the corpus. Ignored by `--format json`, which always carries the whole \
                 series",
                "--format <FORMAT> [default: text] [possible: text (Human-readable prose, \
                 byte-identical to what this CLI has always printed) | json (The \
                 machine-readable contract in this module)] — Output format. `json` carries \
                 every row and the per-class breakdown",
            ]
        );
    }

    #[test]
    fn replay_bare_reads_here_twelve_rows_as_text() {
        let a = replay_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert_eq!(a.every, 12);
        assert!(!a.format.is_json());
    }

    #[test]
    fn replay_flags_land_in_their_own_fields() {
        let a = replay_args(&["--every", "0", "--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert_eq!(a.every, 0);
        assert!(a.format.is_json());
    }

    #[test]
    fn replay_refuses_an_every_that_is_not_a_count() {
        let e = replay_args(&["--every", "many"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::ValueValidation);
    }

    #[test]
    fn replay_refuses_a_format_it_does_not_have() {
        let e = replay_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
