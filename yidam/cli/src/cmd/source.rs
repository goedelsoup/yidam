//! `yidam source` — the source packs a corpus resolves identifiers through (RFC-0048 §4).
//!
//! Five subcommands over one [`crate::sources::load`]: `check` (#1315), `list`, `search` and
//! `add` (#1316), and `import` (#1675).
//!
//! # `check` is offline, and is the gate for an authored pack
//!
//! A corpus that writes a pack for its own publisher has nothing else holding it to the format:
//! no crate compiles it and no template test reads it. So `check` exits nonzero on any error,
//! and a corpus runs it in CI. It reads only the repository: the manifests, the fixtures they
//! name, and `prelude_sources`. It never makes a request, so a pack is checked the same way on
//! a laptop with no network as in CI.
//!
//! # `search` and `list` write nothing; `add` writes a catalog entry and nothing else
//!
//! `add` writes a draft `.yidam/catalog/<slug>.md` as a `catalog:` commit, which is
//! operational: a source anchor added, and nothing said about what it holds. It never writes a
//! node and never writes `obtained: true`. Saying a source was read stays a person's commit, or
//! a `catalog-fetch` that recorded the bytes, which `--fetch` runs as a second commit.
//!
//! # `import` writes onto a proposal branch, not the checkout
//!
//! `import` reads a BibTeX or CSL-JSON file and drafts an entry per record, as `add` would
//! draft one per identifier. A bibliography is tens or hundreds of sources at once, so the
//! entries land as one `catalog:` commit on `propose/import/<file>/<head>`, built in a
//! temporary index. The checkout is not touched, and the branch is reviewed and merged like
//! any proposal. It asks no publisher: what a record says is what the entry says.
//!
//! # `--offline`
//!
//! `search` and `add` ask a publisher, and both take `--offline`, which answers from the pack's
//! recorded fixtures and asks nothing. It is how a pack author previews what a pack will draft,
//! and how the tests of this command run without a network.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde::Serialize;

use crate::cmd::catalog::location::{self, Context as Asking};
use crate::cmd::catalog::{self, transport};
use crate::cmd::operational::{Commit, Writer};
use crate::cmd::propose::write;
use crate::env::Env;
use crate::report::Format;
use crate::sources::bibliography::{self, Record};
use crate::sources::draft::{self, Answered, Asker, Located, Needs, Resolved};
use crate::sources::manifest::{self, Manifest};
use crate::sources::resolve::{self, Enabled, Refusal};
use crate::sources::search::{self, Candidate};
use crate::sources::transform::{self, Draft};
use crate::sources::{self, Origin, Pack, Severity};

#[derive(Debug, Subcommand)]
pub enum SourceCommand {
    /// Check every pack and every `prelude_sources` pin, offline; exit nonzero on an error
    ///
    /// Each manifest parses, each pattern compiles, each resolve template binds, and each
    /// fixture is claimed by a scheme. Each vendored pack is the one its pin asked for. Nothing
    /// is fetched.
    Check {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// The enabled packs, their schemes, and what each needs of the environment
    ///
    /// A pack's transport may require a contact (`YIDAM_CONTACT`) or name auth variables. Each
    /// is listed with whether this environment sets it, so a search that would be refused is
    /// visible before it is run. Values are never printed.
    List {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Ask a pack's search endpoint, and print the identifiers it answers with
    ///
    /// The pack's `[search]` table names the endpoint, and where in its answer each result's
    /// identifier and title are. Writes nothing.
    Search {
        /// The pack, by name.
        pack: String,
        /// What to search for.
        query: String,
        /// The most candidates to print, and the `{limit}` the endpoint is asked for.
        #[arg(long, default_value_t = 10)]
        limit: usize,
        /// Answer from the pack's recorded `[search] fixtures`, and ask nothing.
        #[arg(long)]
        offline: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Write a draft catalog entry for each identifier, as a `catalog:` commit
    ///
    /// Each identifier is `scheme:local-id`. It is resolved through its pack, its `then` chain
    /// is followed, and the scheme's `describe` fills what it can where the build runs
    /// transforms. The draft is written `obtained: false`, with every identifier as a location,
    /// the pack's `ttl_days`, and the pack's `entry.md` as its body. Never a node.
    Add {
        /// One or more `scheme:local-id`.
        #[arg(required = true)]
        identifiers: Vec<String>,
        /// Then run `catalog fetch` on each new entry, as a second commit.
        #[arg(long, conflicts_with = "dry_run")]
        fetch: bool,
        /// Answer each describe from the pack's recorded `[fixtures]`, and ask nothing.
        #[arg(long)]
        offline: bool,
        /// Resolve and report; write nothing, commit nothing.
        #[arg(long)]
        dry_run: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Draft a catalog entry per record of a BibTeX or CSL-JSON file, on a proposal branch
    ///
    /// Each record becomes `.yidam/catalog/<key>.md`, written `obtained: false`. A DOI is a
    /// `doi:` identifier and a URL is a location. A record that cannot be drafted is refused
    /// by its key with the reason, and the run exits nonzero. Nothing is fetched. The entries
    /// land as one `catalog:` commit on `propose/import/<file>/<head>`.
    Import {
        /// A `.bib` file, or a CSL-JSON `.json` file.
        file: PathBuf,
        /// The file's format, when its extension does not say.
        #[arg(long, value_enum)]
        from: Option<bibliography::Format>,
        /// Replace the proposal branch when it already holds a different import.
        #[arg(long, conflicts_with = "dry_run")]
        force: bool,
        /// Read and draft every record, and report; write nothing.
        #[arg(long)]
        dry_run: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

pub fn run(root: Option<&Path>, sub: SourceCommand) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    crate::paths::require_yidam_repo(&root)?;
    match sub {
        SourceCommand::Check { format } => check(&root, format),
        SourceCommand::List { format } => list(&root, format),
        SourceCommand::Search {
            pack,
            query,
            limit,
            offline,
            format,
        } => search_cmd(&root, &pack, &query, limit, offline, format),
        SourceCommand::Add {
            identifiers,
            fetch,
            offline,
            dry_run,
            format,
        } => add(&root, &identifiers, fetch, offline, dry_run, format),
        SourceCommand::Import {
            file,
            from,
            force,
            dry_run,
            format,
        } => import(&root, &file, from, force, dry_run, format),
    }
}

// ── check ────────────────────────────────────────────────────────────────────────────────

#[derive(serde::Serialize)]
struct CheckReport {
    passed: bool,
    packs: Vec<sources::Summary>,
    /// Not `findings`, which the contract gives `check-diff`'s shape.
    pack_findings: Vec<sources::Finding>,
}

fn check(root: &Path, format: Format) -> Result<()> {
    let checked = sources::check(root)?;
    let passed = checked.ok();
    let report = CheckReport {
        passed,
        packs: checked.packs,
        pack_findings: checked.findings,
    };
    crate::report::gate(root, format, report, passed, render_check)
}

fn render_check(report: &CheckReport) {
    if report.packs.is_empty() && report.pack_findings.is_empty() {
        println!(
            "No source packs: nothing in {} or {}, and nothing pinned in prelude_sources.",
            sources::AUTHORED,
            sources::VENDORED
        );
        return;
    }
    if !report.packs.is_empty() {
        println!("Packs");
        for p in &report.packs {
            let origin = match p.origin {
                Origin::Authored => "authored",
                Origin::Vendored if p.shadowed => "shadowed",
                Origin::Vendored => "vendored",
            };
            let schemes = if p.schemes.is_empty() {
                "-".to_string()
            } else {
                p.schemes.join(", ")
            };
            println!(
                "  {:<20} {:<9} {:<9} {schemes} ({} fixture{})",
                p.name,
                p.version.as_deref().unwrap_or("?"),
                origin,
                p.fixtures,
                if p.fixtures == 1 { "" } else { "s" },
            );
        }
    }
    if !report.pack_findings.is_empty() {
        println!();
        for f in &report.pack_findings {
            let tag = match f.severity {
                Severity::Error => "error",
                Severity::Info => "info ",
            };
            println!("  {tag}  {}: {}", f.path, f.message);
        }
    }
    let errors = report
        .pack_findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    println!();
    if report.passed {
        println!("Every pack checks.");
    } else {
        println!("{errors} error(s).");
    }
}

// ── list ─────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct ListReport {
    /// Whether this build runs a pack's `describe` and `extract`.
    transforms_run: bool,
    source_packs: Vec<Listed>,
    /// Pack directories whose manifest does not parse, which declare nothing. `source check`
    /// says why.
    unreadable_packs: Vec<String>,
}

#[derive(Serialize)]
struct Listed {
    name: String,
    version: String,
    origin: Origin,
    path: String,
    description: Option<String>,
    schemes: Vec<ListedScheme>,
    /// The scheme `[search]` answers in, when the pack declares one.
    search: Option<String>,
    /// `[licence]`: the publisher's terms for what the pack reads, and the words to credit it
    /// with. `None` when the pack states none, which says nothing about the terms.
    licence: Option<manifest::Licence>,
    needs: Needs,
    /// Whether this environment meets every need, so a request to the publisher would be made.
    ready: bool,
}

#[derive(Serialize)]
struct ListedScheme {
    scheme: String,
    #[serde(rename = "type")]
    kind: String,
    describe: bool,
    extract: bool,
    /// The schemes its `then` leads to.
    then: Vec<String>,
}

fn list(root: &Path, format: Format) -> Result<()> {
    let packs = sources::load(root)?;
    let enabled = transform::enabled(&packs);
    let env = Env::process();
    let report = ListReport {
        transforms_run: transform::AVAILABLE,
        source_packs: enabled
            .iter()
            .map(|(p, m)| {
                let needs = Needs::of(m, &env);
                Listed {
                    name: p.name.clone(),
                    version: m.pack.version.clone(),
                    origin: p.origin,
                    path: crate::paths::slash(&p.dir),
                    description: m.pack.description.clone(),
                    schemes: m
                        .scheme
                        .iter()
                        .map(|(name, s)| ListedScheme {
                            scheme: name.clone(),
                            kind: s.kind.clone(),
                            describe: s.describe.is_some(),
                            extract: s.extract.is_some(),
                            then: s.then.iter().map(|t| t.scheme.clone()).collect(),
                        })
                        .collect(),
                    search: m.search.as_ref().map(|s| s.scheme.clone()),
                    licence: m.licence.clone(),
                    ready: needs.satisfied(),
                    needs,
                }
            })
            .collect(),
        unreadable_packs: packs
            .iter()
            .filter(|p| p.manifest.is_err())
            .map(|p| crate::paths::slash(&p.dir))
            .collect(),
    };
    crate::report::finish(root, format, report, render_list)
}

fn render_list(r: &ListReport) {
    if r.source_packs.is_empty() {
        println!(
            "No enabled source packs: nothing in {} or {}.",
            sources::AUTHORED,
            sources::VENDORED
        );
    }
    for p in &r.source_packs {
        let origin = match p.origin {
            Origin::Authored => "authored",
            Origin::Vendored => "vendored",
        };
        println!("{} {} ({origin})", p.name, p.version);
        if let Some(d) = &p.description {
            println!("  {d}");
        }
        for s in &p.schemes {
            let mut notes = Vec::new();
            if s.describe {
                notes.push("describe".to_string());
            }
            if s.extract {
                notes.push("extract".to_string());
            }
            if !s.then.is_empty() {
                notes.push(format!("then {}", s.then.join(", ")));
            }
            println!("  {:<14} {:<9} {}", s.scheme, s.kind, notes.join(" · "));
        }
        if let Some(s) = &p.search {
            println!("  search         answers `{s}:` identifiers");
        }
        if let Some(l) = &p.licence {
            println!("  licence        {} ({}) — {}", l.name, l.id, l.url);
            println!("  attribution    {}", l.attribution);
            for x in &l.exclusions {
                println!("  not covered    {x}");
            }
        }
        let n = &p.needs;
        println!(
            "  contact        {}{}",
            n.contact,
            if n.contact_set {
                format!(" — {} is set", crate::env::CONTACT.name)
            } else if n.contact == "required" {
                format!(" — {} is not set", crate::env::CONTACT.name)
            } else {
                String::new()
            }
        );
        for a in &n.auth {
            println!(
                "  auth           {} {}{}",
                a.var,
                if a.set { "is set" } else { "is not set" },
                a.host
                    .as_deref()
                    .map(|h| format!(" — sent only to {h}"))
                    .unwrap_or_default()
            );
        }
        if let Some(b) = &n.blocked {
            println!("  blocked        {b}");
        }
        if let Some(why) = n.unmet() {
            println!("  not ready: a request to this publisher would be refused here: {why}");
        }
        println!();
    }
    if !r.unreadable_packs.is_empty() {
        println!(
            "Not enabled, because the manifest does not parse: {}. `yidam source check` says why.",
            r.unreadable_packs.join(", ")
        );
    }
    if !r.transforms_run {
        println!("Note: {}.", transform::UNAVAILABLE);
    }
}

// ── search ───────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct SearchReport {
    search: Searched,
}

/// What a pack's search endpoint answered: `source search`, and the MCP `search_sources`.
#[derive(Serialize)]
pub(crate) struct Searched {
    pub pack: String,
    pub query: String,
    /// The scheme every candidate's identifier is in.
    pub scheme: String,
    /// The address asked, with the query bound. Asked only when `answered` is `network`.
    pub url: String,
    pub answered: Answered,
    pub candidates: Vec<Candidate>,
}

fn search_cmd(
    root: &Path,
    pack: &str,
    query: &str,
    limit: usize,
    offline: bool,
    format: Format,
) -> Result<()> {
    let packs = sources::load(root)?;
    let search = search(root, &packs, pack, query, limit, offline)?;
    crate::report::finish(root, format, SearchReport { search }, render_search)
}

/// Ask `pack`'s search endpoint for `query`, or read its recorded fixture when `offline`.
pub(crate) fn search(
    root: &Path,
    packs: &[Pack],
    pack: &str,
    query: &str,
    limit: usize,
    offline: bool,
) -> Result<Searched> {
    let enabled = transform::enabled(packs);
    let Some((p, m)) = enabled.iter().find(|(p, _)| p.name == pack) else {
        let names: Vec<&str> = enabled.iter().map(|(p, _)| p.name.as_str()).collect();
        bail!(
            "no enabled source pack is named `{pack}`{}",
            if names.is_empty() {
                " — this repository has none; `yidam source list` reads the same set".to_string()
            } else {
                format!("; the enabled packs are {}", names.join(", "))
            }
        );
    };
    let Some(s) = &m.search else {
        bail!(
            "{} declares no [search], so it has no endpoint to ask; `source add` takes an \
             identifier you already have",
            p.name
        );
    };
    let url = search_url(s, query, limit);
    let bytes = if offline {
        let Some(file) = s.fixtures.get(query) else {
            bail!(
                "offline, and {} records no [search] fixture for `{query}`{}",
                p.name,
                if s.fixtures.is_empty() {
                    String::new()
                } else {
                    format!(
                        "; it records {}",
                        s.fixtures
                            .keys()
                            .map(|q| format!("`{q}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            );
        };
        let path = root.join(&p.dir).join("fixtures").join(file);
        std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?
    } else {
        let env = Env::process();
        if let Some(why) = Needs::of(m, &env).unmet() {
            bail!(
                "{} was not asked: {why}. `--offline` answers from its fixtures",
                p.name
            );
        }
        let contact = transport::contact(&env).map_err(anyhow::Error::msg)?;
        let enabled = Enabled::from_packs(packs);
        let ctx = Asking {
            root,
            bindings: &[],
            packs: &enabled,
            contact: contact.as_deref(),
            env: &env,
        };
        let asked = resolve::Resolved {
            pack: format!("{}@{}", m.pack.name, m.pack.version),
            scheme: s.scheme.clone(),
            url: url.clone(),
            transport: m.transport(),
        };
        let label = format!("{} [search]", p.name);
        ask_publisher(
            &mut transport::Session::from_env(&env)?,
            &label,
            &asked,
            &ctx,
        )
        .map_err(anyhow::Error::msg)?
    };
    let mut candidates = search::candidates(s, &bytes).map_err(anyhow::Error::msg)?;
    candidates.truncate(limit);
    Ok(Searched {
        pack: p.name.clone(),
        query: query.to_string(),
        scheme: s.scheme.clone(),
        url,
        answered: if offline {
            Answered::Fixture
        } else {
            Answered::Network
        },
        candidates,
    })
}

/// The search template with the query and the limit bound, the query percent-encoded.
fn search_url(s: &manifest::Search, query: &str, limit: usize) -> String {
    s.template
        .replace("{query}", &transport::encode_component(query))
        .replace("{limit}", &limit.to_string())
}

fn render_search(r: &SearchReport) {
    let s = &r.search;
    if s.candidates.is_empty() {
        println!("{} answered nothing for `{}`.", s.pack, s.query);
    }
    for c in &s.candidates {
        match &c.title {
            Some(t) => println!("{}  {t}", c.identifier),
            None => println!("{}", c.identifier),
        }
    }
    if s.answered == Answered::Fixture {
        println!(
            "\n(answered from {}'s recorded fixture; nothing was asked)",
            s.pack
        );
    }
}

// ── add ──────────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct AddReport {
    drafts: Vec<Drafted>,
    /// What `--fetch` did with each new entry: `catalog-fetch`'s own outcome.
    fetched: Vec<catalog::EntryOutcome>,
}

#[derive(Serialize)]
struct Drafted {
    /// The entry's file stem, and its `name:`.
    entry: String,
    /// `.yidam/catalog/<entry>.md`.
    path: String,
    /// Whether the file was written. False on `--dry-run`.
    written: bool,
    commit: Option<Commit>,
    #[serde(flatten)]
    resolved: Resolved,
}

/// Ask `r`'s publisher for `r.url` through the policy a fetch would use, and return the body.
///
/// `label` is what the request is for, in the words a refusal names it by.
fn ask_publisher(
    session: &mut transport::Session,
    label: &str,
    r: &resolve::Resolved,
    ctx: &Asking,
) -> Result<Vec<u8>, String> {
    let policy = location::policy_for(label, r, ctx).map_err(|u| u.message())?;
    match session.read(&r.url, &policy) {
        Ok(Ok(body)) => Ok(body),
        Ok(Err(refused)) => Err(format!(
            "{} answered HTTP {} {}",
            r.pack, refused.status, refused.reason
        )),
        Err(e) => Err(format!("{e:#}")),
    }
}

/// Answers each describe by asking the publisher, as `catalog fetch` would ask it: one session,
/// spaced by each pack's `min_interval`, sending the credentials its transport declares.
struct Network<'a> {
    session: transport::Session,
    ctx: Asking<'a>,
}

impl Asker for Network<'_> {
    fn answered(&self) -> Answered {
        Answered::Network
    }
    /// `url` is what the scheme resolves the identifier to, or the listing or catalog a lookup
    /// scheme reads (#1342). Either is on the host the pack declares, so its transport applies.
    fn ask(
        &mut self,
        _: &Pack,
        _: &Manifest,
        identifier: &str,
        url: &str,
    ) -> Result<Vec<u8>, String> {
        let scheme = identifier.split_once(':').map_or(identifier, |(s, _)| s);
        let Some((pack, transport)) = self.ctx.packs.transport_of(scheme) else {
            return Err(format!("no enabled source pack declares `{scheme}`"));
        };
        let r = resolve::Resolved {
            pack: pack.to_string(),
            scheme: scheme.to_string(),
            url: url.to_string(),
            transport: transport.clone(),
        };
        ask_publisher(&mut self.session, identifier, &r, &self.ctx)
    }
}

/// Run `f` with the asker each describe is answered through: the pack's recorded fixtures when
/// `offline`, and otherwise the publisher, asked as `catalog fetch` would ask it.
pub(crate) fn with_asker<T>(
    root: &Path,
    packs: &[Pack],
    offline: bool,
    f: impl FnOnce(&mut dyn Asker) -> T,
) -> Result<T> {
    if offline {
        return Ok(f(&mut draft::Fixtures { root }));
    }
    let env = Env::process();
    let contact = transport::contact(&env).map_err(anyhow::Error::msg)?;
    let enabled = Enabled::from_packs(packs);
    let mut network = Network {
        session: transport::Session::from_env(&env)?,
        ctx: Asking {
            root,
            bindings: &[],
            packs: &enabled,
            contact: contact.as_deref(),
            env: &env,
        },
    };
    Ok(f(&mut network))
}

fn add(
    root: &Path,
    identifiers: &[String],
    fetch: bool,
    offline: bool,
    dry_run: bool,
    format: Format,
) -> Result<()> {
    let packs = sources::load(root)?;
    let catalog_dir = crate::paths::yidam_catalog_dir(root);
    let enabled = Enabled::from_packs(&packs);
    let held = catalogued(&catalog_dir, &enabled);

    // Every identifier resolves, or nothing is written: a run that wrote two of three entries
    // and then refused would leave a person to work out which.
    let (resolved, refused) = with_asker(root, &packs, offline, |asker| {
        let mut resolved = Vec::new();
        let mut refused = Vec::new();
        let mut taken: Vec<String> = Vec::new();
        for raw in identifiers {
            match draft::resolve(root, &packs, raw, asker) {
                Err(why) => refused.push(why),
                Ok(r) => {
                    if let Some((id, at)) = r.locations.iter().find_map(|l| {
                        held.get(enabled.source_of(&l.identifier).as_ref())
                            .map(|at| (&l.identifier, at))
                    }) {
                        refused.push(format!(
                            "`{id}` is already catalogued in {at}; a second entry for one \
                             source would split what is said about it"
                        ));
                        continue;
                    }
                    let entry = free_slug(&catalog_dir, &slug_for(&r), &taken);
                    taken.push(entry.clone());
                    resolved.push((entry, r));
                }
            }
        }
        (resolved, refused)
    })?;
    if !refused.is_empty() {
        bail!(
            "nothing was written:\n{}",
            refused
                .iter()
                .map(|r| format!("  {r}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    let mut writer = Writer::WorkingTree;
    let mut drafts = Vec::new();
    for (entry, r) in resolved {
        let rel = format!(".yidam/catalog/{entry}.md");
        let mut commit = None;
        if !dry_run {
            writer.require_clean(root, std::slice::from_ref(&rel))?;
            let (subject, body) = message(&entry, &r);
            commit = writer.commit(
                root,
                catalog::who().pair(),
                &subject,
                &body,
                &[(rel.clone(), entry_text(&entry, &r))],
            )?;
        }
        drafts.push(Drafted {
            entry,
            path: rel,
            written: !dry_run,
            commit,
            resolved: r,
        });
    }

    let mut fetched = Vec::new();
    if fetch {
        for d in &drafts {
            let opts = catalog::FetchOptions {
                entry: Some(d.entry.clone()),
                location: None,
                bind: Vec::new(),
                dry_run: false,
                archive: false,
                archive_urls: false,
                format,
            };
            fetched.extend(catalog::fetch_in(
                root,
                &opts,
                &mut writer,
                &Env::process(),
            )?);
        }
    }

    let report = AddReport { drafts, fetched };
    crate::report::finish(root, format, report, |r| render_add(r, dry_run, fetch))
}

/// Every source the catalog already records, by [`Enabled::source_of`] its identifier, and the
/// entry it is in. A lookup scheme's identifier is held without its pin, so adding it again
/// finds the entry that pinned an older file.
pub(crate) fn catalogued(dir: &Path, enabled: &Enabled) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for path in crate::walk::walk_md_files(dir) {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        for l in crate::parse::parse_frontmatter(&text)
            .location
            .unwrap_or_default()
        {
            if l.kind.as_deref() == Some("identifier") {
                if let Some(v) = l.value {
                    out.entry(enabled.source_of(v.trim()).into_owned())
                        .or_insert_with(|| format!(".yidam/catalog/{name}"));
                }
            }
        }
    }
    out
}

/// The entry's stem: the describe's name where there is one, else the identifier.
pub(crate) fn slug_for(r: &Resolved) -> String {
    let from = r
        .draft
        .name
        .as_deref()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or(&r.identifier);
    let out = slug(from);
    if out.is_empty() {
        "source".into()
    } else {
        out
    }
}

/// `from` lowercased, each run of anything but ASCII letters and digits one `-`, and cut to
/// sixty characters at a word boundary. Empty when `from` holds no letter or digit.
///
/// `pub(crate)` for `import notes`, which names a node after its note by the same rule.
pub(crate) fn slug(from: &str) -> String {
    let mut out = String::new();
    for c in from.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    // Sixty characters at a word boundary: a title is a sentence, and a file name is not.
    let mut out = out.trim_matches('-').to_string();
    if out.len() > 60 {
        let cut = out[..60].rfind('-').unwrap_or(60);
        out.truncate(cut);
    }
    out
}

/// `base`, or `base-2`, `base-3`… — the first that is neither on disk nor taken by this run.
pub(crate) fn free_slug(dir: &Path, base: &str, taken: &[String]) -> String {
    let free = |s: &str| !dir.join(format!("{s}.md")).exists() && !taken.iter().any(|t| t == s);
    if free(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|s| free(s))
        .unwrap_or_else(|| base.to_string())
}

/// A YAML scalar, quoted when YAML would read it as something else.
fn scalar(s: &str) -> String {
    yidam_core::yaml::to_string(s)
        .map(|y| y.trim_end().to_string())
        .unwrap_or_else(|_| format!("{s:?}"))
}

/// The draft entry: frontmatter from the resolution, body from the pack.
fn entry_text(entry: &str, r: &Resolved) -> String {
    format!("---\n{}---\n\n{}", frontmatter(entry, r), body(r))
}

/// The draft's frontmatter, between the `---` fences and without them.
pub(crate) fn frontmatter(entry: &str, r: &Resolved) -> String {
    let d = &r.draft;
    let mut out = String::new();
    let _ = writeln!(out, "name: {}", scalar(entry));
    if let Some(desc) = d.description.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = writeln!(out, "description: {}", scalar(desc.trim()));
    }
    if let Some(kind) = &d.kind {
        let _ = writeln!(out, "type: {}", scalar(kind));
    }
    out.push_str("obtained: false\n");
    if let Some(date) = d.date.as_deref().filter(|s| !s.trim().is_empty()) {
        let _ = writeln!(out, "date: {}", scalar(date.trim()));
    }
    if let Some(ttl) = r.ttl_days {
        let _ = writeln!(out, "ttl_days: {ttl}");
    }
    // An imported record with neither a DOI nor a URL has nowhere to be found yet.
    if !r.locations.is_empty() {
        out.push_str("location:\n");
    }
    for l in &r.locations {
        out.push_str("  - kind: identifier\n");
        let _ = writeln!(out, "    value: {}", scalar(&l.identifier));
        let _ = writeln!(out, "    description: {}", scalar(&l.description()));
    }
    out
}

/// The draft's body: the source's title, then the pack's `entry.md` below its own H1.
pub(crate) fn body(r: &Resolved) -> String {
    let title = r
        .draft
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&r.identifier);
    let mut out = format!("# {title}\n\n");
    // The pack's own H1 names the pack, not the source, so the entry's title replaces it.
    let body = r.body.trim_start();
    let body = match body.strip_prefix("# ") {
        Some(rest) => rest.split_once('\n').map_or("", |(_, b)| b).trim_start(),
        None => body,
    };
    out.push_str(body);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// The `catalog:` commit: what was added, from where, and what the draft could not fill.
fn message(entry: &str, r: &Resolved) -> (String, String) {
    let subject = format!("catalog: {entry} from {}", r.identifier);
    let mut body = format!(
        "A draft entry from the {} pack, written `obtained: false`: nothing has been read.\n",
        r.pack
    );
    if r.locations.len() > 1 {
        body.push_str("\nLocations:\n");
        for l in &r.locations {
            let _ = writeln!(body, "- {} ({})", l.identifier, l.description());
        }
    }
    match &r.draft.by {
        Some(by) => {
            let _ = writeln!(body, "\nDescribed by {by}.");
        }
        None => {
            if let Some(why) = &r.draft.why {
                let _ = writeln!(body, "\nNot described: {why}.");
            }
        }
    }
    if !r.draft.unfilled.is_empty() {
        let _ = writeln!(body, "Unfilled: {}.", r.draft.unfilled.join(", "));
    }
    (subject, body)
}

fn render_add(r: &AddReport, dry_run: bool, fetch: bool) {
    for d in &r.drafts {
        let verb = if dry_run { "would write" } else { "wrote" };
        println!("{} — {verb} {}", d.resolved.identifier, d.path);
        for l in &d.resolved.locations {
            println!("  {}  {}", l.identifier, l.url);
        }
        match &d.resolved.draft.by {
            Some(by) => println!("  described by {by}"),
            None => {
                if let Some(why) = &d.resolved.draft.why {
                    println!("  not described: {why}");
                }
            }
        }
        if !d.resolved.draft.unfilled.is_empty() {
            println!("  unfilled: {}", d.resolved.draft.unfilled.join(", "));
        }
        for u in &d.resolved.unfollowed {
            println!("  not followed: {u}");
        }
        if let Some(c) = &d.commit {
            println!("  {} {}", &c.sha[..c.sha.len().min(7)], c.subject);
        }
    }
    if fetch {
        println!();
        print!("{}", catalog::render_fetched(&r.fetched, false));
    }
}

// ── import ───────────────────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct ImportReport {
    import: Imported,
}

/// What `source import` made of a bibliography.
#[derive(Serialize)]
struct Imported {
    /// The file, as it was named on the command line.
    file: String,
    from: bibliography::Format,
    /// How many records the file holds: `entries` and `refused` together.
    records: usize,
    entries: Vec<ImportedEntry>,
    refused: Vec<RefusedRecord>,
    /// The proposal branch the entries are on, or would be on under `--dry-run`. Null when
    /// no record could be drafted.
    branch: Option<String>,
    /// The `catalog:` commit this run wrote. Null on `--dry-run`, when nothing was drafted,
    /// and when the branch already held these entries.
    commit: Option<Commit>,
    /// The branch already held exactly these entries, so nothing moved.
    unchanged: bool,
}

#[derive(Serialize)]
struct ImportedEntry {
    /// The record's key, as the file spells it.
    key: String,
    /// The entry's file stem and `name:`: the key, as a slug.
    entry: String,
    path: String,
    #[serde(rename = "type")]
    kind: String,
    /// The `doi:` identifier, when the record has a DOI.
    identifier: Option<String>,
    /// The pack whose scheme resolved the identifier. Null when no enabled pack declares it,
    /// and the identifier is written as it is.
    pack: Option<String>,
    url: Option<String>,
}

#[derive(Serialize)]
struct RefusedRecord {
    key: String,
    /// The line the record starts on. BibTeX only.
    line: Option<usize>,
    reason: String,
}

/// Answers nothing: `import` drafts from the file, and asks no publisher.
struct Unasked;

impl Asker for Unasked {
    fn answered(&self) -> Answered {
        Answered::Fixture
    }
    fn ask(&mut self, _: &Pack, _: &Manifest, _: &str, _: &str) -> Result<Vec<u8>, String> {
        Err("`source import` drafts from the file, and asks no publisher".into())
    }
}

/// A record that will be written, with what it is written from.
struct Planned {
    key: String,
    entry: String,
    resolved: Resolved,
    url: Option<String>,
}

/// What every record is checked against: the packs, the catalog, and the rest of the file.
struct Checking<'a> {
    root: &'a Path,
    packs: &'a [Pack],
    enabled: Enabled,
    /// [`catalogued`], lowercased: a DOI is the same DOI in either case.
    held: HashMap<String, String>,
    records: &'a [Record],
    by_entry: HashMap<String, Vec<usize>>,
    by_doi: HashMap<String, Vec<usize>>,
    from: bibliography::Format,
}

fn import(
    root: &Path,
    file: &Path,
    from: Option<bibliography::Format>,
    force: bool,
    dry_run: bool,
    format: Format,
) -> Result<()> {
    let text =
        std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let from = from.unwrap_or_else(|| bibliography::Format::detect(file, &text));
    let records = bibliography::read(from, &text)
        .map_err(|e| anyhow::anyhow!("{}: {e}. Nothing was written.", file.display()))?;

    let packs = sources::load(root)?;
    let enabled = Enabled::from_packs(&packs);
    let held = catalogued(&crate::paths::yidam_catalog_dir(root), &enabled)
        .into_iter()
        .map(|(k, v)| (k.to_lowercase(), v))
        .collect();
    // A key or a DOI on two records makes each of them a guess, so every one is refused.
    let mut by_entry: HashMap<String, Vec<usize>> = HashMap::new();
    let mut by_doi: HashMap<String, Vec<usize>> = HashMap::new();
    for (n, r) in records.iter().enumerate() {
        by_entry.entry(slug(&r.key)).or_default().push(n);
        if let Some(d) = &r.doi {
            by_doi.entry(d.to_lowercase()).or_default().push(n);
        }
    }
    let checking = Checking {
        root,
        packs: &packs,
        enabled,
        held,
        records: &records,
        by_entry,
        by_doi,
        from,
    };

    let mut planned = Vec::new();
    let mut refused = Vec::new();
    for r in &records {
        match checking.plan(r) {
            Ok(p) => planned.push(p),
            Err(reason) => refused.push(RefusedRecord {
                key: r.key.clone(),
                line: r.line,
                reason,
            }),
        }
    }

    let mut report = Imported {
        file: file.display().to_string(),
        from,
        records: records.len(),
        entries: planned.iter().map(entry_of).collect(),
        refused,
        branch: None,
        commit: None,
        unchanged: false,
    };
    if !planned.is_empty() {
        let (full, short) = write::head(root)?;
        let stem = slug(&file.file_stem().unwrap_or_default().to_string_lossy());
        let branch = format!(
            "propose/import/{}/{short}",
            if stem.is_empty() {
                "bibliography"
            } else {
                &stem
            }
        );
        if !dry_run {
            let name = file.file_name().map_or_else(
                || file.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            let landing = Landing {
                head: &full,
                branch: &branch,
                name: &name,
                from,
                force,
            };
            let landed = land(root, &landing, &planned, &report.refused)?;
            report.unchanged = landed.is_none();
            report.commit = landed;
        }
        report.branch = Some(branch);
    }
    let passed = report.refused.is_empty();
    crate::report::gate(root, format, ImportReport { import: report }, passed, |r| {
        render_import(&r.import, dry_run);
    })
}

fn entry_of(p: &Planned) -> ImportedEntry {
    let r = &p.resolved;
    ImportedEntry {
        key: p.key.clone(),
        entry: p.entry.clone(),
        path: format!(".yidam/catalog/{}.md", p.entry),
        kind: r.draft.kind.clone().unwrap_or_default(),
        identifier: r.locations.first().map(|l| l.identifier.clone()),
        pack: (!r.pack.is_empty()).then(|| r.pack.clone()),
        url: p.url.clone(),
    }
}

impl Checking<'_> {
    /// The records `ns` names, by key and line, for a refusal to point at.
    fn named(&self, ns: &[usize]) -> String {
        ns.iter()
            .map(|n| {
                let o = &self.records[*n];
                match o.line {
                    Some(l) => format!("`{}` (line {l})", o.key),
                    None => format!("`{}`", o.key),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Whether `r` can be drafted, and what from. `Err` is why it is refused, in words a
    /// person correcting the file can act on.
    fn plan(&self, r: &Record) -> Result<Planned, String> {
        if r.key.trim().is_empty() {
            return Err("it has no key, so nothing names its entry".into());
        }
        let entry = slug(&r.key);
        if entry.is_empty() {
            return Err(format!(
                "its key `{}` holds no letter or digit to name an entry by",
                r.key
            ));
        }
        let same = &self.by_entry[&entry];
        if same.len() > 1 {
            return Err(format!(
                "its key names the entry `{entry}`, as {} records' keys do: {}",
                same.len(),
                self.named(same)
            ));
        }
        let Some(kind) = bibliography::catalog_type(self.from, &r.kind) else {
            return Err(format!(
                "`{}` is not a type the importer maps to a catalog type; it maps {}",
                r.kind,
                bibliography::known_types(self.from)
                    .iter()
                    .map(|(k, _)| *k)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        };
        if r.title.is_none() && r.doi.is_none() && r.url.is_none() {
            return Err("it has no title, no DOI and no URL, so nothing names the source".into());
        }
        let rel = format!(".yidam/catalog/{entry}.md");
        if self.root.join(&rel).exists() {
            return Err(format!("{rel} is already in the catalog"));
        }
        let draft = Draft {
            name: r.title.clone(),
            kind: Some(kind.to_string()),
            date: r.date.clone(),
            description: Some(bibliography::description(r)),
            ..Draft::default()
        }
        .settled();
        // The address the DOI resolves to is not a second location.
        let url = r
            .url
            .clone()
            .filter(|u| r.doi.as_deref() != Some(bibliography::normalize_doi(u).as_str()));
        let planned = |resolved| Planned {
            key: r.key.clone(),
            entry: entry.clone(),
            resolved,
            url: url.clone(),
        };
        let Some(doi) = &r.doi else {
            return Ok(planned(unresolved(
                url.clone().unwrap_or_else(|| r.key.clone()),
                Vec::new(),
                draft,
            )));
        };
        let same = &self.by_doi[&doi.to_lowercase()];
        if same.len() > 1 {
            return Err(format!(
                "its DOI `{doi}` is on {} records: {}",
                same.len(),
                self.named(same)
            ));
        }
        let id = format!("doi:{doi}");
        if let Some(at) = self.held.get(&self.enabled.source_of(&id).to_lowercase()) {
            return Err(format!(
                "`{id}` is already catalogued in {at}; a second entry for one source would \
                 split what is said about it"
            ));
        }
        let resolved = match self.enabled.resolve(&id) {
            // A corpus without the scholarly pack still records the DOI, as it did before
            // packs, and a fetch passes over it.
            Err(Refusal::NoPack { .. }) => {
                let located = Located {
                    identifier: id.clone(),
                    url: String::new(),
                    via: None,
                    read_off: None,
                };
                unresolved(id, vec![located], draft)
            }
            Err(refusal) => return Err(refusal.message(&id)),
            Ok(_) => {
                let mut resolved = draft::resolve(self.root, self.packs, &id, &mut Unasked)?;
                // Nothing was asked, so no describe named a further identifier to follow.
                resolved.locations.truncate(1);
                resolved.unfollowed.clear();
                resolved.answered = None;
                resolved.draft = draft;
                resolved
            }
        };
        Ok(planned(resolved))
    }
}

/// A record no pack resolves: its own fields, and the template every entry starts from.
fn unresolved(identifier: String, locations: Vec<Located>, draft: Draft) -> Resolved {
    Resolved {
        identifier,
        pack: String::new(),
        locations,
        draft,
        ttl_days: None,
        answered: None,
        unfollowed: Vec::new(),
        body: draft::ENTRY_TEMPLATE.to_string(),
    }
}

/// An imported entry: [`frontmatter`] and [`body`], with the record's URL as a location.
fn import_text(entry: &str, r: &Resolved, url: Option<&str>) -> String {
    let mut fm = frontmatter(entry, r);
    if let Some(u) = url {
        if r.locations.is_empty() {
            fm.push_str("location:\n");
        }
        fm.push_str("  - kind: url\n");
        let _ = writeln!(fm, "    value: {}", scalar(u));
        fm.push_str("    description: the address the bibliography gives\n");
    }
    format!("---\n{fm}---\n\n{}", body(r))
}

/// Where an import's commit goes, and what it is called.
struct Landing<'a> {
    /// The full sha the commit is built on.
    head: &'a str,
    branch: &'a str,
    /// The file's name, for the subject.
    name: &'a str,
    from: bibliography::Format,
    force: bool,
}

/// Write the entries as one `catalog:` commit on the proposal branch, through
/// [`crate::cmd::import::land`]. `None` when the branch already holds exactly these entries.
fn land(
    root: &Path,
    to: &Landing,
    planned: &[Planned],
    refused: &[RefusedRecord],
) -> Result<Option<Commit>> {
    let files: Vec<(String, String)> = planned
        .iter()
        .map(|p| {
            (
                format!(".yidam/catalog/{}.md", p.entry),
                import_text(&p.entry, &p.resolved, p.url.as_deref()),
            )
        })
        .collect();
    let n = planned.len();
    let subject = format!(
        "catalog: {n} entr{} from {}",
        if n == 1 { "y" } else { "ies" },
        to.name
    );
    let mut body = format!(
        "Draft entries from a {} bibliography, each written `obtained: false`: nothing has \
         been read, and no publisher was asked.\n\n",
        match to.from {
            bibliography::Format::Bibtex => "BibTeX",
            bibliography::Format::CslJson => "CSL-JSON",
        }
    );
    for p in planned {
        let at = p
            .resolved
            .locations
            .first()
            .map(|l| l.identifier.as_str())
            .or(p.url.as_deref())
            .unwrap_or("no location");
        let _ = writeln!(body, "- {} ({at})", p.entry);
    }
    if !refused.is_empty() {
        let _ = writeln!(body, "\nRefused, and not written:");
        for r in refused {
            let _ = writeln!(body, "- {}: {}", r.key, r.reason);
        }
    }

    let proposal = crate::cmd::import::Proposal {
        head: to.head,
        branch: to.branch,
        force: to.force,
    };
    crate::cmd::import::land(
        root,
        &proposal,
        catalog::who().pair(),
        &subject,
        &body,
        &files,
    )
}

fn render_import(r: &Imported, dry_run: bool) {
    let verb = if dry_run { "would write" } else { "drafted" };
    println!(
        "{}: {} record{}, {} drafted, {} refused.",
        r.file,
        r.records,
        if r.records == 1 { "" } else { "s" },
        r.entries.len(),
        r.refused.len()
    );
    for e in &r.entries {
        let at = e
            .identifier
            .as_deref()
            .or(e.url.as_deref())
            .unwrap_or("no location");
        println!("  {verb} {}  {at}", e.path);
    }
    if !r.refused.is_empty() {
        println!();
        println!("Refused, and not written:");
        for f in &r.refused {
            match f.line {
                Some(l) => println!("  {} (line {l}): {}", f.key, f.reason),
                None => println!("  {}: {}", f.key, f.reason),
            }
        }
    }
    let Some(branch) = &r.branch else {
        return;
    };
    println!();
    if dry_run {
        println!("Would commit them on {branch}. Nothing was written.");
    } else if r.unchanged {
        println!("{branch} already holds these entries; nothing was written.");
    } else {
        if let Some(c) = &r.commit {
            println!("{} {} on {branch}", &c.sha[..c.sha.len().min(7)], c.subject);
        }
        println!("  review: git log --reverse -p HEAD..{branch}");
        println!("  accept: git merge {branch}");
    }
}

/// `yidam source`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct SourceArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: SourceCommand,
}

impl SourceArgs {
    /// Run `yidam source` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.root.as_deref(), self.sub)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::error::ErrorKind;
    use clap::Parser;
    use std::path::Path;

    use super::{SourceArgs, SourceCommand};

    #[derive(Parser)]
    struct SourceArgsHarness {
        #[command(flatten)]
        args: SourceArgs,
    }

    fn source_args(argv: &[&str]) -> Result<SourceArgs, clap::Error> {
        SourceArgsHarness::try_parse_from(std::iter::once("source").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn source_declares_root_and_five_subcommands_one_of_which_is_required() {
        assert_eq!(
            crate::cmd::args::declared::<SourceArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<SourceArgsHarness>();
        assert!(required);
        assert_eq!(names, ["check", "list", "search", "add", "import"]);
    }

    #[test]
    fn source_root_and_each_subcommand_land_in_their_own_fields() {
        let a = source_args(&["--root", "there", "list", "--format", "json"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, SourceCommand::List { format } if format.is_json()));
        assert!(matches!(
            source_args(&["check"]).unwrap().sub,
            SourceCommand::Check { format } if !format.is_json()
        ));
        match source_args(&[
            "search",
            "crossref",
            "river gauges",
            "--limit",
            "3",
            "--offline",
        ])
        .unwrap()
        .sub
        {
            SourceCommand::Search {
                pack,
                query,
                limit,
                offline,
                ..
            } => {
                assert_eq!(
                    (pack.as_str(), query.as_str(), limit),
                    ("crossref", "river gauges", 3)
                );
                assert!(offline);
            }
            other => panic!("search parsed as {other:?}"),
        }
        match source_args(&["add", "doi:10.1/a", "pmc:2", "--dry-run"])
            .unwrap()
            .sub
        {
            SourceCommand::Add {
                identifiers,
                fetch,
                dry_run,
                ..
            } => {
                assert_eq!(identifiers, ["doi:10.1/a", "pmc:2"]);
                assert!(!fetch && dry_run);
            }
            other => panic!("add parsed as {other:?}"),
        }
        match source_args(&["import", "refs.bib", "--dry-run"])
            .unwrap()
            .sub
        {
            SourceCommand::Import {
                file,
                from,
                dry_run,
                ..
            } => {
                assert_eq!(file, Path::new("refs.bib"));
                assert!(from.is_none() && dry_run);
            }
            other => panic!("import parsed as {other:?}"),
        }
    }

    #[test]
    fn source_refuses_no_subcommand_an_unknown_one_root_after_it_and_no_identifier() {
        let e = source_args(&[]).unwrap_err();
        assert_eq!(
            e.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let e = source_args(&["resolve"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidSubcommand);
        let e = source_args(&["check", "--root", "there"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnknownArgument);
        let e = source_args(&["add"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
        let e = source_args(&["add", "doi:10.1/a", "--fetch", "--dry-run"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::ArgumentConflict);
    }
}
