// No `unwrap` or `expect` in production code without a stated reason (#1631). Each remaining
// site carries `#[expect(clippy::…, reason = "…")]` saying why it cannot be a `?`; a new one
// fails clippy, which is the gate, and a stale one fails it too. Under `cfg(test)` the two
// lints are not denied, so the expectations are unfulfilled there by construction: allowed
// below rather than repeated as `cfg_attr` on every site. `[lints.clippy]` is not used
// because it also reaches every test target, where unwrapping is the idiom.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![cfg_attr(test, allow(unfulfilled_lint_expectations))]

use anyhow::Result;
use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use std::sync::LazyLock;

mod help;

/// What this binary is, in one line: version, build commit, and compiled features.
///
/// Every correctness story here rests on the binary matching the commit pinned in
/// `.yidam.toml`, and until now the binary could not be asked which one it was —
/// `yidam --version` was refused as an unexpected argument. A repository whose shell
/// resolved a `yidam` from somewhere else had no way to find out except by reading a
/// report's JSON envelope, which is the wrong place to look and the wrong time to learn.
///
/// The features matter as much as the commit. A light `reports` build does not carry
/// `tonpa` or `index-build`, so "command not found" and "this binary cannot do that"
/// are different diagnoses that used to look identical.
///
/// A `static` because clap wants a `&'static str` and the feature list is only knowable
/// once, at startup.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    let b = yidam::report::YidamBlock::current();
    format!("{} ({}) [{}]", b.version, b.commit, b.features.join(" "))
});

#[derive(Parser)]
#[command(
    name = "yidam",
    about = "Corpus analysis and index CLI for yidam-derived repositories",
    version = VERSION.as_str(),
    // `yidam` alone asks what this tool is, and the answer is the short listing. Without
    // this the same invocation is an error about a missing subcommand — which it is, but
    // that is not what the person wanted to know.
    arg_required_else_help = true,
    // `command` became an `Option` so `--help-all` could be an invocation of its own, and
    // clap reads that as `[COMMAND]` — a subcommand you may omit. You may not: omitting it
    // prints help and exits 2. The usage line said `<COMMAND>` before and was already
    // silent about `-h` and `-V`, which are the same kind of exception `--help-all` is.
    override_usage = "yidam [OPTIONS] <COMMAND>"
)]
struct Cli {
    /// List every command, grouped — not just the ones a session usually needs
    #[arg(long = "help-all")]
    help_all: bool,
    /// `Option` only because `--help-all` is an invocation with no subcommand in it.
    /// `arg_required_else_help` is what keeps `None` from meaning "nothing was asked for".
    #[command(subcommand)]
    command: Option<Command>,
}

/// The parser, with the flat subcommand list replaced by one of `help`'s renderings.
///
/// Built in two passes because the listing is rendered from the names and `about` strings
/// of the subcommands this binary compiled — which are only knowable from a built
/// [`clap::Command`]. The first pass is read; the second carries the result as
/// `after_help`. clap is asked for the descriptions rather than told them, so no
/// description exists twice.
///
/// `listing` is [`help::render_short`] for `--help` and [`help::render`] for `--help-all`.
/// The parser is the same either way — only what its help prints differs — so there is one
/// place where the subcommand set is read and no way for the two answers to be taken from
/// different builds.
fn command_with(listing: fn(&[(String, String)]) -> String) -> clap::Command {
    let base = Cli::command();
    let subcommands: Vec<(String, String)> = base
        .get_subcommands()
        .filter(|c| !c.is_hide_set() && c.get_name() != "help")
        .map(|c| {
            (
                c.get_name().to_string(),
                c.get_about().map(|a| a.to_string()).unwrap_or_default(),
            )
        })
        .collect();
    base.help_template(help::TEMPLATE)
        .after_help(listing(&subcommands))
}

/// The parser as every invocation but `--help-all` sees it.
fn command() -> clap::Command {
    command_with(help::render_short)
}

#[derive(Subcommand)]
enum Command {
    /// Repository overview: nodes, open questions, catalog, index freshness, phases.
    ///
    /// Prints the `<!-- REGEN: yidam status -->` block of the repository's README, and writes
    /// nothing; `yidam regen status` writes it.
    Status(yidam::StatusArgs),
    /// List the corpus's unresolved questions, newest first.
    ///
    /// Prints the `<!-- REGEN: yidam open-questions -->` block of the repository's README, and writes
    /// nothing; `yidam regen open-questions` writes it.
    #[command(name = "open-questions")]
    OpenQuestions(yidam::OpenQuestionsArgs),
    /// Index every corpus node by class, with its label and link count.
    ///
    /// Prints the `<!-- REGEN: yidam corpus-index -->` block of the repository's README, and writes
    /// nothing; `yidam regen corpus-index` writes it.
    #[command(name = "corpus-index")]
    CorpusIndex(yidam::CorpusIndexArgs),
    /// Check an embedding provider against an index's reproducibility contract
    #[command(name = "index-verify")]
    IndexVerify(yidam::IndexVerifyArgs),
    /// Report whether the vector index is present, and how stale it is against the corpus.
    ///
    /// Prints the `<!-- REGEN: yidam index-status -->` block of the repository's README, and writes
    /// nothing; `yidam regen index-status` writes it.
    #[command(name = "index-status")]
    IndexStatus(yidam::IndexStatusArgs),
    /// Audit catalog sources: which are cited by the corpus, and which are not.
    ///
    /// Prints the `<!-- REGEN: yidam catalog-audit -->` block of the repository's README, and writes
    /// nothing; `yidam regen catalog-audit` writes it.
    #[command(name = "catalog-audit")]
    CatalogAudit(yidam::CatalogAuditArgs),
    /// Follow a catalog entry's declared address and record what came back.
    ///
    /// Fetches the bytes, files them in the local vault cache under their content address,
    /// appends an `artifacts:` record to the entry, and commits it as `refresh:`.
    ///
    /// It stops there, and the boundary is RFC-0026's: a run authors operational commits
    /// directly and never authors a node. Turning a payload into concepts is `establish:`,
    /// which is a person's act. Uploading to a remote store is `yidam vault push`.
    ///
    /// `kind: file` locations need no network. `url` and `url_template` need the
    /// `catalog-fetch` feature, which is in the default build.
    #[command(name = "catalog-fetch")]
    CatalogFetch(yidam::CatalogFetchArgs),
    /// Take the readings each catalog artifact still lacks: a PDF's text, or a pack's extract.
    ///
    /// Reads the artifact from the local vault cache, files the reading there under its own
    /// content address, records that digest, its media type and what took it under the
    /// artifact's record in `readings:`, and commits it as `extract:`. Lint compares a
    /// quotation of a PDF with its text reading and never runs an extractor itself.
    ///
    /// An artifact fetched from an identifier whose source pack declares an `extract`
    /// transform is read by that transform. Running one needs the `source-transforms`
    /// feature, which is outside the default build; without it the artifact is reported as
    /// skipped. A reading already taken is kept. PDF extraction needs the `pdf-text`
    /// feature, which is in the default build.
    ///
    /// A file inside a zip is read when the location the zip was fetched from lists it under
    /// `members:`. It is unpacked into the cache under its own digest and recorded with
    /// `member:` and `by: unzip`.
    #[command(name = "catalog-extract")]
    CatalogExtract(yidam::CatalogExtractArgs),
    /// Read a dataset's table whole and print a draft of its `columns:` and `key:`.
    ///
    /// The entry is named by its stem or its path. Its one `file` location must be a tracked
    /// `.tsv` or `.csv`. Every row is read; each column's type, `required`, closed `values:` and
    /// a key are inferred, and each line carries the counts behind it as a comment. The draft is
    /// read back as a declaration and the rows held to it before it is printed; a draft `lint`
    /// would reject is refused instead. It writes nothing (RFC-0073).
    #[command(name = "catalog-profile")]
    CatalogProfile(yidam::CatalogProfileArgs),
    /// Retired: writes nothing, and the next release removes it.
    ///
    /// It rewrote a catalog entry's `used-by` list to match the citations. An entry no longer
    /// stores what cites it: `yidam catalog-audit` reports that from the citations, and
    /// `yidam migrate used-by` deletes the stored lists. It exits 0 with an empty
    /// `reconciled`, and says on stderr when an entry still declares a list.
    #[command(name = "catalog-reconcile")]
    CatalogReconcile(yidam::CatalogReconcileArgs),
    /// The gate table, from `.github/workflows/ci.yml`.
    ///
    /// Prints the `<!-- REGEN: yidam gates -->` block of the repository's README: every
    /// `run:` step of every job, in the order they run, with what switches a job on. Writes
    /// nothing; `yidam regen gates` writes it.
    Gates(yidam::GatesArgs),
    /// The reading routes, by occasion, from the vendored `routes.yml`.
    ///
    /// Prints the `<!-- REGEN: yidam routes -->` block of the repository's `AGENTS.md`: what
    /// every occasion reads, then each occasion's sections, then the reference list (RFC-0039).
    /// Writes nothing; `yidam regen routes` writes it.
    Routes(yidam::RoutesArgs),
    /// Index the domain agents in `.yidam/agents/`.
    ///
    /// Prints the `<!-- REGEN: yidam agents-index -->` block of the repository's README, and writes
    /// nothing; `yidam regen agents-index` writes it.
    #[command(name = "agents-index")]
    AgentsIndex(yidam::AgentsIndexArgs),
    /// Index the domain skills in `.yidam/skills/`.
    ///
    /// Prints the `<!-- REGEN: yidam skills-index -->` block of the repository's README, and writes
    /// nothing; `yidam regen skills-index` writes it.
    #[command(name = "skills-index")]
    SkillsIndex(yidam::SkillsIndexArgs),
    /// Index the domain-computer crates in `crates/`.
    ///
    /// Prints the `<!-- REGEN: yidam crates-index -->` block of the repository's README, and writes
    /// nothing; `yidam regen crates-index` writes it.
    #[command(name = "crates-index")]
    CratesIndex(yidam::CratesIndexArgs),
    /// Index the domain-computer packages in `packages/`.
    ///
    /// Prints the `<!-- REGEN: yidam packages-index -->` block of the repository's README, and writes
    /// nothing; `yidam regen packages-index` writes it.
    #[command(name = "packages-index")]
    PackagesIndex(yidam::PackagesIndexArgs),
    /// Report the freshness of `.yidam/bundle.yiz` against the corpus it was built from.
    ///
    /// Prints the `<!-- REGEN: yidam bundle-status -->` block of the repository's README, and writes
    /// nothing; `yidam regen bundle-status` writes it.
    #[command(name = "bundle-status")]
    BundleStatus(yidam::BundleStatusArgs),
    /// Print the README's `vault-status` block — `yidam vault status` probes the stores
    ///
    /// One character from `yidam vault status`, which answers "is my vault set up?" by asking
    /// the stores. This prints the `<!-- REGEN: yidam vault-status -->` block of the
    /// repository's README, the arrangement every clone shares, and writes nothing;
    /// `yidam regen vault-status` writes it.
    ///
    /// Reads committed files only — never the local cache, and never the network — because a
    /// generated block that varied by machine could not be checked.
    #[command(name = "vault-status")]
    VaultStatus(yidam::VaultStatusArgs),
    /// Is this setup sound? One screen of checks, each with a verdict and a remedy.
    ///
    /// Read-only and offline. Exits nonzero when something is wrong now; warnings — no
    /// index, an old pin — are reported and do not affect the exit code unless `--strict`.
    Doctor(yidam::DoctorArgs),
    /// What is due? The nine clocks, read together, on a schedule.
    ///
    /// Index staleness, a catalog entry's TTL, how long a question has gone unanswered,
    /// how long a phase has been in flight, which nodes cite a source that has since
    /// changed, which questions put to another corpus were asked at a stale pin, which
    /// members of a declared list no instance covers, how many releases the template has
    /// cut past the pin, and which dates a node carries are near. None said it was time.
    ///
    /// **What is due is not what is wrong.** A corpus with three expired sources is not
    /// unhealthy, it is owed — so this exits zero however much is due, and `yidam doctor`
    /// remains the report that answers whether anything is broken. `--strict` exits
    /// nonzero, for a scheduled job that wants a signal.
    ///
    /// Every interval is declared by the corpus, never compiled in: `[catalog] ttl_days`
    /// for sources, `[[due.coverage]]` for lists, `[[due.dates]]` for dates, `[due]` for the
    /// rest. A clock with no interval reports it and never comes due. Read-only, and offline
    /// but for one bounded `git ls-remote` against the template's origin.
    Due(yidam::DueArgs),
    /// Where is this repository in its loop, and what is the next act?
    ///
    /// One report in four halves: what is **owed** (`due`'s nine clocks), what is **in
    /// flight** (the unsettled inquiry refs `phases` lists), what is **blocked** (what
    /// `lint`'s ratchet and `graph-check` would fail on today), and what is **next**.
    ///
    /// It composes and does not compute: every number is read from the command that already
    /// owns it, so this report and its sources cannot come to disagree.
    ///
    /// **The order under `next` is this command's — blocked, owed, in flight, practice — and
    /// not a kuten's.** No kuten profile declares a phase order; what one declares is a *set*
    /// of phase types and the kind of question the practice presses toward, and those are
    /// named as what they are. A repository holding no kuten gets the other three halves and
    /// is told that one needs a declaration.
    ///
    /// **Being owed is not being broken.** This exits zero however much is owed; `--strict`
    /// exits nonzero, for a scheduled job that wants a signal. `yidam doctor` answers what is
    /// wrong and `yidam lint` is the gate. Offline, and it writes nothing but `--record`'s
    /// round record, which is local, gitignored state under `.yidam/loop/`.
    Cycle(yidam::CycleArgs),
    /// Run one of the loop's Claude Code hooks: `session-start` or `stop`.
    ///
    /// Installed into `.claude/settings.json` by the scaffold and by `yidam migrate`, and not
    /// often run by hand. `session-start` prints `cycle --brief`, which Claude Code adds to the
    /// session's context, and records the round. `stop` records the round the turn ended on
    /// and, when anything moved, prints a `systemMessage` saying what. A stop whose checkout
    /// matches the last round's fingerprint reads nothing.
    ///
    /// **Always exits zero**, and prints nothing outside a corpus or on any failure: a hook
    /// never fails the session. It writes only the round record, local gitignored state
    /// under `.yidam/loop/`.
    Hook(yidam::HookArgs),
    /// Refresh every REGEN block in one pass, or one generator's — `regen status`.
    ///
    /// The one command that writes a `<!-- REGEN -->` block. Each generator it runs —
    /// `status`, `corpus-index`, `gates` and the rest — is also a command of its own, and run
    /// that way it only prints, naming on stderr any block it found stale (#2445).
    Regen(yidam::RegenArgs),
    /// Rename a corpus node or a catalog entry, rewriting every edge into it
    Rename(yidam::RenameArgs),
    /// Change an ontology and every instance that adopted it, as one event
    ///
    /// A class definition cannot be corrected in place once the class contract gates:
    /// editing it puts every instance in violation until each is fixed by hand. These
    /// subcommands do both halves together and write a record of what they touched.
    ///
    /// `references` is the one that migrates data rather than the ontology over it, and it
    /// belongs here for the same reason: one mechanical rewrite across hundreds of files,
    /// under one commit subject, with a record of what it refused.
    Migrate(yidam::MigrateArgs),
    /// Measure the committed goal set: anchored traversal against flat retrieval
    Bench(yidam::BenchArgs),
    /// Report where each class and its instances have parted: what is authored and not declared, and declared and not used
    ///
    /// Read-only, and it exits zero whatever it finds. For each class it lists the
    /// relationships its instances author that the class does not declare, with how many
    /// commits each has stood undeclared; the edges it declares that no link exercises; and
    /// the properties it declares that no instance carries. `lint` is silent about the first
    /// under `edge_policy: characteristic`, by design. This counts what `lint` may not refuse.
    Fit(yidam::FitArgs),
    /// Search corpus nodes, fusing vector and keyword rankings — as `serve --mcp` does, in a shell
    ///
    /// Degrades to keyword search, saying why, when there is no index or this build cannot
    /// read one. `--corpora` reaches the other corpora sharing the vector index
    /// `[index.remote]` names; every result says which corpus it came from.
    Retrieve(yidam::RetrieveArgs),
    /// Execute a typed path over the resolved graph — `reach -measured-by-> gage`
    ///
    /// `--paths FROM TO` prints the typed paths that connect two nodes instead, each one a
    /// query that has been run and returns TO.
    Query(yidam::QueryArgs),
    /// Build a context pack for one goal — a query's full answer, filled to a token budget,
    /// with an account of what did not fit
    Pack(yidam::PackArgs),
    /// Say which of a question's words the corpus names — before the question is asked
    ///
    /// Looks each content word up in the corpus's classes, properties, relationships, node
    /// labels and slugs, as `serve --mcp`'s `covers` tool does. Advisory: exits 0 whether or not
    /// every word is found, and a pass does not mean the question is answerable.
    Covers(yidam::CoversArgs),
    /// Quote what a query would cost before running it — nodes matched, and what each
    /// projection would run to in characters and approximate tokens
    Estimate(yidam::EstimateArgs),
    /// Count what a query matches, and keep that number in prose current — `count district`
    ///
    /// A figure worth publishing twice — in the graph, where it is computed, and in a
    /// sentence, where it is remembered — should be computed once. With a query, this prints
    /// the number the graph holds. With none, it reads every
    /// `<!-- REGEN: yidam count <query> -->44<!-- /REGEN -->` block in the tracked markdown
    /// set, including the ones sitting mid-sentence, which is the form RFC-0043 added the
    /// marker contract for, and names on stderr each one that is stale. `yidam regen count`
    /// writes them.
    ///
    /// A query that does not typecheck refuses its block and exits 1. It never writes a `0`:
    /// a query that cannot run has not counted zero of anything.
    Count(yidam::CountArgs),
    /// Quote a computed signal in prose and keep it current — `signal finding/x share`
    ///
    /// A calculator writes a value to `.yidam/computed/`, and a sentence quotes it. With a node
    /// reference and a signal name, this prints the value the computed file holds. With
    /// nothing, it reads every `<!-- REGEN: yidam signal … -->0.75<!-- /REGEN -->` block in
    /// the tracked markdown and node files and names on stderr each one that is stale;
    /// `yidam regen signal` writes them (RFC-0058). In a node file a block may name the signal
    /// alone, and reads the node's own row.
    ///
    /// The modifiers `percent`, `places=N` and `grouped` follow the name. A block that does not
    /// resolve keeps what it holds, is named, and exits 1.
    Signal(yidam::SignalArgs),
    /// Report the corpus graph: nodes, resolved edges, and the classes that license them
    Graph(yidam::GraphArgs),
    /// Show the neighbourhood of one node — the traversal `serve --mcp` performs
    Neighbors(yidam::NeighborsArgs),
    /// The graph gate CI runs: orphans, broken links, missing labels.
    ///
    /// Read-only. Exits nonzero when the graph does not hold together.
    #[command(name = "graph-check")]
    GraphCheck(yidam::GraphCheckArgs),
    /// List the decision records in `.yidam/decisions/`, newest first.
    ///
    /// Prints the `<!-- REGEN: yidam decisions-log -->` block of `.yidam/decisions/README.md`,
    /// and writes nothing; `yidam regen decisions-log` writes it, when that file carries one.
    #[command(name = "decisions-log")]
    DecisionsLog(yidam::DecisionsLogArgs),
    /// Show corpus node and edge changes between two git refs
    Diff(yidam::DiffArgs),
    /// Ask what a code diff names that the ontology does not (RFC-0021).
    ///
    /// Read-only, and it never gates: every finding is a question about the corpus, and
    /// the answer — a new class, or a decision not to have one — is an author's.
    ///
    /// The range is optional, as `log`'s is and unlike `diff`'s, and defaults to the
    /// merge-base with `main` (or `master`) — this branch's worth of work. #389 settled
    /// that on the argument the original copy of `diff`'s required range did not consider:
    /// `diff` compares two corpus states and neither is privileged, while this asks what
    /// *this branch* named that the ontology has not, and that has an obvious range.
    ///
    /// Where that range would be empty — on the baseline itself, or with no baseline at
    /// all — it refuses rather than reporting nothing, because nothing is what it also
    /// prints when your branch is genuinely clean.
    #[command(name = "check-diff")]
    CheckDiff(yidam::CheckDiffArgs),
    /// Bundle ontology, corpus, skills, decisions, and vector index into .yidam/bundle.yiz
    /// (backwards-compatible alias for `export --format bundle`)
    Bundle(yidam::BundleArgs),
    /// Export the domain model in the specified format
    Export(yidam::ExportArgs),
    /// Extract embedding text from corpus instances to .yidam/embeddings/
    Embed(yidam::EmbedArgs),
    /// Build the vector index from embeddings, as Arrow IPC every reader decodes
    #[command(name = "index-build")]
    IndexBuild(yidam::IndexBuildArgs),
    /// Put the embedding model where this corpus reads it, from a directory or by download
    ///
    /// For a machine that cannot reach Hugging Face: copy a model cache from one that can, and
    /// `model fetch --from` seeds it here. `retrieve` answers by keyword until the model loads.
    Model(yidam::ModelArgs),
    /// Mirror the local vector index into the vector bucket declared in [index.remote]
    ///
    /// Writes every row `.yidam/index/` holds and deletes the ones this corpus no longer has.
    /// Never touches a record that is not this corpus's — the embedding contract, or another
    /// corpus sharing the index.
    #[command(name = "index-push")]
    IndexPush(yidam::IndexPushArgs),
    /// Write the smallest runnable corpus into the current repository
    ///
    /// A class per `--class`, an example node in each, and a catalog entry — five files
    /// by default, and they pass `graph-check` and `lint` as written. Every placeholder
    /// says what to replace it with. Derives nothing, reads no template, and does not
    /// commit: the first commit's `genesis:` subject names your domain, and only you
    /// know it.
    Init(yidam::InitArgs),
    /// Copy the yidam template into TARGET and initialise a fresh git repo
    Clone(yidam::CloneArgs),
    /// Overlay yidam infrastructure onto an existing git repo at TARGET
    Overlay(yidam::OverlayArgs),
    /// Scan git history and write a decision record into .yidam/decisions/
    /// for each epistemic commit (heuristic verb classification)
    Backfill(yidam::BackfillArgs),
    /// Show commit history classified as testimony or pipeline work
    Log(yidam::LogArgs),
    /// Open, run and settle a phase — the unit of bounded inquiry
    ///
    /// `prelude/PHASES.md` has specified a phase as a branch, a declared input state, a body
    /// of agent work and a `--no-ff` merge since before anything could hold one. `start`
    /// snapshots what the phase begins from, `run` records its steps as they complete so an
    /// interrupted phase is legible, and `settle` checks it produced outputs and drafts the
    /// merge. Nothing here merges anything: `phase:` is an epistemic verb and a person writes
    /// it.
    ///
    /// See docs/rfcs/0026-orchestrator-layer.md and docs/rfcs/0028-kuten-layer.md §3.
    Phase(yidam::PhaseArgs),
    /// Run the capability manifest on a cluster, with the run invariant as a permission
    ///
    /// `yidam run` holds *a run authors operational commits and only proposes epistemic
    /// ones* as a code path, which on one machine is enough. On a cluster the pod that
    /// computes is not the pod that lands, so the sentence is made into which pod holds the
    /// credential: `step` builds a commit it cannot land, `land` is the only command that
    /// writes a ref, `pin` and `admit` read. `workflow` writes the Argo manifest that
    /// arranges them.
    ///
    /// See docs/cluster-runs.md and docs/rfcs/0026-orchestrator-layer.md §7.
    Cluster(yidam::ClusterArgs),
    /// Show active inquiry phases (ma/* and rigpa/* branches)
    Phases(yidam::PhasesArgs),
    /// Reconstruct corpus health across the repository's whole history
    ///
    /// Every other report answers about now. This answers about the shape of the change,
    /// which is where a corpus that is quietly accumulating uncited nodes becomes visible.
    Replay(yidam::ReplayArgs),
    /// Serve the domain computer over a stdio protocol
    Serve(yidam::ServeArgs),
    /// Run corpus quality checks against the baseline ratchet
    Lint(yidam::LintArgs),
    /// Emit JSON Schema for the corpus shapes into .yidam/schemas/
    Schema(yidam::SchemaArgs),
    /// Inspect and validate samudaya/ seed files
    #[command(name = "samudaya-audit")]
    SamudayaAudit(yidam::SamudayaAuditArgs),
    /// Print the closed commit vocabulary, optionally checking one subject against it
    Vocabulary(yidam::VocabularyArgs),
    /// Read a set of derived repositories and report what they say about the prelude
    ///
    /// Points at one or more yidam-derived repositories and reports, per norm, how
    /// many of them kept it. The output is evidence about the *prelude*, not about
    /// any one corpus: a norm that every derivation fails is a finding about the
    /// norm, and the report is shaped so that reads off it directly.
    ///
    /// Read-only. Nothing is checked out, nothing is written, and it is safe
    /// against repositories somebody is working in. Exits zero however much lost —
    /// divergence is a question for a person, not a defect in this build.
    ///
    /// Two controls are applied and both are printed rather than divided out. A
    /// repository whose vendored prelude does not state a rule is reported as
    /// `vintage` and never as having broken it; members are ordered by authored
    /// commit count, with the count beside every row.
    ///
    /// Members are lettered rather than named, because most derived repositories
    /// are private and this report is written to be pasted somewhere. `--paths`
    /// opts back in.
    ///
    /// See docs/post-genesis-measurement.md for the hand-run this replaces.
    Cohort(yidam::CohortArgs),
    /// Invoke the declared capabilities that are stale and commit what they produced
    ///
    /// Reads `.yidam/capabilities.toml`, resolves the steps into dependency order, and
    /// for each one that is stale materializes its declared `reads` out of HEAD into a
    /// scratch directory, invokes it there, and lands what it wrote — plus a receipt
    /// naming the input commit and every digest — as one operational commit.
    ///
    /// Named with a step, it runs that step and everything the step declares it comes
    /// `after`, so a step is never invoked against an upstream that had not run. Named
    /// with nothing, it runs the whole manifest.
    ///
    /// A step whose input state matches its committed receipt is skipped rather than
    /// invoked, and the report says which and why. A capability that reads something the
    /// repository does not hold declares `ageing_days` and is re-run on that cadence; the
    /// interval is declared per capability and is never compiled into this binary.
    ///
    /// The declared verb decides where the commit goes. An operational verb advances the
    /// branch you invoked the run from; an epistemic one lands on `propose/<head>` and
    /// leaves your branch where it was, for a person to merge or delete. There is no way
    /// for a manifest or a policy to say otherwise, so no run advances the current branch
    /// with an epistemic commit. A step may not come `after` an epistemic one, because
    /// what that step writes is not on the branch a dependent would read.
    ///
    /// The step is invoked in a scratch tree and never in your checkout, so a run is safe
    /// mid-edit — and because the index is not touched either, your working tree is
    /// behind HEAD afterwards. The report says so and names the command that syncs it.
    ///
    /// See docs/rfcs/0026-orchestrator-layer.md for what a run may author and why.
    Run(yidam::RunArgs),
    /// Ask pinned peers one question and land their answers as a cited `?` question
    ///
    /// Reads `.yidam/gathers/<name>.toml`: a question, a one-step query in this corpus's
    /// own classes, the property that is the answer, and per peer a correspondence
    /// naming which of its classes and properties mean the same. The query is translated
    /// per peer and run against each installed, pinned bundle; every answer becomes a
    /// `cites:` entry quoting the peer verbatim at its commit.
    ///
    /// Lands one `? …` node — and one more per key the peers answer differently — as
    /// `open:` commits on `propose/gather/<name>/<head>`. Nothing is imported, no edge
    /// is drawn and no claim is merged. Every peer is reported: answered, empty,
    /// unaligned, refused (a live path dependency, or an unpinned or unlocked bundle),
    /// missing, or installed and not named. A repeat over unchanged peers writes nothing.
    ///
    /// See docs/rfcs/0026-orchestrator-layer.md §8.
    Gather(yidam::GatherArgs),
    /// Read a dependency's rules against a corpus, through a role it declares
    ///
    /// A role, `.yidam/roles/<role>/role.toml` in the rule corpus, declares abstract classes,
    /// properties and relationships, and the class whose nodes are its norms. Each norm's
    /// `selects` is a query in the role's words. A binding, `.yidam/intersections/<name>.toml`,
    /// says how a subject corpus fills the role. `run` translates each norm into the subject's
    /// names, runs it with `query`'s executor, and reports which nodes it applies to and what
    /// could not be asked. `check` gates the same, and every role against its fixtures.
    ///
    /// Writes nothing, except that `run <name> --land` commits the rows as a record under
    /// `.yidam/runs/intersect/<name>/`, each row with the files and pins it rests on.
    /// See docs/rfcs/0079-rules-read-another-corpus-through-a-role.md.
    Intersect(yidam::IntersectArgs),
    /// Run agent electors on a question and propose each position onto its seat
    ///
    /// Each seat declares its occupant in `.yidam/sangha/dispatch/<seat>.toml` on its own
    /// `ma/<seat>` branch: the model and version, the argv that runs it, the files it reads,
    /// and which of those are its operative configuration. Everything is read at the seat's
    /// tip. A seat is refused unless its `electors.md` row there already names the same
    /// `Model`, `Version` and `Config` — the registry is read, the run only corroborates it.
    ///
    /// The elector runs in a scratch tree holding what it declared, is handed `$YIDAM_SEAT`,
    /// `$YIDAM_QUESTION` and `$YIDAM_POSITION`, and may write only its position and its
    /// commitments file. The position and a receipt land as one `open:` (or `revise:`)
    /// commit on `propose/elector/<seat>/<question>/<tip>`, parented on the seat's tip.
    /// Nothing moves `ma/*`, transports a position, or resolves anything.
    ///
    /// Reports each seat and the `independence:` its rows derive — never a count of
    /// positions. Exits non-zero if any seat named was refused or failed.
    ///
    /// See docs/rfcs/0026-orchestrator-layer.md §9.
    Dispatch(yidam::DispatchArgs),
    /// Draft findings as proposed epistemic commits on a `propose/<head>` branch
    ///
    /// Turns findings that are failing the gate into commits a person reviews and
    /// merges, amends, or deletes. Three acts only — `open` records a finding's
    /// question against the node it is about, `withdraw` deletes a node this corpus
    /// declared over-collected via `[propose] withdraw_uncited_after`, and `close`
    /// retires a question this command opened whose finding is gone.
    ///
    /// Nothing merges itself and nothing synthesizes: no edge is drawn, no claim is
    /// re-tagged, and no node is authored. Writes git objects and one ref — the working
    /// tree, the index and HEAD are untouched, so it is safe to run mid-edit. `.yidam/`
    /// must be committed, because the findings are read from the working tree and the
    /// commits are built on HEAD.
    ///
    /// See docs/rfcs/0020-proposal-surface.md for why the surface is this small.
    Propose(yidam::ProposeArgs),
    /// Report what `serve --mcp` was asked, from the record `[serve] record` keeps
    ///
    /// Reads `.yidam/record/calls.jsonl` and answers the four questions it exists for: which
    /// calls came back empty, whether retrieval was served degraded, whether anything acted on
    /// a clock, and which tools were never called. A corpus that keeps no record is told so —
    /// *nothing was recorded* is not *nothing was asked*. Reads only, and exits 0 whatever the
    /// record says, unless `--fold` is passed.
    ///
    /// The file is gitignored. `--fold` counts its new lines into `.yidam/consumption.json` and
    /// commits that as one `refresh:` commit on the current branch. The report then reads both.
    /// The file is never truncated, so a line a server appends during the fold is kept.
    Record(yidam::RecordArgs),
    /// Report the sangha: electors, positions, and settled resolutions
    Sangha(yidam::SanghaArgs),
    /// Manage bundle dependencies in .yidam/tonpa/
    #[cfg(feature = "tonpa")]
    Tonpa(yidam::TonpaArgs),
    /// Keep artifacts by content address, in a local cache and a declared store
    ///
    /// The bytes a corpus rests on — a fetched source, a built index — are large, derived,
    /// or licensed, and git is the wrong place for all three. A vault holds them; the
    /// repository holds the record of which bytes, so losing a vault costs no claim.
    ///
    /// Not gated on a feature. Addressing, the cache and a `file://` store need no network,
    /// and the light build is the one that most needs to read a vault.
    Vault(yidam::VaultArgs),
    /// Compile, ask, and test the rules this repository writes about itself
    ///
    /// A gate's refusals are rules, and a rule compiled into this binary is one the corpus it
    /// governs cannot argue with. A policy is a committed file instead: git stores the rule,
    /// and this evaluates it.
    ///
    /// Not gated on a feature, and not for size. A build that cannot evaluate policy is a
    /// build that cannot refuse.
    Policy(yidam::PolicyArgs),
    /// Draft corpus nodes from material outside the corpus, on a proposal branch (#1675)
    ///
    /// `notes` reads a folder of Markdown notes and drafts a node of one class per note, and
    /// an edge per `[[wikilink]]` that names another note or an existing node. Every edge is
    /// `untyped-wikilink`, for `lint` to name, and no claim is tagged. The nodes land as one
    /// `migrate:` commit on `propose/import/<folder>/<head>`; the checkout is not touched.
    Import(yidam::ImportArgs),
    /// Find and add sources through the packs this repository resolves identifiers with (RFC-0048)
    ///
    /// A pack names a family of sources by identifier — `doi:…`, `pmc:…` — and says how each
    /// resolves to an address. A corpus writes its own in `.yidam/sources/` and vendors others
    /// by pinning them in `prelude_sources`. `check` holds both to the pack format offline, and
    /// is the CI gate for a pack the corpus wrote. `list` and `search` write nothing; `add` and
    /// `import` write draft catalog entries, `obtained: false`, as `catalog:` commits.
    Source(yidam::SourceArgs),
    /// Check the arguments this repository derives from its corpus (RFC-0045)
    ///
    /// A memo, dossier or finding under `[derive] paths` declares a `reach:` and `cites:`
    /// spans of corpus nodes. `check` holds it to the three rules for a claim leaving the
    /// repository: each span sits in one paragraph of the node it names, the tier is the
    /// weakest standing beneath them and must be one the reach admits, and every refusal a
    /// cited paragraph declares under `refuses:` is answered under `answers:`.
    Derive(yidam::DeriveArgs),
    /// Declare what this corpus's practice is aimed at, and read the corpus against it
    ///
    /// A repository declares what it is *about* and, until now, never what its work is
    /// *for*. A kuten is that declaration: vendored with the prelude, adopted by a decision
    /// record, and narrowing the loop without widening the model.
    ///
    /// With no subcommand it prints the `AGENTS.md` REGEN block — the one path a
    /// declaration has into what an agent reads at session start — and `yidam regen kuten`
    /// writes it. `check` reads; `adopt` writes the decision record.
    Kuten(yidam::KutenArgs),
    /// Print what this corpus has practiced, for `PRACTICE.md` — regenerated, never authored
    ///
    /// A corpus's practice is in its history (#287). This samples a handful of points across
    /// the authored history and reads each against the kuten that point's own tree held,
    /// in `kuten check`'s verdict vocabulary; where no kuten is held it describes conduct
    /// without a baseline and says so. Merges and `regen:` commits are outside the
    /// population, so the commit that carries the document is never counted by it.
    ///
    /// A repository with no `PRACTICE.md` has opted out: run directly, this prints the
    /// section that opts back in; under `yidam regen` it is a no-op. Run directly it writes
    /// nothing; `yidam regen practice` writes the block.
    Practice(yidam::PracticeArgs),
    /// Read a range of commits against the criteria this corpus declared
    ///
    /// The genesis rubric scores a repository's birth and fires once. Nothing said whether a
    /// *session's* work was any good except the gates, which say only whether it broke
    /// something. This reports one row per declared criterion, with the evidence each reading
    /// came from, and no overall number.
    ///
    /// The criteria come from the vendored kuten's `rubric` slot, or from the template's own
    /// where a repository holds no kuten — which is every repository today, and the report
    /// says whose selection it used.
    ///
    /// It writes nothing and exits zero however it reads: a kuten binds nobody, and a score
    /// that gated would be a gate decided by one. The single refusal is a range spanning a
    /// kuten revision, where there is no one set of criteria to answer with.
    Score(yidam::ScoreArgs),
}

/// The binary's exit code, and the only place this program calls [`std::process::exit`]
/// for a failure (#926).
///
/// A gate that ran and failed is not described here: [`yidam::report::GateFailed`] carries
/// no message because the report already printed one, in the format the caller asked for.
/// Writing `Error: gate failed` above a JSON envelope would put a second, unparseable answer
/// on stderr. Everything else gets what `fn main() -> Result<()>` used to print — anyhow's
/// `Error: {:?}`, then exit 1 — so no exit code and no message moved.
fn main() {
    if let Err(e) = run() {
        if e.downcast_ref::<yidam::report::GateFailed>().is_none() {
            eprintln!("Error: {e:?}");
        }
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = match command()
        .try_get_matches()
        .and_then(|m| Cli::from_arg_matches(&m))
    {
        Ok(cli) => cli,
        // clap says a subcommand was not recognized without saying who did not recognize
        // it, and the answer is often a binary older than the command, from somewhere the
        // caller did not mean. Name it before exiting; `--help` and `--version` are not
        // errors and take clap's own path.
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::InvalidSubcommand | ErrorKind::UnknownArgument
            ) =>
        {
            let _ = e.print();
            // clap's own last line is "For more information, try '--help'", and since #921
            // `--help` is the short list, not all of it. A reader sent there after mistyping
            // `vault-status` would not find it, and would read the short listing as the
            // whole tool. This is the one place the short listing can mislead, so it is the
            // one place that says where the rest are.
            if e.kind() == ErrorKind::InvalidSubcommand {
                eprintln!(
                    "note: `yidam --help-all` lists every command, not just the common ones."
                );
            }
            eprintln!("\n{}", yidam::running_binary_note());
            std::process::exit(2);
        }
        Err(e) => e.exit(),
    };
    // `--help-all` is answered before anything else, including the shadow check below: it is
    // a question about this binary's surface and not about any repository, and it is the
    // answer `--help` now points a reader at.
    if cli.help_all {
        command_with(help::render).print_help()?;
        return Ok(());
    }
    let Some(command) = cli.command else {
        // `arg_required_else_help` above means clap has already answered a bare `yidam`, so
        // reaching here would be a parser that stopped requiring what this match needs.
        // Printing the listing is the same thing the reader wanted either way.
        command().print_help()?;
        std::process::exit(2);
    };
    // Before doing any work, and for every subcommand: a `yidam` from elsewhere answering
    // for a repository that pins its own is the failure that reads as success.
    yidam::warn_if_shadowed();
    match command {
        Command::Status(args) => args.run(),
        Command::OpenQuestions(args) => args.run(),
        Command::CorpusIndex(args) => args.run(),
        Command::IndexVerify(args) => args.run(),
        Command::IndexStatus(args) => args.run(),
        Command::CatalogAudit(args) => args.run(),
        Command::CatalogFetch(args) => args.run(),
        Command::CatalogExtract(args) => args.run(),
        Command::CatalogProfile(args) => args.run(),
        Command::CatalogReconcile(args) => args.run(),
        Command::Gates(args) => args.run(),
        Command::Routes(args) => args.run(),
        Command::AgentsIndex(args) => args.run(),
        Command::SkillsIndex(args) => args.run(),
        Command::CratesIndex(args) => args.run(),
        Command::PackagesIndex(args) => args.run(),
        Command::BundleStatus(args) => args.run(),
        Command::VaultStatus(args) => args.run(),
        Command::Doctor(args) => args.run(),
        Command::Due(args) => args.run(),
        Command::Cycle(args) => args.run(),
        Command::Hook(args) => args.run(),
        Command::Regen(args) => args.run(),
        Command::Cohort(args) => args.run(),
        Command::Run(args) => args.run(),
        Command::Gather(args) => args.run(),
        Command::Intersect(args) => args.run(),
        Command::Dispatch(args) => args.run(),
        Command::Propose(args) => args.run(),
        Command::Rename(args) => args.run(),
        Command::Bench(args) => args.run(),
        Command::Fit(args) => args.run(),
        Command::Query(args) => args.run(),
        Command::Retrieve(args) => args.run(),
        Command::Pack(args) => args.run(),
        Command::Estimate(args) => args.run(),
        Command::Covers(args) => args.run(),
        Command::Count(args) => args.run(),
        Command::Signal(args) => args.run(),
        Command::Graph(args) => args.run(),
        Command::Neighbors(args) => args.run(),
        Command::GraphCheck(args) => args.run(),
        Command::DecisionsLog(args) => args.run(),
        Command::Diff(args) => args.run(),
        Command::CheckDiff(args) => args.run(),
        Command::Bundle(args) => args.run(),
        Command::Export(args) => args.run(),
        Command::Embed(args) => args.run(),
        Command::IndexBuild(args) => args.run(),
        Command::IndexPush(args) => args.run(),
        Command::Init(args) => args.run(),
        Command::Clone(args) => args.run(),
        Command::Overlay(args) => args.run(),
        Command::Backfill(args) => args.run(),
        Command::Log(args) => args.run(),
        Command::Phase(args) => args.run(),
        Command::Cluster(args) => args.run(),
        Command::Phases(args) => args.run(),
        Command::Replay(args) => args.run(),
        Command::Serve(args) => args.run(),
        Command::Lint(args) => args.run(),
        Command::Migrate(args) => args.run(),
        Command::Schema(args) => args.run(),
        Command::SamudayaAudit(args) => args.run(),
        Command::Record(args) => args.run(),
        Command::Sangha(args) => args.run(),
        Command::Vocabulary(args) => args.run(),
        #[cfg(feature = "tonpa")]
        Command::Tonpa(args) => args.run(),
        Command::Vault(args) => args.run(),
        Command::Policy(args) => args.run(),
        Command::Model(args) => args.run(),
        Command::Import(args) => args.run(),
        Command::Source(args) => args.run(),
        Command::Derive(args) => args.run(),
        Command::Kuten(args) => args.run(),
        Command::Practice(args) => args.run(),
        Command::Score(args) => args.run(),
    }
}
