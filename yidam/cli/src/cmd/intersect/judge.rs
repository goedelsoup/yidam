//! A norm's `judges` module, evaluated over the reduct, and the law it must obey
//! (RFC-0079 §6 and §8).
//!
//! **One sealed engine per norm.** The engine holds the norm's module and, where the role
//! wrote one, its `_test.rego`, and nothing else: no default, nothing from `.yidam/policy/`,
//! no other norm's module. [`crate::policy::Policies::sealed`] is the constructor RFC-0026
//! uses for a constitutional family, for the same reason. A rule another corpus authored is
//! not something this repository's own files may supersede.
//!
//! **The verdict family.** The module declares `package norm` and two partial sets of
//! tokens, `violated` and `satisfied`. A selected node in only one is that verdict, a node in
//! neither is `undetermined`. Anything else is the rule failing, and a failing rule gives no
//! verdict on any node: a token in both sets, a token outside `selected`, a set that is not a
//! set of strings, a rule that does not answer, one that runs past the engine's time limit,
//! and a module that calls into a denied namespace.
//!
//! **The law.** A rule must answer about the subject, not about how the subject was written
//! down for it. So the verdicts are computed again under three variations: a second seed
//! (`tokens`), the second order (`order`), and the subject with nodes of a class the binding
//! does not bind added beside every bound node (`unbound-nodes`). Mapped back through each
//! reduct's own tokens, every variation must give the same rows. A rule that ranks tokens, or
//! reads `input.nodes[0]`, fails the first two. The third tests this binary: an unbound node
//! must change neither the selection nor the reduct, so it is the variation a rule cannot
//! fail and the executor can.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::cmd::query::{check, exec, lang};
use crate::parse::CorpusLink;
use crate::policy::Policies;

use super::binding::Layer;
use super::decl::RoleFile;
use super::opened::{strip_yml, RoleFiles};
use super::reduct::{self, Order, View, SEEDS};
use crate::cmd::lint::checks::class_of;
use crate::corpus::{Edges, Node};

/// The package a `judges` module declares.
const PACKAGE: &str = "data.norm";

/// The names of the law's three variations, in the order they are tried.
pub(super) const VARIATIONS: [&str; 3] = ["tokens", "order", "unbound-nodes"];

/// One file a judge is made of: as read, with the path the report records and its hash.
#[derive(Debug, Clone)]
pub(super) struct RuleFile {
    /// The file name, which is also the module's name inside the engine.
    pub name: String,
    pub rel: String,
    pub sha256: String,
    pub source: String,
}

impl RuleFile {
    /// Read `file` from a role's directory. `None` is a file that is not there.
    pub(super) fn read(files: &RoleFiles, role: &str, file: &str) -> anyhow::Result<Option<Self>> {
        let rel = format!(".yidam/roles/{role}/{file}");
        match files.read(role, file) {
            Ok(Some(bytes)) => Ok(Some(Self {
                name: file.to_string(),
                rel,
                sha256: crate::deps::sha256_hex(&bytes),
                source: String::from_utf8_lossy(&bytes).into_owned(),
            })),
            Ok(None) => Ok(None),
            Err(e) => Err(anyhow::Error::new(e).context(format!("reading {rel}"))),
        }
    }
}

/// A norm's `judges` module, and the test file beside it.
#[derive(Debug, Clone)]
pub(super) struct Judge {
    pub module: RuleFile,
    pub test: Option<RuleFile>,
}

/// Read the module a norm names, from beside `role.toml`.
///
/// The name is a bare file name ending `.rego`: no directory, so a role cannot reach outside
/// its own directory for a rule, and not a `_test.rego`, which is the test of a module and not
/// one. A missing file is a load error, as a norm with no `selects` is: the role says this
/// norm is judged, and there is no judge.
pub(super) fn load(files: &RoleFiles, role: &str, norm: &str, name: &str) -> anyhow::Result<Judge> {
    let bare = !name.contains('/')
        && crate::paths::foreign_path(name).is_none()
        && name != ".."
        && name != ".";
    if !bare || !name.ends_with(".rego") || name.ends_with("_test.rego") {
        anyhow::bail!(
            "norm `{norm}` of role `{role}` is judged by `{name}`; a judge is the name of a \
             `.rego` module beside role.toml, not a path and not a `_test.rego`"
        );
    }
    let read = |file: &str| RuleFile::read(files, role, file);
    let Some(module) = read(name)? else {
        anyhow::bail!(
            "norm `{norm}` of role `{role}` is judged by `{name}`, and \
             .yidam/roles/{role}/{name} does not exist"
        );
    };
    let stem = name.trim_end_matches(".rego");
    let test = read(&format!("{stem}_test.rego"))?;
    Ok(Judge { module, test })
}

/// What a selected node is, by the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Verdict {
    Satisfied,
    Violated,
    Undetermined,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Satisfied => "satisfied",
            Self::Violated => "violated",
            Self::Undetermined => "undetermined",
        }
    }
}

/// Why a rule gives no verdicts, or a measure no quantities. The caller adds the layer, the
/// norm and the fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Refusal {
    pub code: &'static str,
    pub message: String,
    /// The rule that failed: `data.norm.violated`, or a test's path.
    pub rule: Option<String>,
    /// For `intersection-not-equivariant`: which of [`VARIATIONS`].
    pub variation: Option<&'static str>,
    /// For `intersection-not-equivariant`: the first row that differs, by node id, or
    /// `summary` where it is a measure's summary that differs.
    pub row: Option<String>,
}

impl Refusal {
    pub(super) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            rule: None,
            variation: None,
            row: None,
        }
    }

    fn rule(mut self, rule: impl Into<String>) -> Self {
        self.rule = Some(rule.into());
        self
    }
}

/// The failure codes a judge can be refused under.
pub(super) mod code {
    pub const DOES_NOT_COMPILE: &str = "does-not-compile";
    pub const WRONG_PACKAGE: &str = "wrong-package";
    pub const DENIED_BUILTIN: &str = "denied-builtin";
    pub const EVALUATION_FAILED: &str = "evaluation-failed";
    pub const NOT_A_SET: &str = "not-a-set";
    pub const TOKEN_OUTSIDE_SELECTION: &str = "token-outside-selection";
    pub const VERDICT_IN_BOTH: &str = "verdict-in-both";
    pub const TOKEN_COLLISION: &str = "token-collision";
    /// A measure's row that cannot be written: unnamed, said twice, or holding no value.
    #[cfg_attr(not(feature = "calculators-gluon"), allow(dead_code))]
    pub const MALFORMED_ROW: &str = "malformed-row";
    pub const TEST_FAILED: &str = "test-failed";
    pub const NOT_EQUIVARIANT: &str = "intersection-not-equivariant";
}

/// The last non-empty line of an error chain: the engine's own words, without the context
/// lines this module added on the way up.
fn engine_words(e: &anyhow::Error) -> String {
    format!("{e:#}")
        .split(": ")
        .filter(|l| !l.trim().is_empty())
        .last()
        .unwrap_or("evaluation failed")
        .trim()
        .to_string()
}

/// Compile a norm's judge into its own sealed engine.
///
/// The denied namespaces are asked for explicitly, though no build of this binary compiles
/// the builtins they name: a rule written for a fuller Rego is refused by name, here, rather
/// than by an unknown-function error that does not say why.
pub(super) fn compile(judge: &Judge) -> std::result::Result<Policies, Refusal> {
    let mut modules = vec![(judge.module.name.clone(), judge.module.source.clone())];
    if let Some(test) = &judge.test {
        modules.push((test.name.clone(), test.source.clone()));
    }
    for (name, source) in &modules {
        let denied = denied_calls(source);
        if !denied.is_empty() {
            return Err(Refusal::new(
                code::DENIED_BUILTIN,
                format!(
                    "{name} calls {}, in a namespace a rule may not reach: a judge reads the \
                     reduct and nothing else",
                    denied.join(", ")
                ),
            ));
        }
    }
    let policies = Policies::sealed(&modules)
        .map_err(|e| Refusal::new(code::DOES_NOT_COMPILE, engine_words(&e)))?;
    match policies.disallowed_builtins() {
        Ok(found) if found.is_empty() => {}
        Ok(found) => {
            let calls: Vec<String> = found.iter().map(|(f, c)| format!("{c} in {f}")).collect();
            return Err(Refusal::new(
                code::DENIED_BUILTIN,
                format!(
                    "{}: a namespace a rule may not reach; a judge reads the reduct and \
                     nothing else",
                    calls.join(", ")
                ),
            ));
        }
        Err(e) => return Err(Refusal::new(code::DOES_NOT_COMPILE, engine_words(&e))),
    }
    match Policies::package_of(&judge.module.source) {
        Some(p) if p == PACKAGE => Ok(policies),
        other => Err(Refusal::new(
            code::WRONG_PACKAGE,
            format!(
                "{} declares {}; a judge declares `package norm`",
                judge.module.name,
                match other {
                    Some(p) => format!("`package {}`", p.trim_start_matches("data.")),
                    None => "no package".to_string(),
                }
            ),
        )),
    }
}

/// Calls into a denied namespace, read off the source before it is compiled.
///
/// The parse tree [`Policies::disallowed_builtins`] reads is the authority, and it is asked
/// too. This scan exists because a build without a namespace's builtins refuses the module at
/// compile time, as an unknown function, and a reader should be told the rule reached for the
/// network, not that it misspelled something. It reads code only: comments and strings are
/// skipped.
fn denied_calls(source: &str) -> Vec<String> {
    let mut found = BTreeSet::new();
    for line in source.lines() {
        let code = line.split('#').next().unwrap_or_default();
        let mut in_string = false;
        let mut word = String::new();
        let chars: Vec<char> = code.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            if *c == '"' {
                in_string = !in_string;
                word.clear();
                continue;
            }
            if in_string {
                continue;
            }
            if c.is_alphanumeric() || *c == '_' || *c == '.' {
                word.push(*c);
                continue;
            }
            if *c == '(' && i > 0 {
                let namespace = word.split('.').next().unwrap_or_default();
                if word.contains('.') && crate::policy::DENIED_NAMESPACES.contains(&namespace) {
                    found.insert(word.clone());
                }
            }
            word.clear();
        }
    }
    found.into_iter().collect()
}

/// Run the judge's `_test.rego`, as `yidam policy test` would: an empty input, and an
/// undefined test is a failure.
pub(super) fn tests(policies: &mut Policies) -> std::result::Result<(), Refusal> {
    let outcomes = policies
        .run_tests()
        .map_err(|e| Refusal::new(code::TEST_FAILED, engine_words(&e)))?;
    match outcomes.into_iter().find(|o| o.is_failure()) {
        None => Ok(()),
        Some(o) => Err(Refusal::new(
            code::TEST_FAILED,
            o.detail.unwrap_or_else(|| "failed".to_string()),
        )
        .rule(o.rule)),
    }
}

/// The verdicts of one reduct, by node id.
fn verdicts(
    policies: &mut Policies,
    reduct: &reduct::Reduct,
) -> std::result::Result<BTreeMap<String, Verdict>, Refusal> {
    let input = reduct.to_json();
    let mut ask = |rule: &str| -> std::result::Result<BTreeSet<String>, Refusal> {
        let path = format!("{PACKAGE}.{rule}");
        match policies.members(PACKAGE, rule, &input) {
            Ok(Ok(set)) => Ok(set),
            Ok(Err(shape)) => Err(Refusal::new(code::NOT_A_SET, shape).rule(path)),
            Err(e) => Err(Refusal::new(code::EVALUATION_FAILED, engine_words(&e)).rule(path)),
        }
    };
    let violated = ask("violated")?;
    let satisfied = ask("satisfied")?;
    let selected: BTreeSet<&String> = reduct.selected().iter().collect();
    for (rule, set) in [("violated", &violated), ("satisfied", &satisfied)] {
        if let Some(t) = set.iter().find(|t| !selected.contains(t)) {
            return Err(Refusal::new(
                code::TOKEN_OUTSIDE_SELECTION,
                format!("`{rule}` holds `{t}`, which is not a token of a node this norm selected"),
            )
            .rule(format!("{PACKAGE}.{rule}")));
        }
    }
    if let Some(t) = violated.intersection(&satisfied).next() {
        let id = reduct.ids.get(t).cloned().unwrap_or_else(|| t.clone());
        return Err(Refusal::new(
            code::VERDICT_IN_BOTH,
            format!("`{id}` is in both `violated` and `satisfied`"),
        ));
    }
    let mut out = BTreeMap::new();
    for t in reduct.selected() {
        let verdict = match (violated.contains(t), satisfied.contains(t)) {
            (true, _) => Verdict::Violated,
            (_, true) => Verdict::Satisfied,
            _ => Verdict::Undetermined,
        };
        let id = reduct.ids.get(t).cloned().unwrap_or_else(|| t.clone());
        out.insert(id, verdict);
    }
    Ok(out)
}

/// The verdicts of `view` under one seed and one order.
fn judge_once(
    policies: &mut Policies,
    view: View<'_>,
    layer: &Layer,
    role: &RoleFile,
    selected: &BTreeSet<String>,
    seed: &str,
    order: Order,
) -> std::result::Result<BTreeMap<String, Verdict>, Refusal> {
    let reduct = reduct::build(view, layer, role, selected, seed, order)
        .map_err(|m| Refusal::new(code::TOKEN_COLLISION, m))?;
    verdicts(policies, &reduct)
}

/// One corpus and what a norm selected in it.
#[derive(Clone, Copy)]
pub(super) struct Selected<'a> {
    pub view: View<'a>,
    pub ids: &'a BTreeSet<String>,
}

/// The first row two verdict tables disagree on.
fn first_difference(
    a: &BTreeMap<String, Verdict>,
    b: &BTreeMap<String, Verdict>,
) -> Option<(String, String)> {
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for id in keys {
        let (x, y) = (a.get(id), b.get(id));
        if x != y {
            let say = |v: Option<&Verdict>| match v {
                Some(v) => v.as_str(),
                None => "not judged",
            };
            return Some((
                id.clone(),
                format!("`{id}` is {} by the baseline and {}", say(x), say(y)),
            ));
        }
    }
    None
}

/// Hold a rule to the law: what `once` answers under every variation must be what it answers
/// under the baseline. `unbound` is the same corpus with unbound nodes added, and what the
/// norm selected there. `difference` names the first row two answers disagree on, and says how.
///
/// One loop for both rule forms, so a verdict and a quantity are held to the same three
/// variations and refused in the same words.
pub(super) fn law<'a, T>(
    baseline: Selected<'a>,
    unbound: Selected<'a>,
    mut once: impl FnMut(Selected<'a>, &str, Order) -> std::result::Result<T, Refusal>,
    difference: impl Fn(&T, &T) -> Option<(String, String)>,
) -> std::result::Result<T, Refusal> {
    let rows = once(baseline, SEEDS[0], Order::First)?;
    for variation in VARIATIONS {
        let (at, seed, order) = match variation {
            "tokens" => (baseline, SEEDS[1], Order::First),
            "order" => (baseline, SEEDS[0], Order::Second),
            _ => (unbound, SEEDS[0], Order::First),
        };
        let other = once(at, seed, order)?;
        if let Some((row, said)) = difference(&rows, &other) {
            return Err(Refusal {
                code: code::NOT_EQUIVARIANT,
                message: format!(
                    "{said} under `{variation}`: the rule read how the subject was encoded, \
                     not the subject"
                ),
                rule: None,
                variation: Some(variation),
                row: Some(row),
            });
        }
    }
    Ok(rows)
}

/// Judge `baseline` and hold the module to [`law`].
pub(super) fn lawful(
    policies: &mut Policies,
    layer: &Layer,
    role: &RoleFile,
    baseline: Selected<'_>,
    unbound: Selected<'_>,
) -> std::result::Result<BTreeMap<String, Verdict>, Refusal> {
    law(
        baseline,
        unbound,
        |at, seed, order| judge_once(policies, at.view, layer, role, at.ids, seed, order),
        first_difference,
    )
}

/// What a norm selects, checked once: every query it translated to, with its check.
pub(super) type Plan = Vec<(lang::Query, check::Checked)>;

/// The node ids a plan selects in `view`, as the report spells them.
pub(super) fn select(plan: &Plan, view: View<'_>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (query, checked) in plan {
        let outcome = exec::execute(
            query,
            checked,
            view.nodes,
            view.edges,
            view.corpus_dir,
            None,
        );
        out.extend(outcome.matched.into_iter().map(strip_yml));
    }
    out
}

/// The `unbound-nodes` variation's corpus, and the edges resolved over it.
pub(super) struct Unbound {
    pub nodes: Vec<Node>,
    pub edges: Edges,
}

impl Unbound {
    pub fn view<'a>(&'a self, corpus_dir: &'a str) -> View<'a> {
        View {
            nodes: &self.nodes,
            edges: &self.edges,
            corpus_dir,
        }
    }
}

/// A name `taken` does not hold, built from `stem`.
fn free_name(stem: &str, taken: &BTreeSet<String>) -> String {
    let mut name = stem.to_string();
    let mut n = 0;
    while taken.contains(&name) {
        n += 1;
        name = format!("{stem}-{n}");
    }
    name
}

/// The corpus with a node of an unbound class beside every bound node, linked to it and from
/// it by an unbound relationship.
///
/// Built in memory, by re-reading each node from its own text, so the executor and the edge
/// resolver see the added nodes exactly as they would see files. The class and relationship
/// are reserved names, chosen so that neither the corpus nor the binding uses them.
pub(super) fn with_unbound_nodes(view: View<'_>, layer: &Layer) -> Unbound {
    let classes: BTreeSet<String> = view
        .nodes
        .iter()
        .map(class_of)
        .chain(layer.maps.classes.values().flatten().cloned())
        .collect();
    let relationships: BTreeSet<String> = view
        .nodes
        .iter()
        .flat_map(|n| n.inst.links.iter().flatten())
        .filter_map(|l| l.relationship.clone())
        .chain(
            layer
                .maps
                .relationships
                .values()
                .map(|b| b.relationship.clone()),
        )
        .collect();
    let class = free_name("yidam-unbound", &classes);
    let relationship = free_name("yidam-unbound-to", &relationships);

    let mut nodes = Vec::with_capacity(view.nodes.len() * 2);
    let mut added = Vec::new();
    for (i, n) in view.nodes.iter().enumerate() {
        let mut copy = Node::parse(n.path.clone(), n.rel.clone(), n.text.clone());
        let bound = layer.maps.role_class_of(&class_of(n)).is_some();
        let file = n
            .path
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or_default()
            .to_string();
        let root = n.path.parent().and_then(Path::parent);
        if let (true, Some(root)) = (bound, root) {
            let name = format!("n{i}.yml");
            copy.inst
                .links
                .get_or_insert_with(Vec::new)
                .push(CorpusLink {
                    target: Some(format!("../{class}/{name}")),
                    relationship: Some(relationship.clone()),
                    ..CorpusLink::default()
                });
            let text = format!(
                "class: {class}\nlinks:\n  - target: ../{}/{file}\n    relationship: {relationship}\n",
                class_of(n)
            );
            added.push(Node::parse(
                PathBuf::from(root).join(&class).join(&name),
                format!("{}/{class}/{name}", view.corpus_dir),
                text,
            ));
        }
        nodes.push(copy);
    }
    nodes.extend(added);
    let edges = Edges::build(&nodes);
    Unbound { nodes, edges }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_denied_call_is_found_in_code_and_not_in_a_comment_or_a_string() {
        let src = "package norm\n\
                   # http.send({}) in a comment\n\
                   x := \"http.send(1)\"\n\
                   y := http.send({\"url\": \"u\"})\n\
                   z := count([1])\n";
        assert_eq!(denied_calls(src), vec!["http.send".to_string()]);
    }

    #[test]
    fn a_free_name_steps_past_the_taken_ones() {
        let taken = BTreeSet::from(["a".to_string(), "a-1".to_string()]);
        assert_eq!(free_name("a", &taken), "a-2");
        assert_eq!(free_name("b", &taken), "b");
    }

    #[test]
    fn the_first_difference_names_the_row_and_both_verdicts() {
        let a = BTreeMap::from([("x/a".to_string(), Verdict::Violated)]);
        let b = BTreeMap::from([("x/a".to_string(), Verdict::Undetermined)]);
        let (row, said) = first_difference(&a, &b).expect("they differ");
        assert_eq!(row, "x/a");
        assert!(
            said.contains("violated") && said.contains("undetermined"),
            "{said}"
        );
        assert!(first_difference(&a, &a).is_none());
    }

    /// No rule can see an unbound node, so `unbound-nodes` holds the binary to the law: a
    /// selection that grew when unbound nodes were added is a row judged under one corpus and
    /// not the other.
    #[test]
    fn a_selection_that_reads_unbound_nodes_fails_the_law() {
        let role: RoleFile =
            toml::from_str("[norms]\nclass = \"norm\"\nselects = \"selects\"\n[classes.thing]\n")
                .expect("the role parses");
        let layer = Layer::identity(&role);
        let nodes: Vec<Node> = ["a", "b"]
            .iter()
            .map(|id| {
                let rel = format!("corpus/thing/{id}.yml");
                Node::parse(PathBuf::from("/s").join(&rel), &rel, "class: thing\n")
            })
            .collect();
        let edges = Edges::build(&nodes);
        let view = View {
            nodes: &nodes,
            edges: &edges,
            corpus_dir: "corpus",
        };
        let module =
            "package norm\n\nimport rego.v1\n\nsatisfied := {t | some t in input.selected}\n\
                      violated := set()\n";
        let mut policies =
            Policies::sealed(&[("j.rego".into(), module.into())]).expect("the module compiles");
        let one = BTreeSet::from(["thing/a".to_string()]);
        let both = BTreeSet::from(["thing/a".to_string(), "thing/b".to_string()]);
        let at = |ids| Selected { view, ids };

        let rows = lawful(&mut policies, &layer, &role, at(&one), at(&one)).expect("lawful");
        assert_eq!(rows.get("thing/a"), Some(&Verdict::Satisfied));

        let refused = lawful(&mut policies, &layer, &role, at(&one), at(&both))
            .expect_err("a selection that grew is not equivariant");
        assert_eq!(refused.code, code::NOT_EQUIVARIANT);
        assert_eq!(refused.variation, Some("unbound-nodes"));
        assert_eq!(refused.row.as_deref(), Some("thing/b"));
    }
}
