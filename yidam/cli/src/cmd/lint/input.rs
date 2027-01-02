//! What every check is answered about.
//!
//! One value, built once per run, carrying the corpus and everything derived from it. A
//! check is a function of this and nothing else — no root, no options, no second walk — so
//! [`super::ROSTER`] can be a list of `fn(&Input) -> Check` rather than four hundred lines
//! of assembly (#928). `doctor`'s [`Subject`](crate::cmd::doctor) is the same shape for the
//! same reason.
//!
//! **Derived lazily, and shared.** Every field below is a [`OnceLock`] filled on first ask,
//! which is what lets the expensive readings — the git replays, the prose walk, the
//! `crates/` scan — be named once and reached from the several checks that need them
//! without anybody re-deriving one. It is the pattern [`Corpus`] already uses for nodes,
//! classes and edges, and the reason a check may be written without first asking who else
//! is going to want its inputs.
//!
//! **The reads are still where the repository is.** A check function stays pure — it takes
//! records and returns findings — and the git, disk and network readings happen here. That
//! split is what makes the arms that have never fired in a real corpus testable at all, and
//! it is unchanged by this bundle: it is exactly which side of the line each reading was on
//! before.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::authorship::{Authorship, Region};
use crate::corpus::{Class, Corpus, DecisionRecord, Edges, Node, Overlay, Source};

use super::{
    articles, asks, attest, calculators, checks, citations, commitments, deliberation, edge_claims,
    elector_receipt, independence, line_citations, lineage, local_citations, quotations, scope,
    ttl, unread, Options,
};

/// Every path git tracks under the root, or why git could not list them. Empty with no reason where
/// there is no repository to ask.
pub(crate) struct Tracked {
    pub(crate) files: Vec<String>,
    pub(crate) unread: Option<String>,
}

/// The files [`Input::authored_text`] read, and why git could not name the rest where it could
/// not (#3138).
pub(crate) struct Authored<'a> {
    pub(crate) files: Vec<(String, std::borrow::Cow<'a, str>)>,
    pub(crate) unread: Option<String>,
}

/// The corpus, the options, and every reading the checks are answered from.
///
/// Borrowed rather than owned for the four bases: several derived values hold references
/// into the corpus and the authorship manifest ([`checks::ProseView`] and
/// [`checks::UnauthoredLink`] both do), and a struct that owned what its own cached values
/// borrow from could not be written at all.
pub(crate) struct Input<'a> {
    root: &'a Path,
    opts: &'a Options,
    overlay: &'a Overlay,
    corpus: &'a Corpus,
    authorship: &'a Authorship,

    defined: OnceLock<HashSet<String>>,
    universal: OnceLock<crate::universal::Universal>,
    config: crate::config::Config,
    policy_overrides: OnceLock<Vec<(String, String)>>,
    deps: OnceLock<std::collections::BTreeMap<String, citations::Installed>>,
    cites: OnceLock<Vec<Vec<String>>>,
    claim_fields: OnceLock<crate::claims::ClaimFields>,
    prose_fields: OnceLock<crate::prose::ProseFields>,
    retrievable: OnceLock<crate::retrievable::Retrievable>,
    catalog_ages: OnceLock<Vec<ttl::Age>>,
    tables: OnceLock<Vec<(String, String)>>,
    skills: OnceLock<Vec<(String, String)>>,
    annotations: OnceLock<Vec<checks::Annotation>>,
    sangha: OnceLock<crate::cmd::sangha::SanghaReport>,
    registered: OnceLock<Vec<String>>,
    attestations: OnceLock<Vec<attest::Attestation>>,
    scope_audits: OnceLock<Vec<scope::ScopeAudit>>,
    independence_audits: OnceLock<Vec<independence::IndependenceAudit>>,
    receipt_audits: OnceLock<Vec<elector_receipt::ReceiptAudit>>,
    deliberation_asked: OnceLock<deliberation::Asked>,
    standings: OnceLock<Vec<lineage::Standing>>,
    commitments: OnceLock<Vec<commitments::Commitments>>,
    prose_paths: OnceLock<Vec<PathBuf>>,
    regen_files: OnceLock<Vec<(String, std::borrow::Cow<'a, str>)>>,
    tracked: OnceLock<Tracked>,
    authored_text: OnceLock<Authored<'a>>,
    links: OnceLock<(Vec<checks::ProseLink>, Vec<checks::UnauthoredLink<'a>>)>,
    object_links: OnceLock<Vec<checks::ProseLink>>,
    stale_regions: OnceLock<Vec<&'a Region>>,
    line_citations: OnceLock<Vec<line_citations::LineCitation>>,
    types: OnceLock<checks::TypeIndex>,
    tag_prose: OnceLock<Vec<checks::ProseView<'a>>>,
    scripts: OnceLock<Vec<calculators::Script>>,
    packs: OnceLock<crate::sources::resolve::Enabled>,

    // ── whole groups ────────────────────────────────────────────────────────────
    //
    // Thirteen producers answer several checks from one walk, and the roster takes one field of
    // the `Checks` each returns. Cached here rather than at the call site so the walk happens
    // once however many of its checks are asked for — and so that a roster entry is still one
    // expression. A field is named for the spec its check is built from, and
    // `every_entry_produces_the_check_its_spec_declares` runs every entry to hold the two
    // together (#1630).
    citation_checks: OnceLock<citations::Checks>,
    local_citation_checks: OnceLock<local_citations::Checks>,
    ask_checks: OnceLock<asks::Checks>,
    quotation_checks: OnceLock<quotations::Checks>,
    /// The environment the vault cache is found from, read once where the input is built.
    env: crate::env::Env,
    edge_claim_checks: OnceLock<edge_claims::Checks>,
    article_checks: OnceLock<articles::Checks>,
    scope_checks: OnceLock<scope::Checks>,
    lineage_checks: OnceLock<lineage::Checks>,
    commitment_checks: OnceLock<commitments::Checks>,
    calculator_checks: OnceLock<calculators::Checks>,
    pin_checks: OnceLock<super::pins::Checks>,
    question_checks: OnceLock<super::questions::Checks>,
    declared_tables: OnceLock<Vec<super::tables::Table>>,
    table_checks: OnceLock<super::tables::Checks>,
    moves: OnceLock<super::moves::Moves<'a>>,
}

impl<'a> Input<'a> {
    pub(crate) fn new(
        root: &'a Path,
        opts: &'a Options,
        overlay: &'a Overlay,
        corpus: &'a Corpus,
        authorship: &'a Authorship,
    ) -> Self {
        Self {
            root,
            opts,
            overlay,
            corpus,
            authorship,
            defined: OnceLock::new(),
            universal: OnceLock::new(),
            config: crate::config::Config::at(root),
            policy_overrides: OnceLock::new(),
            deps: OnceLock::new(),
            cites: OnceLock::new(),
            claim_fields: OnceLock::new(),
            prose_fields: OnceLock::new(),
            retrievable: OnceLock::new(),
            catalog_ages: OnceLock::new(),
            tables: OnceLock::new(),
            skills: OnceLock::new(),
            annotations: OnceLock::new(),
            sangha: OnceLock::new(),
            registered: OnceLock::new(),
            attestations: OnceLock::new(),
            scope_audits: OnceLock::new(),
            independence_audits: OnceLock::new(),
            receipt_audits: OnceLock::new(),
            deliberation_asked: OnceLock::new(),
            standings: OnceLock::new(),
            commitments: OnceLock::new(),
            prose_paths: OnceLock::new(),
            regen_files: OnceLock::new(),
            tracked: OnceLock::new(),
            authored_text: OnceLock::new(),
            links: OnceLock::new(),
            object_links: OnceLock::new(),
            stale_regions: OnceLock::new(),
            line_citations: OnceLock::new(),
            types: OnceLock::new(),
            tag_prose: OnceLock::new(),
            scripts: OnceLock::new(),
            packs: OnceLock::new(),
            citation_checks: OnceLock::new(),
            local_citation_checks: OnceLock::new(),
            ask_checks: OnceLock::new(),
            quotation_checks: OnceLock::new(),
            env: crate::env::Env::process(),
            edge_claim_checks: OnceLock::new(),
            article_checks: OnceLock::new(),
            scope_checks: OnceLock::new(),
            lineage_checks: OnceLock::new(),
            commitment_checks: OnceLock::new(),
            calculator_checks: OnceLock::new(),
            pin_checks: OnceLock::new(),
            question_checks: OnceLock::new(),
            declared_tables: OnceLock::new(),
            table_checks: OnceLock::new(),
            moves: OnceLock::new(),
        }
    }

    // ── the bases ───────────────────────────────────────────────────────────────

    pub(crate) fn root(&self) -> &'a Path {
        self.root
    }

    /// The unsaved buffers, for a check that reads a file outside the corpus.
    pub(crate) fn overlay(&self) -> &'a Overlay {
        self.overlay
    }

    /// `.yidam/catalog`, where an edge `source:` written as a bare stem resolves (#1158).
    pub(crate) fn catalog_dir(&self) -> &Path {
        self.corpus.catalog_dir()
    }

    /// Where a `links:` target may land.
    pub(crate) fn link_bounds(&self) -> crate::corpus::LinkBounds {
        self.corpus.link_bounds()
    }

    pub(crate) fn opts(&self) -> &'a Options {
        self.opts
    }

    pub(crate) fn nodes(&self) -> &'a [Node] {
        self.corpus.nodes()
    }

    pub(crate) fn classes(&self) -> &'a [Class] {
        self.corpus.classes()
    }

    pub(crate) fn sources(&self) -> &'a [Source] {
        self.corpus.sources()
    }

    /// Every decision record: for whether they parse, and whether anything refers to them.
    pub(crate) fn decisions(&self) -> &'a [DecisionRecord] {
        self.corpus.decisions()
    }

    pub(crate) fn edges(&self) -> &'a Edges {
        self.corpus.edges()
    }

    /// Where each renamed node went, for a finding about the path it left (#3254).
    pub(crate) fn moves(&self) -> &super::moves::Moves<'a> {
        self.moves
            .get_or_init(|| super::moves::Moves::over(self.nodes()))
    }

    // ── derived ─────────────────────────────────────────────────────────────────

    /// The class names this corpus defines, as a set.
    pub(crate) fn defined(&self) -> &HashSet<String> {
        self.defined
            .get_or_init(|| self.corpus.defined_classes().map(str::to_string).collect())
    }

    /// The universal declarations, read through the overlay like every class — so the editor
    /// lints an unsaved `universal.yml` against the buffer rather than against the file on
    /// disk.
    pub(crate) fn universal(&self) -> &crate::universal::Universal {
        self.universal.get_or_init(|| {
            crate::universal::Universal::parse(
                &self
                    .overlay
                    .read(&crate::universal::Universal::path(self.root)),
            )
            .explained(&crate::newer::PinAt::Disk(self.root.to_path_buf()))
        })
    }

    /// What this corpus has declared about itself.
    ///
    /// Read leniently: a malformed config must not take the checks down mid-edit. `lint`,
    /// `propose` and `cycle` refuse the file before the checks run
    /// ([`super::refuse_unloadable`]), so the defaults are read here only by the language
    /// server, which is the caller the degrade is for.
    pub(crate) fn config(&self) -> &crate::config::YidamConfig {
        self.config.lenient()
    }

    /// Commits a dated finding may hold before it escalates — absent, and escalating nothing,
    /// for every corpus that has not argued about a number.
    pub(crate) fn escalate_after(&self) -> Option<usize> {
        self.config().lint.escalate_after
    }

    /// The vault names an artifact record is allowed to route to.
    ///
    /// Read straight from the config rather than through `vault::resolve`, deliberately:
    /// `resolve` enforces the one-vault rule, and a corpus that has declared two has a
    /// configuration problem rather than a *catalog* problem. Reporting every artifact as
    /// unroutable because a second vault exists would blame the records for something they
    /// did not do.
    pub(crate) fn declared_vaults(&self) -> Vec<String> {
        self.config().vault.keys().cloned().collect()
    }

    /// Which disclosure decisions this repository decided for itself.
    ///
    /// Read here rather than in the check, which stays pure — the same split every other
    /// check in this module keeps.
    ///
    /// A policy that does not compile is not reported as an override: it is a failure, and
    /// `yidam policy check` and `yidam doctor` are where it is reported as one. Swallowing it
    /// into an empty list here would turn a broken rule into a clean gate.
    pub(crate) fn policy_overrides(&self) -> &[(String, String)] {
        self.policy_overrides.get_or_init(|| {
            crate::policy::Policies::load(self.root)
                .map(|p| {
                    p.origins()
                        .filter_map(|(d, o)| match o {
                            crate::policy::Origin::Local(path) => {
                                Some((d.to_string(), self.rel(path)))
                            }
                            crate::policy::Origin::Inherited => None,
                        })
                        .collect()
                })
                .unwrap_or_default()
        })
    }

    /// What this repository depends on and can actually read.
    ///
    /// Off disk, in the light build: `--features tonpa` buys the network, and derived-repo CI
    /// downloads a binary rather than compiling one — so a citation check behind that feature
    /// would never run where it counts.
    ///
    /// A `tonpa.lock` or `tonpa.toml` that does not load degrades to no dependencies here, so
    /// the editor keeps answering mid-edit. `lint`, `propose` and `cycle` refuse either file
    /// first (#1995, #1616, #2007), so no gate, draft or report is made from the empty set. A lock
    /// in a later format is no edit in progress, and the editor refuses that as well (#3287).
    pub(crate) fn deps(&self) -> &std::collections::BTreeMap<String, citations::Installed> {
        self.deps
            .get_or_init(|| citations::installed(self.root).unwrap_or_default())
    }

    /// The source packs this repository enables, authored then vendored, a vendored pack an
    /// authored one shadows left out. A directory that cannot be read enables nothing; `source
    /// check` is where an unreadable pack is reported.
    pub(crate) fn packs(&self) -> &crate::sources::resolve::Enabled {
        self.packs
            .get_or_init(|| crate::sources::resolve::Enabled::load(self.root).unwrap_or_default())
    }

    /// Which nodes cite each catalog source.
    ///
    /// [`Node`] carries the text `load_nodes` already read, so nothing here re-reads the
    /// corpus to hand the same bytes to a check a second time.
    pub(crate) fn cites(&self) -> &[Vec<String>] {
        self.cites.get_or_init(|| {
            checks::citations(
                self.sources(),
                self.nodes(),
                self.catalog_dir(),
                &self.quotations(),
            )
        })
    }

    /// Which properties hold quotations, from the classes and `universal.yml` this input
    /// already holds, so the editor reads an unsaved declaration.
    ///
    /// Built on each call rather than held, because it borrows [`Self::universal`], and it
    /// is a map over the classes and nothing more. The quotation checks and the citation count
    /// both read it, so they cannot disagree about which values are quotations (#1174).
    pub(crate) fn quotations(&self) -> quotations::Declared<'_> {
        quotations::Declared::new(self.classes(), self.universal())
    }

    /// The `type: claim` properties each class declared, so the structural arm of the claim
    /// reader sees anything at all.
    ///
    /// From the classes this input already holds, and so through the
    /// [`crate::corpus::Overlay`] — where until #1116 it walked and re-read the ontology
    /// itself, and keyed the result by each file's declared `class:` while
    /// [`Self::prose_fields`] beside it keyed by the stem. One corpus answering to two names
    /// is what that cost; the stem is the one `class_of` resolves a node to.
    pub(crate) fn claim_fields(&self) -> &crate::claims::ClaimFields {
        self.claim_fields
            .get_or_init(|| crate::claims::ClaimFields::from_classes(self.classes()))
    }

    /// The properties each class flagged `retrievable: true`, from the classes already parsed.
    ///
    /// The other half of what `embed` composes a node's text from, so a check measuring that
    /// text reads the same declarations [`crate::retrievable::Retrievable::load`] reads.
    pub(crate) fn retrievable(&self) -> &crate::retrievable::Retrievable {
        self.retrievable.get_or_init(|| {
            crate::retrievable::Retrievable::from_declarations(
                self.classes().iter().map(crate::retrievable::declared),
            )
        })
    }

    /// Which keys on each class carry prose.
    ///
    /// Built from the classes already parsed rather than re-read from disk, and through the
    /// overlay for `universal.yml`, so the editor measures an unsaved declaration. Keyed by
    /// the `.ont.yml` stem, which is the directory an instance's class resolves to — the same
    /// keying [`crate::claims::ClaimFields`] documents.
    ///
    /// The reduction is [`crate::prose::declared`]'s, where this wrote it out again beside
    /// the copy in `ProseFields::load` (#1116) — and the two had already drifted: that one
    /// dropped a property whose `name:` was blank or whitespace and this one kept it.
    pub(crate) fn prose_fields(&self) -> &crate::prose::ProseFields {
        self.prose_fields.get_or_init(|| {
            crate::prose::ProseFields::from_declarations(
                self.universal().prose().to_vec(),
                self.classes()
                    .iter()
                    .map(crate::prose::declared)
                    .collect::<Vec<_>>(),
            )
        })
    }

    /// How old each source record is, and whether this corpus asked to be told.
    ///
    /// `today` is resolved once here rather than inside the check, so the one wall-clock
    /// report in the tool has a single place its clock enters.
    pub(crate) fn catalog_ages(&self) -> &[ttl::Age] {
        self.catalog_ages.get_or_init(|| {
            ttl::ages(
                self.sources(),
                self.opts
                    .history
                    .dates(self.root, self.corpus.catalog_dir()),
                self.config().catalog.ttl_days,
                &super::today_iso(),
            )
        })
    }

    /// The prose a reader meets a table in: catalog entries, and the READMEs that carry REGEN
    /// blocks.
    pub(crate) fn tables(&self) -> &[(String, String)] {
        self.tables.get_or_init(|| {
            let readmes = [
                self.corpus.dir().join("README.md"),
                self.corpus.catalog_dir().join("README.md"),
            ];
            self.corpus
                .catalog_paths()
                .iter()
                .chain(readmes.iter().filter(|p| p.exists()))
                .map(|p| (self.rel(p), self.overlay.read(p)))
                .collect()
        })
    }

    /// The domain skills `skills-index` lists — `.yidam/skills/*.md` but its README — read
    /// through the overlay, so the editor reports a `status:` as it is being typed.
    pub(crate) fn skills(&self) -> &[(String, String)] {
        self.skills.get_or_init(|| {
            crate::walk::walk_md_files(&crate::paths::yidam_skills_dir(self.root))
                .iter()
                .map(|p| (self.rel(p), self.overlay.read(p)))
                .collect()
        })
    }

    /// Resolution records, when this repository runs a sangha at all.
    ///
    /// Collective mode is opt-in, so an absent directory is the common case and walks to
    /// nothing.
    pub(crate) fn annotations(&self) -> &[checks::Annotation] {
        self.annotations.get_or_init(|| {
            let dir = crate::paths::yidam_sangha_dir(self.root).join("resolutions");
            crate::walk::walk_md_files(&dir)
                .iter()
                .flat_map(|p| checks::annotations_in(&self.rel(p), &self.overlay.read(p)))
                .collect()
        })
    }

    /// The seats the records name, and the seats the registry carries.
    ///
    /// Read through the sangha report rather than re-parsed here: a second reading of "who is
    /// an elector" is how a repository comes to be described two ways at once, and
    /// `electors.md` is a table whose column order is the kind of thing that drifts.
    pub(crate) fn sangha(&self) -> &crate::cmd::sangha::SanghaReport {
        self.sangha
            .get_or_init(|| crate::cmd::sangha::sangha_data(self.root))
    }

    /// The elector branches the registry carries.
    pub(crate) fn registered(&self) -> &[String] {
        self.registered.get_or_init(|| {
            self.sangha()
                .electors
                .iter()
                .map(|e| e.branch.clone())
                .collect()
        })
    }

    /// RFC-0012's verification, and its condition is the registry's own declaration: a seat's
    /// tip is verified when, and only when, its row binds a key. Empty in a corpus that binds
    /// none — every corpus today — and it does not touch git there.
    pub(crate) fn attestations(&self) -> &[attest::Attestation] {
        self.attestations
            .get_or_init(|| attest::attest(self.root, &self.sangha().electors))
    }

    /// Whether the registry binds a distinct signing key to every seat.
    pub(crate) fn keys_bind_seats(&self) -> bool {
        attest::binds_distinct_key_per_seat(&self.sangha().electors)
    }

    /// Article V's node and edge clauses, decided against the original settlement records.
    ///
    /// The two scope checks use these historical facts alone. Article III's
    /// separate warning compares readable citations with current elector refs.
    /// Even the first `resolve:` may be missing its record.
    pub(crate) fn scope_audits(&self) -> &[scope::ScopeAudit] {
        self.scope_audits
            .get_or_init(|| scope::audit(self.root, &self.sangha().resolutions))
    }

    /// What `electors.md` said about each participating seat at that seat's own tip (#823).
    ///
    /// Read here and not at HEAD: a seat's row is mutable and a model upgrade is material, so
    /// HEAD would re-judge every past resolution the day somebody bumps a model. Like the
    /// scope audit, the git reading happens where there is a repository and the check stays
    /// pure. A tip this clone does not carry reads as `unrecorded`, which is already the
    /// vocabulary's word for *the registry does not say*.
    pub(crate) fn independence_audits(&self) -> &[independence::IndependenceAudit] {
        self.independence_audits
            .get_or_init(|| independence::audit(self.root, &self.sangha().resolutions))
    }

    /// Each dispatched elector's receipt beside its seat's row, both read at one tip (#477).
    ///
    /// The tips are the seats' current refs and every tip a resolution names; see
    /// [`elector_receipt::audit`]. A thin clone without the `ma/*` commits has no receipts to
    /// read and reports nothing, which is the same answer it gets from the independence audit.
    pub(crate) fn receipt_audits(&self) -> &[elector_receipt::ReceiptAudit] {
        self.receipt_audits
            .get_or_init(|| elector_receipt::audit(self.root, &self.sangha().resolutions))
    }

    /// The resolution records added after this repository's PROTOCOL.md asked for `rounds:`
    /// and `positions:` (#592). Decided by ancestry, here where there is a repository, so
    /// `resolution-deliberation-unrecorded` stays pure. Empty in a shallow clone.
    pub(crate) fn deliberation_asked(&self) -> &deliberation::Asked {
        self.deliberation_asked
            .get_or_init(|| deliberation::asked(self.root, &self.sangha().resolutions))
    }

    /// Where each elector branch stands in the settled line, and what it says about where it
    /// stands. Read here for the same reason the scope audit is: the checks stay pure, and the
    /// refs are the one thing they cannot be handed off disk.
    pub(crate) fn standings(&self) -> &[lineage::Standing] {
        self.standings
            .get_or_init(|| lineage::standings(self.root, &self.sangha().resolutions))
    }

    /// What each seat's own branch says it is standing on (#294).
    ///
    /// Read from the branch and not from the baseline, because a commitments file is never
    /// transported — it is an index of one seat's own grounds, and a resolution that could
    /// reach for it would be synthesizing from something no elector filed as a position. The
    /// git reading happens here for the same reason the three above do: the checks stay pure
    /// over what was read.
    pub(crate) fn commitments(&self) -> &[commitments::Commitments] {
        self.commitments
            .get_or_init(|| commitments::read(self.root))
    }

    /// Every authored prose surface the link checks walk: `.yidam/` and `docs/`.
    ///
    /// What counts as authored is declared rather than hard-coded; see
    /// [`crate::authorship`]. `.yidam/.vendor/` used to be named here as the single
    /// exception, on a rationale that generalizes — a defect in the prelude is fixed upstream
    /// and adopted by re-vendoring, so reporting one to a derived repo hands it a finding it
    /// cannot act on. It is now the built-in instance of the general mechanism, and a
    /// repository that is not a vendoring repository can say the same about a generated
    /// directory or a frozen import of its own.
    ///
    /// `docs/` is included — documentation about the repository is authored, and its links rot
    /// the same way. Not `crates/` or `web/`, whose READMEs carry illustrative targets rather
    /// than references to files that are supposed to exist.
    pub(crate) fn prose_paths(&self) -> &[PathBuf] {
        self.prose_paths.get_or_init(|| {
            let mut paths = crate::walk::walk_linkable_files(&self.root.join(".yidam"));
            paths.extend(crate::walk::walk_linkable_files(&self.root.join("docs")));
            paths
        })
    }

    /// Reuse the graph's path index even when unsaved buffers follow the disk walk.
    fn prose_text(&self, path: &Path) -> std::borrow::Cow<'a, str> {
        if path.starts_with(self.corpus.dir()) {
            if let Some(i) = self.edges().index_of(path) {
                return std::borrow::Cow::Borrowed(&self.nodes()[i].text);
            }
        }
        std::borrow::Cow::Owned(self.overlay.read(path))
    }

    /// Every authored file the generators can write into (#524).
    ///
    /// The walk is the prose-link walk plus the repository README, which `yidam status` and
    /// `yidam vault-status` write and which nothing else reads. A file with no markers
    /// contributes nothing, so a walk wider than the generators' own list costs a read and
    /// cannot miss a target — which a list copied from the ten `update_file_regen` call sites
    /// would.
    pub(crate) fn regen_files(&self) -> &[(String, std::borrow::Cow<'a, str>)] {
        self.regen_files.get_or_init(|| {
            let readme = [self.root.join("README.md")];
            self.prose_paths()
                .iter()
                .chain(readme.iter().filter(|p| p.exists()))
                .map(|p| (self.rel(p), p))
                // The same authorship rule the prose-link check applies: a finding in
                // vendored prelude content is one the derived repository cannot act on.
                .filter(|(rel, _)| {
                    self.authorship
                        .covering(rel)
                        .is_none_or(|r| r.kind.reportable())
                })
                .map(|(rel, p)| (rel, self.prose_text(p)))
                .collect()
        })
    }

    /// Every tracked path under the root, listed once for the checks that ask.
    ///
    /// `ls-files` without `--full-name`, so the paths are relative to the root even where the
    /// root is a directory inside a larger checkout.
    pub(crate) fn tracked(&self) -> &Tracked {
        self.tracked.get_or_init(
            || match unread::asked(self.root, unread::tracked(self.root)) {
                Ok(files) => Tracked {
                    files,
                    unread: None,
                },
                Err(why) => Tracked {
                    files: Vec::new(),
                    unread: Some(why.to_string()),
                },
            },
        )
    }

    /// Every file this repository authors, read (#1068).
    ///
    /// [`Self::regen_files`], and then whatever else git tracks under the root: code,
    /// `AGENTS.md`, a crate's README. For the one question no narrower walk answers, which is
    /// whether any file names a record. Measured across thirteen derived corpora, a walk of
    /// `.yidam/` and `docs/` called 32 of 61 decision records uncited that a file in their own
    /// repository names by path, 23 of them from outside that walk.
    ///
    /// A root git does not answer for tracks nothing ([`Self::tracked`]), and the prose walk is
    /// then the whole of it. A binary file reads as empty.
    ///
    /// Only files no declared region covers, which is narrower than `regen_files`. A generated
    /// or vendored file is reportable, since a generator or an upstream can act on a finding
    /// in it. But what such a file says is not this repository saying it: the prelude names
    /// `decisions/ontology` in every derived corpus, whether or not that corpus has the record.
    pub(crate) fn authored_text(&self) -> &Authored<'a> {
        self.authored_text.get_or_init(|| {
            let mine = |rel: &str| self.authorship.covering(rel).is_none();
            let mut files: Vec<_> = self
                .regen_files()
                .iter()
                .filter(|(rel, _)| mine(rel))
                .cloned()
                .collect();
            let walked: HashSet<String> = self
                .regen_files()
                .iter()
                .map(|(rel, _)| rel.clone())
                .collect();
            let tracked = self.tracked();
            let mut rest: Vec<&str> = tracked
                .files
                .iter()
                .map(String::as_str)
                .filter(|rel| !walked.contains(*rel) && mine(rel))
                .collect();
            rest.sort_unstable();
            files.extend(
                rest.into_iter()
                    .map(|rel| (rel.to_string(), self.prose_text(&self.root.join(rel)))),
            );
            Authored {
                files,
                unread: tracked.unread.clone(),
            }
        })
    }

    /// The markdown links in this repository's own prose.
    pub(crate) fn prose_links(&self) -> &[checks::ProseLink] {
        &self.links().0
    }

    /// The markdown links in prose some other repository answers for.
    pub(crate) fn unauthored(&self) -> &[checks::UnauthoredLink<'a>] {
        &self.links().1
    }

    /// Both halves of one walk: a link is this repository's or a declared region's, never
    /// both, and deciding that twice is how the two checks would come to disagree about which
    /// file a finding belongs to.
    fn links(&self) -> &(Vec<checks::ProseLink>, Vec<checks::UnauthoredLink<'a>>) {
        self.links.get_or_init(|| {
            let mut mine: Vec<checks::ProseLink> = Vec::new();
            let mut theirs: Vec<checks::UnauthoredLink<'a>> = Vec::new();
            for p in self.prose_paths() {
                let rel = self.rel(p);
                let region = self.authorship.covering(&rel);
                // `excluded` is the one kind that means *do not look*; the file is not even
                // read.
                if region.is_some_and(|r| !r.kind.reportable()) {
                    continue;
                }
                let dir = p.parent().unwrap_or(self.root);
                let links = checks::prose_links(&rel, dir, &self.prose_text(p));
                match region {
                    Some(region) => theirs.extend(
                        links
                            .into_iter()
                            .map(|link| checks::UnauthoredLink { region, link }),
                    ),
                    None => mine.extend(links),
                }
            }
            (mine, theirs)
        })
    }

    /// The links from the artifact into the corpus (#577).
    ///
    /// Empty unless `[object] paths` are declared and the corpus is not `projected`; see
    /// [`crate::coupling`] for which files are read and why. A file the prose walk already
    /// reads is left out — `docs/` is declared an object path in one derived corpus — so no
    /// link is judged by both `broken-prose-link` and `broken-object-link`.
    pub(crate) fn object_links(&self) -> &[checks::ProseLink] {
        self.object_links.get_or_init(|| {
            let registers = crate::kuten::Registers::of_globs(self.config().object.paths.clone());
            if !crate::coupling::applies(self.root, &registers) {
                return Vec::new();
            }
            let prose: HashSet<String> = self.prose_paths().iter().map(|p| self.rel(p)).collect();
            crate::coupling::object_files(self.root, &registers, self.authorship)
                .into_iter()
                .filter(|rel| !prose.contains(rel))
                .flat_map(|rel| {
                    let text = self.overlay.read(&self.root.join(&rel));
                    crate::coupling::inbound(self.root, &rel, &text)
                })
                .collect()
        })
    }

    /// Declared regions that no longer describe anything on disk.
    pub(crate) fn stale_regions(&self) -> &[&'a Region] {
        self.stale_regions
            .get_or_init(|| crate::authorship::stale(self.root, self.authorship))
    }

    /// The links that also name a line, decided against the cited files.
    ///
    /// Through the overlay, so the buffer someone is editing a passage out of is the one the
    /// citation is held to. Authored links only: a line citation in vendored or generated
    /// prose is somebody else's to fix, the same judgement `unauthored-prose-link` records.
    ///
    /// The artifact's links into the corpus as well (#577), so a line-naming citation from a
    /// crate into a node is verified by the same checks as one from a node into a crate.
    pub(crate) fn line_citations(&self) -> &[line_citations::LineCitation] {
        self.line_citations.get_or_init(|| {
            line_citations::collect(
                self.root,
                self.prose_links().iter().chain(self.object_links()),
                &|p| self.overlay.read(p),
            )
        })
    }

    /// The types `crates/` defines, for the one check whose subject is the ontology and whose
    /// evidence is the code. Read through the overlay like everything else, so the editor
    /// resolves a class against the buffer somebody is deleting a struct out of.
    ///
    /// **Only when a class asked.** The walk is skipped entirely where no class declares
    /// `implemented_by:`, which is every corpus measured and every corpus that predates the
    /// field — so a repository that never opted in pays nothing for a check that would report
    /// nothing.
    ///
    /// Authorship regions are deliberately *not* consulted. Elsewhere a region says whose
    /// finding a file's contents are; here the finding's subject is a class in this
    /// repository's own ontology, and a type is evidence that it exists wherever it lives. A
    /// generated implementation is still an implementation.
    pub(crate) fn types(&self) -> &checks::TypeIndex {
        self.types.get_or_init(|| {
            if !self.classes().iter().any(|c| c.implemented_by.is_some()) {
                return checks::TypeIndex::build([]);
            }
            let texts: Vec<(String, String)> =
                crate::walk::walk_rust_files(&self.root.join("crates"))
                    .iter()
                    .map(|p| (self.rel(p), self.overlay.read(p)))
                    .collect();
            checks::TypeIndex::build(texts.iter().map(|(r, t)| (r.as_str(), t.as_str())))
        })
    }

    /// Nodes and classes both: a malformed evidence tag is a defect of prose, and a class file
    /// carries prose.
    pub(crate) fn tag_prose(&self) -> &[checks::ProseView<'a>] {
        self.tag_prose
            .get_or_init(|| checks::prose_views(self.nodes(), self.classes()))
    }

    // ── groups ──────────────────────────────────────────────────────────────────

    /// One walk of the citations, four readings of it — the same predicate `check_citation`
    /// answers from over MCP (#357).
    pub(crate) fn citation_checks(&self) -> &citations::Checks {
        self.citation_checks
            .get_or_init(|| citations::checks(self.nodes(), self.deps()))
    }

    /// The other direction of the same join: a node resting on a verbatim span of another node
    /// in this corpus (RFC-0034). No dependency, no network, no pin — which is why it is the
    /// arm every corpus can actually use, and the external four have never had a subject in
    /// any measured corpus.
    pub(crate) fn local_citation_checks(&self) -> &local_citations::Checks {
        self.local_citation_checks.get_or_init(|| {
            local_citations::checks(self.nodes(), self.claim_fields(), self.moves())
        })
    }

    /// `.yidam/asks/`, read once for both of its checks (#1467).
    pub(crate) fn ask_checks(&self) -> &asks::Checks {
        self.ask_checks.get_or_init(|| asks::checks(self.root()))
    }

    /// A value that is a span of a catalogued document (RFC-0046), held against the bytes this
    /// machine's vault cache has. The cache is resolved from the environment exactly as
    /// `catalog fetch` resolves it, and a machine with none has every quotation unchecked
    /// rather than a lint run that fails.
    /// The code-artifact pin checks (RFC-0051 §3): one `git cat-file` per repository the
    /// catalog pins into, shared by all five.
    pub(crate) fn pin_checks(&self) -> &super::pins::Checks {
        self.pin_checks
            .get_or_init(|| super::pins::checks(self.root(), self.sources()))
    }

    /// The question set held to the corpus beside it, read through the overlay like the nodes.
    pub(crate) fn question_checks(&self) -> &super::questions::Checks {
        self.question_checks.get_or_init(|| {
            super::questions::checks(&super::questions::Subject {
                root: self.root,
                overlay: self.overlay,
                nodes: self.nodes(),
                edges: self.edges(),
                fields: self.claim_fields(),
                moves: self.moves(),
            })
        })
    }

    /// Every table a `dataset` entry declares (RFC-0059), read through the overlay so the
    /// editor holds an unsaved table to its declaration. Shared by the three table checks and
    /// by `broken-prose-link`'s `#row=` resolution.
    pub(crate) fn declared_tables(&self) -> &[super::tables::Table] {
        self.declared_tables.get_or_init(|| {
            super::tables::declared(self.root(), self.sources(), &|p| self.overlay.try_read(p))
        })
    }

    pub(crate) fn table_checks(&self) -> &super::tables::Checks {
        self.table_checks
            .get_or_init(|| super::tables::checks(self.declared_tables(), self.nodes()))
    }

    pub(crate) fn quotation_checks(&self) -> &quotations::Checks {
        self.quotation_checks.get_or_init(|| {
            let cache = crate::vault::Cache::resolve(&self.env).ok();
            quotations::checks(
                self.nodes(),
                &self.quotations(),
                self.sources(),
                self.catalog_dir(),
                cache.as_ref(),
            )
        })
    }

    /// The graph's own half of the same discipline (#587): an edge is a claim written as
    /// structure, and these are the checks that ask it what it rests on. The third compares
    /// that standing to the ones its own endpoints declare (#858), which is why the claim
    /// fields go in — a node's standing is a property its class declared `type: claim`. The
    /// fourth resolves what an edge's `source:` names against the catalog and the decision
    /// log (#1067), which is why those go in too. The fifth asks whether the record it names was
    /// replaced (#3312).
    pub(crate) fn edge_claim_checks(&self) -> &edge_claims::Checks {
        self.edge_claim_checks.get_or_init(|| {
            edge_claims::checks(
                self.nodes(),
                self.edges(),
                self.universal(),
                self.claim_fields(),
                self.sources(),
                self.decisions(),
                self.catalog_dir(),
            )
        })
    }

    /// The domain articles, read from the genesis commit and evaluated (#593).
    pub(crate) fn article_checks(&self) -> &articles::Checks {
        self.article_checks.get_or_init(|| {
            let mut sealed = articles::read(self.root, || {
                articles::input(self.sangha(), self.nodes(), self.edges())
            });
            if let articles::Sealed::Read { rules, unread, .. } = &mut sealed {
                // Asked only where a rule read the report, which is what walked the branches.
                if let Some(why) = (!rules.is_empty())
                    .then(|| self.sangha())
                    .and_then(|s| s.unread.as_ref())
                {
                    unread.push(format!(
                        "each rule was asked about a sangha report that says no branch is \
                         present, because git could not list them: {why}"
                    ));
                }
            }
            articles::checks(&sealed)
        })
    }

    pub(crate) fn scope_checks(&self) -> &scope::Checks {
        self.scope_checks
            .get_or_init(|| scope::checks(self.scope_audits()))
    }

    pub(crate) fn lineage_checks(&self) -> &lineage::Checks {
        self.lineage_checks
            .get_or_init(|| lineage::checks(self.standings()))
    }

    pub(crate) fn commitment_checks(&self) -> &commitments::Checks {
        self.commitment_checks
            .get_or_init(|| commitments::checks(self.commitments()))
    }

    /// Every calculator the manifest declares, admitted once (#1099).
    ///
    /// Cached like every other group, and here it is not only tidiness: admitting a script
    /// builds a gluon VM and typechecks a prelude, and the three checks that read the verdict
    /// must not each pay for one. A corpus declaring no typed calculator — every corpus today —
    /// walks no VM at all, because the list is empty.
    pub(crate) fn calculator_checks(&self) -> &calculators::Checks {
        self.calculator_checks.get_or_init(|| {
            calculators::checks(
                self.scripts
                    .get_or_init(|| calculators::read(self.root, self.overlay)),
            )
        })
    }

    /// `path`, relative to the repository root — the form every finding names a file in.
    ///
    /// One helper rather than the six copies of `strip_prefix(root).unwrap_or(p)` this
    /// assembly used to carry: a finding's path is half the baseline's identity, and two
    /// spellings of it are two ways to write an entry nothing can match.
    fn rel(&self, path: &Path) -> String {
        crate::paths::rel_to(self.root, path)
    }
}
