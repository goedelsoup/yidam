//! The coverage matrix: which commands and which corpus features the CLI suite drives over
//! each shipped example (#2139, #2151).
//!
//! This crate does not compute it. `tests/suite/coverage_matrix.rs` in the CLI reads it out of
//! the suite's own source, and its module comment is the definition of "covered". That test
//! builds a [`Matrix`], renders the markdown golden from it, and writes the same value as
//! `tests/goldens/coverage-matrix.json`, which the merge reads back through [`Matrix::parse`].
//! The type lives here so the test that writes the file and the report that carries it share
//! one shape held by the compiler, where two hand-kept shapes would agree only by review.
//!
//! # Why a row is a string of marks
//!
//! The marks are the markdown table's own, one per example in [`Matrix::examples`]' order, so
//! a row of the committed JSON reads as the row of the table it is and a change to one cell is
//! a one-line diff. An array of words would be a line a cell, six hundred of them.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

/// A command the suite runs over the example, or a feature a test that runs a command over
/// the example names.
pub const COVERED: char = 'x';

/// In the command table, a pair no test reaches. In the feature table, a feature the example
/// does not carry, which is nothing to cover.
pub const BLANK: char = '-';

/// Feature table only: the example carries the feature and no test names it.
pub const CARRIED: char = 'o';

/// Both tables over one set of examples.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matrix {
    /// The columns of both tables, in the order every row's marks follow.
    pub examples: Vec<String>,
    pub commands: Table,
    pub features: Table,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    /// How many cells are [`COVERED`].
    pub covered: usize,
    /// What `covered` is out of: every cell of the command table, and the carried cells of
    /// the feature table. A feature an example does not carry is not in the denominator.
    pub of: usize,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    /// One mark per example.
    pub cells: String,
}

impl Table {
    /// A table whose counts are what its rows say, so no caller states them separately.
    pub fn of_rows(rows: Vec<Row>, features: bool) -> Self {
        let (covered, of) = counts(&rows, features);
        Self { covered, of, rows }
    }
}

fn counts(rows: &[Row], features: bool) -> (usize, usize) {
    let count = |mark: char| -> usize {
        rows.iter()
            .map(|r| r.cells.chars().filter(|c| *c == mark).count())
            .sum()
    };
    let covered = count(COVERED);
    let of = if features {
        covered + count(CARRIED)
    } else {
        rows.iter().map(|r| r.cells.chars().count()).sum()
    };
    (covered, of)
}

impl Matrix {
    /// Read the committed JSON form, refusing one that does not describe a grid.
    ///
    /// The file is written by a test and read by a page, with a person's `git add` between
    /// them. A hand edit that drops a mark would shift every later cell of its row under the
    /// wrong example, and a stale count would be printed above cells that contradict it, so
    /// both are errors here and not something the page is left to draw.
    pub fn parse(text: &str) -> Result<Self> {
        let matrix: Matrix = serde_json::from_str(text).context("parsing the coverage matrix")?;
        if matrix.examples.is_empty() {
            bail!("the coverage matrix names no examples");
        }
        matrix.check("commands", &matrix.commands, false)?;
        matrix.check("features", &matrix.features, true)?;
        Ok(matrix)
    }

    fn check(&self, table: &str, t: &Table, features: bool) -> Result<()> {
        let allowed: &[char] = if features {
            &[COVERED, BLANK, CARRIED]
        } else {
            &[COVERED, BLANK]
        };
        for row in &t.rows {
            let width = row.cells.chars().count();
            if width != self.examples.len() {
                bail!(
                    "coverage matrix, {table} row `{}`: {width} mark(s) for {} example(s)",
                    row.name,
                    self.examples.len()
                );
            }
            if let Some(unknown) = row.cells.chars().find(|c| !allowed.contains(c)) {
                bail!(
                    "coverage matrix, {table} row `{}`: `{unknown}` is not a mark of this table",
                    row.name
                );
            }
        }
        let (covered, of) = counts(&t.rows, features);
        if (t.covered, t.of) != (covered, of) {
            bail!(
                "coverage matrix, {table}: says {} of {} covered and its rows say {covered} of \
                 {of}",
                t.covered,
                t.of
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, cells: &str) -> Row {
        Row {
            name: name.to_string(),
            cells: cells.to_string(),
        }
    }

    fn sample() -> Matrix {
        Matrix {
            examples: vec!["a".to_string(), "b".to_string()],
            commands: Table::of_rows(vec![row("lint", "x-"), row("clone", "--")], false),
            features: Table::of_rows(vec![row("corpus", "xo"), row("warehouse", "-x")], true),
        }
    }

    fn refused(matrix: &Matrix) -> String {
        let text = serde_json::to_string(matrix).expect("serializes");
        Matrix::parse(&text)
            .expect_err("a matrix that is not a grid was read")
            .to_string()
    }

    #[test]
    fn the_counts_are_read_from_the_rows() {
        let m = sample();
        assert_eq!((m.commands.covered, m.commands.of), (1, 4));
        // The uncarried cell is not in the denominator.
        assert_eq!((m.features.covered, m.features.of), (2, 3));
    }

    #[test]
    fn what_is_written_is_what_is_read() {
        let m = sample();
        let text = serde_json::to_string_pretty(&m).expect("serializes");
        assert_eq!(Matrix::parse(&text).expect("parses"), m);
    }

    #[test]
    fn a_row_of_the_wrong_width_is_refused() {
        let mut m = sample();
        m.commands.rows[0].cells = "x".to_string();
        assert!(refused(&m).contains("1 mark(s) for 2 example(s)"));
    }

    #[test]
    fn a_mark_the_table_does_not_use_is_refused() {
        let mut m = sample();
        // `o` means something only where a feature can be carried.
        m.commands.rows[1].cells = "o-".to_string();
        assert!(refused(&m).contains("is not a mark of this table"));
    }

    #[test]
    fn a_count_its_rows_contradict_is_refused() {
        let mut m = sample();
        m.features.covered = 3;
        assert!(refused(&m).contains("its rows say 2 of 3"));
    }

    #[test]
    fn a_matrix_over_no_examples_is_refused() {
        let mut m = sample();
        m.examples.clear();
        assert!(refused(&m).contains("names no examples"));
    }
}
