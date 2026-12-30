//! The `run` and `check` reports as text.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::collate;
use super::report::{
    CheckReport, Failure, ParameterRow, PreemptionRow, QuantityRow, RunReport, SummaryRow,
    VerdictRow,
};

fn print_failures(failures: &[Failure]) {
    if failures.is_empty() {
        return;
    }
    println!("  failures:");
    for f in failures {
        let mut at = String::new();
        if let Some(fixture) = &f.fixture {
            let _ = write!(at, " on fixture `{fixture}`");
        }
        if let Some(rule) = &f.rule {
            let _ = write!(at, " in `{rule}`");
        }
        println!(
            "    {}: `{}` refused{at} ({}): {}",
            f.norm, f.query, f.code, f.message
        );
    }
}

/// A quantity's value as a line of text writes it: a text bare, anything else as JSON.
pub(super) fn plain(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The selected nodes, each with its verdict where the norm was judged and its quantities
/// where it was measured, and then the measure's summary.
fn print_selected(
    indent: &str,
    applies_to: &[String],
    verdicts: Option<&[VerdictRow]>,
    quantities: Option<&[QuantityRow]>,
    summary: &[SummaryRow],
) {
    let by_node: BTreeMap<&str, &VerdictRow> = verdicts
        .unwrap_or_default()
        .iter()
        .map(|v| (v.node.as_str(), v))
        .collect();
    for node in applies_to {
        let mut line = format!("{indent}{node}");
        if let Some(v) = by_node.get(node.as_str()) {
            let _ = write!(line, "  {}", v.verdict);
            preempted(&mut line, &v.preempted_by);
        }
        for q in quantities
            .unwrap_or_default()
            .iter()
            .filter(|q| &q.node == node)
        {
            let _ = write!(line, "  {}={}", q.name, plain(&q.value));
            preempted(&mut line, &q.preempted_by);
        }
        println!("{line}");
    }
    if !summary.is_empty() {
        let said: Vec<String> = summary
            .iter()
            .map(|s| format!("{}={}", s.name, plain(&s.value)))
            .collect();
        println!("{indent}summary: {}", said.join(", "));
    }
}

/// The parameters a norm holds, on a line of their own.
fn print_parameters(indent: &str, parameters: &[ParameterRow]) {
    if !parameters.is_empty() {
        let held: Vec<String> = parameters
            .iter()
            .map(|p| format!("{}={}", p.name, plain(&p.value)))
            .collect();
        println!("{indent}parameters: {}", held.join(", "));
    }
}

/// A row's `preempted_by`, after the verdict or quantity it annotates.
fn preempted(line: &mut String, by: &[PreemptionRow]) {
    for p in by {
        let _ = write!(
            line,
            "  preempted by {}:{} (because {})",
            p.layer, p.norm, p.because
        );
    }
}

/// A declined measure, on a line of its own.
fn print_declined(indent: &str, declined: Option<&str>) {
    if let Some(reason) = declined {
        println!("{indent}measures declined: {reason}");
    }
}

pub(super) fn print_run(report: &RunReport) {
    for layer in &report.layers {
        let named = match layer.name == layer.corpus {
            true => format!("`{}`", layer.corpus),
            false => format!("`{}` (`{}`)", layer.name, layer.corpus),
        };
        println!(
            "{}: subject `{}` ({}), layer {named} role `{}` ({})",
            report.intersection, report.subject.corpus, report.subject.pin, layer.role, layer.pin
        );
    }
    // A layer's name before each norm only where there is more than one to tell apart.
    let several = report.layers.len() > 1;
    for norm in &report.norms {
        println!();
        let id = match several {
            true => format!("{}:{}", norm.layer, norm.norm),
            false => norm.norm.clone(),
        };
        match norm.unasked.is_empty() {
            true => println!("  {id}  {}", norm.alignment),
            false => println!(
                "  {id}  {} (unasked: {})",
                norm.alignment,
                norm.unasked.join(", ")
            ),
        }
        print_parameters("    ", &norm.parameters);
        if norm.applies_to.is_empty() && norm.alignment != "unaligned" {
            println!("    (applies to nothing)");
        }
        print_selected(
            "    ",
            &norm.applies_to,
            norm.verdicts.as_deref(),
            norm.quantities.as_deref(),
            &norm.summary,
        );
        print_declined("    ", norm.declined.as_deref());
    }
    if !report.overlaps.is_empty() {
        println!();
        println!("  overlaps (each norm meets one of another layer with no precedence between them; listed, not judged):");
        for overlap in &report.overlaps {
            let norms: Vec<String> = overlap
                .norms
                .iter()
                .map(|n| format!("{}:{}", n.layer, n.norm))
                .collect();
            println!("    {}  {}", overlap.node, norms.join(", "));
        }
    }
    if !report.gaps.is_empty() {
        println!();
        println!("  gaps:");
        for gap in &report.gaps {
            let mut line = format!("    {}", gap.kind);
            if let Some(term) = gap.text_term() {
                let _ = write!(line, "  {term}");
            }
            if let Some(sc) = &gap.subject_class {
                let _ = write!(line, "  on {sc}");
            }
            if !gap.nodes.is_empty() {
                let _ = write!(line, "  at {}", gap.nodes.join(", "));
            }
            if !gap.norms.is_empty() {
                let _ = write!(line, "  ({})", gap.norms.join(", "));
            }
            println!("{line}");
        }
    }
    if !report.failures.is_empty() {
        println!();
    }
    print_failures(&report.failures);
    let violations = report.violations.as_deref().unwrap_or_default();
    if !violations.is_empty() {
        println!();
        println!("  violations (this binding sets fail_on_violated, so each fails the run):");
        for v in violations {
            println!("    {}  {}:{}", v.node, v.layer, v.norm);
        }
    }
}

pub(super) fn print_check(report: &CheckReport) {
    if report.is_empty() {
        println!("No roles under .yidam/roles/ and no bindings under .yidam/intersections/.");
        return;
    }
    for role in &report.roles {
        println!("role `{}`: {}", role.role, role.description);
        for norm in &role.norms {
            println!("  {}", norm.norm);
            print_parameters("    ", &norm.parameters);
            for fixture in &norm.fixtures {
                let ruled = fixture.verdicts.is_some()
                    || fixture.quantities.is_some()
                    || !fixture.summary.is_empty();
                match (fixture.applies_to.is_empty(), ruled) {
                    (true, false) => println!("    {}: nothing", fixture.fixture),
                    (false, false) => {
                        println!("    {}: {}", fixture.fixture, fixture.applies_to.join(", "))
                    }
                    (empty, true) => {
                        match empty {
                            true => println!("    {}: nothing", fixture.fixture),
                            false => println!("    {}:", fixture.fixture),
                        }
                        print_selected(
                            "      ",
                            &fixture.applies_to,
                            fixture.verdicts.as_deref(),
                            fixture.quantities.as_deref(),
                            &fixture.summary,
                        );
                    }
                }
            }
            // Said once: what declines one fixture's measure declines every fixture's.
            print_declined(
                "    ",
                norm.fixtures.iter().find_map(|f| f.declined.as_deref()),
            );
        }
        print_failures(&role.failures);
        println!();
    }
    for run in &report.intersections {
        print_run(run);
        println!();
    }
    for collation in &report.collations {
        collate::print(collation);
        println!();
    }
    println!(
        "{}",
        match (report.passed, report.collations.is_empty()) {
            (true, _) => "passed",
            (false, true) => "failed: a norm was refused, or the binding left a gap",
            (false, false) =>
                "failed: a norm was refused, a seat was not read, or a map left a gap",
        }
    );
}
