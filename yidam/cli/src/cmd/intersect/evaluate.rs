//! The evaluation: a role's norms over its fixtures, and a binding's layers over its subject.
//!
//! A norm's `selects` is checked against the role, translated through the layer's maps, run, and
//! its rule put to what it selected. [`evaluate_binding`] opens the files first, and nothing
//! after it reads one.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Result};

use crate::cmd::lint::checks::class_of;
use crate::cmd::query::{check, exec, lang};
use crate::corpus::Node;

use super::binding::{role_and_layer, Binding, Corpora, Layer};
use super::decl::LayerDecl;
use super::maps::{translate, Maps, Translation};
use super::opened::{node_id, Opened};
use super::precedence::{overlaps, pairs_nothing, preempt, resolve_precedence, violations};
use super::report::{
    Basis, Failure, FileRow, FixtureRow, Gap, LayerBasis, LayerRow, NormRow, QuantityRow,
    RoleNormRow, RoleRow, RunReport, Spelled, SubjectRow, SummaryRow, VerdictRow, GAP_KINDS,
};
use super::role::{Norm, Role, FIXTURE_DIR};
use super::{judge, measure, reduct};

impl Failure {
    /// A rule file's refusal, as the report writes it: a judge's module or a measure's script.
    fn ruled(
        layer: Option<String>,
        norm: &Norm,
        file: &judge::RuleFile,
        refusal: judge::Refusal,
    ) -> Self {
        Self {
            layer,
            norm: norm.id.clone(),
            query: file.rel.clone(),
            code: refusal.code.to_string(),
            message: refusal.message,
            fixture: None,
            rule: refusal.rule,
            variation: refusal.variation.map(str::to_string),
            row: refusal.row,
        }
    }
}

fn verdict_rows(rows: BTreeMap<String, judge::Verdict>) -> Vec<VerdictRow> {
    rows.into_iter()
        .map(|(node, v)| VerdictRow {
            node,
            verdict: v.as_str(),
            preempted_by: Vec::new(),
        })
        .collect()
}

/// A measure's answer as the report's three fields: `(quantities, summary, declined)`.
pub(super) type Measured = (Option<Vec<QuantityRow>>, Vec<SummaryRow>, Option<String>);

fn measured(outcome: measure::Outcome) -> Measured {
    match outcome {
        measure::Outcome::Declined(reason) => (None, Vec::new(), Some(reason.to_string())),
        measure::Outcome::Measured(rows) => (
            Some(
                rows.quantities
                    .into_iter()
                    .map(|((node, name), value)| QuantityRow {
                        node,
                        name,
                        value,
                        preempted_by: Vec::new(),
                    })
                    .collect(),
            ),
            rows.summary
                .into_iter()
                .map(|(name, value)| SummaryRow { name, value })
                .collect(),
            None,
        ),
    }
}

/// The role's own check of a norm, or the failure that refuses it.
fn role_checked(
    role: &Role,
    norm: &Norm,
) -> std::result::Result<(lang::Query, check::Checked), Box<Failure>> {
    let refuse = |code: String, message: String| {
        Box::new(Failure {
            layer: None,
            norm: norm.id.clone(),
            query: norm.selects.clone(),
            code,
            message,
            ..Failure::default()
        })
    };
    let query = match &norm.query {
        Ok(q) => q.clone(),
        Err(r) => return Err(refuse(r.code.to_string(), r.message.clone())),
    };
    let checked = match check::check(&query, &role.schema()) {
        Ok(checked) => checked,
        Err(r) => return Err(refuse(r.code.to_string(), r.message)),
    };
    // A name in the norm's list is held to the role as one in its `selects` is.
    let selected = selected_class(&query);
    let declared = selected
        .and_then(|c| role.file.classes.get(c))
        .map(|c| &c.properties);
    if let Some(unknown) = norm
        .reads
        .iter()
        .find(|r| !declared.is_some_and(|d| d.contains_key(*r)))
    {
        return Err(refuse(
            check::code::UNDECLARED_PROPERTY.to_string(),
            format!(
                "the norm says its rule reads `{unknown}`, which role `{}` does not declare on \
                 `{}`, the class the norm selects",
                role.name,
                selected.unwrap_or_default()
            ),
        ));
    }
    Ok((query, checked))
}

/// The role class whose nodes a query selects: its last step's.
fn selected_class(query: &lang::Query) -> Option<&str> {
    query.steps.last().map(|s| s.class.as_str())
}

/// Every norm of a role against every fixture.
pub(super) fn evaluate_role(role: &Role) -> RoleRow {
    let mut norms = Vec::new();
    let mut failures = Vec::new();
    let identity = Layer::identity(&role.file);
    // Each fixture with unbound nodes added, built once and read by every norm with a rule.
    let unbound: Vec<judge::Unbound> = match role.norms.iter().any(Norm::has_rule) {
        true => role
            .fixtures
            .iter()
            .map(|f| judge::with_unbound_nodes(f.view(), &identity))
            .collect(),
        false => Vec::new(),
    };
    for norm in &role.norms {
        let plan: judge::Plan = match role_checked(role, norm) {
            Ok(q) => vec![q],
            Err(f) => {
                failures.push(*f);
                continue;
            }
        };
        let mut fixtures: Vec<FixtureRow> = role
            .fixtures
            .iter()
            .map(|fixture| FixtureRow {
                fixture: fixture.name.clone(),
                applies_to: judge::select(&plan, fixture.view()).into_iter().collect(),
                verdicts: None,
                quantities: None,
                summary: Vec::new(),
                declined: None,
            })
            .collect();
        if let Some(j) = &norm.judge {
            let judged = judge::compile(j)
                .and_then(|mut policies| {
                    judge::tests(&mut policies)?;
                    Ok(policies)
                })
                .map_err(|r| (None, r))
                .and_then(|mut policies| {
                    let mut rows = Vec::new();
                    for (i, fixture) in role.fixtures.iter().enumerate() {
                        let ids: BTreeSet<String> =
                            fixtures[i].applies_to.iter().cloned().collect();
                        let view = unbound[i].view(FIXTURE_DIR);
                        let unbound_ids = judge::select(&plan, view);
                        let verdicts = judge::lawful(
                            &mut policies,
                            &identity,
                            &role.file,
                            judge::Selected {
                                view: fixture.view(),
                                ids: &ids,
                            },
                            judge::Selected {
                                view,
                                ids: &unbound_ids,
                            },
                        )
                        .map_err(|r| (Some(fixture.name.clone()), r))?;
                        rows.push(verdict_rows(verdicts));
                    }
                    Ok(rows)
                });
            match judged {
                Ok(rows) => {
                    for (row, verdicts) in fixtures.iter_mut().zip(rows) {
                        row.verdicts = Some(verdicts);
                    }
                }
                Err((fixture, refusal)) => failures.push(Failure {
                    fixture,
                    ..Failure::ruled(None, norm, &j.module, refusal)
                }),
            }
        }
        if let Some(m) = &norm.measure {
            // Every fixture or none: a script that fails on one answers for no fixture.
            let all: std::result::Result<Vec<Measured>, _> = role
                .fixtures
                .iter()
                .enumerate()
                .map(|(i, fixture)| {
                    let ids: BTreeSet<String> = fixtures[i].applies_to.iter().cloned().collect();
                    let view = unbound[i].view(FIXTURE_DIR);
                    let unbound_ids = judge::select(&plan, view);
                    measure::measure(
                        m,
                        &norm.parameters,
                        &identity,
                        &role.file,
                        judge::Selected {
                            view: fixture.view(),
                            ids: &ids,
                        },
                        judge::Selected {
                            view,
                            ids: &unbound_ids,
                        },
                    )
                    .map(measured)
                    .map_err(|r| (fixture.name.clone(), r))
                })
                .collect();
            match all {
                Ok(rows) => {
                    for (row, (quantities, summary, declined)) in fixtures.iter_mut().zip(rows) {
                        row.quantities = quantities;
                        row.summary = summary;
                        row.declined = declined;
                    }
                }
                Err((fixture, refusal)) => failures.push(Failure {
                    fixture: Some(fixture),
                    ..Failure::ruled(None, norm, &m.script, refusal)
                }),
            }
        }
        norms.push(RoleNormRow {
            norm: norm.id.clone(),
            parameters: norm.parameters.clone(),
            fixtures,
        });
    }
    RoleRow {
        corpus: ".".to_string(),
        role: role.name.clone(),
        description: role.file.description.clone(),
        files: role.files(true),
        norms,
        failures,
    }
}

/// The role terms a query names: `(classes, relationships)`. A relationship is named by a hop
/// and by a degree predicate, which counts its links.
pub(super) fn terms(query: &lang::Query) -> (BTreeSet<&str>, BTreeSet<&str>) {
    (
        query.steps.iter().map(|s| s.class.as_str()).collect(),
        query
            .hops
            .iter()
            .map(|h| h.relationship.as_str())
            .chain(degrees(query))
            .collect(),
    )
}

/// The relationships a query's degree predicates count.
fn degrees(query: &lang::Query) -> impl Iterator<Item = &str> {
    query
        .steps
        .iter()
        .flat_map(|s| &s.filter)
        .filter(|p| p.degree.is_some())
        .map(|p| p.prop.as_str())
}

/// A norm's `selects` in the subject's names. A degree predicate over a relationship the maps
/// do not bind leaves the norm `unaligned`, as a hop over one does: a count of links no
/// relationship carries is not asked, and is not read as a zero (RFC-0086 §6).
///
/// [`translate`] drops such a combination and lists its class as unasked, which `gather` reads
/// as a correspondence that maps no relationship; so the refusal is made here, before it.
///
/// `reads` is what the norm's rule reads of a node it selects. A subject class that leaves one
/// unbound is unasked, as it is where a predicate names the property: the reduct would drop the
/// property, and the rule could not tell that from a node that carries none.
fn translate_norm(query: &lang::Query, reads: &[String], maps: &Maps) -> Translation {
    let mut unbound: Vec<String> = Vec::new();
    for rel in degrees(query) {
        if !maps.relationships.contains_key(rel) && !unbound.iter().any(|u| u == rel) {
            unbound.push(rel.to_string());
        }
    }
    match (unbound.is_empty(), translate(query, maps)) {
        (true, Translation::Unaligned(terms)) => Translation::Unaligned(terms),
        (
            true,
            Translation::Translated {
                mut queries,
                mut unasked,
            },
        ) => {
            let role_class = selected_class(query).unwrap_or_default();
            for sc in maps.subject_classes(role_class) {
                if reads
                    .iter()
                    .any(|r| maps.property(role_class, sc, r).is_none())
                {
                    queries.retain(|q| selected_class(q) != Some(sc.as_str()));
                    unasked.insert(sc.clone());
                }
            }
            Translation::Translated { queries, unasked }
        }
        (false, Translation::Unaligned(mut terms)) => {
            terms.extend(
                unbound
                    .into_iter()
                    .filter(|u| !terms.contains(u))
                    .collect::<Vec<_>>(),
            );
            Translation::Unaligned(terms)
        }
        (false, Translation::Translated { .. }) => Translation::Unaligned(unbound),
    }
}

/// Load one binding, evaluate its layer's norms against its subject, and report.
/// Evaluate one binding: the report, and the files it was read from.
/// Every layer of a binding, each evaluated alone, then the host's precedence and the overlaps
/// between layers (RFC-0079 §10). The order of `[[layers]]` is the order of the report.
pub(super) fn evaluate_binding(root: &Path, name: &str) -> Result<(RunReport, Basis)> {
    let binding = Binding::read(root, name)?;
    let corpora = Corpora::open(root, &binding)?;
    let (report, basis) = evaluate(&binding, &corpora)?;
    for warning in &basis.warnings {
        crate::stderr::log_line!("{warning}");
    }
    Ok((report, basis))
}

/// A query as it would be written.
pub(super) fn spell(query: &lang::Query) -> String {
    let step = |s: &lang::Step| match s.filter.is_empty() {
        true => s.class.clone(),
        false => format!(
            "{}[{}]",
            s.class,
            s.filter
                .iter()
                .map(lang::Pred::spelled)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let mut out = String::new();
    for (i, s) in query.steps.iter().enumerate() {
        if i > 0 {
            let _ = write!(out, " {} ", query.hops[i - 1].spelled());
        }
        out.push_str(&step(s));
    }
    out
}

/// Evaluate `binding` over `corpora`, which hold every seat it reads: what `intersect run`
/// reports, and the files each row rests on.
pub(super) fn evaluate(binding: &Binding, corpora: &Corpora) -> Result<(RunReport, Basis)> {
    let name = &binding.name;
    let file = binding.file.clone();
    let text = &binding.text;
    let binding = &binding.decl;
    let Some(subject) = corpora.get(&binding.subject.corpus) else {
        bail!(
            "{file}: the subject `{}` was not read",
            binding.subject.corpus
        );
    };
    // The host's own corpus: a layer when one names `.`, and where each `because` must be.
    let host = corpora.get(".");

    let mut outcomes = Vec::new();
    for decl in &binding.layers {
        let Some(rules) = corpora.get(&decl.corpus) else {
            bail!("{file}: the layer corpus `{}` was not read", decl.corpus);
        };
        outcomes.push(evaluate_layer(&file, decl.clone(), subject, rules)?);
    }
    let precedence = resolve_precedence(&file, &binding.precedence, &outcomes, host)?;
    let entries = binding.precedence.iter();
    let warnings = entries.filter_map(|d| pairs_nothing(&file, d, &outcomes));
    let warnings = warnings.collect();

    let mut layers = Vec::new();
    let mut norms = Vec::new();
    let mut gaps = Vec::new();
    let mut failures = Vec::new();
    let mut basis = Basis {
        binding: FileRow {
            path: file,
            sha256: crate::deps::sha256_hex(text.as_bytes()),
        },
        layers: BTreeMap::new(),
        warnings,
    };
    for outcome in outcomes {
        basis.layers.insert(outcome.row.name.clone(), outcome.basis);
        layers.push(outcome.row);
        norms.extend(outcome.norms);
        gaps.extend(outcome.gaps);
        failures.extend(outcome.failures);
    }
    preempt(&mut norms, &precedence);
    let overlaps = overlaps(&norms, &precedence);
    let violations = binding.fail_on_violated.then(|| violations(&norms));

    let report = RunReport {
        intersection: name.to_string(),
        subject: SubjectRow {
            corpus: subject.name.clone(),
            pin: subject.pin.clone(),
        },
        layers,
        norms,
        gaps,
        failures,
        overlaps,
        violations,
        landed: None,
    };
    Ok((report, basis))
}

/// What one layer yields, evaluated alone: its norms see its own reduct and nothing of
/// another layer's.
pub(super) struct LayerOutcome {
    pub(super) row: LayerRow,
    pub(super) norms: Vec<NormRow>,
    pub(super) gaps: Vec<Gap>,
    pub(super) failures: Vec<Failure>,
    pub(super) basis: LayerBasis,
}

/// One layer of a binding, evaluated over `subject` with the rules `rules` holds.
fn evaluate_layer(
    file: &str,
    decl: LayerDecl,
    subject: &Opened,
    rules: &Opened,
) -> Result<LayerOutcome> {
    let (role, layer) = role_and_layer(file, decl, subject, rules)?;
    Ok(evaluate_checked(&role, &layer, subject, rules))
}

/// A layer already checked against `role` and `subject`, evaluated over `subject`. A
/// collation's seat is evaluated here too, as the one layer of its own binding (RFC-0086 §4).
pub(super) fn evaluate_checked(
    role: &Role,
    layer: &Layer,
    subject: &Opened,
    rules: &Opened,
) -> LayerOutcome {
    let corpus = rules.name.clone();

    let subject_schema = subject.schema();
    let by_id: BTreeMap<String, &Node> = subject
        .nodes
        .iter()
        .map(|n| (node_id(n, &subject.corpus_dir), n))
        .collect();

    let mut norms = Vec::new();
    let mut failures = Vec::new();
    let mut unaligned_gaps = Vec::new();
    let mut empty_gaps = Vec::new();
    // (term, subject class) → (nodes, norms)
    let mut missing: BTreeMap<(String, String), (BTreeSet<String>, BTreeSet<String>)> =
        BTreeMap::new();
    let mut parsed: Vec<(&Norm, lang::Query)> = Vec::new();
    let view = reduct::View {
        nodes: &subject.nodes,
        edges: &subject.edges,
        corpus_dir: &subject.corpus_dir,
    };
    // The subject with unbound nodes added, built once and read by every norm with a rule.
    let unbound = role
        .norms
        .iter()
        .any(Norm::has_rule)
        .then(|| judge::with_unbound_nodes(view, layer));

    for norm in &role.norms {
        let query = match role_checked(role, norm) {
            Ok((q, _)) => q,
            Err(mut f) => {
                f.layer = Some(layer.name.clone());
                failures.push(*f);
                continue;
            }
        };
        match translate_norm(&query, &norm.reads, &layer.maps) {
            Translation::Unaligned(terms) => {
                unaligned_gaps.push(Gap {
                    kind: "unaligned-norm",
                    layer: layer.name.clone(),
                    term: Some(terms.join(", ")),
                    subject_class: None,
                    norms: vec![norm.id.clone()],
                    nodes: Vec::new(),
                    spelled: Some(Spelled::of(&terms, &role.file, &layer.maps)),
                });
                norms.push(NormRow {
                    layer: layer.name.clone(),
                    norm: norm.id.clone(),
                    alignment: "unaligned",
                    unasked: Vec::new(),
                    applies_to: Vec::new(),
                    parameters: norm.parameters.clone(),
                    verdicts: None,
                    quantities: None,
                    summary: Vec::new(),
                    declined: None,
                });
            }
            Translation::Translated { queries, unasked } => {
                let mut plan: judge::Plan = Vec::new();
                let mut failed = false;
                for translated in &queries {
                    match check::check(translated, &subject_schema) {
                        Ok(checked) => plan.push((translated.clone(), checked)),
                        // A combination whose hop the subject's schema does not license
                        // joins two classes no edge can join: it selects nothing, and is no
                        // more a failure than a predicate no node satisfies. The binding's
                        // load already refused a relationship whose authoring end lacks it.
                        Err(r) if r.code == check::code::UNLICENSED_HOP => {}
                        Err(r) => {
                            failed = true;
                            failures.push(Failure {
                                layer: Some(layer.name.clone()),
                                norm: norm.id.clone(),
                                query: spell(translated),
                                code: r.code.to_string(),
                                message: r.message,
                                ..Failure::default()
                            });
                        }
                    }
                }
                if failed {
                    // The selection would be a part read as the whole.
                    continue;
                }
                let selected = judge::select(&plan, view);
                // The `unbound-nodes` variation's corpus, and what the norm selects in it.
                let against = unbound.as_ref().filter(|_| norm.has_rule()).map(|u| {
                    let view = u.view(&subject.corpus_dir);
                    (view, judge::select(&plan, view))
                });
                let at = judge::Selected {
                    view,
                    ids: &selected,
                };
                let mut verdicts = None;
                let mut measure: Measured = (None, Vec::new(), None);
                if let Some((unbound_view, unbound_ids)) = &against {
                    let unbound_at = judge::Selected {
                        view: *unbound_view,
                        ids: unbound_ids,
                    };
                    if let Some(j) = &norm.judge {
                        let judged = judge::compile(j).and_then(|mut policies| {
                            judge::lawful(&mut policies, layer, &role.file, at, unbound_at)
                        });
                        match judged {
                            Ok(rows) => verdicts = Some(verdict_rows(rows)),
                            // A rule that failed answers for no node.
                            Err(refusal) => failures.push(Failure::ruled(
                                Some(layer.name.clone()),
                                norm,
                                &j.module,
                                refusal,
                            )),
                        }
                    }
                    if let Some(m) = &norm.measure {
                        match measure::measure(
                            m,
                            &norm.parameters,
                            layer,
                            &role.file,
                            at,
                            unbound_at,
                        ) {
                            Ok(outcome) => measure = measured(outcome),
                            Err(refusal) => failures.push(Failure::ruled(
                                Some(layer.name.clone()),
                                norm,
                                &m.script,
                                refusal,
                            )),
                        }
                    }
                }
                let (quantities, summary, declined) = measure;
                for id in &selected {
                    let Some(node) = by_id.get(id) else { continue };
                    let sc = class_of(node);
                    let Some(rc) = layer.maps.role_class_of(&sc) else {
                        continue;
                    };
                    let Some(bound) = layer.maps.properties.get(rc).and_then(|m| m.get(&sc)) else {
                        continue;
                    };
                    for (role_prop, subject_prop) in bound {
                        if exec::node_scalars(node, subject_prop).is_empty() {
                            let entry = missing
                                .entry((format!("{rc}.{role_prop}"), sc.clone()))
                                .or_default();
                            entry.0.insert(id.clone());
                            entry.1.insert(norm.id.clone());
                        }
                    }
                }
                if selected.is_empty() {
                    empty_gaps.push(Gap {
                        kind: "empty-norm",
                        layer: layer.name.clone(),
                        term: None,
                        subject_class: None,
                        norms: vec![norm.id.clone()],
                        nodes: Vec::new(),
                        spelled: None,
                    });
                }
                norms.push(NormRow {
                    layer: layer.name.clone(),
                    norm: norm.id.clone(),
                    alignment: match unasked.is_empty() {
                        true => "aligned",
                        false => "partial",
                    },
                    unasked: unasked.into_iter().collect(),
                    applies_to: selected.into_iter().collect(),
                    parameters: norm.parameters.clone(),
                    verdicts,
                    quantities,
                    summary,
                    declined,
                });
            }
        }
        parsed.push((norm, query));
    }

    // Unbound terms, each with the norms it cost.
    let mut gaps = Vec::new();
    let naming = |pred: &dyn Fn(&Norm, &lang::Query) -> bool| -> Vec<String> {
        parsed
            .iter()
            .filter(|(n, q)| pred(n, q))
            .map(|(n, _)| n.id.clone())
            .collect()
    };
    for (role_class, decl) in &role.file.classes {
        let subject_classes = layer.maps.subject_classes(role_class);
        if subject_classes.is_empty() {
            gaps.push(Gap {
                kind: "unbound-term",
                layer: layer.name.clone(),
                term: Some(role_class.clone()),
                subject_class: None,
                norms: naming(&|_, q| terms(q).0.contains(role_class.as_str())),
                nodes: Vec::new(),
                spelled: Some(Spelled::of(&[role_class], &role.file, &layer.maps)),
            });
            continue;
        }
        for sc in subject_classes {
            for role_prop in decl.properties.keys() {
                if layer.maps.property(role_class, sc, role_prop).is_none() {
                    gaps.push(Gap {
                        kind: "unbound-term",
                        layer: layer.name.clone(),
                        term: Some(format!("{role_class}.{role_prop}")),
                        subject_class: Some(sc.clone()),
                        norms: naming(&|n, q| {
                            let read = selected_class(q) == Some(role_class.as_str())
                                && n.reads.contains(role_prop);
                            read || q.steps.iter().any(|s| {
                                &s.class == role_class
                                    && s.filter
                                        .iter()
                                        .any(|p| p.degree.is_none() && &p.prop == role_prop)
                            })
                        }),
                        nodes: Vec::new(),
                        spelled: None,
                    });
                }
            }
        }
    }
    for role_rel in role.file.relationships.keys() {
        if !layer.maps.relationships.contains_key(role_rel) {
            gaps.push(Gap {
                kind: "unbound-term",
                layer: layer.name.clone(),
                term: Some(role_rel.clone()),
                subject_class: None,
                norms: naming(&|_, q| terms(q).1.contains(role_rel.as_str())),
                nodes: Vec::new(),
                spelled: Some(Spelled::of(&[role_rel], &role.file, &layer.maps)),
            });
        }
    }
    gaps.extend(unaligned_gaps);
    for ((term, sc), (nodes, norms)) in missing {
        gaps.push(Gap {
            kind: "missing-property",
            layer: layer.name.clone(),
            term: Some(term),
            subject_class: Some(sc),
            norms: norms.into_iter().collect(),
            nodes: nodes.into_iter().collect(),
            spelled: None,
        });
    }
    let mut subject_classes: Vec<&str> = subject.classes.iter().map(|c| c.name.as_str()).collect();
    subject_classes.sort();
    subject_classes.dedup();
    for sc in subject_classes {
        if layer.maps.role_class_of(sc).is_none() {
            gaps.push(Gap {
                kind: "unbound-subject-class",
                layer: layer.name.clone(),
                term: None,
                subject_class: Some(sc.to_string()),
                norms: Vec::new(),
                nodes: Vec::new(),
                spelled: None,
            });
        }
    }
    gaps.extend(empty_gaps);
    // Stable, so each kind keeps the order it was found in.
    gaps.sort_by_key(|g| GAP_KINDS.iter().position(|k| *k == g.kind));

    let basis = LayerBasis {
        role: FileRow {
            path: role.toml_rel.clone(),
            sha256: role.toml_sha256.clone(),
        },
        norms: role
            .norms
            .iter()
            .map(|n| (n.id.clone(), n.files()))
            .collect(),
    };
    LayerOutcome {
        row: LayerRow {
            name: layer.name.clone(),
            corpus,
            role: role.name.clone(),
            pin: rules.pin.clone(),
            files: role.files(false),
        },
        norms,
        gaps,
        failures,
        basis,
    }
}
