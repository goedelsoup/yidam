use anyhow::Result;
use std::path::Path;

use crate::cmd::phases::phase_tally;
use crate::corpus::Corpus;
use crate::git::genesis_date;
use crate::paths::{yidam_corpus_dir, yidam_index_dir};
use crate::regen::update_file_regen;

#[derive(serde::Serialize)]
struct StatusReport {
    nodes: usize,
    open_questions: usize,
    /// Of `open_questions`, the nodes whose every open claim is unanswerable (RFC-0061).
    unanswerable: usize,
    catalog_entries: usize,
    /// Source records past the TTL the corpus declared. Zero when none is declared.
    catalog_expired: usize,
    claims_verified: usize,
    claims_inference: usize,
    claims_open: usize,
    /// The same three over the corpus's **edges** — every link's `claim_tag` (#857).
    ///
    /// Beside the node figures and never folded into them. `ClaimCounts` is *measured against
    /// supposed* over one node's text; an edge is in no node's text and belongs to two nodes
    /// at once, so one merged number would answer about a denominator nobody chose — and
    /// would move every derived repository's headline figures on upgrade. A consumer that
    /// wants the corpus-wide total adds the two.
    edge_claims_verified: usize,
    edge_claims_inference: usize,
    edge_claims_open: usize,
    index_present: bool,
    /// Files under `.yidam/computed/`, the signal names they carry, and how many nodes those
    /// signals reach (#1028).
    ///
    /// **`--format json` only, and for a different reason than `index_present` above.** An
    /// index is a build artifact of one machine; `.yidam/computed/` is committed, so a cell
    /// rendering it *would* satisfy the rule the block is held to. It stays out because the
    /// README line answers what this corpus **is** — how many nodes, how much of it is
    /// measured, when it began — and a computed signal is what a calculator most recently
    /// worked out about it. That moves on a `compute:` commit rather than on a corpus edit, and
    /// it is zero in fifteen of the sixteen corpora derived from this template, so the cell
    /// would read as missing rather than as nothing.
    ///
    /// Freshness is not here either, for the reason [`crate::cmd::doctor`] has it: a stale
    /// computed answer is a finding with a remedy, and this report carries no verdicts.
    computed_files: usize,
    /// Every signal name the corpus computes, in byte order. A consumer reads it to know what
    /// the corpus computes; what it may *filter on* is `meta.json`'s `columns` and the
    /// ontology's ordered properties (#1029, RFC-0041) — a signal joins them only once it is
    /// declared on a class.
    computed_signals: Vec<String>,
    computed_nodes: usize,
    /// Computed files no capability's `writes` covers — nothing in the manifest is accountable
    /// for them. A list rather than a count, because the answer is a path to go and look at.
    computed_unowned: Vec<String>,
    /// Bounded work not yet on the baseline. Before `phase_tally` this counted every
    /// `ma/*` and `rigpa/*` ref and no `phase/*` ref at all — see [`crate::git::RefKind`].
    ///
    /// **This and the three counts below are reported here and nowhere else.** They used to
    /// render into the README block as well, and could not: see [`status`].
    active_phases: usize,
    /// Merged `phase/*` and `rigpa/*` refs still present. PHASES.md prescribes deleting them.
    settled_phases: usize,
    /// Refs whose work reached the baseline by a merge that rewrote its commits, so they are not
    /// ancestors of it and never will be. A new field rather than a fold into `settled_phases`:
    /// these were counted as `active_phases` until #773, and a consumer that saw that number
    /// fall needs to be able to see where it went.
    rewritten_phases: usize,
    /// Standing `ma/*` elector positions, which are neither active work nor drift.
    positions: usize,
    /// The date of the first commit. `null` in a projection (RFC-0064 §2.3): its first commit
    /// is the host repository's, which says nothing about when this corpus began.
    genesis: Option<String>,
    /// `authored` or `projection`, as `.yidam/config.toml` declares it.
    mode: &'static str,
}

/// The corpus in one line, into the README block and onto the terminal, and the same numbers
/// plus the phase tally as JSON.
///
/// **The two renderings do not carry the same fields, on purpose.** `--format json` is a report:
/// it answers about the repository as it stands, and a phase count is one of the more useful
/// things it can say. The markdown block is *committed*, and `yidam regen --check` gates it, so
/// it is held to a stricter rule:
///
/// > A REGEN block held by `--check` must be a function of what every checkout of that commit
/// > has in common.
///
/// A phase count is not. It reads remote-tracking refs, and which of those a checkout holds is a
/// property of how it was fetched, not of the commit — so for one commit there was no value that
/// was green both in a clone that had fetched and in a default CI checkout, and `--check` was
/// unwinnable rather than wrong (#647). Worse, it moved with no commit at all: pushing a phase
/// branch reddened the gate on every open pull request, on a file none of them touched.
///
/// `yidam phases` is where the live view belongs — being current is the point there rather than a
/// hazard — and `status --format json` keeps all four counts for anything reading them.
///
/// **Index freshness broke the same rule and was not noticed for two releases (#895).** The cell
/// read `index present` or `index not initialized` from a stat of `.yidam/index/`, which is a
/// build artifact of `--features index` and is in no commit. So the gate's verdict was a fact
/// about the machine: measured on one derived corpus, same tree and same commit, moving the
/// index directory aside took `regen --check` from exit 1 to exit 0. CI never has an index and
/// so never saw the failure, and the contributors who did were exactly the ones who had adopted
/// the feature the repository invited them to adopt.
///
/// Both horns of the repair are closed rather than one. Git-ignoring the index — what the
/// reporting corpus did by hand, and what the scaffolded `.gitignore` now does — makes *absent*
/// the only committed answer, but a block asserting absence is still wrong on the machine
/// holding one. So the assertion leaves the block: `index_present` stays in `--format json`,
/// [`crate::cmd::index_status`] writes a block that does not depend on the tree, and
/// `yidam doctor` and `yidam due` answer freshness where being current is the point.
///
/// **The count of expired sources broke it a third way (#3180).** The cell read `N sources · M
/// expired`, and `M` moves with the calendar, so a block current when it was committed was stale
/// some days later. It also moves with the merge button: an entry with no `retrieved:` is dated by
/// the commit that last touched its file, and a squash merge gives one tree a new date. So the
/// block holds the number of sources and nothing about their age. The terminal line still carries
/// the cell, `catalog_expired` is still in `--format json`, and `doctor`, `due` and `lint`'s
/// `catalog-expired` still answer it by entry.
///
/// The other half of that contract is depth, and it is not answered here: `genesis` reads the
/// repository's first commit, which a shallow clone does not have. [`crate::git::is_shallow`] is
/// why that now reports `unknown` instead of a date it invented, and
/// [`crate::cmd::regen`] is where the gate refuses rather than gating a value it cannot compute.
pub fn status(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let read = Corpus::open(&crate::paths::resolve_root(root)?);
    let said = render(&read, format, false, Some(crate::dates::today_days()))?;
    if let Some(report) = said.report {
        return crate::report::emit(read.root(), report);
    }
    crate::regen::emit(&said.line);
    let block = super::regen::beside(&read, said.block, |c| {
        Ok(render(c, format, false, None)?.block)
    })?;
    write_block(&read, &block)
}

/// The generator of the block, over the corpus `regen` reads the others from.
pub(crate) fn status_from(read: &Corpus) -> Result<()> {
    // Under `--check` nothing is printed, and the block does not hold the count.
    let today = crate::regen::printing().then(crate::dates::today_days);
    let said = render(read, crate::report::Format::Text, true, today)?;
    crate::regen::emit(&said.line);
    write_block(read, &said.block)
}

fn write_block(read: &Corpus, block: &str) -> Result<()> {
    update_file_regen(&read.root().join("README.md"), "yidam status", block)
}

/// What [`status`] says, before any of it is printed or written.
struct Said {
    /// The committed block. Nothing in it depends on the day it is written.
    block: String,
    /// The terminal's line: the block, and the expired sources where there are any.
    line: String,
    /// With `--format json` only.
    report: Option<StatusReport>,
}

/// `today` is the day the catalog's ages are measured on, in days since the epoch. `None` where
/// nothing being said holds the count, and then git is not asked for the entries' dates.
fn render(
    read: &Corpus,
    format: crate::report::Format,
    retain: bool,
    today: Option<i64>,
) -> Result<Said> {
    let root = read.root();
    let fields = crate::claims::ClaimFields::from_classes(read.classes());
    let tally = |node: &crate::corpus::Node| {
        let text = &node.text;
        let fields = fields.for_class(node.inst.class.as_deref().unwrap_or_default());
        let label = node.inst.label.as_deref().unwrap_or_default();
        let (open, counts) = crate::claims::status_counts(node, fields);
        let terminal = open
            && crate::claims::Terminal::of_node(label, text, fields)
                .unanswerable
                .is_some();
        // Edge counts historically read raw bytes, including inline markers.
        let edges = if node.stripped.is_some() {
            crate::claims::count_in_edges(text)
        } else {
            crate::claims::count_edges_of(&node.inst)
        };
        (open, terminal, counts, edges)
    };
    // Keep Git and configuration on the caller thread. The node workers
    // only read instances, so the catalog and history can proceed independently.
    let (totals, catalog_entries, catalog_expired, mode, genesis, phases) =
        std::thread::scope(|scope| -> Result<_> {
            let nodes = scope.spawn(|| {
                if retain {
                    crate::corpus::load::ordered_map(read.nodes(), tally)
                } else {
                    read.map_instances(tally)
                }
            });
            let catalog_entries = read.catalog_paths().len();
            let catalog_expired = match today {
                Some(today) => expired(read, today)?,
                None => 0,
            };

            let mode = match read.left_out().names(crate::config::FILE) {
                true => Default::default(),
                false => crate::projection::mode(root)?,
            };
            let genesis = match mode.generated_by() {
                None => Some(genesis_date(root)),
                Some(_) => None,
            };
            // Text blocks must not depend on which refs this checkout holds.
            let phases = format.is_json().then(|| phase_tally(root));
            let totals = nodes
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e));
            Ok((
                totals,
                catalog_entries,
                catalog_expired,
                mode,
                genesis,
                phases,
            ))
        })?;
    let node_count = totals.len();
    let mut open_count = 0usize;
    let mut unanswerable_count = 0usize;
    let mut claims = crate::claims::ClaimCounts::default();
    let mut edge_claims = crate::claims::ClaimCounts::default();
    for (open, terminal, node, edges) in totals {
        open_count += usize::from(open);
        unanswerable_count += usize::from(terminal);
        claims.add(node);
        edge_claims.add(edges);
    }

    // In a projection the line says who wrote it, where an authored corpus says when it began.
    let origin_cell = match (&genesis, mode.generated_by()) {
        (Some(date), _) => format!("genesis {date}"),
        (None, by) => format!("projected by `{}`", by.unwrap_or_default()),
    };

    // Rendered only where the corpus tags edges. This line is committed into the README and
    // `yidam regen --check` gates it, so a permanent `edges —` would redden that gate in every
    // derived repository on upgrade over a distinction none of them had made. Where the corpus
    // *has* made it, the figure is the point.
    let edges_cell = match edge_claims.total() {
        0 => String::new(),
        _ => format!("edges {} · ", edge_claims.cell()),
    };
    // No parenthesis at zero: this line is committed into the README and gated by `regen
    // --check`, and no corpus wrote the form before RFC-0061.
    let open_cell = match unanswerable_count {
        0 => format!("{open_count} open"),
        m => format!("{open_count} open ({m} unanswerable)"),
    };
    let line = |expired_cell: &str| {
        format!(
            "**{node_count} nodes** · {open_cell} · {catalog_entries} sources{expired_cell} · \
             claims {} · {edges_cell}{origin_cell}",
            claims.cell()
        )
    };
    let block = line("");
    // Shown only when there are any. A corpus that declared no TTL is asking nothing here, and a
    // permanent `· 0 expired` is a number nobody can act on.
    let line = match catalog_expired {
        0 => block.clone(),
        n => line(&format!(" · {n} expired")),
    };

    let report = phases.map(|phases| {
        let phases = phases.unwrap_or_else(|why| {
            crate::stderr::log_line!(
                "warning: git could not be asked for the inquiry branches, so each count of them \
                 is 0: {why}"
            );
            Default::default()
        });
        // Read only here, for the same reason as `phases` above: a stat of `.yidam/index/`
        // answers about one machine, and the block is committed. See [`status`].
        let index_present = yidam_index_dir(root).exists();
        // Read only here, for the reason `phases` and `index_present` are: the text path must
        // not look at it. See the field docs on `computed_files`.
        let computed = crate::computed::Signals::load(root);
        StatusReport {
            nodes: node_count,
            open_questions: open_count,
            unanswerable: unanswerable_count,
            catalog_entries,
            catalog_expired,
            claims_verified: claims.verified,
            claims_inference: claims.inference,
            claims_open: claims.open,
            edge_claims_verified: edge_claims.verified,
            edge_claims_inference: edge_claims.inference,
            edge_claims_open: edge_claims.open,
            index_present,
            computed_files: computed.files.len(),
            computed_signals: computed.names(),
            computed_nodes: computed.nodes(),
            computed_unowned: computed
                .files
                .iter()
                .filter(|f| f.declared_by.is_empty())
                .map(|f| f.path.clone())
                .collect(),
            active_phases: phases.active,
            settled_phases: phases.settled,
            rewritten_phases: phases.rewritten,
            positions: phases.positions,
            genesis,
            mode: mode.word(),
        }
    });

    Ok(Said {
        block,
        line,
        report,
    })
}

/// How many source records are past their TTL on day `today`.
fn expired(read: &Corpus, today: i64) -> Result<usize> {
    let root = read.root();
    let ages = crate::cmd::lint::ttl::ages(
        read.sources(),
        &crate::cmd::lint::ttl::committed_dates(root, read.catalog_dir()),
        // Strictly (#2318): the projection mode reads the same file and stops on it, so a warning
        // here would only print above the error.
        crate::config::Config::at(root).strict()?.catalog.ttl_days,
        crate::cmd::export::unix_to_iso(today as u64 * 86_400)
            .split('T')
            .next()
            .unwrap_or_default(),
    );
    if let Some(why) = ages
        .iter()
        .filter(|a| a.undatable())
        .find_map(|a| a.unread.as_ref())
    {
        crate::stderr::log_line!(
            "warning: git could not be asked when the catalog was committed, so an entry that has \
             expired may not be counted: {why}"
        );
    }
    Ok(ages.iter().filter(|a| a.overdue_days().is_some()).count())
}

/// What `index-status` found, before it is turned into prose.
///
/// Deliberately carries `built_at` as the raw timestamp and no age string: an age is a
/// function of when you ask, and a report field that changes every minute cannot be a
/// golden. Humanizing it is the client's job — an affordance, not a verdict.
#[derive(Debug, serde::Serialize)]
pub struct IndexStatusReport {
    /// Whether an index was found to read: this checkout's `.yidam/index/`, or the main
    /// worktree's under RFC-0069's ancestry rule.
    pub index_present: bool,
    /// Which index answered: `local` or `shared`, the values the MCP contract's `index_source`
    /// uses. Null when none did.
    pub index_source: Option<&'static str>,
    /// The directory read. Null when none was.
    pub index_path: Option<String>,
    /// Whether it carries a readable `meta.json`. An index without one is present and
    /// undescribable, which is a different state from absent.
    pub meta_present: bool,
    pub built_at: Option<u64>,
    /// Civil date of `built_at`, so a reader does not have to convert one.
    pub built: Option<String>,
    pub model: Option<String>,
    pub embedding_dim: Option<u64>,
    /// Distinct nodes the index carries.
    pub node_count: Option<u64>,
    /// Rows the index carries, one per passage (RFC-0060). Above `node_count` by the passages
    /// long nodes were split into. An index built before passages has one row per node, and
    /// reads `node_count` here.
    pub row_count: Option<u64>,
    /// Corpus files modified since the build. This is the freshness verdict. For the main
    /// worktree's index, the files that differ from the commit it was built at.
    pub stale_nodes: usize,
    /// Installed dependencies whose rows the index does not hold as installed, by name
    /// (#2349). Apart from `stale_nodes`, which counts this corpus's files.
    pub stale_dependencies: Vec<StaleDependency>,
    /// Why no dependency was compared, where `tonpa.toml` or `tonpa.lock` does not load. Said on
    /// stderr and by `doctor`, and in no report: `stale_dependencies` is empty then, as it is
    /// where each is up to date (#3287).
    #[serde(skip)]
    pub dependencies_unread: Option<String>,
}

/// The file beside `tonpa.arrow` that says which dependencies its rows came from, and at what
/// pin (#2349). Written by every `index-build`, as `{}` when no dependency contributed a row,
/// so its absence means an index built before it existed.
///
/// A sidecar and not a key in `meta.json`, because `bundle` ships `meta.json` verbatim and a
/// dependency is not this corpus's to describe to the readers of its bundle.
pub(crate) const TONPA_SIDECAR: &str = "tonpa.json";

/// One dependency's entry in [`TONPA_SIDECAR`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct IndexedDependency {
    /// Every `origin_pin` its records carried, which is one in the ordinary case. More than one
    /// when `embed` kept an older record of a node it could not read; none when the records
    /// predate the stamp, or the dependency is a live path, which has no pin.
    #[serde(default)]
    pub pins: std::collections::BTreeSet<String>,
    /// Nodes it contributed, before passages.
    #[serde(default)]
    pub nodes: usize,
}

/// A dependency whose rows the index does not hold as installed (#2349).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct StaleDependency {
    /// The name `tonpa.toml` and `tonpa.lock` give it, the `origin` its rows carry.
    pub name: String,
    /// `behind`: indexed from other content than is installed. `not_indexed`: installed, and
    /// no row of it in the index. `uninstalled`: rows in the index, and nothing installed.
    /// `unrecorded`: the index predates [`TONPA_SIDECAR`] and cannot say.
    pub reason: &'static str,
}

impl StaleDependency {
    /// The reason as a reader is told it.
    pub(crate) fn describe(&self) -> String {
        let why = match self.reason {
            "behind" => "behind what is installed",
            "not_indexed" => "installed, not indexed",
            "uninstalled" => "indexed, no longer installed",
            _ => "indexed before dependency pins were recorded",
        };
        format!("{} ({why})", self.name)
    }
}

pub(crate) fn index_status_data(root: &Path) -> IndexStatusReport {
    index_status_from(root, &crate::index_source::resolve(root))
}

/// [`index_status_data`] over a resolution the caller already holds, so `doctor`, which also
/// needs to know whether the main worktree's index was refused, asks git once.
pub(crate) fn index_status_from(
    root: &Path,
    resolution: &crate::index_source::Resolution,
) -> IndexStatusReport {
    let (index_dir, source) = match resolution.found() {
        Some((dir, source)) => (dir.to_path_buf(), Some(source.as_str())),
        None => (yidam_index_dir(root), None),
    };
    let absent = IndexStatusReport {
        index_present: index_dir.exists(),
        index_source: source,
        index_path: source.map(|_| index_dir.display().to_string()),
        meta_present: false,
        built_at: None,
        built: None,
        model: None,
        embedding_dim: None,
        node_count: None,
        row_count: None,
        stale_nodes: 0,
        stale_dependencies: Vec::new(),
        dependencies_unread: None,
    };
    if !index_dir.exists() {
        return absent;
    }
    let Ok(meta_str) = std::fs::read_to_string(index_dir.join("meta.json")) else {
        return absent;
    };
    let meta: serde_json::Value =
        serde_json::from_str(&meta_str).unwrap_or(serde_json::Value::Null);
    let generated_at = meta["generated_at"].as_u64().unwrap_or(0);
    let (stale_dependencies, dependencies_unread) =
        match stale_dependencies(root, &index_dir, generated_at) {
            Ok(stale) => (stale, None),
            Err(why) => (Vec::new(), Some(format!("{why:#}"))),
        };
    IndexStatusReport {
        index_present: true,
        index_source: source,
        index_path: source.map(|_| index_dir.display().to_string()),
        meta_present: true,
        built_at: Some(generated_at),
        built: Some(unix_to_date_str(generated_at)),
        model: Some(meta["model_name"].as_str().unwrap_or("unknown").to_string()),
        embedding_dim: Some(meta["embedding_dim"].as_u64().unwrap_or(0)),
        node_count: Some(meta["node_count"].as_u64().unwrap_or(0)),
        row_count: Some(
            meta["row_count"]
                .as_u64()
                .or_else(|| meta["node_count"].as_u64())
                .unwrap_or(0),
        ),
        stale_nodes: stale_corpus_files(root, source, &meta, generated_at),
        stale_dependencies,
        dependencies_unread,
    }
}

/// Installed dependencies the index at `index_dir` does not hold as installed (#2349).
///
/// [`stale_corpus_files`] looks under `.yidam/corpus` and nowhere else, so before this an index
/// was reported current after `tonpa update`, and `retrieve` served a dependency's old text
/// with no notice. What is installed is `deps::resolved` and `tonpa.lock`; what the index
/// holds is [`TONPA_SIDECAR`]. A fetched dependency, pinned paths among them, compares the
/// lock's digest with the pins its rows carried, which reads no file. A live path dependency
/// has no pin, so any file under its corpus written after the build counts, the mtime rule
/// this corpus's own files fall back to.
///
/// Empty when `merge_imported_index` is off: `retrieve` then reads no dependency row. An error
/// when `tonpa.toml` or `tonpa.lock` does not load, which the caller says beside the rest of the
/// report and does not fail on.
fn stale_dependencies(
    root: &Path,
    index_dir: &Path,
    generated_at: u64,
) -> Result<Vec<StaleDependency>> {
    if !crate::deps::merges_imported_index(root)? {
        return Ok(Vec::new());
    }
    let installed = crate::deps::resolved(root)?;
    let digests = crate::deps::locked_digests(root)?;
    let recorded: Option<std::collections::BTreeMap<String, IndexedDependency>> =
        std::fs::read_to_string(index_dir.join(TONPA_SIDECAR))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
    let stale = |name: &str, reason| StaleDependency {
        name: name.to_string(),
        reason,
    };
    let Some(recorded) = recorded else {
        // Built before the sidecar. With no `tonpa.arrow` it holds no dependency row, so every
        // installed one is unindexed; with one, it cannot say whose rows they are.
        let reason = match index_dir.join("tonpa.arrow").exists() {
            true => "unrecorded",
            false => "not_indexed",
        };
        return Ok(installed.iter().map(|d| stale(&d.name, reason)).collect());
    };
    let mut out: Vec<StaleDependency> = Vec::new();
    for dep in &installed {
        let Some(indexed) = recorded.get(&dep.name) else {
            out.push(stale(&dep.name, "not_indexed"));
            continue;
        };
        let behind = match dep.kind {
            crate::deps::DependencyKind::Fetched => {
                let want = digests.get(&dep.name);
                indexed.pins.len() != 1 || indexed.pins.iter().next() != want
            }
            crate::deps::DependencyKind::Path => {
                count_stale_corpus_files(&dep.corpus_dir, generated_at) > 0
            }
        };
        if behind {
            out.push(stale(&dep.name, "behind"));
        }
    }
    for name in recorded.keys() {
        if !installed.iter().any(|d| &d.name == name) {
            out.push(stale(name, "uninstalled"));
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// The prose, rendered *from* the report, so the two cannot say different things.
pub(crate) fn render_index_status(r: &IndexStatusReport, now: u64) -> String {
    if !r.index_present {
        return "_Index not initialized. Run `yidam index build` to build._".to_string();
    }
    if !r.meta_present {
        return "Index present — no metadata file found.".to_string();
    }
    let generated_at = r.built_at.unwrap_or(0);
    let date_str = r.built.clone().unwrap_or_default();
    let age_str = humanize_age(now.saturating_sub(generated_at));
    let body = render_index_body(r, &date_str, &age_str);
    match (r.index_source, &r.index_path) {
        (Some("shared"), Some(path)) => format!(
            "{body}\nSource:       the main worktree's index at {path} (this worktree has none)"
        ),
        _ => body,
    }
}

fn render_index_body(r: &IndexStatusReport, date_str: &str, age_str: &str) -> String {
    if r.stale_nodes > 0 || !r.stale_dependencies.is_empty() {
        let mut lines = vec![format!("Vector index: built {date_str} ({age_str})")];
        if r.stale_nodes > 0 {
            let stale = r.stale_nodes;
            lines.push(format!(
                "Stale nodes:  {stale} corpus instance(s) added or modified since last build"
            ));
        }
        // A dependency's text reaches the index through `embed`, so its remedy names both.
        let action = match r.stale_dependencies.is_empty() {
            true => "run `yidam index build` to refresh",
            false => {
                let named: Vec<String> =
                    r.stale_dependencies.iter().map(|d| d.describe()).collect();
                lines.push(format!("Dependencies: {}", named.join(", ")));
                "run `yidam embed && yidam index build` to refresh"
            }
        };
        lines.push(format!("Action:       {action}"));
        lines.join("\n")
    } else {
        format!(
            "Vector index: built {date_str} ({age_str}), up-to-date\n\
             Model:        {} ({} dims)\n\
             Nodes:        {} ({} passage(s))",
            r.model.clone().unwrap_or_default(),
            r.embedding_dim.unwrap_or(0),
            r.node_count.unwrap_or(0),
            r.row_count.unwrap_or(0)
        )
    }
}

/// What the committed block holds — and it is not [`render_index_status`].
///
/// Every field that render carries is a fact about one working tree: whether the directory
/// exists, when the binary that built it ran, how many corpus files have been touched since.
/// None of it is in any commit, and `yidam regen --check` gates this block. Writing the live
/// verdict here made the gate's exit code a property of the machine running it (#895) — green
/// in CI, which never has an index, and red on a contributor who had built one.
///
/// So the block says the one thing about the index that *is* true of every checkout: that this
/// is not where the answer lives. A constant rather than a removal, because a removal leaves a
/// block behind in every corpus that already has one — refreshed by nothing and checked by
/// nothing, which is the state #831 exists to have ended. `yidam regen` rewrites this one in
/// place, so a corpus upgrades by running the command the gate already prescribes.
///
/// The live verdict is not lost. It goes to stdout below, to `--format json`, and to the two
/// commands whose whole business is the current machine — `yidam doctor`'s `index` check and
/// `yidam due`'s index row, both of which call [`index_status_data`] rather than re-deriving it.
const COMMITTED_INDEX_BLOCK: &str =
    "_The vector index is a build artifact and is in no commit — whether one exists, and how \
     stale it is, is a fact about a working tree rather than about this revision. Run \
     `yidam index status` for this machine's answer, or `yidam doctor` for it alongside the \
     rest._";

pub fn index_status(root: Option<&std::path::Path>, format: crate::report::Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let data = index_status_data(&root);
    if let Some(why) = &data.dependencies_unread {
        crate::stderr::log_line!("the index's dependencies were not compared: {why}");
    }
    if format.is_json() {
        return crate::report::emit(&root, data);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_else(|_| data.built_at.unwrap_or(0));
    // Live to the terminal, where being current is the point. `emit` is suppressed under
    // `--check`, so the measured verdict reaches no gated artifact.
    crate::regen::emit(&render_index_status(&data, now));

    let corpus = yidam_corpus_dir(&root);
    update_file_regen(
        &corpus.join("README.md"),
        "yidam index-status",
        COMMITTED_INDEX_BLOCK,
    )?;
    update_file_regen(
        &root.join("crates").join("README.md"),
        "yidam index-status",
        COMMITTED_INDEX_BLOCK,
    )
}

/// Corpus files changed since the index was built.
///
/// For a shared index, by commit: every file in a linked worktree was written when the
/// worktree was checked out, after the main index was built, so by mtime a fresh worktree has
/// changed all of them (RFC-0069).
///
/// For a local index, by commit *and* by mtime (#2064). By mtime alone, a file restored byte
/// for byte, or rewritten by a branch switched away and back, counted as changed. By commit
/// alone, a file the index was built from while it was uncommitted counted as changed until
/// the next build. So a file counts when it differs from the indexed commit and was written
/// after the build, or is gone. A file that differs and was not written since is what the
/// index read; a file written since that matches the commit is what the index read too.
///
/// By mtime as before wherever git cannot answer: no `indexed_commit`, a commit this
/// repository no longer has, or a corpus that is not a git repository.
fn stale_corpus_files(
    root: &Path,
    source: Option<&str>,
    meta: &serde_json::Value,
    generated_at: u64,
) -> usize {
    let by_commit = match (source, meta["indexed_commit"].as_str()) {
        (Some("shared"), Some(commit)) => crate::index_source::corpus_changed_since(root, commit),
        (_, Some(commit)) => {
            crate::index_source::corpus_paths_changed_since(root, commit).map(|paths| {
                paths
                    .iter()
                    .filter(|p| written_since(&root.join(p), generated_at))
                    .count()
            })
        }
        _ => None,
    };
    by_commit.unwrap_or_else(|| count_stale_corpus_files(&yidam_corpus_dir(root), generated_at))
}

/// Was `path` written after `generated_at`, or is it gone? A deletion has no mtime to read, and
/// an index that still holds the file is behind either way.
fn written_since(path: &Path, generated_at: u64) -> bool {
    match std::fs::metadata(path) {
        Err(_) => true,
        Ok(m) => modified_after(m.modified(), generated_at),
    }
}

fn modified_after(modified: std::io::Result<std::time::SystemTime>, generated_at: u64) -> bool {
    modified
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() > generated_at)
        .unwrap_or(false)
}

fn count_stale_corpus_files(corpus: &Path, generated_at: u64) -> usize {
    if !corpus.exists() {
        return 0;
    }
    walkdir::WalkDir::new(corpus)
        .into_iter()
        .filter_entry(crate::walk::not_git)
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            e.metadata()
                .map(|m| modified_after(m.modified(), generated_at))
                .unwrap_or(false)
        })
        .count()
}

// Civil (Gregorian) date string from a Unix timestamp, via `crate::dates::civil_from_days`.
pub(crate) fn unix_to_date_str(ts: u64) -> String {
    let (y, m, d) = crate::dates::civil_from_days(ts as i64 / 86400);
    format!("{y:04}-{m:02}-{d:02}")
}

fn humanize_age(secs: u64) -> String {
    if secs < 3600 {
        format!("{} minute(s) ago", secs / 60)
    } else if secs < 86400 {
        format!("{} hour(s) ago", secs / 3600)
    } else {
        format!("{} day(s) ago", secs / 86400)
    }
}

/// `yidam status`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct StatusArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl StatusArgs {
    /// Run `yidam status` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| status(self.root.as_deref(), self.format.value))
    }
}

/// `yidam index status`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct IndexStatusArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl IndexStatusArgs {
    /// Run `yidam index status` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| index_status(self.root.as_deref(), self.format.value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One tree read on two days gives one block (#3180), and the count on the terminal and in
    /// the report moves, which is what shows that the second day reached it. Both ways an entry
    /// is dated are here: by its own `retrieved:`, and by the commit that last touched it.
    #[test]
    fn the_block_is_the_same_on_a_later_day() {
        use crate::git::fixture;
        use crate::report::Format;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fixture::init(root);
        fixture::write(
            root,
            ".yidam/corpus/concept/a.yml",
            "class: concept\nlabel: A\n",
        );
        fixture::write(
            root,
            ".yidam/catalog/declared.md",
            "---\nname: declared\nretrieved: 2026-01-01\nttl_days: 30\n---\n\n# Declared\n",
        );
        fixture::write(
            root,
            ".yidam/catalog/committed.md",
            "---\nname: committed\nttl_days: 60\n---\n\n# Committed\n",
        );
        fixture::commit_at(root, "genesis: two sources", fixture::FIXTURE_DATE);

        let on = |date: &str, format| {
            let day = crate::dates::days_from_civil_str(date).unwrap();
            render(&Corpus::open(root), format, false, Some(day)).unwrap()
        };
        let days = ["2026-01-02", "2026-02-15", "2027-01-01"];
        let text = days.map(|day| on(day, Format::Text));
        for (said, cell) in text.iter().zip(["", " · 1 expired", " · 2 expired"]) {
            assert_eq!(said.block, text[0].block);
            assert!(
                said.block.contains(" · 2 sources · claims "),
                "{}",
                said.block
            );
            assert_eq!(
                said.line,
                said.block.replace(" sources", &format!(" sources{cell}"))
            );
        }
        let counted = days.map(|day| on(day, Format::Json).report.unwrap().catalog_expired);
        assert_eq!(counted, [0, 1, 2]);
    }

    /// Every row of #2349's table: what is installed against what the index recorded.
    mod dependency_staleness {
        use super::*;
        use std::collections::BTreeMap;

        const BUILT: u64 = 1_800_000_000;

        /// A root with `hydro` fetched (locked at `00`) and `sib` a live path dependency, both
        /// installed, and an index directory with no sidecar yet.
        fn installed(tmp: &Path) -> std::path::PathBuf {
            crate::deps::test_lock::lock(tmp, &["hydro"]);
            let hydro = crate::paths::tonpa_dir(tmp).join("hydro");
            std::fs::create_dir_all(hydro.join("corpus")).unwrap();
            std::fs::write(hydro.join("manifest.yml"), "domain: hydro\n").unwrap();
            let sib = yidam_corpus_dir(&tmp.join("sib")).join("gauge");
            std::fs::create_dir_all(&sib).unwrap();
            std::fs::write(sib.join("a.yml"), "id: a\n").unwrap();
            stamp(&sib.join("a.yml"), BUILT - 100);
            std::fs::write(
                crate::paths::tonpa_config_path(tmp),
                "[dependencies.sib]\npath = \"sib\"\n",
            )
            .unwrap();
            let index = yidam_index_dir(tmp);
            std::fs::create_dir_all(&index).unwrap();
            index
        }

        fn stamp(path: &Path, secs: u64) {
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }

        fn record(index: &Path, entries: &[(&str, &[&str])]) {
            let map: BTreeMap<String, IndexedDependency> = entries
                .iter()
                .map(|(name, pins)| {
                    (
                        name.to_string(),
                        IndexedDependency {
                            pins: pins.iter().map(|p| p.to_string()).collect(),
                            nodes: 1,
                        },
                    )
                })
                .collect();
            std::fs::write(
                index.join(TONPA_SIDECAR),
                serde_json::to_string(&map).unwrap(),
            )
            .unwrap();
        }

        fn found(tmp: &Path, index: &Path) -> Vec<(String, &'static str)> {
            stale_dependencies(tmp, index, BUILT)
                .unwrap()
                .into_iter()
                .map(|d| (d.name, d.reason))
                .collect()
        }

        fn pair(name: &str, reason: &'static str) -> (String, &'static str) {
            (name.to_string(), reason)
        }

        #[test]
        fn an_index_recorded_at_the_installed_pins_is_current() {
            let tmp = tempfile::TempDir::new().unwrap();
            let index = installed(tmp.path());
            record(&index, &[("hydro", &["00"]), ("sib", &[])]);
            assert_eq!(found(tmp.path(), &index), []);
        }

        #[test]
        fn a_fetched_dependency_locked_at_another_digest_is_behind() {
            let tmp = tempfile::TempDir::new().unwrap();
            let index = installed(tmp.path());
            record(&index, &[("hydro", &["ff"]), ("sib", &[])]);
            assert_eq!(found(tmp.path(), &index), [pair("hydro", "behind")]);
            // Records from before the stamp carry no pin, and cannot vouch for one.
            record(&index, &[("hydro", &[]), ("sib", &[])]);
            assert_eq!(found(tmp.path(), &index), [pair("hydro", "behind")]);
        }

        #[test]
        fn a_path_dependency_edited_after_the_build_is_behind() {
            let tmp = tempfile::TempDir::new().unwrap();
            let index = installed(tmp.path());
            record(&index, &[("hydro", &["00"]), ("sib", &[])]);
            let node = yidam_corpus_dir(&tmp.path().join("sib")).join("gauge/a.yml");
            stamp(&node, BUILT + 100);
            assert_eq!(found(tmp.path(), &index), [pair("sib", "behind")]);
        }

        #[test]
        fn installed_after_the_build_is_not_indexed_and_removed_is_uninstalled() {
            let tmp = tempfile::TempDir::new().unwrap();
            let index = installed(tmp.path());
            record(&index, &[("hydro", &["00"]), ("gone", &["11"])]);
            assert_eq!(
                found(tmp.path(), &index),
                [pair("gone", "uninstalled"), pair("sib", "not_indexed")]
            );
        }

        #[test]
        fn an_index_from_before_the_sidecar_says_what_it_can() {
            let tmp = tempfile::TempDir::new().unwrap();
            let index = installed(tmp.path());
            assert_eq!(
                found(tmp.path(), &index),
                [pair("hydro", "not_indexed"), pair("sib", "not_indexed")]
            );
            std::fs::write(index.join("tonpa.arrow"), b"").unwrap();
            assert_eq!(
                found(tmp.path(), &index),
                [pair("hydro", "unrecorded"), pair("sib", "unrecorded")]
            );
        }

        #[test]
        fn nothing_is_reported_while_retrieval_ignores_dependencies() {
            let tmp = tempfile::TempDir::new().unwrap();
            let index = installed(tmp.path());
            std::fs::write(
                crate::paths::tonpa_config_path(tmp.path()),
                "[dependencies.sib]\npath = \"sib\"\n\n[index]\nmerge_imported_index = false\n",
            )
            .unwrap();
            assert_eq!(found(tmp.path(), &index), []);
        }

        #[test]
        fn status_and_its_prose_name_a_stale_dependency() {
            let tmp = tempfile::TempDir::new().unwrap();
            let index = installed(tmp.path());
            record(&index, &[("hydro", &["ff"]), ("sib", &[])]);
            std::fs::write(
                index.join("meta.json"),
                format!(r#"{{"generated_at": {BUILT}, "model_name": "m"}}"#),
            )
            .unwrap();
            let data = index_status_data(tmp.path());
            assert_eq!(data.stale_dependencies.len(), 1);
            let prose = render_index_status(&data, BUILT + 60);
            assert!(
                prose.contains("Dependencies: hydro (behind what is installed)"),
                "{prose}"
            );
            assert!(
                prose.contains("yidam embed && yidam index build"),
                "{prose}"
            );
            assert!(!prose.contains("up-to-date"), "{prose}");
        }
    }

    mod local_index_staleness {
        use super::*;
        use crate::git::fixture::{commit, git, git_out, init, write};

        const BUILT: u64 = 1_800_000_000;

        /// Set `rel`'s mtime to before or after the build, whatever the clock says.
        fn stamp(root: &Path, rel: &str, secs: u64) {
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            std::fs::File::options()
                .write(true)
                .open(root.join(rel))
                .unwrap()
                .set_modified(t)
                .unwrap();
        }

        fn stale(root: &Path, commit: Option<&str>) -> usize {
            let meta = match commit {
                Some(c) => serde_json::json!({ "indexed_commit": c }),
                None => serde_json::json!({}),
            };
            stale_corpus_files(root, Some("local"), &meta, BUILT)
        }

        /// A corpus with one committed node, indexed at its commit, every file older than the
        /// build.
        fn built(tmp: &Path) -> String {
            init(tmp);
            write(tmp, ".yidam/corpus/a/x.yml", "id: x");
            write(tmp, ".yidam/corpus/a/y.yml", "id: y");
            commit(tmp, "genesis: test");
            stamp(tmp, ".yidam/corpus/a/x.yml", BUILT - 100);
            stamp(tmp, ".yidam/corpus/a/y.yml", BUILT - 100);
            git_out(tmp, &["rev-parse", "--short", "HEAD"])
        }

        /// The issue's table, step for step (#2064).
        #[test]
        fn a_file_restored_byte_for_byte_has_not_changed() {
            let tmp = tempfile::tempdir().unwrap();
            let c = built(tmp.path());
            assert_eq!(stale(tmp.path(), Some(&c)), 0);

            write(tmp.path(), ".yidam/corpus/a/x.yml", "id: x\nedited: true");
            stamp(tmp.path(), ".yidam/corpus/a/x.yml", BUILT + 100);
            assert_eq!(stale(tmp.path(), Some(&c)), 1);

            git(tmp.path(), &["checkout", "--", ".yidam/corpus/a/x.yml"]);
            stamp(tmp.path(), ".yidam/corpus/a/x.yml", BUILT + 200);
            assert_eq!(stale(tmp.path(), Some(&c)), 0);
            // By mtime, the count this replaced, the same tree reads as one change.
            assert_eq!(stale(tmp.path(), None), 1);
        }

        /// An index built while a file was uncommitted read that file as it is.
        #[test]
        fn a_file_uncommitted_at_the_build_and_untouched_since_has_not_changed() {
            let tmp = tempfile::tempdir().unwrap();
            let c = built(tmp.path());
            write(tmp.path(), ".yidam/corpus/a/x.yml", "id: x\nedited: true");
            stamp(tmp.path(), ".yidam/corpus/a/x.yml", BUILT - 50);
            write(tmp.path(), ".yidam/corpus/a/z.yml", "id: z");
            stamp(tmp.path(), ".yidam/corpus/a/z.yml", BUILT - 50);
            assert_eq!(stale(tmp.path(), Some(&c)), 0);

            stamp(tmp.path(), ".yidam/corpus/a/z.yml", BUILT + 50);
            assert_eq!(stale(tmp.path(), Some(&c)), 1);
        }

        /// A commit since the build counts, and so does a deletion, which has no mtime.
        #[test]
        fn a_committed_change_and_a_deletion_both_count() {
            let tmp = tempfile::tempdir().unwrap();
            let c = built(tmp.path());
            write(tmp.path(), ".yidam/corpus/a/x.yml", "id: x\nedited: true");
            commit(tmp.path(), "refine: x");
            stamp(tmp.path(), ".yidam/corpus/a/x.yml", BUILT + 100);
            std::fs::remove_file(tmp.path().join(".yidam/corpus/a/y.yml")).unwrap();
            assert_eq!(stale(tmp.path(), Some(&c)), 2);
        }

        /// A commit git cannot find falls back to mtime rather than reading as nothing changed.
        #[test]
        fn an_unknown_commit_falls_back_to_mtime() {
            let tmp = tempfile::tempdir().unwrap();
            built(tmp.path());
            stamp(tmp.path(), ".yidam/corpus/a/x.yml", BUILT + 100);
            assert_eq!(stale(tmp.path(), Some("0000000")), 1);
            assert_eq!(stale(tmp.path(), Some(crate::git::UNKNOWN_COMMIT)), 1);
        }
    }

    #[test]
    fn unix_epoch_is_1970_01_01() {
        assert_eq!(unix_to_date_str(0), "1970-01-01");
    }

    #[test]
    fn known_date_2026_07_01() {
        // 2026-07-01 00:00:00 UTC
        assert_eq!(unix_to_date_str(1782864000), "2026-07-01");
    }

    /// What this function computed while Hinnant's algorithm was inlined here, kept verbatim
    /// so the fold onto [`crate::dates::civil_from_days`] has something to be differential
    /// against. Note the `u64` intermediates and the `if z >= 0` era: this copy and the one
    /// in `cmd::export` were arranged differently, which is exactly the shape that is right
    /// in one copy and wrong in the other.
    fn unix_to_date_str_before_the_fold(ts: u64) -> String {
        let z = ts as i64 / 86400 + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = (z - era * 146097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// 1970 → 2100 at 90,061-second steps: 45,525 timestamps, ~1.042 days apart. The stride
    /// is deliberately not a whole number of days, so it drifts through every month length,
    /// every leap year and the century rule rather than sitting on one phase of them.
    #[test]
    fn unix_to_date_str_is_unchanged_by_the_fold() {
        const STEP: u64 = 90_061;
        const SAMPLES: u64 = 45_525;
        for i in 0..SAMPLES {
            let ts = i * STEP;
            assert_eq!(
                unix_to_date_str(ts),
                unix_to_date_str_before_the_fold(ts),
                "diverged at unix {ts}"
            );
        }
    }

    /// The two call sites reached the day count by different routes — `(secs / 86400) as i64`
    /// in `cmd::export`, `ts as i64 / 86400` here — and the fold passes each through
    /// unchanged. Both parameters are `u64`, so the routes agree; this asserts that rather
    /// than leaving it on trust.
    #[test]
    fn the_two_day_count_routes_agree() {
        const STEP: u64 = 90_061;
        const SAMPLES: u64 = 45_525;
        for i in 0..SAMPLES {
            let ts = i * STEP;
            assert_eq!(
                (ts / 86400) as i64,
                ts as i64 / 86400,
                "diverged at unix {ts}"
            );
        }
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::{IndexStatusArgs, StatusArgs};

    #[derive(Parser)]
    struct StatusArgsHarness {
        #[command(flatten)]
        args: StatusArgs,
    }

    fn status_args(argv: &[&str]) -> Result<StatusArgs, clap::Error> {
        StatusArgsHarness::try_parse_from(std::iter::once("status").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn status_bare_reads_here_as_text() {
        let a = status_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn status_flags_land_in_their_own_fields() {
        let a = status_args(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn status_refuses_a_format_it_does_not_have() {
        let e = status_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[derive(Parser)]
    struct IndexStatusArgsHarness {
        #[command(flatten)]
        args: IndexStatusArgs,
    }

    fn index_status_args(argv: &[&str]) -> Result<IndexStatusArgs, clap::Error> {
        IndexStatusArgsHarness::try_parse_from(
            std::iter::once("index-status").chain(argv.iter().copied()),
        )
        .map(|h| h.args)
    }

    #[test]
    fn index_status_bare_reads_here_as_text() {
        let a = index_status_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn index_status_flags_land_in_their_own_fields() {
        let a = index_status_args(&["--format", "json", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.format.value.is_json());
    }

    #[test]
    fn index_status_refuses_a_format_it_does_not_have() {
        let e = index_status_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
