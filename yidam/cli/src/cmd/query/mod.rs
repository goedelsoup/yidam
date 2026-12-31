//! `yidam query` — typed pattern execution over the resolved graph (RFC-0018, #261).
//!
//! Six export formats exist so the graph can be queried somewhere that is not yidam. Until
//! this, the entire traversal surface here was `neighbors --depth N`, which chains outbound
//! and inbound edges unconditionally and filters on neither relationship nor direction —
//! carrying both out as *labels* on the result and reading neither as an input. E1 typed the
//! graph and nothing traversed by any of it; `unlicensed-edge`'s own rationale names the gap
//! it left, that "a traversal that walks by relationship will not find it".
//!
//! # `query` never gates
//!
//! Exit 1 here says the *query* was wrong, never that the corpus is. A query that runs and
//! matches nothing exits 0. It appears in `--help` without the `*` that marks the commands
//! which write, and it writes nothing.
//!
//! Exit 2 is not available and is not borrowed: its only site is clap's pre-dispatch arm for
//! an unrecognised subcommand, which `tests/suite/binary_pin.rs` pins. A rejection therefore
//! **emits its report and then fails**, the shape `doctor`, `regen`, `rename` and
//! `index-verify` already have — propagating an ordinary `Err` instead would print
//! `Error: {:?}` with no envelope, and every rejection this surface specifies would be
//! invisible to a JSON consumer.
//!
//! The failure travels as [`crate::report::GateFailed`], which `main.rs` turns into exit 1
//! having printed nothing (#926). That is not the `Err` the paragraph above rules out: the
//! report has already been emitted, and the sentinel carries no message precisely so that
//! nothing lands on stderr above it. Until #926 this was a `std::process::exit(1)` called
//! from inside a published library.

pub mod absence;
pub mod anchor;
pub mod at;
pub mod check;
pub mod exec;
pub mod lang;
pub mod paths;

use anyhow::Result;
use std::fmt::Write as _;

use crate::retrieval::Retrieval;
use crate::walk::{walk_corpus_instances, walk_ont_files};

/// Fields a projection may name, beyond `properties.<name>`.
const KNOWN_FIELDS: &[&str] = &["node", "class", "label", "description", "body"];

pub const DEFAULT_SELECT: &str = "node,class,label";
pub const DEFAULT_LIMIT: usize = 50;

/// How wide a similarity anchor opens, by default.
///
/// **One.** An anchor is a starting point, not an answer: a five-wide anchor followed by a
/// two-hop walk is a flood wearing a type, and the whole claim under test is that entering at
/// the right node and walking typed edges beats reading five and hoping. `retrieve`'s own
/// default of 5 is right for retrieval, where the caller *is* the ranking, and wrong here.
/// The report lists the entry nodes with their scores, so a `k` that was too narrow is
/// visible rather than inferred.
pub const DEFAULT_ANCHOR_K: usize = 1;

/// What a query run is asked for, beyond the query itself.
pub struct Options {
    pub select: Vec<String>,
    pub limit: usize,
    pub anchor_k: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            select: DEFAULT_SELECT.split(',').map(String::from).collect(),
            limit: DEFAULT_LIMIT,
            anchor_k: DEFAULT_ANCHOR_K,
        }
    }
}

/// Everything a query reads about the corpus, loaded once.
///
/// Separated from [`run`] for the MCP server, which answers many queries against one corpus
/// and must not re-walk `.yidam/corpus` per call. The CLI loads one and drops it.
pub struct Graph {
    pub nodes: Vec<crate::corpus::Node>,
    /// The resolved graph over [`Self::nodes`], built with them.
    ///
    /// Held rather than derived in `exec::execute`, which is where it used to be built —
    /// once per query, out of a `nodes_by_path` map that three other call sites were
    /// building independently. See [`crate::corpus::Edges`].
    pub edges: crate::corpus::Edges,
    pub classes: Vec<crate::corpus::Class>,
    pub universal: crate::universal::Universal,
    /// Repo-relative, e.g. `.yidam/corpus` — the prefix node ids are stripped of.
    pub corpus_dir: String,
    /// The repository this corpus was loaded from.
    ///
    /// Carried so an *absent* answer can ask a question a present one never needs to: whether
    /// an installed dependency holds what this corpus does not (#283). [`Context::now`] reads
    /// the dependency set `tonpa.lock` names from here; the look into each package's corpus is
    /// lazy and happens only when the answer came back empty, which is the one time it is
    /// worth a directory read per package.
    pub root: std::path::PathBuf,
    /// Installed dependencies, when the caller asked to query across them (`--across`, #268).
    ///
    /// Empty by default, and that is the boundary: a query that did not ask cannot see a
    /// foreign node, and one that did sees it labelled.
    pub across: Vec<Foreign>,
}

/// A dependency's corpus, as a query sees it.
///
/// **Its own everything.** Its own nodes, its own classes, its own `universal.yml`, and its
/// own execution — the query runs once per corpus rather than once over a merged node list.
/// That is not a performance choice: it is what makes it *structurally impossible* for a hop
/// to cross the boundary, because no execution ever holds two corpora's nodes at once. The
/// alternative — merge and rely on relative paths not resolving across directories — is true
/// today and is a property of the filesystem layout rather than of this code.
pub struct Foreign {
    pub package: String,
    pub nodes: Vec<crate::corpus::Node>,
    /// This dependency's own graph — see [`Graph::edges`]. Built from its own nodes and
    /// never from a merged list, which is the same boundary the type note draws.
    pub edges: crate::corpus::Edges,
    pub classes: Vec<crate::corpus::Class>,
    pub universal: crate::universal::Universal,
    pub corpus_dir: String,
}

impl Graph {
    pub fn load(root: &std::path::Path) -> Self {
        Self::from_corpus(crate::corpus::Corpus::open(root))
    }

    pub(crate) fn from_corpus(read: crate::corpus::Corpus) -> Self {
        let root_buf = read.root().to_path_buf();
        let root = root_buf.as_path();
        let corpus_dir = read.dir().to_path_buf();
        let universal = read.universal();
        let (nodes, classes, edges) = read.into_parts();
        let rel = crate::paths::slash(corpus_dir.strip_prefix(root).unwrap_or(&corpus_dir));
        Self {
            nodes,
            edges,
            classes,
            universal,
            corpus_dir: rel,
            root: root.to_path_buf(),
            across: Vec::new(),
        }
    }

    /// The same, plus every installed dependency's corpus.
    ///
    /// A dependency's `universal.yml` is read from its own bundle, not inherited from here:
    /// a corpus-wide property declaration is that corpus's, and applying this repository's to
    /// a dependency's nodes would accept property names it never declared.
    pub fn across(root: &std::path::Path) -> anyhow::Result<Self> {
        Ok(Self {
            across: Self::foreign(root)?,
            ..Self::load(root)
        })
    }

    /// The foreign half alone.
    ///
    /// Split out so a caller that already holds a local [`Graph`] pays only for what it does
    /// not have. `serve --mcp` is that caller: it loads the corpus once at startup and would
    /// otherwise re-read every local instance file to obtain a set of *dependencies*.
    ///
    /// A `tonpa.toml` or `tonpa.lock` that does not load is an error (#2003, #1995): read as no
    /// dependencies, a query across them would answer for this corpus alone under `scope: across`.
    pub fn foreign(root: &std::path::Path) -> anyhow::Result<Vec<Foreign>> {
        let overlay = crate::corpus::Overlay::default();
        Ok(crate::deps::resolved(root)?
            .into_iter()
            .map(|dep| {
                let dir = dep.corpus_dir;
                // The dependency's root is its corpus dir's parent — `.yidam/tonpa/<pkg>/`
                // for a fetched one, `<sibling>/.yidam/` for a path one. `rel_of` strips it,
                // so ids come out as `<class>/<name>.yml` on both sides of the boundary and
                // the package name is what distinguishes them.
                let owner = dir.parent().unwrap_or(&dir).to_path_buf();
                let nodes =
                    crate::corpus::load_nodes(&owner, &walk_corpus_instances(&dir), &overlay);
                Foreign {
                    edges: crate::corpus::Edges::build(&nodes),
                    nodes,
                    classes: crate::corpus::load_classes(&owner, &walk_ont_files(&dir), &overlay),
                    universal: crate::universal::Universal::parse(
                        &std::fs::read_to_string(dir.join("universal.yml")).unwrap_or_default(),
                    ),
                    corpus_dir: "corpus".to_string(),
                    package: dep.name,
                }
            })
            .collect())
    }
}

/// A step, echoed back as structure.
///
/// The report carries the *parsed* query as well as the string, so a programmatic consumer
/// can read back what it asked without re-parsing — which is the reason RFC-0018 does not
/// also offer a structured input form.
#[derive(Debug, serde::Serialize)]
pub struct StepView {
    pub class: String,
    pub anchor: Option<String>,
    pub predicates: Vec<String>,
    /// Classes this step may match after `*` narrowing.
    pub classes: Vec<String>,
    /// The hop that *leaves* this step, if there is one.
    pub hop: Option<HopView>,
}

#[derive(Debug, serde::Serialize)]
pub struct HopView {
    pub relationship: String,
    pub direction: &'static str,
}

#[derive(Debug, serde::Serialize)]
pub struct QueryReport {
    /// Which of this command's two report shapes this is — always `query`.
    ///
    /// `--between` emits a [`SeriesReport`], and both flatten into the same RFC-0016 envelope
    /// at the same `format_version`. Without a discriminator a consumer tells them apart by
    /// testing for a key that is *absent* — exactly the inference [`QueryReport::at`]'s own
    /// doc forbids, eight fields down.
    pub kind: &'static str,
    pub query: String,
    /// `local`, or `across` when the query ran over the dependency set too (#268).
    ///
    /// A client must never have to infer the scope of an answer, which is why this is a field
    /// and not something read off the presence of qualified ids: a corpus with no
    /// dependencies installed answers `across` with the same rows a `local` run gives, and
    /// the difference between "nothing foreign matched" and "nothing foreign was looked at"
    /// is the whole point.
    pub scope: &'static str,
    pub steps: Vec<StepView>,
    /// Present and null when the query ran, so a consumer testing the key does not have to
    /// distinguish "accepted" from "a binary too old to say".
    pub rejected: Option<check::Rejection>,
    /// What the similarity anchor did, or null when the query had none.
    pub anchor: Option<anchor::Anchor>,
    /// Why the answer is empty, when it is — and null when the query matched something.
    ///
    /// Present-and-null rather than absent, for the reason every other field on this report
    /// is: a client testing the key must not have to distinguish "the query found something"
    /// from "a binary too old to say why it did not". #283's whole finding is that an empty
    /// result is where an agent invents, so the one thing this key must never be is ambiguous.
    pub absence: Option<absence::Absence>,
    /// The commit this answer is about, or null for the working tree.
    ///
    /// Present-and-null rather than absent: an answer about a past commit and an answer about
    /// now are different claims, and a consumer must never have to infer which it holds from
    /// the absence of a key.
    pub at: Option<at::Revision>,
    pub diagnostics: Vec<check::Diagnostic>,
    /// Nodes satisfying the final step, capped by `--limit`.
    pub results: Vec<exec::Row>,
    /// How many satisfied it. Always the full count — see the note on `--limit` in
    /// [`exec::Cost`]'s docs: computing this requires the full candidate walk, so `--limit`
    /// bounds the projection and not the traversal.
    pub matched: usize,
    pub returned: usize,
    pub cost: exec::Cost,
    /// True when the corpus declares no classes at all, in which case class names were not
    /// checked — the carve-out `unknown_class` itself makes.
    pub unschematised: bool,
}

fn view(query: &lang::Query, checked: &check::Checked) -> Vec<StepView> {
    query
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| StepView {
            class: step.class.clone(),
            anchor: step.anchor.clone(),
            predicates: step.filter.iter().map(lang::Pred::spelled).collect(),
            classes: checked.narrowed.get(index).cloned().unwrap_or_default(),
            hop: query.hops.get(index).map(|h| HopView {
                relationship: h.relationship.clone(),
                direction: match h.direction {
                    lang::Dir::Out => "out",
                    lang::Dir::In => "in",
                },
            }),
        })
        .collect()
}

/// A report for a query that never ran.
///
/// **`at` is a parameter and not a hardcoded `None`.** A rejection about a past commit is
/// still about that commit: `yidam query 'gage~"x"' --at HEAD~1 --format json` emitted
/// `"code": "anchor-at-revision"` — a code only reachable when `--at` was supplied — beside
/// `"at": null`, which the field's own doc defines as *the working tree*. Only the typecheck
/// path patched it back in afterwards, so the parse, `unknown-field` and anchor rejections
/// all told a consumer the answer was about now.
pub(crate) fn rejected_report(
    query: &str,
    rejection: check::Rejection,
    at: Option<&at::Revision>,
) -> QueryReport {
    QueryReport {
        kind: "query",
        query: query.to_string(),
        scope: "local",
        steps: Vec::new(),
        rejected: Some(rejection),
        anchor: None,
        // A rejected query never ran, so there is no absence to diagnose. The two are
        // deliberately not merged: `rejected` says the query is wrong, `absence` says the
        // query is right and the corpus is quiet, and a surface that collapsed them would
        // tell an agent its typo was a true negative.
        absence: None,
        at: at.cloned(),
        diagnostics: Vec::new(),
        results: Vec::new(),
        matched: 0,
        returned: 0,
        cost: exec::Cost::default(),
        unschematised: false,
    }
}

/// Build the report, loading the corpus — and, only if the query anchors, the index.
///
/// The index is loaded behind the parse rather than beside it: decoding the vector table is
/// the most expensive thing this command can do, and the overwhelming majority of queries
/// never anchor. A parse that fails twice costs nothing worth measuring; a corpus that decodes
/// its embeddings on every `yidam query reach` does.
///
/// An error only when `tonpa.lock` does not load (#1995): the dependency set is read for an
/// empty answer's offer to look next door, and a lock that names nothing readable would make
/// that offer silently absent.
pub fn run(root: &std::path::Path, text: &str, opts: &Options) -> Result<QueryReport> {
    run_scoped(root, text, opts, false)
}

/// [`run`], over every installed dependency's corpus as well (`--across`, #268).
pub fn run_across(root: &std::path::Path, text: &str, opts: &Options) -> Result<QueryReport> {
    run_scoped(root, text, opts, true)
}

/// Two named entry points rather than a boolean at every call site: `run(root, q, o)` and
/// `run(root, q, o, true)` read the same at a glance and mean opposite things about whether a
/// foreign node can appear in the answer.
fn run_scoped(
    root: &std::path::Path,
    text: &str,
    opts: &Options,
    across: bool,
) -> Result<QueryReport> {
    let graph = match across {
        true => Graph::across(root)?,
        false => Graph::load(root),
    };
    run_graph(&graph, text, opts)
}

pub(crate) fn run_graph(graph: &Graph, text: &str, opts: &Options) -> Result<QueryReport> {
    let root = &graph.root;
    let anchored = lang::parse(text).is_ok_and(|q| q.steps.iter().any(|s| s.anchor.is_some()));
    if !anchored {
        return Ok(run_on(&Context::now(graph, None)?, text, opts));
    }
    Ok(match load_index(root) {
        Ok(retrieval) => run_on(&Context::now(graph, Some(&retrieval))?, text, opts),
        // Not a degraded anchor: a degraded one loaded fine and will answer badly. This is an
        // index that could not be read at all, and answering the class scan instead would be
        // answering a different question under the query the caller typed.
        Err(e) => rejected_report(
            text,
            check::Rejection {
                step: None,
                code: check::code::ANCHOR_UNRESOLVABLE,
                message: format!(
                    "the similarity anchor needs the index, and it did not load: {e:#}"
                ),
            },
            // The present tense: `run_scoped` is the working-tree path.
            None,
        ),
    })
}

/// Build the report against the corpus as it stood at one commit.
///
/// HEAD's corpus is reconstructed too, and only to answer one question: would this query be
/// judged differently today? #262 asks for that in a line — *"where the two disagree, say so
/// rather than silently using either"* — and the cost of saying so is one more tree read,
/// which is the cheapest half of this command.
///
/// # HEAD is a commit here, not the working tree
///
/// This called `Graph::load`, which walks `.yidam/corpus` on disk. So the note that says *"…
/// would be rejected against HEAD's"* was comparing against whatever is checked out, and an
/// **untracked** `.yidam/corpus/<class>.ont.yml` made it disappear — or, symmetrically, appear
/// — with nothing else in the output changing. It also meant the historical path read the
/// working tree, against this module's one stated property. `Graph::at(.., "HEAD")` is the
/// same reconstruction the answer itself comes from, and it costs a `cat-file` the [`at::Blobs`]
/// cache mostly already holds.
pub fn run_at(
    root: &std::path::Path,
    rev: &str,
    text: &str,
    opts: &Options,
) -> Result<QueryReport> {
    let revision = at::resolve(root, rev)?;
    // Shared across both reconstructions: HEAD and a nearby commit differ by the objects that
    // changed between them, and the rest is one read either way.
    let mut blobs = at::Blobs::default();
    let graph = Graph::at_with(root, &revision.commit, &mut blobs)?;
    let head = Graph::at_with(root, "HEAD", &mut blobs)?;
    let head_schema = head_schema(&head);
    let ctx = Context {
        graph: &graph,
        // No index. A similarity anchor at a past commit is refused inside `run_on`, with the
        // reason — not by handing it an absent index and letting it report `no_index`, which
        // would be true of nothing and would send a reader off to run `index build`.
        retrieval: None,
        history: Some(History {
            revision: &revision,
            head: &head_schema,
        }),
        // A dependency set has no history, so a past commit's empty answer offers none.
        installed: Vec::new(),
    };
    Ok(run_on(&ctx, text, opts))
}

/// What the check reads about a corpus, gathered once.
fn head_schema(graph: &Graph) -> check::Schema<'_> {
    check::Schema {
        classes: &graph.classes,
        universal: &graph.universal,
        authored: exec::authored(&graph.nodes),
    }
}

/// One commit's answer, in a series.
#[derive(Debug, serde::Serialize)]
pub struct SeriesRow {
    pub commit: String,
    pub date: String,
    /// Null when the query typechecked at this commit.
    pub rejected: Option<check::Rejection>,
    pub diagnostics: Vec<check::Diagnostic>,
    pub results: Vec<exec::Row>,
    pub matched: usize,
    pub returned: usize,
    pub cost: exec::Cost,
    /// True when the corpus declared no classes at this commit, so class names were not
    /// checked — the same carve-out [`QueryReport::unschematised`] reports, which a row
    /// without it renders as an ordinary answer.
    pub unschematised: bool,
    /// Whether this row's answer differs from the previous row's.
    ///
    /// Computed from the **full matched set**, not from its size. The text renderer compared
    /// the rendered string `"{n} result(s)"`, so a commit that deleted one node and added
    /// another — the one commit in the range where the answer actually moved — printed
    /// `2 result(s)` twice and carried no marker. Carried as a field rather than derived at
    /// render time so a JSON consumer reads the same series a human does.
    pub changed: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct SeriesReport {
    /// Which of this command's two report shapes this is — always `series`. See
    /// [`QueryReport::kind`].
    pub kind: &'static str,
    pub query: String,
    pub scope: &'static str,
    /// The range as written.
    pub range: String,
    /// Why no series was produced, and null when one was.
    ///
    /// Present-and-null, like every other report field here. A rejection that depends only on
    /// the query text is wrong at *every* commit in the range, so it belongs to the series and
    /// not to a row — and `--between` used to return `Ok(())` unconditionally, which made
    /// `yidam query 'this is (( not valid' --between HEAD..HEAD` print `0 commit(s) touching
    /// the corpus` at exit 0: a syntax error rendered as an empty range.
    pub rejected: Option<check::Rejection>,
    /// One row per commit in the range that touched the corpus, oldest first.
    ///
    /// Filtered by path exactly as `replay`'s own walk is: a row per commit in a range would
    /// be mostly commits where nothing about the corpus moved, and the reader is looking for
    /// the one where the answer did.
    pub series: Vec<SeriesRow>,
}

/// The answer at every commit in a range that touched the corpus.
///
/// A separate report type rather than a `series` field on [`QueryReport`], because a series
/// has no single `matched` and no single `cost` — and a report carrying both shapes would
/// have to leave one half meaningless, which a consumer reads as zero.
pub fn run_between(
    root: &std::path::Path,
    range: &str,
    text: &str,
    opts: &Options,
) -> Result<SeriesReport> {
    let commits = at::commits_in(root, range)?;
    let series_report = |rejected, series| SeriesReport {
        kind: "series",
        query: text.to_string(),
        scope: "local",
        range: range.to_string(),
        rejected,
        series,
    };
    // Once, before a single tree is reconstructed. A rejection that depends only on the query
    // text is wrong at every commit in the range, and this reconstructed all of them first and
    // then emitted the identical refusal per row — N `ls-tree` and N `cat-file` subprocesses
    // to say one thing N times, at exit 0 because a series does not gate.
    let parsed = match precheck(text, opts, true) {
        Ok(parsed) => parsed,
        Err(rejection) => return Ok(series_report(Some(rejection), Vec::new())),
    };
    // Once, not once per commit: it is the same tree for every row, and rebuilding it — the
    // typecheck *and* `exec::authored`'s walk of every node's links — would make the
    // divergence note the most expensive thing in the command.
    //
    // Reconstructed rather than walked, for the reason `run_at` gives: the working tree is
    // not HEAD, and this path may not read it.
    let mut blobs = at::Blobs::default();
    let head = Graph::at_with(root, "HEAD", &mut blobs)?;
    let head_schema = head_schema(&head);
    let mut series = Vec::new();
    // The previous row's answer, as the pair that identifies one: why it was refused, if it
    // was, and every node that matched if it was not.
    let mut previous: Option<(Option<check::Code>, Vec<String>)> = None;
    for revision in commits {
        let graph = Graph::at_with(root, &revision.commit, &mut blobs)?;
        let ctx = Context {
            graph: &graph,
            retrieval: None,
            history: Some(History {
                revision: &revision,
                head: &head_schema,
            }),
            installed: Vec::new(),
        };
        let (report, answer) = run_checked(&ctx, text, &parsed, opts);
        let key = (report.rejected.as_ref().map(|r| r.code), answer);
        let changed = previous.as_ref().is_some_and(|p| *p != key);
        previous = Some(key);
        series.push(SeriesRow {
            commit: revision.commit,
            date: revision.date,
            rejected: report.rejected,
            diagnostics: report.diagnostics,
            results: report.results,
            matched: report.matched,
            returned: report.returned,
            cost: report.cost,
            unschematised: report.unschematised,
            changed,
        });
    }
    Ok(series_report(None, series))
}

pub(crate) fn load_index(root: &std::path::Path) -> Result<Retrieval> {
    let model = crate::model::load_domain_model(root)?;
    let config = crate::config::Config::at(root);
    Ok(crate::retrieval::load(root, &config, &model, &crate::env::Env::process())?.0)
}

/// The historical half of a query's context: the commit it is about, and HEAD's schema.
///
/// **One field, not two `Option`s.** `at` and `head` were separate and were set together at
/// every call site, with nothing making them: a `Context` carrying `at` and no `head`
/// typechecks, answers about a past commit, and silently produces no divergence note — the
/// `_ => Vec::new()` arm that read "the ontology has not moved" and "nobody compared" as the
/// same observation. Pairing them in one value is what removes that arm.
///
/// HEAD is a [`check::Schema`] rather than a [`Graph`] because a series built one per row out
/// of a tree that does not change across the range — [`exec::authored`] walks every node's
/// links — and it is the same schema at every commit in it.
#[derive(Clone, Copy)]
pub struct History<'a> {
    pub revision: &'a at::Revision,
    pub head: &'a check::Schema<'a>,
}

/// What a query runs against.
///
/// A struct rather than positional arguments, because the historical half exists only for
/// `--at` and `--between` and passing `None` at every present-tense call site is how the
/// meaning of the others gets lost.
pub struct Context<'a> {
    pub graph: &'a Graph,
    /// `None` when the caller knows the query does not anchor. An anchored query arriving with
    /// `None` is rejected rather than silently run unanchored — dropping an anchor would
    /// return the whole class and look exactly like a query that worked.
    pub retrieval: Option<&'a Retrieval>,
    /// The commit `graph` was reconstructed at and the schema to compare it against, or
    /// `None` for the working tree.
    ///
    /// Carried so the report can say where the same query would be judged differently today.
    /// The historical ontology decides — it is the schema that commit's data obeys — and this
    /// is what keeps "decides" from meaning "silently picks".
    pub history: Option<History<'a>>,
    /// The dependencies an empty answer may offer to look in, read with the corpus: empty
    /// for a past commit and for a query that already spanned them.
    pub installed: Vec<crate::deps::ResolvedDependency>,
}

impl<'a> Context<'a> {
    /// The working tree, and the dependency set as `tonpa.toml` and `tonpa.lock` name it now.
    ///
    /// An error when either file does not load (#2003, #1995), rather than a context with no
    /// dependencies: an empty answer would then omit the offer to look next door.
    pub fn now(graph: &'a Graph, retrieval: Option<&'a Retrieval>) -> Result<Self> {
        let installed = match graph.across.is_empty() {
            true => crate::deps::resolved(&graph.root)?,
            false => Vec::new(),
        };
        Ok(Self::served(graph, retrieval, installed))
    }

    /// The working tree, with a dependency set the caller already read: `serve`'s, from its
    /// startup snapshot, so a tool call never reads `tonpa.lock`.
    pub fn served(
        graph: &'a Graph,
        retrieval: Option<&'a Retrieval>,
        installed: Vec<crate::deps::ResolvedDependency>,
    ) -> Self {
        Context {
            graph,
            retrieval,
            history: None,
            installed,
        }
    }

    /// The commit this answer is about, or `None` for the working tree.
    pub fn at(&self) -> Option<&'a at::Revision> {
        self.history.map(|h| h.revision)
    }
}

/// Build the report against an already-loaded corpus.
pub fn run_on(ctx: &Context, text: &str, opts: &Options) -> QueryReport {
    let parsed = match precheck(text, opts, ctx.at().is_some()) {
        Ok(parsed) => parsed,
        Err(rejection) => return rejected_report(text, rejection, ctx.at()),
    };
    run_checked(ctx, text, &parsed, opts).0
}

/// Every rejection that depends on the query text and the projection alone — on no corpus,
/// and on no commit.
///
/// Separated so `--between` can refuse **once** rather than per row, and so it can refuse at
/// exit 1: these are wrong at every commit in a range, unlike `unknown-class`, which is the
/// ordinary answer for a class the corpus grew into and is what makes a series tolerate a
/// rejected row at all.
fn precheck(
    text: &str,
    opts: &Options,
    at_revision: bool,
) -> Result<lang::Query, check::Rejection> {
    let parsed = lang::parse(text).map_err(|e| check::Rejection {
        step: e.token,
        code: check::code::PARSE,
        message: e.message,
    })?;

    // **An anchor is an entry, and only the first step is entered.** The grammar allows one
    // anywhere; a later step is *arrived at* by a hop, and ranking a set that a typed edge
    // already produced is a similarity filter — a different operation, with a different cost
    // model and a different meaning for `matched`. RFC-0018 specifies the entry form and only
    // that, so the other form is refused with the reason rather than quietly reinterpreted.
    if let Some(step) = parsed
        .steps
        .iter()
        .skip(1)
        .position(|s| s.anchor.is_some())
        .map(|i| i + 1)
    {
        return Err(check::Rejection {
            step: Some(step),
            code: check::code::ANCHOR_NOT_ENTRY,
            message: "an anchor enters the graph, and only the first step is entered — this \
                      step is reached by a hop. Anchor the first step instead, or filter this \
                      one with a predicate."
                .to_string(),
        });
    }

    // **An anchor cannot be evaluated as of a past commit.** The index is built from one
    // commit's text — `index/meta.json` records which — and anchoring at another would enter
    // the graph through today's embeddings and then walk that commit's edges. Degrading to
    // keyword search over the historical text is well-defined and is *a different retrieval
    // than the same query gets at HEAD*, which would make a series where the answer changed
    // because the arm changed. Refused with the reason rather than silently either.
    if at_revision && parsed.steps.iter().any(|s| s.anchor.is_some()) {
        return Err(check::Rejection {
            step: Some(0),
            code: check::code::ANCHOR_AT_REVISION,
            message: "the vector index is built from one commit's text, so a similarity \
                      anchor cannot be resolved as of another. Enter at the class and filter \
                      with a predicate, or drop the revision."
                .to_string(),
        });
    }

    if let Some(bad) = opts
        .select
        .iter()
        .find(|f| !KNOWN_FIELDS.contains(&f.as_str()) && !f.starts_with("properties."))
    {
        return Err(check::Rejection {
            step: None,
            code: check::code::UNKNOWN_FIELD,
            message: format!(
                "`{bad}` is not a projectable field — {} or `properties.<name>`",
                KNOWN_FIELDS.join(", ")
            ),
        });
    }

    Ok(parsed)
}

/// The query as one dependency spells it: each step's class under the slug that dependency
/// files it by (#3097).
///
/// A class is found by its slug, its label or a name it declares, through
/// [`crate::corpus::class_meant`]: the reading the `elsewhere` hint makes before it offers a
/// spanning run. A class found by another name is said in `diagnostics`, once, because whose
/// word matched is the reader's to judge: a shared alias is less agreement than a shared slug.
/// A row then shows the class its own corpus files it under, as it always has.
///
/// `Err` is the exclusion for a name two classes share. Neither is chosen. A name no class goes
/// by is left as written, and the check refuses it in its own words.
fn in_the_words_of(
    foreign: &Foreign,
    parsed: &lang::Query,
    diagnostics: &mut Vec<check::Diagnostic>,
) -> Result<lang::Query, check::Diagnostic> {
    use crate::corpus::{class_meant, Meant, NamedBy};
    let mut asked = parsed.clone();
    let mut said: Vec<(usize, String, String, NamedBy)> = Vec::new();
    for (index, step) in asked.steps.iter_mut().enumerate() {
        if step.class == "*" {
            continue;
        }
        match class_meant(&foreign.classes, &step.class) {
            Meant::Nothing | Meant::One(_, NamedBy::Slug) => {}
            Meant::One(slug, by) => {
                let word = std::mem::replace(&mut step.class, slug.clone());
                if !said.iter().any(|(_, w, ..)| *w == word) {
                    said.push((index, word, slug, by));
                }
            }
            Meant::Several(slugs, by) => {
                return Err(excluded(
                    foreign,
                    index,
                    &format!(
                        "`{}` is {} of {} of its classes, `{}`, and none is chosen",
                        step.class,
                        by.noun(),
                        slugs.len(),
                        slugs.join("`, `")
                    ),
                ));
            }
        }
    }
    diagnostics.extend(
        said.into_iter()
            .map(|(step, word, slug, by)| check::Diagnostic {
                level: check::level::INFO,
                step,
                code: check::diagnostic_code::CLASS_RESOLVED,
                message: format!(
                    "`{}` calls `{word}` `{slug}`, matched by {}, and was asked for `{slug}`",
                    foreign.package,
                    by.phrase()
                ),
            }),
    );
    Ok(asked)
}

/// The diagnostic that names a dependency a spanning query left out.
fn excluded(foreign: &Foreign, step: usize, why: &str) -> check::Diagnostic {
    check::Diagnostic {
        level: check::level::INFO,
        step,
        code: check::diagnostic_code::CORPUS_EXCLUDED,
        message: format!("`{}` was not queried: {why}", foreign.package),
    }
}

/// The report for a query that has already passed [`precheck`], and every node that matched.
///
/// The second half of the pair is the **full** match list, not the prefix `--limit` projects:
/// it is what makes a series row's `changed` a statement about the answer rather than about
/// its size. `run_on` drops it.
fn run_checked(
    ctx: &Context,
    text: &str,
    parsed: &lang::Query,
    opts: &Options,
) -> (QueryReport, Vec<String>) {
    let graph = ctx.graph;
    let retrieval = ctx.retrieval;

    let schema = check::Schema {
        classes: &graph.classes,
        universal: &graph.universal,
        authored: exec::authored(&graph.nodes),
    };

    let verdict = check::check(parsed, &schema);

    // Both ontologies are in hand exactly when the query is about a past commit, so this is
    // where the two verdicts get compared. Computed before the historical one is unwrapped:
    // a rejection deserves the note as much as an answer does, and more, because a reader
    // looking at a refusal wants to know whether it is the query or the year that is wrong.
    let moved: Vec<check::Diagnostic> = match ctx.history {
        Some(History { revision, head }) => {
            at::divergence(&verdict, &check::check(parsed, head), revision)
        }
        None => Vec::new(),
    };

    let mut checked = match verdict {
        Ok(checked) => checked,
        Err(rejection) => {
            let mut report = rejected_report(text, rejection, ctx.at());
            report.diagnostics = moved;
            return (report, Vec::new());
        }
    };

    // Taken by value here and the rest of `checked` kept: `view` still needs `narrowed`, and
    // the foreign corpora append to this list.
    let mut diagnostics = std::mem::take(&mut checked.diagnostics);

    // Every dependency is checked before the anchor is resolved, because the anchor enters
    // each one through the classes *its own* check narrowed the step to (#2348).
    let mut queried: Vec<(&Foreign, lang::Query, check::Checked)> =
        Vec::with_capacity(graph.across.len());
    for foreign in &graph.across {
        let asked = match in_the_words_of(foreign, parsed, &mut diagnostics) {
            Ok(asked) => asked,
            Err(excluded) => {
                diagnostics.push(excluded);
                continue;
            }
        };
        let schema = check::Schema {
            classes: &foreign.classes,
            universal: &foreign.universal,
            authored: exec::authored(&foreign.nodes),
        };
        // Checked against **its own** ontology, and a corpus that cannot answer the query is
        // excluded with the reason rather than failing the run. A shared class name is not
        // agreement — `concept` here and `concept` there are two names — so a dependency that
        // declares neither is not a defect in the query, and a dependency that declares one
        // and licenses the hop differently is answering a question about itself.
        match check::check(&asked, &schema) {
            Ok(checked) => queried.push((foreign, asked, checked)),
            Err(rejection) => diagnostics.push(excluded(
                foreign,
                rejection.step.unwrap_or(0),
                &format!("{} ({})", rejection.message, rejection.code),
            )),
        }
    }

    // Resolved after the typecheck, never before. Retrieval is the expensive half and a
    // rejected query must not pay for it — and the narrowed class set the anchor filters on
    // is something only the check knows.
    let resolved = match parsed.steps[0].anchor.as_deref() {
        None => None,
        Some(text_anchor) => {
            let Some(retrieval) = retrieval else {
                return (
                    rejected_report(
                        text,
                        check::Rejection {
                            step: Some(0),
                            code: check::code::ANCHOR_UNAVAILABLE,
                            message: "this caller supplied no index, so a similarity anchor \
                                      cannot be resolved"
                                .to_string(),
                        },
                        ctx.at(),
                    ),
                    Vec::new(),
                );
            };
            // One corpus per execution, entered through its own rows: this repository's
            // first, then each dependency that passed its own check, in the order it runs.
            let empty = Vec::new();
            let corpora: Vec<anchor::Corpus> = std::iter::once(anchor::Corpus {
                origin: None,
                nodes: &graph.nodes,
                corpus_dir: &graph.corpus_dir,
                classes: checked.narrowed.first().unwrap_or(&empty),
            })
            .chain(queried.iter().map(|(foreign, _, checked)| anchor::Corpus {
                origin: Some(foreign.package.as_str()),
                nodes: &foreign.nodes,
                corpus_dir: &foreign.corpus_dir,
                classes: checked.narrowed.first().unwrap_or(&empty),
            }))
            .collect();
            // **What is still refused, and why it is not degraded instead.** An index that
            // holds no row for a dependency the step could enter — a remote one, or a local one
            // built before the dependency was installed or with `merge_imported_index` off —
            // could enter that dependency by keyword only, beside this corpus entered by
            // meaning, under one `degraded` flag that would then be false of half the entries.
            // The message names which of the two it is and what would make it answerable.
            if let Some(message) = anchor::unspannable(retrieval, &corpora) {
                return (
                    rejected_report(
                        text,
                        check::Rejection {
                            step: Some(0),
                            code: check::code::ANCHOR_ACROSS,
                            message,
                        },
                        ctx.at(),
                    ),
                    Vec::new(),
                );
            }
            match anchor::resolve(retrieval, 0, text_anchor, opts.anchor_k, &corpora) {
                Ok(resolved) => Some(resolved),
                Err(message) => {
                    return (
                        rejected_report(
                            text,
                            check::Rejection {
                                step: Some(0),
                                code: check::code::ANCHOR_UNRESOLVABLE,
                                message,
                            },
                            ctx.at(),
                        ),
                        Vec::new(),
                    )
                }
            }
        }
    };

    let outcome = exec::execute(
        parsed,
        &checked,
        &graph.nodes,
        &graph.edges,
        &graph.corpus_dir,
        resolved.as_ref().map(|r| &r.corpora[0]),
    );
    let mut matched = outcome.matched.len();
    let shown: Vec<String> = outcome.matched.iter().take(opts.limit).cloned().collect();
    let (mut results, mut chars) =
        exec::project(&shown, &graph.nodes, &graph.corpus_dir, &opts.select);
    for row in &mut results {
        // Present and null for this repository's own nodes rather than absent — the
        // convention `retrieve` already follows. A consumer testing the key must not have to
        // distinguish "local" from "a binary too old to say", and #268's requirement is that
        // a result be attributed *at every point of presentation*, which includes the one
        // where everything happens to be local.
        row.insert("origin".into(), serde_json::Value::Null);
    }
    let mut cost = outcome.cost.clone();

    for (index, (foreign, asked, checked)) in queried.iter().enumerate() {
        let outcome = exec::execute(
            asked,
            checked,
            &foreign.nodes,
            &foreign.edges,
            &foreign.corpus_dir,
            // This corpus's own entries, resolved through its own rows; the local corpus is
            // the first set, so a dependency's is one past its place in the run.
            resolved.as_ref().map(|r| &r.corpora[index + 1]),
        );
        matched += outcome.matched.len();
        let shown: Vec<String> = outcome
            .matched
            .into_iter()
            .take(opts.limit.saturating_sub(results.len()))
            .collect();
        let (rows, foreign_chars) =
            exec::project(&shown, &foreign.nodes, &foreign.corpus_dir, &opts.select);
        chars += foreign_chars;
        cost.edges_walked += outcome.cost.edges_walked;
        cost.nodes_read += outcome.cost.nodes_read;
        cost.corpus_nodes += outcome.cost.corpus_nodes;
        for mut row in rows {
            // Qualified at the point the row is built, not at render time. A consumer reading
            // `node` must get an id it can hand back to `get_node`, and an unqualified one
            // from a dependency names a local node that may not exist — or, worse, one that
            // does and is a different thing.
            if let Some(node) = row.get("node").and_then(|v| v.as_str()) {
                let qualified = format!("{}::{node}", foreign.package);
                row.insert("node".into(), serde_json::Value::String(qualified));
            }
            row.insert(
                "origin".into(),
                serde_json::Value::String(foreign.package.clone()),
            );
            results.push(row);
        }
    }

    // Diagnosed only on an empty answer, and only after the dependency loop has had its say:
    // a `--across` run that found a foreign row matched, and the local corpus being quiet is
    // then a fact about the boundary rather than about the answer.
    //
    // The look next door is a directory read per installed package. It is the reason this is
    // behind the emptiness test rather than computed alongside `matched` — an answer with rows
    // has no question to ask, and that is the overwhelming majority of them.
    let absence = match matched {
        0 => Some(absence::diagnose(
            ctx,
            parsed,
            &checked,
            &schema.authored,
            &outcome,
            resolved.as_ref().map(|r| &r.anchor),
        )),
        _ => None,
    };

    // Moved out rather than cloned: nothing below reads `outcome` again, and this is the list
    // a series compares one row against the next.
    let answer = outcome.matched;

    let report = QueryReport {
        kind: "query",
        query: text.to_string(),
        // Not inferred from whether any foreign row came back. A repository with no
        // dependencies installed answers `across` with exactly the rows a `local` run gives,
        // and "nothing foreign matched" must stay distinguishable from "nothing foreign was
        // looked at".
        scope: match graph.across.is_empty() {
            true => "local",
            false => "across",
        },
        steps: view(parsed, &checked),
        rejected: None,
        anchor: resolved.map(|r| r.anchor),
        absence,
        at: ctx.at().cloned(),
        diagnostics: diagnostics.into_iter().chain(moved).collect(),
        returned: results.len(),
        results,
        matched,
        cost: exec::Cost {
            chars,
            tokens: chars / 4,
            ..cost
        },
        unschematised: checked.unschematised,
    };
    (report, answer)
}

/// A commit, short enough to read and long enough to paste.
pub(crate) fn short(commit: &str) -> &str {
    &commit[..commit.len().min(8)]
}

/// The series, one line per commit, with the answer's *size* rather than its contents.
///
/// A series exists to show where an answer changed, and printing every row's nodes buries
/// that under the rows where nothing moved. The nodes are one line further in — under
/// `--format json`, or under `--at` on the commit the reader has now identified.
pub fn render_series(report: &SeriesReport) -> String {
    // A rejection about the query text is about every row there would have been, so it is
    // printed instead of the series and not inside it.
    if let Some(rejection) = &report.rejected {
        return render_rejection(rejection, None, &[]);
    }
    let mut out = format!("{} commit(s) touching the corpus\n", report.series.len());
    for row in &report.series {
        let answer = match &row.rejected {
            Some(rejection) => format!("rejected ({})", rejection.code),
            None => format!("{} result(s)", row.matched),
        };
        // The marker is the point of the report. Two hundred rows of "3 result(s)" and one
        // "4 result(s)" is a series a reader scans; the same rows with the changed one
        // unmarked is a series a reader gives up on.
        let _ = writeln!(
            out,
            "  {} {}  {}{}",
            short(&row.commit),
            row.date,
            answer,
            match row.changed {
                true => "  ← changed",
                false => "",
            }
        );
        // **Rendered, not computed and dropped.** Without these a series over a class the
        // corpus grew into prints a column of `rejected (unknown-class)` with nothing saying
        // the name is a perfectly good class today — the exact misreading the rejection-path
        // diagnostic loop was added one function earlier to prevent.
        for d in &row.diagnostics {
            let _ = writeln!(out, "    [{}] step {}: {}", d.level, d.step + 1, d.message);
        }
        // Only when nothing has already said it: an `ontology-moved` note on an unschematised
        // row is this sentence with the comparison attached, and printing both is one line of
        // noise on every commit before the corpus had a schema.
        if row.unschematised && !row.diagnostics.iter().any(|d| d.code == "ontology-moved") {
            out.push_str(
                "    [info] this corpus declared no classes at this commit, so class names \
                 were not checked\n",
            );
        }
    }
    if report.series.is_empty() {
        out.push_str("  no commit in this range touched .yidam/corpus\n");
    }
    out.trim_end().to_string()
}

/// A refusal, with the commit it is about and whatever the comparison had to say.
///
/// Shared by both report shapes, and the reason it takes `at`: in text mode
/// `diff <(yidam query bogus) <(yidam query bogus --at v0.1.0)` was byte-identical, because
/// this branch never printed `report.at` even when it was set. So whenever both ontologies
/// reject — which is every genuine typo — a reader who asked about a tag was told the name
/// "is not a class this corpus declares" and concluded they had mistyped against today's.
fn render_rejection(
    rejection: &check::Rejection,
    at: Option<&at::Revision>,
    diagnostics: &[check::Diagnostic],
) -> String {
    let mut out = format!(
        "rejected ({}){}{}: {}",
        rejection.code,
        match rejection.step {
            Some(step) => format!(" at step {}", step + 1),
            None => String::new(),
        },
        match at {
            Some(rev) => format!(" as of {} ({})", short(&rev.commit), rev.date),
            None => String::new(),
        },
        rejection.message
    );
    // A rejection carries diagnostics in exactly one case, and it is the case they matter
    // most in: a query refused at a past commit that would be accepted today. Returning
    // early here printed the refusal and swallowed the reason it is not the user's typo.
    for d in diagnostics {
        let _ = write!(out, "\n  [{}] step {}: {}", d.level, d.step + 1, d.message);
    }
    out
}

pub fn render(report: &QueryReport) -> String {
    if let Some(rejection) = &report.rejected {
        return render_rejection(rejection, report.at.as_ref(), &report.diagnostics);
    }
    let mut out = format!(
        "{} result(s){}{}\n",
        report.matched,
        match report.matched > report.returned {
            true => format!(" — showing {}", report.returned),
            false => String::new(),
        },
        // Which commit this is about, on the first line. An answer about a past commit that
        // reads like an answer about now is the failure mode of the whole flag.
        match &report.at {
            Some(rev) => format!(" at {} ({})", short(&rev.commit), rev.date),
            None => String::new(),
        }
    );
    for row in &report.results {
        let field = |name: &str| {
            row.get(name)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let (node, label) = (field("node"), field("label"));
        let _ = writeln!(
            out,
            "  {}{}{}",
            // #268's requirement is that a foreign result be distinguishable *at every point
            // of presentation*. The qualified id carries the attribution and sits at the end
            // of the line, where a reader scanning a list does not look; this puts it where
            // they do. An agent about to write a claim must not have to parse an id to notice
            // that the answer came from a corpus this repository merely cites.
            match field("origin").as_str() {
                "" => String::new(),
                pkg => format!("[{pkg}] "),
            },
            match label.is_empty() {
                true => node.clone(),
                false => format!("{label}  ({node})"),
            },
            // Anything the caller selected beyond the default is worth showing, or
            // `--select` would silently do nothing in text mode.
            row.iter()
                .filter(|(k, _)| !["node", "class", "label", "origin"].contains(&k.as_str()))
                .map(|(k, v)| match v {
                    serde_json::Value::String(s) => format!("  {k}={s}"),
                    serde_json::Value::Null => format!("  {k}=—"),
                    // A quotation's entries, or a list's records: compact JSON, which stays
                    // on the row's one line whatever the text quoted holds.
                    entries => format!("  {k}={entries}"),
                })
                .collect::<String>()
        );
    }
    if let Some(a) = &report.anchor {
        // Which nodes it entered on, always — an answer that surprises is usually an anchor
        // that landed somewhere else, and that is one line away rather than a `--format json`
        // away.
        let _ = writeln!(
            out,
            "  anchored on {} — {}",
            match a.entries.is_empty() {
                true => "nothing".to_string(),
                false => a
                    .entries
                    .iter()
                    .map(|e| format!("{} ({:.2})", e.node, e.score))
                    .collect::<Vec<_>>()
                    .join(", "),
            },
            match (a.degraded_reason, a.repair) {
                (Some(reason), Some(repair)) =>
                    format!("keyword search, not similarity ({reason}); {repair}"),
                _ => "semantic search".to_string(),
            }
        );
    }
    // Before the diagnostics rather than after: this is the answer to the question a reader
    // of an empty result is actually holding, and burying it under a list of notes about
    // steps that ran fine is how it gets skimmed past.
    if let Some(a) = &report.absence {
        let _ = writeln!(
            out,
            "  [absent] step {}: {} ({})",
            a.step + 1,
            a.message,
            a.code
        );
    }
    for d in &report.diagnostics {
        let _ = writeln!(out, "  [{}] step {}: {}", d.level, d.step + 1, d.message);
    }
    if report.unschematised {
        out.push_str("  [info] this corpus declares no classes, so class names were not checked\n");
    }
    let c = &report.cost;
    let _ = writeln!(
        out,
        "{} step(s), {} edge(s) walked, {} of {} node(s) read, ~{} token(s){}",
        c.steps,
        c.edges_walked,
        c.nodes_read,
        c.corpus_nodes,
        c.tokens,
        // Said on every `--across` run, including the one where nothing foreign matched.
        // Otherwise a spanning query over a corpus with no dependencies installed is
        // indistinguishable from a local one, which is the difference the flag is for.
        match report.scope {
            "across" => " — across the dependency set",
            _ => "",
        }
    );
    out.trim_end().to_string()
}

/// Which corpus a query runs against — the working tree, or one of the three flags, as one
/// value.
///
/// `at`, `between` and `across` were three parameters of which at most one may be set, under
/// an `#[allow(clippy::too_many_arguments)]` that was suppressing the lint which had noticed
/// exactly that. Clap refuses the combinations at the boundary; nothing below clap did, and
/// `query(.., Some(rev), Some(range), ..)` silently answered about the range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// The working tree.
    Now,
    /// The working tree and every installed dependency's corpus (`--across`, #268).
    Across,
    /// One commit (`--at`, #262).
    At(String),
    /// Every commit in a range that touched the corpus (`--between`, #262).
    Between(String),
    /// A pinned path dependency at its locked commit (`--dependency`, RFC-0063 §2). Becomes
    /// [`Scope::At`] in the sibling before anything is read, so there is no second reader.
    Dependency(String),
}

/// The corpus at a revision could not be reconstructed.
///
/// One code for both flags, because the failures are one fact: the argument does not name a
/// commit or a range in this repository, or git could not return an object the corpus tree at
/// it names. Either way there is no corpus to answer about.
fn history_unreadable(e: anyhow::Error) -> check::Rejection {
    check::Rejection {
        step: None,
        code: check::code::HISTORY_UNREADABLE,
        message: format!("{e:#}"),
    }
}

/// Execute a query against the resolved graph.
pub fn query(
    root: Option<&std::path::Path>,
    text: &str,
    select: Option<String>,
    limit: usize,
    anchor_k: usize,
    scope: Scope,
    format: crate::report::Format,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let opts = Options {
        select: select
            .unwrap_or_else(|| DEFAULT_SELECT.to_string())
            .split(',')
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty())
            .collect(),
        limit,
        anchor_k: anchor_k.max(1),
    };

    answer(&root, text, &opts, scope, format)
}

/// [`query`] once its options are read, so a scope that names another repository can answer
/// there.
fn answer(
    root: &std::path::Path,
    text: &str,
    opts: &Options,
    scope: Scope,
    format: crate::report::Format,
) -> Result<()> {
    let report = match scope {
        // Refused before any report: a name that is not a readable pin is a wrong argument,
        // and there is no corpus yet to say anything about.
        Scope::Dependency(name) => {
            let (sibling, rev) = crate::deps::pinned_dependency(root, &name)?;
            return answer(&sibling, text, opts, Scope::At(rev), format);
        }
        Scope::Between(range) => return series(root, &range, text, opts, format),
        // **Emitted, not propagated.** `run_at` fails on a revision that is not one, and
        // propagating that printed `Error: …` on stderr with an empty stdout at exit 1 —
        // indistinguishable, to a `--format json` consumer, from a crash or a truncated pipe.
        // This module's docstring states the rule in as many words: a rejection emits its
        // report and *then* fails, or every rejection it specifies is invisible.
        Scope::At(rev) => run_at(root, &rev, text, opts)
            .unwrap_or_else(|e| rejected_report(text, history_unreadable(e), None)),
        // Propagated: a `tonpa.lock` that does not load is not a rejection of the query.
        Scope::Across => run_across(root, text, opts)?,
        Scope::Now => run(root, text, opts)?,
    };
    let rejected = report.rejected.is_some();
    crate::report::gate(root, format, report, !rejected, |r| {
        println!("{}", render(r))
    })
}

/// `--between`: the series, or the one refusal that applies to every row of it.
fn series(
    root: &std::path::Path,
    range: &str,
    text: &str,
    opts: &Options,
    format: crate::report::Format,
) -> Result<()> {
    let report = run_between(root, range, text, opts).unwrap_or_else(|e| SeriesReport {
        kind: "series",
        query: text.to_string(),
        scope: "local",
        range: range.to_string(),
        rejected: Some(history_unreadable(e)),
        series: Vec::new(),
    });
    // A series does not gate on its *rows*. One rejected row in a range is the ordinary case
    // — the class did not exist yet — and exiting 1 for it would make `--between` unusable on
    // any query about a class the corpus grew into. A rejection of the series itself is a
    // different claim: the query text or the range was wrong, and it is wrong at every commit
    // in it. That is what exit 1 has always meant here.
    let rejected = report.rejected.is_some();
    crate::report::gate(root, format, report, !rejected, |r| {
        println!("{}", render_series(r))
    })
}

/// `yidam query`'s arguments (#1629).
///
/// Two commands share this variant: a query, and `--paths FROM TO`. Which one runs, each
/// one's defaults, and the one [`Scope`] the four scope flags make were a pair of match arms
/// in the binary. They are [`QueryArgs::plan`] now, so a unit test can hold them.
#[derive(clap::Args, Debug)]
pub struct QueryArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// The query. Whitespace around a hop is required: `-rel->` and `<-rel-` are single
    /// tokens, which is what makes a hyphenated relationship unambiguous
    #[arg(required_unless_present = "paths")]
    query: Option<String>,
    /// Print the typed paths between two nodes, fewest hops first, as runnable queries.
    /// Nodes are written `class/name`, as `query` prints them
    #[arg(long, num_args = 2, value_names = ["FROM", "TO"],
          conflicts_with_all = ["query", "select", "anchor_k", "at", "between", "across",
                                "dependency"])]
    paths: Option<Vec<String>>,
    /// With `--paths`: the most hops a path may take [default: 4]
    // `conflicts_with` and not only `requires`: clap waives a required argument that
    // conflicts with one present, and `--paths` conflicts with the query, so `requires`
    // alone let `query reach --max-hops 3` through with the flag ignored.
    #[arg(long, requires = "paths", conflicts_with = "query")]
    max_hops: Option<usize>,
    /// Fields to project, comma-separated: node, class, label, description, body, or
    /// `properties.<name>`
    #[arg(long)]
    select: Option<String>,
    /// Maximum results shown. The count reported is always the full one — a limit
    /// bounds the projection, not the traversal. With `--paths`, the paths shown
    /// [default: 50, or 5 with --paths]
    #[arg(long)]
    limit: Option<usize>,
    /// How many entry nodes a `class~"…"` anchor opens on. An anchor is a starting
    /// point, not an answer — widening it walks from every entry
    #[arg(long, default_value_t = DEFAULT_ANCHOR_K)]
    anchor_k: usize,
    /// Answer as of a commit — a sha, tag, or `HEAD~5`. Reconstructed from git objects;
    /// the working tree is never touched
    #[arg(long, value_name = "REF", conflicts_with = "between")]
    at: Option<String>,
    /// Answer at every commit in `a..b` that touched the corpus, as a series. Git's own
    /// range meaning: `a` itself is excluded
    #[arg(long, value_name = "A..B")]
    between: Option<String>,
    /// Query installed dependencies as well. Every result says whose corpus it came
    /// from, and no hop crosses a corpus boundary
    #[arg(long, conflicts_with_all = ["at", "between"])]
    across: bool,
    /// Answer from a pinned path dependency at its locked commit: `--root <path> --at
    /// <rev>`, both read from .yidam/tonpa.toml and the lock
    #[arg(long, value_name = "NAME", conflicts_with_all = ["dir", "at", "between", "across"])]
    dependency: Option<String>,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

/// What `yidam query`'s flags ask for, decided before anything is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Plan {
    /// `--paths FROM TO`: the typed paths between two nodes ([`paths::paths`]).
    Paths {
        from: String,
        to: String,
        max_hops: usize,
        limit: usize,
    },
    /// A query, over one scope ([`query`]).
    Query {
        text: String,
        select: Option<String>,
        limit: usize,
        anchor_k: usize,
        scope: Scope,
    },
}

impl QueryArgs {
    /// The plan these flags select. Reads no corpus.
    ///
    /// `--paths` is decided first, whatever else is set, and each plan takes its own default
    /// limit. Clap gives `--paths` exactly two values; any other count is refused here
    /// rather than indexed.
    pub(crate) fn plan(&self) -> Result<Plan> {
        if let Some(ends) = self.paths.as_deref() {
            let [from, to] = ends else {
                anyhow::bail!(
                    "`--paths` takes two nodes, FROM and TO, and was given {}",
                    ends.len()
                );
            };
            return Ok(Plan::Paths {
                from: from.clone(),
                to: to.clone(),
                max_hops: self.max_hops.unwrap_or(paths::DEFAULT_MAX_HOPS),
                limit: self.limit.unwrap_or(paths::DEFAULT_LIMIT),
            });
        }
        Ok(Plan::Query {
            // Clap requires the query unless `--paths` is present, and that plan is above.
            text: self.query.clone().unwrap_or_default(),
            select: self.select.clone(),
            limit: self.limit.unwrap_or(DEFAULT_LIMIT),
            anchor_k: self.anchor_k,
            scope: self.scope(),
        })
    }

    /// The one corpus the scope flags name.
    ///
    /// Clap has already refused every combination of the four; this is where that becomes a
    /// fact the rest of the command can rely on rather than a convention. A caller that
    /// skipped clap gets `--at`, then `--between`, then `--across`, then `--dependency`.
    fn scope(&self) -> Scope {
        match (&self.at, &self.between, self.across, &self.dependency) {
            (Some(rev), ..) => Scope::At(rev.clone()),
            (_, Some(range), ..) => Scope::Between(range.clone()),
            (_, _, true, _) => Scope::Across,
            (.., Some(name)) => Scope::Dependency(name.clone()),
            _ => Scope::Now,
        }
    }

    /// Run `yidam query` as these arguments ask.
    pub fn run(self) -> Result<()> {
        let root = self.root.as_deref();
        match self.plan()? {
            Plan::Paths {
                from,
                to,
                max_hops,
                limit,
            } => paths::paths(root, &from, &to, max_hops, limit, self.format.value),
            Plan::Query {
                text,
                select,
                limit,
                anchor_k,
                scope,
            } => query(
                root,
                &text,
                select,
                limit,
                anchor_k,
                scope,
                self.format.value,
            ),
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{Plan, QueryArgs, Scope};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: QueryArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<QueryArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("query").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    fn plan(argv: &[&str]) -> Plan {
        try_parse(argv).unwrap().plan().unwrap()
    }

    fn scope(argv: &[&str]) -> Scope {
        match plan(argv) {
            Plan::Query { scope, .. } => scope,
            other => panic!("{argv:?} planned {other:?}"),
        }
    }

    #[test]
    fn a_query_takes_its_own_defaults() {
        assert_eq!(
            plan(&["reach"]),
            Plan::Query {
                text: "reach".into(),
                select: None,
                limit: 50,
                anchor_k: 1,
                scope: Scope::Now,
            }
        );
    }

    #[test]
    fn a_query_passes_its_flags_through() {
        assert_eq!(
            plan(&[
                "reach",
                "--select",
                "node,label",
                "--limit",
                "7",
                "--anchor-k",
                "3"
            ]),
            Plan::Query {
                text: "reach".into(),
                select: Some("node,label".into()),
                limit: 7,
                anchor_k: 3,
                scope: Scope::Now,
            }
        );
    }

    #[test]
    fn paths_takes_its_own_defaults() {
        assert_eq!(
            plan(&["--paths", "reach/a", "gage/b"]),
            Plan::Paths {
                from: "reach/a".into(),
                to: "gage/b".into(),
                max_hops: 4,
                limit: 5,
            }
        );
    }

    #[test]
    fn paths_passes_its_flags_through() {
        assert_eq!(
            plan(&[
                "--paths",
                "reach/a",
                "gage/b",
                "--max-hops",
                "2",
                "--limit",
                "9"
            ]),
            Plan::Paths {
                from: "reach/a".into(),
                to: "gage/b".into(),
                max_hops: 2,
                limit: 9,
            }
        );
    }

    #[test]
    fn paths_is_decided_before_the_query() {
        // A combination clap refuses, set directly: the order is the decision's, not clap's.
        let mut args = try_parse(&["--paths", "reach/a", "gage/b"]).unwrap();
        args.query = Some("reach".into());
        args.across = true;
        assert!(matches!(args.plan().unwrap(), Plan::Paths { .. }));
    }

    #[test]
    fn paths_with_other_than_two_nodes_is_refused_by_its_whole_text() {
        let mut args = try_parse(&["--paths", "reach/a", "gage/b"]).unwrap();
        args.paths = Some(vec!["reach/a".into()]);
        assert_eq!(
            args.plan().unwrap_err().to_string(),
            "`--paths` takes two nodes, FROM and TO, and was given 1"
        );
    }

    #[test]
    fn each_scope_flag_selects_its_scope() {
        assert_eq!(scope(&["reach"]), Scope::Now);
        assert_eq!(
            scope(&["reach", "--at", "HEAD~5"]),
            Scope::At("HEAD~5".into())
        );
        assert_eq!(
            scope(&["reach", "--between", "a..b"]),
            Scope::Between("a..b".into())
        );
        assert_eq!(scope(&["reach", "--across"]), Scope::Across);
        assert_eq!(
            scope(&["reach", "--dependency", "upstream"]),
            Scope::Dependency("upstream".into())
        );
    }

    #[test]
    fn the_scope_flags_rank_at_between_across_dependency() {
        // Combinations clap refuses, set directly: the order is the decision's, not clap's.
        let mut args = try_parse(&["reach"]).unwrap();
        args.at = Some("r".into());
        args.between = Some("a..b".into());
        args.across = true;
        args.dependency = Some("d".into());
        assert_eq!(args.scope(), Scope::At("r".into()));
        args.at = None;
        assert_eq!(args.scope(), Scope::Between("a..b".into()));
        args.between = None;
        assert_eq!(args.scope(), Scope::Across);
        args.across = false;
        assert_eq!(args.scope(), Scope::Dependency("d".into()));
    }

    /// The flag conflicts the variant declares, held here because the plan relies on them.
    #[test]
    fn clap_refuses_what_the_plan_does_not_decide() {
        assert!(try_parse(&[]).is_err(), "a query or --paths is required");
        assert!(try_parse(&["reach", "--max-hops", "3"]).is_err());
        assert!(try_parse(&["--paths", "a/x", "b/y", "reach"]).is_err());
        assert!(try_parse(&["reach", "--at", "r", "--between", "a..b"]).is_err());
        assert!(try_parse(&["reach", "--across", "--at", "r"]).is_err());
        assert!(try_parse(&["reach", "--dependency", "d", "--root", "."]).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> Options {
        Options::default()
    }

    fn with(select: &[&str], limit: usize) -> Options {
        Options {
            select: select.iter().map(|f| f.to_string()).collect(),
            limit,
            ..Options::default()
        }
    }

    /// A repository with a corpus, materialized so the loaders have something to read.
    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let corpus = dir.path().join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("reach")).unwrap();
        std::fs::create_dir_all(corpus.join("gage")).unwrap();
        std::fs::write(
            corpus.join("reach.ont.yml"),
            "class: reach\nproperties:\n  - name: regulated\n    type: string\nedges:\n  \
             - relationship: measured-by\n    target: gage\n    direction: out\n",
        )
        .unwrap();
        std::fs::write(corpus.join("gage.ont.yml"), "class: gage\n").unwrap();
        std::fs::write(
            corpus.join("reach/tailwater.yml"),
            "class: reach\nlabel: Tailwater\nproperties:\n  regulated: \"yes — outlet works\"\n\
             links:\n  - target: ../gage/canyon.yml\n    relationship: measured-by\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("gage/canyon.yml"),
            "class: gage\nlabel: Canyon Outlet\n",
        )
        .unwrap();
        dir
    }

    #[test]
    fn a_typed_hop_answers_and_reports_its_cost() {
        let dir = fixture();
        let report = run(dir.path(), "reach -measured-by-> gage", &opts()).unwrap();
        assert!(report.rejected.is_none(), "{:?}", report.rejected);
        assert_eq!(report.matched, 1);
        assert_eq!(
            report.results[0]["label"],
            serde_json::json!("Canyon Outlet")
        );
        assert_eq!(report.cost.steps, 2);
        assert_eq!(report.cost.edges_walked, 1);
        assert!(report.cost.tokens > 0);
        assert_eq!(report.scope, "local");
    }

    /// #261's acceptance: an unknown name fails with a diagnosis, never as an empty result.
    #[test]
    fn an_unknown_class_is_a_diagnosis_and_not_an_empty_result() {
        let dir = fixture();
        let report = run(dir.path(), "gauge", &opts()).unwrap();
        let rejection = report.rejected.expect("must be rejected");
        assert_eq!(rejection.code, "unknown-class");
        assert!(rejection.message.contains("gage"), "{}", rejection.message);
        assert_eq!(report.matched, 0);
    }

    #[test]
    fn a_query_that_matches_nothing_is_not_a_rejection() {
        let dir = fixture();
        let report = run(dir.path(), "reach[regulated=no]", &opts()).unwrap();
        assert!(report.rejected.is_none());
        assert_eq!(report.matched, 0);
    }

    #[test]
    fn a_parse_error_is_reported_on_the_contract_rather_than_as_prose() {
        let dir = fixture();
        let report = run(dir.path(), "reach -measured-by->", &opts()).unwrap();
        assert_eq!(report.rejected.unwrap().code, "parse");
    }

    /// #263: the anchor resolves, the walk stays typed, and the report says which path
    /// retrieval took. No index in this fixture, so it is the keyword one — and the point of
    /// the assertion is that it *says so* rather than that it degraded.
    #[test]
    fn an_anchored_query_enters_by_similarity_and_says_how_it_resolved() {
        let dir = fixture();
        let report = run(
            dir.path(),
            r#"reach~"outlet works" -measured-by-> gage"#,
            &opts(),
        )
        .unwrap();
        assert!(report.rejected.is_none(), "{:?}", report.rejected);
        let anchor = report
            .anchor
            .clone()
            .expect("an anchored query reports its anchor");
        assert_eq!(anchor.step, 0);
        assert_eq!(anchor.k, DEFAULT_ANCHOR_K);
        assert_eq!(anchor.entries.len(), 1);
        assert_eq!(anchor.entries[0].node, "reach/tailwater.yml");
        assert!(anchor.degraded);
        assert_eq!(anchor.degraded_reason, Some("no_index"));
        assert_eq!(report.matched, 1);
        assert!(render(&report).contains("anchored on reach/tailwater.yml"));
    }

    // ── --across (#268) ───────────────────────────────────────────────────────

    /// A repository and one installed dependency, both declaring `concept` and both holding
    /// a node called `hydrology`. The collision is the fixture's whole point: a shared class
    /// name is not agreement, and two nodes sharing a string must come back as two answers.
    fn with_dependency() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let ont = "class: concept\nedges:\n  - relationship: relates-to\n    target: concept\n\
                   \x20   direction: out\n";
        let write = |rel: &str, body: &str| {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        write(".yidam/corpus/concept.ont.yml", ont);
        write(
            ".yidam/corpus/concept/hydrology.yml",
            "class: concept\nlabel: Local hydrology\nlinks:\n  - target: flow.yml\n    \
             relationship: relates-to\n",
        );
        write(
            ".yidam/corpus/concept/flow.yml",
            "class: concept\nlabel: Local flow\n",
        );
        write(
            ".yidam/tonpa/upstream/manifest.yml",
            "commit: \"abc1234\"\n",
        );
        write(".yidam/tonpa/upstream/corpus/concept.ont.yml", ont);
        write(
            ".yidam/tonpa/upstream/corpus/concept/hydrology.yml",
            "class: concept\nlabel: Upstream hydrology\nlinks:\n  - target: routing.yml\n    \
             relationship: relates-to\n",
        );
        write(
            ".yidam/tonpa/upstream/corpus/concept/routing.yml",
            "class: concept\nlabel: Upstream routing\n",
        );
        crate::deps::test_lock::lock(dir.path(), &["upstream"]);
        dir
    }

    fn origins(report: &QueryReport) -> Vec<String> {
        report
            .results
            .iter()
            .map(|r| {
                r.get("origin")
                    .and_then(|v| v.as_str())
                    .unwrap_or("<local>")
                    .to_string()
            })
            .collect()
    }

    /// Without the flag a dependency is not looked at, and the report says `local`.
    #[test]
    fn a_query_that_did_not_ask_cannot_see_a_dependency() {
        let dir = with_dependency();
        let report = run(dir.path(), "concept", &opts()).unwrap();
        assert_eq!(report.scope, "local");
        assert_eq!(report.matched, 2);
    }

    /// Every result is attributed, including the local ones — present and null rather than
    /// absent, so a consumer testing the key never has to distinguish "local" from "a binary
    /// too old to say".
    #[test]
    fn across_attributes_every_result_including_the_local_ones() {
        let dir = with_dependency();
        let report = run_across(dir.path(), "concept", &opts()).unwrap();
        assert_eq!(report.scope, "across");
        assert_eq!(report.matched, 4);
        assert_eq!(
            origins(&report),
            vec!["<local>", "<local>", "upstream", "upstream"]
        );
        assert!(report.results.iter().all(|r| r.contains_key("origin")));
    }

    /// Two corpora hold `concept/hydrology.yml`. A shared class name is not agreement, and an
    /// unqualified id would name a node that is not the one that answered.
    #[test]
    fn a_foreign_id_is_qualified_so_a_collision_is_two_answers() {
        let dir = with_dependency();
        let report = run_across(dir.path(), "concept", &opts()).unwrap();
        let nodes: Vec<&str> = report
            .results
            .iter()
            .filter_map(|r| r.get("node").and_then(|v| v.as_str()))
            .collect();
        assert!(nodes.contains(&"concept/hydrology.yml"));
        assert!(nodes.contains(&"upstream::concept/hydrology.yml"));
    }

    /// **The boundary.** The local node links `routing.yml`, a name only the dependency has.
    /// A merged execution would resolve it; one execution per corpus cannot, and the only
    /// answer is the one the dependency reached through its *own* edge.
    #[test]
    fn no_hop_crosses_the_corpus_boundary() {
        let dir = with_dependency();
        std::fs::write(
            dir.path().join(".yidam/corpus/concept/hydrology.yml"),
            "class: concept\nlabel: Local hydrology\nlinks:\n  - target: routing.yml\n    \
             relationship: relates-to\n",
        )
        .unwrap();
        let report = run_across(dir.path(), "concept -relates-to-> concept", &opts()).unwrap();
        assert_eq!(report.matched, 1, "{:?}", report.results);
        assert_eq!(
            report.results[0]["node"],
            serde_json::json!("upstream::concept/routing.yml"),
            "the only match must be the one the dependency reached itself"
        );
    }

    /// A dependency whose ontology cannot answer the query is excluded with the reason, and
    /// the local answer still comes back. A shared class name is not agreement; the absence
    /// of one is not a defect in the query.
    #[test]
    fn a_dependency_that_cannot_typecheck_the_query_is_excluded_with_the_reason() {
        let dir = with_dependency();
        std::fs::rename(
            dir.path()
                .join(".yidam/tonpa/upstream/corpus/concept.ont.yml"),
            dir.path().join(".yidam/tonpa/upstream/corpus/note.ont.yml"),
        )
        .unwrap();
        let report = run_across(dir.path(), "concept", &opts()).unwrap();
        assert_eq!(report.matched, 2, "the local answer survives");
        let excluded = report
            .diagnostics
            .iter()
            .find(|d| d.code == "corpus-excluded")
            .expect("said which corpus and why");
        assert_eq!(excluded.level, "info");
        assert!(
            excluded.message.contains("upstream"),
            "{}",
            excluded.message
        );
    }

    /// Scope is a field, not something read off the rows. A corpus with nothing installed
    /// answers `across` with exactly the rows a local run gives, and "nothing foreign matched"
    /// must stay distinguishable from "nothing foreign was looked at".
    #[test]
    fn across_over_no_dependencies_still_says_it_looked() {
        let dir = fixture();
        let report = run_across(dir.path(), "reach", &opts()).unwrap();
        // No dependencies are installed, so there is nothing to widen to — and the report is
        // honest that this is a local answer rather than claiming a scope it did not have.
        assert_eq!(report.scope, "local");
    }

    /// The text path must show the boundary too. An agent about to write a claim should not
    /// have to parse an id to notice the answer came from a corpus this repository cites.
    #[test]
    fn the_text_report_marks_a_foreign_row() {
        let dir = with_dependency();
        let rendered = render(&run_across(dir.path(), "concept", &opts()).unwrap());
        assert!(
            rendered.contains("[upstream] Upstream hydrology"),
            "{rendered}"
        );
        assert!(rendered.contains("across the dependency set"), "{rendered}");
    }

    /// #2348: an anchored span answers, entering each corpus through that corpus's own
    /// nodes and walking each from its own entries — so the hop out of the dependency's
    /// `hydrology` lands on the dependency's `routing`, never on this corpus's `flow`.
    ///
    /// No index here, so every corpus is entered by keyword and the report says so once.
    #[test]
    fn an_anchored_across_enters_each_corpus_through_its_own_nodes() {
        let dir = with_dependency();
        let report = run_across(
            dir.path(),
            r#"concept~"hydrology" -relates-to-> concept"#,
            &opts(),
        )
        .unwrap();
        assert!(report.rejected.is_none(), "{:?}", report.rejected);
        assert_eq!(report.scope, "across");

        let anchor = report.anchor.as_ref().expect("the anchor is reported");
        let entries: Vec<(&str, Option<&str>)> = anchor
            .entries
            .iter()
            .map(|e| (e.node.as_str(), e.origin.as_deref()))
            .collect();
        assert_eq!(
            entries,
            [
                ("concept/hydrology.yml", None),
                ("upstream::concept/hydrology.yml", Some("upstream")),
            ]
        );
        assert_eq!((anchor.k, anchor.k_per), (1, "corpus"));
        assert_eq!(anchor.degraded_reason, Some("no_index"));

        let nodes: Vec<&str> = report
            .results
            .iter()
            .filter_map(|r| r.get("node").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(nodes, ["concept/flow.yml", "upstream::concept/routing.yml"]);
        assert_eq!(origins(&report), ["<local>", "upstream"]);

        let rendered = render(&report);
        assert!(
            rendered.contains("anchored on concept/hydrology.yml"),
            "{rendered}"
        );
        assert!(
            rendered.contains("upstream::concept/hydrology.yml"),
            "{rendered}"
        );
    }

    /// An anchor is an entry. Ranking a set a typed edge already produced is a different
    /// operation, and refusing it beats reinterpreting it.
    #[test]
    fn an_anchor_on_a_later_step_is_refused_with_the_reason() {
        let dir = fixture();
        let report = run(dir.path(), r#"reach -measured-by-> gage~"canyon""#, &opts()).unwrap();
        let rejection = report.rejected.expect("must be rejected");
        assert_eq!(rejection.code, "anchor-not-entry");
        assert_eq!(rejection.step, Some(1));
    }

    /// The anchored entry replaces the class scan; that substitution is the whole mechanism.
    /// Same class, one anchored query and one not, over a class with more than one instance.
    #[test]
    fn an_anchor_enters_at_one_node_where_the_class_scan_enters_at_all_of_them() {
        let dir = fixture();
        std::fs::write(
            dir.path().join(".yidam/corpus/reach/canyon.yml"),
            "class: reach\nlabel: Canyon\nproperties:\n  regulated: \"no\"\n",
        )
        .unwrap();
        let scanned = run(dir.path(), "reach", &opts()).unwrap();
        let anchored = run(dir.path(), r#"reach~"tailwater outlet""#, &opts()).unwrap();
        assert_eq!(scanned.matched, 2);
        assert_eq!(anchored.matched, 1);
        assert_eq!(
            anchored.results[0]["node"],
            serde_json::json!("reach/tailwater.yml")
        );

        // And what it cost. A *degraded* anchor still reads every candidate to score it — the
        // narrowing arrives with the index, not with the syntax — so this asserts the honest
        // number rather than the flattering one. `bench` refuses to publish a figure from
        // this path for exactly that reason.
        assert_eq!(scanned.cost.nodes_read, 2);
        assert_eq!(anchored.cost.nodes_read, 2);
    }

    #[test]
    fn an_unknown_projection_field_is_refused_with_the_known_ones() {
        let dir = fixture();
        let report = run(dir.path(), "reach", &with(&["colour"], 50)).unwrap();
        let rejection = report.rejected.unwrap();
        assert_eq!(rejection.code, "unknown-field");
        assert!(rejection.message.contains("properties.<name>"));
    }

    /// `--limit` bounds the projection and not the traversal, so `matched` stays true.
    #[test]
    fn a_limit_caps_the_projection_and_not_the_count() {
        let dir = fixture();
        let report = run(dir.path(), "*", &with(&["node", "class", "label"], 1)).unwrap();
        assert_eq!(report.matched, 2);
        assert_eq!(report.returned, 1);
        assert!(render(&report).contains("showing 1"));
    }

    #[test]
    fn a_corpus_with_no_ontology_says_so_rather_than_rejecting_every_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".yidam/corpus/thing")).unwrap();
        std::fs::write(
            dir.path().join(".yidam/corpus/thing/one.yml"),
            "class: thing\nlabel: One\n",
        )
        .unwrap();
        let report = run(dir.path(), "thing", &opts()).unwrap();
        assert!(report.rejected.is_none());
        assert!(report.unschematised);
        assert!(render(&report).contains("declares no classes"));
    }

    #[test]
    fn the_text_report_shows_a_selected_property() {
        let dir = fixture();
        let report = run(
            dir.path(),
            "reach",
            &with(&["node", "properties.regulated"], 50),
        )
        .unwrap();
        assert!(render(&report).contains("properties.regulated=yes — outlet works"));
    }

    #[test]
    fn the_text_report_shows_the_entries_of_a_quotation() {
        let dir = fixture();
        std::fs::write(
            dir.path().join(".yidam/corpus/reach/tailwater.yml"),
            "class: reach\nlabel: Tailwater\nproperties:\n  regulated:\n    - of: permit\n      \
             span: |\n        outlet\n        works\n",
        )
        .unwrap();
        let report = run(
            dir.path(),
            "reach",
            &with(&["node", "properties.regulated"], 50),
        )
        .unwrap();
        let text = render(&report);
        assert!(
            text.contains(r#"properties.regulated=[{"of":"permit","span":"outlet\nworks\n"}]"#),
            "{text}"
        );
    }

    #[test]
    fn the_report_echoes_the_parsed_query_as_structure() {
        let dir = fixture();
        let report = run(dir.path(), "reach -measured-by-> gage", &opts()).unwrap();
        assert_eq!(report.steps[0].class, "reach");
        assert_eq!(
            report.steps[0].hop.as_ref().unwrap().relationship,
            "measured-by"
        );
        assert_eq!(report.steps[0].hop.as_ref().unwrap().direction, "out");
        assert!(report.steps[1].hop.is_none());
    }

    /// The foreign half alone, as `serve` calls it, is an error beside a `tonpa.lock` that
    /// does not load (#1995), not an empty set of dependencies.
    #[test]
    fn the_foreign_half_is_an_error_beside_a_lock_that_does_not_load() {
        let dir = fixture();
        let lock = crate::paths::tonpa_lock_path(dir.path());
        std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
        std::fs::write(&lock, "[[package]\nname = \n").unwrap();
        let e = format!("{:#}", Graph::foreign(dir.path()).err().unwrap());
        assert!(e.contains("tonpa.lock"), "{e}");
    }
}
