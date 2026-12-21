//! RFC-0049 §6: what changed between the contract the last export committed and this one.
//!
//! An additive change becomes a migration a pipeline can run unattended. A breaking change is
//! refused, because the tables it would alter hold rows somebody loaded: dropping a column
//! the ontology no longer declares is a decision about that data, and not the export's.
//!
//! A rename arrives here as a removal and an addition, since the ontology records no class or
//! property rename. That is why a rename is refused rather than guessed: the two halves are
//! reported together, and the author decides whether they are one change.
//!
//! A class's metrics (RFC-0071 §7) and its edge bounds (RFC-0072 §7) are compared too. Neither
//! is a column, so a breaking change to one has no statement to write: it is refused for what
//! it does to a consumer, whose queries and joins were written against the promise.

use std::collections::BTreeMap;

use super::contract::{Bound, Column, ColumnType, Contract, Metric, Table, TableKind};

/// A change a migration applies without touching a loaded row.
#[derive(Debug, Clone)]
pub(crate) enum Additive {
    /// A table the last contract did not have; a vocab table is seeded with its values.
    CreateTable(Table),
    AddColumn {
        table: String,
        column: Column,
    },
    /// A column that was required no longer is.
    DropNotNull {
        table: String,
        column: String,
    },
    AddValues {
        table: String,
        values: Vec<String>,
    },
}

/// A change that alters or discards what a table already holds.
#[derive(Debug, Clone)]
pub(crate) enum Breaking {
    DropTable {
        table: String,
    },
    DropColumn {
        table: String,
        column: String,
    },
    TypeChange {
        table: String,
        column: String,
        from: ColumnType,
        to: ColumnType,
    },
    /// A column that was optional is now required. Existing rows may hold nulls.
    Tightened {
        table: String,
        column: String,
    },
    /// A new column that is required on a table that already exists. BigQuery cannot add a
    /// `NOT NULL` column to a table, and the rows already there would have no value for it.
    RequiredAdded {
        table: String,
        column: Column,
    },
    ValueRemoved {
        table: String,
        value: String,
    },
    /// A metric the last contract had and this one does not, either because it was removed or
    /// because it is now invalid and the export skips it (RFC-0071 §7).
    MetricRemoved {
        table: String,
        metric: String,
    },
    /// A metric whose `aggregate`, `over` or `by` changed: a figure under the same name that
    /// is no longer the same figure. Each side as [`formula`] writes it.
    MetricRedefined {
        table: String,
        metric: String,
        from: String,
        to: String,
    },
    /// A group's bound that promised a ceiling or a floor and no longer does (RFC-0072 §7).
    /// `to` is `None` when the bound is gone.
    BoundLoosened {
        table: String,
        relationship: String,
        direction: String,
        from: String,
        to: Option<String>,
    },
    /// A group declared loop-free that no longer is (#2381). A recursive query over its link
    /// tables that dropped its depth guard may now not terminate.
    AcyclicRemoved {
        table: String,
        relationship: String,
        direction: String,
    },
}

impl Additive {
    /// The change as one line of the export's report.
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::CreateTable(t) => format!("table `{}` added", t.name),
            Self::AddColumn { table, column } => {
                format!("column `{table}.{}` added", column.name)
            }
            Self::DropNotNull { table, column } => {
                format!("column `{table}.{column}` is no longer required")
            }
            Self::AddValues { table, values } => {
                format!("`{table}` gains {}", quoted(values))
            }
        }
    }

    fn slug(&self) -> String {
        match self {
            Self::CreateTable(t) => format!("create_{}", t.name),
            Self::AddColumn { table, column } => format!("add_{table}__{}", column.name),
            Self::DropNotNull { table, column } => format!("optional_{table}__{column}"),
            Self::AddValues { table, .. } => format!("values_{table}"),
        }
    }
}

impl Breaking {
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::DropTable { table } => format!("table `{table}` removed"),
            Self::DropColumn { table, column } => format!("column `{table}.{column}` removed"),
            Self::TypeChange {
                table,
                column,
                from,
                to,
            } => format!(
                "column `{table}.{column}` changes type from {} to {}",
                from.name(),
                to.name()
            ),
            Self::Tightened { table, column } => {
                format!("column `{table}.{column}` becomes required")
            }
            Self::RequiredAdded { table, column } => format!(
                "column `{table}.{}` is added as required to a table that already has rows",
                column.name
            ),
            Self::ValueRemoved { table, value } => {
                format!("value `{value}` removed from `{table}`")
            }
            Self::MetricRemoved { table, metric } => {
                format!("metric `{table}.{metric}` removed")
            }
            Self::MetricRedefined {
                table,
                metric,
                from,
                to,
            } => format!("metric `{table}.{metric}` changes from `{from}` to `{to}`"),
            Self::AcyclicRemoved {
                table,
                relationship,
                direction,
            } => format!(
                "edge `{relationship}` ({direction}) of `{table}` no longer declares acyclic"
            ),
            Self::BoundLoosened {
                table,
                relationship,
                direction,
                from,
                to,
            } => match to {
                Some(to) => format!(
                    "edge `{relationship}` ({direction}) of `{table}` loosens from `{from}` to \
                     `{to}`"
                ),
                None => format!(
                    "edge `{relationship}` ({direction}) of `{table}` no longer declares \
                     `{from}`"
                ),
            },
        }
    }
}

/// A metric's definition in one line: `sum(cost) by service`, `count(*)`.
pub(crate) fn formula(m: &Metric) -> String {
    let over = m.over.as_deref().unwrap_or("*");
    match &m.by {
        Some(by) => format!("{}({over}) by {by}", m.aggregate),
        None => format!("{}({over})", m.aggregate),
    }
}

/// Whether moving a group's bound from `from` to `to` drops a ceiling or a floor a consumer
/// was promised (RFC-0072 §7). A first declaration has no `from` and never reaches here;
/// removing `many` loosens nothing; every tightening is not compared.
fn loosens(from: &str, to: Option<&str>) -> bool {
    match from {
        "one" => to != Some("one"),
        "zero-or-one" => !matches!(to, Some("one" | "zero-or-one")),
        "one-or-more" => !matches!(to, Some("one" | "one-or-more")),
        _ => false,
    }
}

fn quoted(values: &[String]) -> String {
    values
        .iter()
        .map(|v| format!("`{v}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Debug, Default)]
pub(crate) struct Diff {
    pub additive: Vec<Additive>,
    pub breaking: Vec<Breaking>,
}

impl Diff {
    /// The migration's file-name slug: the change, when there is one, and `evolve` otherwise.
    pub(crate) fn slug(&self) -> String {
        match self.additive.as_slice() {
            [one] => one.slug(),
            _ => "evolve".into(),
        }
    }
}

/// Compare `old` (the committed contract) with `new`, table by table in `new`'s order and
/// then the tables only `old` has, so two runs over one pair report in one order.
///
/// Descriptions and a link table's targets are not schema: neither is compared. Nor is a
/// metric's inherited unit, or which targets a bounded group names. A table that is dropped
/// is reported once, with none of its metrics or bounds reported again on their own.
pub(crate) fn diff(old: &Contract, new: &Contract) -> Diff {
    let before: BTreeMap<&str, &Table> = old.tables.iter().map(|t| (t.name.as_str(), t)).collect();
    let after: BTreeMap<&str, &Table> = new.tables.iter().map(|t| (t.name.as_str(), t)).collect();
    let mut d = Diff::default();

    for table in &new.tables {
        let Some(prev) = before.get(table.name.as_str()) else {
            d.additive.push(Additive::CreateTable(table.clone()));
            continue;
        };
        columns(prev, table, &mut d);
        values(prev, table, &mut d);
        metrics(prev, table, &mut d);
        bounds(prev, table, &mut d);
        acyclic(prev, table, &mut d);
    }
    for table in &old.tables {
        if !after.contains_key(table.name.as_str()) {
            d.breaking.push(Breaking::DropTable {
                table: table.name.clone(),
            });
        }
    }
    d
}

fn columns(prev: &Table, table: &Table, d: &mut Diff) {
    let before: BTreeMap<&str, &Column> =
        prev.columns.iter().map(|c| (c.name.as_str(), c)).collect();
    let name = || table.name.clone();
    for column in &table.columns {
        match before.get(column.name.as_str()) {
            None if column.required => d.breaking.push(Breaking::RequiredAdded {
                table: name(),
                column: column.clone(),
            }),
            None => d.additive.push(Additive::AddColumn {
                table: name(),
                column: column.clone(),
            }),
            Some(old) => {
                if old.ty != column.ty {
                    d.breaking.push(Breaking::TypeChange {
                        table: name(),
                        column: column.name.clone(),
                        from: old.ty,
                        to: column.ty,
                    });
                }
                match (old.required, column.required) {
                    (false, true) => d.breaking.push(Breaking::Tightened {
                        table: name(),
                        column: column.name.clone(),
                    }),
                    (true, false) => d.additive.push(Additive::DropNotNull {
                        table: name(),
                        column: column.name.clone(),
                    }),
                    _ => {}
                }
            }
        }
    }
    for old in &prev.columns {
        if !table.columns.iter().any(|c| c.name == old.name) {
            d.breaking.push(Breaking::DropColumn {
                table: name(),
                column: old.name.clone(),
            });
        }
    }
}

fn values(prev: &Table, table: &Table, d: &mut Diff) {
    let (TableKind::Vocab { values: before, .. }, TableKind::Vocab { values: after, .. }) =
        (&prev.kind, &table.kind)
    else {
        return;
    };
    let added: Vec<String> = after
        .iter()
        .filter(|v| !before.contains(v))
        .cloned()
        .collect();
    if !added.is_empty() {
        d.additive.push(Additive::AddValues {
            table: table.name.clone(),
            values: added,
        });
    }
    for v in before.iter().filter(|v| !after.contains(v)) {
        d.breaking.push(Breaking::ValueRemoved {
            table: table.name.clone(),
            value: v.clone(),
        });
    }
}

/// RFC-0071 §7: a metric added is not a schema change; one removed, or one whose `aggregate`,
/// `over` or `by` changed, is breaking. Metrics are matched by name.
fn metrics(prev: &Table, table: &Table, d: &mut Diff) {
    for old in &prev.metrics {
        match table.metrics.iter().find(|m| m.name == old.name) {
            None => d.breaking.push(Breaking::MetricRemoved {
                table: table.name.clone(),
                metric: old.name.clone(),
            }),
            Some(new)
                if (&old.aggregate, &old.over, &old.by) != (&new.aggregate, &new.over, &new.by) =>
            {
                d.breaking.push(Breaking::MetricRedefined {
                    table: table.name.clone(),
                    metric: old.name.clone(),
                    from: formula(old),
                    to: formula(new),
                });
            }
            Some(_) => {}
        }
    }
}

/// RFC-0072 §7: a group is matched by relationship and direction, and only a loosening of its
/// bound is reported.
fn bounds(prev: &Table, table: &Table, d: &mut Diff) {
    let find = |b: &Bound| {
        table
            .cardinality
            .iter()
            .find(|n| n.relationship == b.relationship && n.direction == b.direction)
    };
    for old in &prev.cardinality {
        let to = find(old).map(|n| n.cardinality.clone());
        if loosens(&old.cardinality, to.as_deref()) {
            d.breaking.push(Breaking::BoundLoosened {
                table: table.name.clone(),
                relationship: old.relationship.clone(),
                direction: old.direction.clone(),
                from: old.cardinality.clone(),
                to,
            });
        }
    }
}

/// #2381: a group is matched by relationship and direction, and only the removal of its
/// declaration is reported. Adding one is not compared, as adding a bound is not.
fn acyclic(prev: &Table, table: &Table, d: &mut Diff) {
    for old in &prev.acyclic {
        let kept = table
            .acyclic
            .iter()
            .any(|n| n.relationship == old.relationship && n.direction == old.direction);
        if !kept {
            d.breaking.push(Breaking::AcyclicRemoved {
                table: table.name.clone(),
                relationship: old.relationship.clone(),
                direction: old.direction.clone(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::Class;
    use crate::warehouse::contract::derive;

    fn contract(classes: &[(&str, &str)]) -> Contract {
        let parsed: Vec<Class> = classes
            .iter()
            .map(|(n, y)| Class::parse(format!(".yidam/corpus/{n}.ont.yml"), *y))
            .collect();
        derive(&parsed).unwrap()
    }

    const BASE: &str = "properties:\n\
                        \x20 - name: provider\n    type: string\n    values: [gcp, aws]\n\
                        \x20 - name: zone\n    type: string\n\
                        \x20 - name: vcpus\n    type: number\n";

    fn base() -> Contract {
        contract(&[("instance", BASE)])
    }

    fn changed(yaml: &str) -> Diff {
        diff(&base(), &contract(&[("instance", yaml)]))
    }

    fn described(d: &Diff) -> (Vec<String>, Vec<String>) {
        (
            d.additive.iter().map(Additive::describe).collect(),
            d.breaking.iter().map(Breaking::describe).collect(),
        )
    }

    #[test]
    fn no_change_is_an_empty_diff() {
        let d = diff(&base(), &base());
        assert!(d.additive.is_empty() && d.breaking.is_empty(), "{d:?}");
    }

    #[test]
    fn a_description_is_not_schema() {
        let d = changed(&format!("description: now described\n{BASE}"));
        assert!(d.additive.is_empty() && d.breaking.is_empty(), "{d:?}");
    }

    #[test]
    fn an_added_class_creates_its_table() {
        let d = diff(
            &base(),
            &contract(&[("instance", BASE), ("network", "{}\n")]),
        );
        assert_eq!(described(&d).0, ["table `network` added"]);
        assert!(d.breaking.is_empty());
    }

    #[test]
    fn an_added_property_adds_its_column() {
        let d = changed(&format!("{BASE}  - name: region\n    type: string\n"));
        assert_eq!(described(&d).0, ["column `instance.region` added"]);
    }

    #[test]
    fn an_added_edge_creates_its_link_table() {
        let d = diff(
            &contract(&[("instance", BASE), ("network", "{}\n")]),
            &contract(&[
                (
                    "instance",
                    &format!("{BASE}edges:\n  - relationship: attached-to\n    target: network\n"),
                ),
                ("network", "{}\n"),
            ]),
        );
        assert_eq!(
            described(&d).0,
            ["table `edge_instance__attached_to` added"]
        );
    }

    #[test]
    fn an_added_value_is_inserted() {
        let d = changed(&BASE.replace("[gcp, aws]", "[gcp, aws, azure]"));
        assert_eq!(
            described(&d).0,
            ["`vocab_instance__provider` gains `azure`"]
        );
        assert!(d.breaking.is_empty());
    }

    #[test]
    fn a_loosened_requirement_drops_not_null() {
        let required = BASE.replace(
            "name: zone\n    type: string\n",
            "name: zone\n    type: string\n    required: true\n",
        );
        let d = diff(&contract(&[("instance", &required)]), &base());
        assert_eq!(
            described(&d).0,
            ["column `instance.zone` is no longer required"]
        );
        assert!(d.breaking.is_empty());
    }

    #[test]
    fn a_removed_class_is_breaking() {
        let d = diff(
            &contract(&[("instance", BASE), ("network", "{}\n")]),
            &base(),
        );
        assert_eq!(described(&d).1, ["table `network` removed"]);
    }

    #[test]
    fn a_removed_property_is_breaking() {
        let d = changed(&BASE.replace("  - name: vcpus\n    type: number\n", ""));
        assert_eq!(described(&d).1, ["column `instance.vcpus` removed"]);
    }

    #[test]
    fn a_rename_is_reported_as_both_its_halves() {
        let d = changed(&BASE.replace("name: zone", "name: location"));
        let (added, broken) = described(&d);
        assert_eq!(added, ["column `instance.location` added"]);
        assert_eq!(broken, ["column `instance.zone` removed"]);
    }

    #[test]
    fn a_type_change_is_breaking() {
        let d = changed(&BASE.replace("type: number", "type: string"));
        assert_eq!(
            described(&d).1,
            ["column `instance.vcpus` changes type from float to string"]
        );
    }

    #[test]
    fn a_tightened_requirement_is_breaking() {
        let d = changed(&BASE.replace(
            "name: zone\n    type: string\n",
            "name: zone\n    type: string\n    required: true\n",
        ));
        assert_eq!(described(&d).1, ["column `instance.zone` becomes required"]);
        assert!(d.additive.is_empty());
    }

    #[test]
    fn a_removed_value_is_breaking() {
        let d = changed(&BASE.replace("[gcp, aws]", "[gcp]"));
        assert_eq!(
            described(&d).1,
            ["value `aws` removed from `vocab_instance__provider`"]
        );
    }

    #[test]
    fn a_required_property_added_to_an_existing_class_is_breaking() {
        let d = changed(&format!(
            "{BASE}  - name: region\n    type: string\n    required: true\n"
        ));
        assert!(d.additive.is_empty(), "{d:?}");
        assert_eq!(
            described(&d).1,
            ["column `instance.region` is added as required to a table that already has rows"]
        );
    }

    const COST: &str = "properties:\n\
                        \x20 - name: cost\n    type: number\n    unit: USD\n\
                        \x20 - name: share\n    type: number\n\
                        \x20 - name: service\n    type: string\n\
                        \x20 - name: region\n    type: string\n";

    /// The `report` class with `metrics` as its `metrics:` entries.
    fn report(metrics: &str) -> Contract {
        contract(&[("report", &format!("{COST}metrics:\n{metrics}"))])
    }

    const TOTAL: &str = "  - name: total\n    aggregate: sum\n    over: cost\n    by: service\n";

    #[test]
    fn an_added_metric_is_not_a_schema_change() {
        let d = diff(&contract(&[("report", COST)]), &report(TOTAL));
        assert!(d.additive.is_empty() && d.breaking.is_empty(), "{d:?}");
    }

    #[test]
    fn a_removed_metric_is_breaking() {
        let d = diff(&report(TOTAL), &contract(&[("report", COST)]));
        assert_eq!(described(&d).1, ["metric `report.total` removed"]);
        assert!(d.additive.is_empty());
    }

    #[test]
    fn a_metric_that_becomes_invalid_reads_as_removed() {
        let d = diff(
            &report(TOTAL),
            &report(&TOTAL.replace("over: cost", "over: credits")),
        );
        assert_eq!(described(&d).1, ["metric `report.total` removed"]);
    }

    #[test]
    fn a_changed_aggregate_over_or_by_is_breaking() {
        for (changed, to) in [
            (TOTAL.replace("sum", "avg"), "avg(cost) by service"),
            (
                TOTAL.replace("over: cost", "over: share"),
                "sum(share) by service",
            ),
            (
                TOTAL.replace("by: service", "by: region"),
                "sum(cost) by region",
            ),
            (TOTAL.replace("    by: service\n", ""), "sum(cost)"),
        ] {
            let d = diff(&report(TOTAL), &report(&changed));
            assert_eq!(
                described(&d).1,
                [format!(
                    "metric `report.total` changes from `sum(cost) by service` to `{to}`"
                )]
            );
        }
    }

    #[test]
    fn a_metric_description_and_its_inherited_unit_are_not_compared() {
        let described_total = format!("{TOTAL}    description: Spend, per service.\n");
        let d = diff(&report(TOTAL), &report(&described_total));
        assert!(d.additive.is_empty() && d.breaking.is_empty(), "{d:?}");
        let new_unit = contract(&[(
            "report",
            &format!(
                "{}metrics:\n{TOTAL}",
                COST.replace("unit: USD", "unit: EUR")
            ),
        )]);
        let d = diff(&report(TOTAL), &new_unit);
        assert!(d.additive.is_empty() && d.breaking.is_empty(), "{d:?}");
    }

    #[test]
    fn a_metric_on_a_dropped_table_goes_with_the_table() {
        let d = diff(
            &contract(&[
                ("instance", BASE),
                ("report", &format!("{COST}metrics:\n{TOTAL}")),
            ]),
            &base(),
        );
        assert_eq!(described(&d).1, ["table `report` removed"]);
    }

    /// A `case` class whose `reported-in` group, out to region and country, has `bound`
    /// (none when empty).
    fn bounded(bound: &str) -> Contract {
        let card = if bound.is_empty() {
            String::new()
        } else {
            format!("    cardinality: {bound}\n")
        };
        contract(&[
            (
                "case",
                &format!(
                    "edges:\n  - relationship: reported-in\n    target: region\n{card}\
                     \x20 - relationship: reported-in\n    target: country\n{card}"
                ),
            ),
            ("region", "{}\n"),
            ("country", "{}\n"),
        ])
    }

    /// A `unit` class whose `requires` group, out to `unit`, declares `acyclic` (none when
    /// empty).
    fn looping(acyclic: &str) -> Contract {
        let key = if acyclic.is_empty() {
            String::new()
        } else {
            format!("    acyclic: {acyclic}\n")
        };
        contract(&[(
            "unit",
            &format!("edges:\n  - relationship: requires\n    target: unit\n{key}"),
        )])
    }

    #[test]
    fn removing_an_acyclic_declaration_is_breaking_and_adding_one_is_not_compared() {
        for from in ["true", "prerequisite"] {
            let d = diff(&looping(from), &looping(""));
            assert!(d.additive.is_empty(), "{d:?}");
            assert_eq!(
                described(&d).1,
                ["edge `requires` (out) of `unit` no longer declares acyclic"]
            );
        }
        for (from, to) in [("", "true"), ("true", "true"), ("true", "prerequisite")] {
            let d = diff(&looping(from), &looping(to));
            assert!(
                d.additive.is_empty() && d.breaking.is_empty(),
                "{from}: {d:?}"
            );
        }
    }

    /// Every row of RFC-0072 §7's table: each pair of bounds, absence included, and whether
    /// the move is breaking.
    #[test]
    fn each_bound_move_is_breaking_exactly_as_the_rfc_tables_it() {
        let all = ["", "one", "zero-or-one", "one-or-more", "many"];
        let breaking = [
            ("one", "zero-or-one"),
            ("one", "one-or-more"),
            ("one", "many"),
            ("one", ""),
            ("zero-or-one", "one-or-more"),
            ("zero-or-one", "many"),
            ("zero-or-one", ""),
            ("one-or-more", "zero-or-one"),
            ("one-or-more", "many"),
            ("one-or-more", ""),
        ];
        for from in all {
            for to in all {
                let d = diff(&bounded(from), &bounded(to));
                assert!(d.additive.is_empty(), "{from} -> {to}: {d:?}");
                if breaking.contains(&(from, to)) {
                    let want = if to.is_empty() {
                        format!("edge `reported-in` (out) of `case` no longer declares `{from}`")
                    } else {
                        format!(
                            "edge `reported-in` (out) of `case` loosens from `{from}` to `{to}`"
                        )
                    };
                    assert_eq!(described(&d).1, [want], "{from} -> {to}");
                } else {
                    assert!(d.breaking.is_empty(), "{from} -> {to}: {d:?}");
                }
            }
        }
    }

    #[test]
    fn a_bound_is_matched_by_direction_and_not_by_its_targets() {
        let one_target = contract(&[
            (
                "case",
                "edges:\n  - relationship: reported-in\n    target: region\n    \
                 cardinality: one\n",
            ),
            ("region", "{}\n"),
            ("country", "{}\n"),
        ]);
        let d = diff(&one_target, &bounded("one"));
        assert!(d.breaking.is_empty(), "a new target is not compared: {d:?}");
        // One relationship both ways: the `in` group loosens, and the `out` group, unchanged,
        // is not mistaken for it.
        let both = |inward: &str| {
            contract(&[
                (
                    "case",
                    &format!(
                        "edges:\n  - relationship: reported-in\n    target: region\n    \
                         cardinality: one\n\
                         \x20 - relationship: reported-in\n    target: region\n    \
                         direction: in\n    cardinality: {inward}\n"
                    ),
                ),
                ("region", "{}\n"),
            ])
        };
        let d = diff(&both("one"), &both("many"));
        assert_eq!(
            described(&d).1,
            ["edge `reported-in` (in) of `case` loosens from `one` to `many`"]
        );
    }

    #[test]
    fn the_slug_names_a_single_change_and_evolve_otherwise() {
        let one = changed(&format!("{BASE}  - name: region\n    type: string\n"));
        assert_eq!(one.slug(), "add_instance__region");
        let two = changed(&format!(
            "{BASE}  - name: region\n    type: string\n  - name: os\n    type: string\n"
        ));
        assert_eq!(two.slug(), "evolve");
    }
}
