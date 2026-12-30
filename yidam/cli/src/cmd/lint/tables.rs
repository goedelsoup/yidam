//! The declared-table checks (RFC-0059 §2.2): a `dataset` entry's `columns:` is a declaration,
//! and its table file is held to it.
//!
//! All three read the working tree, and ask git only whether the file is tracked: a table is
//! the bytes a calculator would read now, and an untracked one is a file no clone would have.

use std::collections::HashSet;
use std::path::Path;

use super::model::{Check, CheckSpec, Severity, Violation};
use super::unread;
use crate::corpus::{Node, Source};
use crate::table::{self, Declaration, Rows};

pub(crate) const DECLARATION_INVALID: CheckSpec = CheckSpec {
    id: "table-declaration-invalid",
    title: "A dataset entry's `columns:` declares a table it can be held to",
    severity: Severity::Error,
    rationale: "An entry that carries `columns:` either declares a table or is reported. A \
             declaration with a refused column type, a duplicate column, a key naming no column, \
             or a file that is not one tracked `.tsv` or `.csv` cannot be checked against, so it \
             is reported here and its file is not read against it (RFC-0059 §2.2).",
};
pub(crate) const SHAPE: CheckSpec = CheckSpec {
    id: "table-shape",
    title: "A declared table holds the rows its declaration describes",
    severity: Severity::Error,
    rationale:
        "A table its declaration does not describe is read by a calculator as if it did. The \
             header, each row's width, each required cell, each cell's type, each closed value \
             and each key are held to the declaration, by the reader `yidam run` and the `#row=` \
             citation share. One file reports twenty findings, then a count (RFC-0059 §2.2).",
};
pub(crate) const REF_UNRESOLVED: CheckSpec = CheckSpec {
    id: "table-ref-unresolved",
    title: "A table's `ref` cell names a node the corpus holds",
    severity: Severity::Warn,
    rationale: "A `ref` cell names a node in RFC-0032's reference grammar. A warning and not an \
             error, because an extract may run ahead of the corpus and the cell is still a fact \
             about the source (RFC-0059 §2.2).",
};

/// One declared table, as far as it could be read.
pub(crate) enum Table {
    /// The declaration is malformed, or the file is missing, untracked or unreadable as its
    /// format. Each string is one reason, said about the entry.
    Invalid { entry_rel: String, why: Vec<String> },
    /// The table beside this one was read, and git could not say whether its file is tracked
    /// (#3138).
    Unlisted { entry_rel: String, why: String },
    /// The file was read. `departures` is what [`table::shape`] found, uncapped.
    Read {
        decl: Declaration,
        rows: Rows,
        departures: Vec<table::Departure>,
    },
}

/// Every table the catalog declares, read and shaped.
///
/// The one place a declaration meets its file, shared by `lint`, `yidam run` and the `#row=`
/// citation so the three cannot disagree about what a table holds. `read` is how a file's bytes
/// are obtained — the overlay under `lint`, the disk under `run` — and `tracked` is git's
/// listing, which is consulted only when some entry declares a table.
pub(crate) fn declared(
    root: &Path,
    sources: &[Source],
    read: &dyn Fn(&Path) -> Option<String>,
) -> Vec<Table> {
    let decls: Vec<(&Source, Result<Declaration, Vec<String>>)> = sources
        .iter()
        .filter(|s| s.malformed.is_none())
        .filter_map(|s| table::declaration(s).map(|d| (s, d)))
        .collect();
    if decls.is_empty() {
        return Vec::new();
    }
    // Outside a repository nothing is tracked and the file is read, as `run` reads it.
    let listed = unread::tracked(root);
    let untold = listed
        .as_ref()
        .err()
        .and_then(|why| unread::reason(root, why));
    let unlisted: Vec<Table> = untold
        .into_iter()
        .flat_map(|why| {
            decls
                .iter()
                .filter(|(_, d)| d.is_ok())
                .map(move |(s, _)| Table::Unlisted {
                    entry_rel: s.rel.clone(),
                    why: why.clone(),
                })
        })
        .collect();
    decls
        .into_iter()
        .map(|(s, d)| match d {
            Err(why) => Table::Invalid {
                entry_rel: s.rel.clone(),
                why,
            },
            Ok(decl) => {
                let file = root.join(&decl.path);
                let text = read(&file);
                let tracked = listed.as_ref().map_or(true, |l| l.contains(&decl.path));
                let unreadable = |detail: String| Table::Read {
                    departures: vec![table::Departure {
                        line: 0,
                        column: None,
                        detail,
                    }],
                    rows: Rows::default(),
                    decl: decl.clone(),
                };
                match text {
                    // There, but not text: the same departure `yidam run` reports.
                    None if tracked && file.is_file() => unreadable("is not UTF-8".to_string()),
                    None => Table::Invalid {
                        entry_rel: s.rel.clone(),
                        why: vec![format!("names `{}`, which does not exist", decl.path)],
                    },
                    Some(_) if !tracked => Table::Invalid {
                        entry_rel: s.rel.clone(),
                        why: vec![format!(
                            "names `{}`, which git does not track — a table is read from the \
                             tree a clone has",
                            decl.path
                        )],
                    },
                    Some(text) => match table::read(&text, decl.format) {
                        Err(e) => {
                            unreadable(format!("is not readable as {}: {e}", decl.format.name()))
                        }
                        Ok(rows) => {
                            let departures = table::shape(&decl, &rows);
                            Table::Read {
                                decl,
                                rows,
                                departures,
                            }
                        }
                    },
                }
            }
        })
        .chain(unlisted)
        .collect()
}

/// The group's checks, one field per spec and named for it, so the roster reaches each
/// by the name of what it reports rather than by its place in a list (#1630).
pub(crate) struct Checks {
    pub(crate) declaration_invalid: Check,
    pub(crate) shape: Check,
    pub(crate) ref_unresolved: Check,
}

/// The three checks, one field each: declaration, shape, refs.
pub(crate) fn checks(tables: &[Table], nodes: &[Node]) -> Checks {
    let mut invalid = Vec::new();
    let mut shape = Vec::new();
    let mut refs = Vec::new();
    let held = held(nodes);
    for t in tables {
        match t {
            Table::Invalid { entry_rel, why } => {
                for w in why {
                    invalid.push(Violation::new(entry_rel.clone(), w.clone()));
                }
            }
            // The table may be sound, so this does not gate.
            Table::Unlisted { entry_rel, why } => invalid.push(
                Violation::new(
                    entry_rel.clone(),
                    format!("git could not be asked whether its file is tracked: {why}"),
                )
                .at(Severity::Warn),
            ),
            Table::Read {
                decl,
                rows,
                departures,
            } => {
                for d in departures.iter().take(table::SHAPE_CAP) {
                    shape.push(Violation::new(decl.path.clone(), d.to_string()));
                }
                if departures.len() > table::SHAPE_CAP {
                    shape.push(Violation::new(
                        decl.path.clone(),
                        format!(
                            "and {} more departures from `{}`'s declaration",
                            departures.len() - table::SHAPE_CAP,
                            decl.entry
                        ),
                    ));
                }
                for (line, column, cell) in table::refs(decl, rows) {
                    if !resolves(&held, cell) {
                        refs.push(Violation::new(
                            decl.path.clone(),
                            format!("line {line}, column `{column}`: `{cell}` names no node in this corpus"),
                        ));
                    }
                }
            }
        }
    }
    Checks {
        declaration_invalid: Check::new(&DECLARATION_INVALID, invalid),
        shape: Check::new(&SHAPE, shape),
        ref_unresolved: Check::new(&REF_UNRESOLVED, refs),
    }
}

/// The id of every node `nodes` holds: what a `ref` cell is resolved against.
pub(crate) fn held(nodes: &[Node]) -> HashSet<String> {
    nodes
        .iter()
        .filter_map(|n| crate::corpus::NodeId::of_rel(&n.rel))
        .map(crate::corpus::NodeId::into_string)
        .collect()
}

/// Whether a `ref` cell names a node in `held`. The one resolution `table-ref-unresolved`
/// makes, and the one `catalog-profile` drafts a `ref` column by.
pub(crate) fn resolves(held: &HashSet<String>, cell: &str) -> bool {
    crate::computed::node_reference(cell).is_some_and(|r| held.contains(r.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl_with_ref() -> Declaration {
        Declaration {
            entry: "r".into(),
            entry_rel: ".yidam/catalog/r.md".into(),
            path: "data/r.tsv".into(),
            format: table::Format::Tsv,
            columns: vec![
                table::Column {
                    name: "id".into(),
                    r#type: "string".into(),
                    required: true,
                    unit: None,
                    values: None,
                },
                table::Column {
                    name: "who".into(),
                    r#type: "ref".into(),
                    required: false,
                    unit: None,
                    values: None,
                },
            ],
            key: vec!["id".into()],
        }
    }

    #[test]
    fn twenty_five_bad_rows_report_twenty_and_a_count() {
        let decl = decl_with_ref();
        let mut text = "id\twho\n".to_string();
        for _ in 0..25 {
            text.push_str("\t\n");
        }
        let rows = table::read(&text, table::Format::Tsv).unwrap();
        let departures = table::shape(&decl, &rows);
        assert_eq!(departures.len(), 25);
        let Checks { shape, .. } = checks(
            &[Table::Read {
                decl,
                rows,
                departures,
            }],
            &[],
        );
        assert_eq!(shape.violations.len(), 21);
        assert!(shape.violations[20].detail.starts_with("and 5 more"));
    }

    #[test]
    fn an_unresolved_ref_is_a_warning_on_the_table_file() {
        let decl = decl_with_ref();
        let rows = table::read("id\twho\nA\tcommittee/nobody\nB\t\n", table::Format::Tsv).unwrap();
        let Checks {
            ref_unresolved: refs,
            ..
        } = checks(
            &[Table::Read {
                decl,
                rows,
                departures: Vec::new(),
            }],
            &[],
        );
        assert_eq!(refs.severity, Severity::Warn);
        assert_eq!(refs.violations.len(), 1, "the empty cell is no reference");
        assert_eq!(refs.violations[0].node, "data/r.tsv");
        assert!(refs.violations[0].detail.contains("line 2, column `who`"));
    }

    /// After a `#` prelude (#2033), a finding names the row's line in the file.
    #[test]
    fn a_finding_after_a_prelude_names_the_file_line() {
        let decl = decl_with_ref();
        let text = "# who filed\n\nid\twho\nA\tcommittee/nobody\n\tperson/x\n";
        let rows = table::read(text, table::Format::Tsv).unwrap();
        let departures = table::shape(&decl, &rows);
        let Checks {
            shape,
            ref_unresolved: refs,
            ..
        } = checks(
            &[Table::Read {
                decl,
                rows,
                departures,
            }],
            &[],
        );
        assert_eq!(shape.violations.len(), 1);
        assert!(
            shape.violations[0].detail.contains("line 5, column `id`"),
            "{}",
            shape.violations[0].detail
        );
        assert!(refs.violations[0].detail.contains("line 4, column `who`"));
    }
}
