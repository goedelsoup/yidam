//! `yidam catalog fetch` — follow a declared address, keep the bytes, record what was kept.
//!
//! The middle that #720 found missing. A catalog entry carries a dereferenceable address, the
//! linter checks its syntax, the vault content-addresses bytes, `ttl_days` says when it is
//! time and `refresh:` is in the commit vocabulary — and no code path connected the five.
//! This is that path: **address → bytes → cache → record → commit.**
//!
//! # Where a fetch stops
//!
//! At the record. This never authors a corpus node, and the boundary is not a scoping
//! convenience — it is RFC-0026's invariant, which the commit writer enforces mechanically:
//!
//! > A run authors **operational** commits directly. Every **epistemic** commit it produces
//! > goes to a proposal branch, and nothing merges itself.
//!
//! Turning a fetched payload into concepts is `establish:`, which is epistemic, which means a
//! person. #720 says why that line is the one most worth holding: a connector that wrote
//! nodes from JSON would be *"the single change most capable of destroying what makes this
//! corpus worth having — bijection, 2–10 sentences, a human deciding what concept a thing
//! is."*
//!
//! # And where it stops on the way out
//!
//! At the local cache. Uploading is `yidam vault push`, which already exists, already
//! consults `redistributable`, and already refuses to send what a corpus marked private. A
//! fetch that also pushed would be a second place that decision is made — and the one place
//! it would be made without a person having looked at the bytes.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::location::{self, Plan};
use super::paging;
use super::record;
use super::superseded;
use super::transport::{self, Next, Policy, Session};
use crate::cmd::operational::{Commit, Writer};
use crate::env::Env;
use crate::parse::{parse_frontmatter, ArtifactOrigin, CatalogArtifact, CatalogLocation};
use crate::paths::yidam_catalog_dir;
use crate::sources::manifest::Paginate;
use crate::sources::reading;
use crate::sources::resolve::{Enabled, WAYBACK};
use crate::vault::{Cache, ContentHash, Route};
use crate::walk::walk_md_files;

pub struct FetchOptions {
    /// Restrict to one entry, by file stem or `name:`. Absent means every entry.
    pub entry: Option<String>,
    /// Restrict to one location, by its index in the entry's own `location:` list.
    ///
    /// The same index `ArtifactOrigin::Location` records, so `--location 1` and `from: 1`
    /// name the same thing. An entry commonly lists a human-facing page and a machine
    /// endpoint; without this a fetch would take the page as well.
    pub location: Option<usize>,
    /// `--bind name=value`, filling a `url_template`'s slots.
    pub bind: Vec<(String, String)>,
    /// Resolve and report; fetch nothing, write nothing, commit nothing.
    pub dry_run: bool,
    /// Look each identifier whose pack says `archive = "wayback"` up in the Wayback Machine,
    /// and add the capture nearest its bytes' `retrieved:` date to the entry as a `wayback:`
    /// location.
    ///
    /// A read of the availability API. It never asks the archive to capture anything.
    pub archive: bool,
    /// `--archive=url`: look each `kind: url` location up as well. Not a `url_template`, whose
    /// address changes with its bindings, and not an address already on `web.archive.org`.
    pub archive_urls: bool,
    pub format: crate::report::Format,
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Obtained {
    location: usize,
    declared: String,
    /// The URL or path actually followed, after binding. Equal to `declared` for a `url`.
    followed: String,
    sha256: String,
    bytes: u64,
    media_type: Option<String>,
    /// Whether the cache already held these bytes — a re-fetch that found no change.
    cached: bool,
    /// Where `vault push` would send it, as prose. Never a credential.
    route: String,
    /// `<pack>@<version>` that resolved an identifier location. Absent for every other kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pack: Option<String>,
    /// How many pages made the bytes, where the scheme declares `paginate` (#1341).
    #[serde(skip_serializing_if = "Option::is_none")]
    pages: Option<usize>,
    /// The earlier record these bytes read the same as, where they differ from it (#2838).
    #[serde(skip_serializing_if = "Option::is_none")]
    same_text_as: Option<String>,
    /// The `charset` the server declared, which the record does not keep.
    #[serde(skip)]
    charset: Option<String>,
}

/// A location whose publisher answered with something other than success (RFC-0048 §5).
///
/// A finding on the entry, and not retried. A 403 is the publisher's answer, and nothing here
/// steps around it.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Declined {
    location: usize,
    declared: String,
    /// The URL asked, with no credential in it.
    followed: String,
    status: u16,
    why: String,
}

/// A Wayback capture `--archive` looked up for one location.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Archived {
    location: usize,
    /// The address looked up.
    followed: String,
    /// The date the lookup asked for the capture nearest, `YYYY-MM-DD`: when the entry's bytes
    /// were retrieved (#1366). Absent when the run obtained bytes the entry did not hold, or the
    /// location has no record, and the archive answered with the capture nearest today.
    asked: Option<String>,
    /// The capture's date, `YYYY-MM-DD`. Absent when the archive holds no successful capture.
    captured: Option<String>,
    /// The `wayback:` location added to the entry. Absent with no capture, and on a dry run.
    added: Option<String>,
    /// The digest of the capture's `id_` bytes, read until that location holds a record of
    /// them, and recorded as its artifact (#1589) unless the entry already holds the same bytes
    /// with no `from:`. Absent when the capture could not be read.
    sha256: Option<String>,
    /// Whether the capture's bytes equal the source's: this run's, or the latest record's where
    /// the publisher declined. Absent when either digest is, or the source is paginated. A
    /// mismatch never fails the run.
    matches: Option<bool>,
    /// Whether the source is paginated, so `matches` is absent by design. Text only.
    #[serde(skip)]
    paged: bool,
    /// False when `sha256` was read but no record of it lands: a held record of the same bytes
    /// with no `from:` stands for every location. Text only.
    #[serde(skip)]
    recorded: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct Skipped {
    location: usize,
    declared: String,
    why: String,
    /// Whether it was skipped because no credential the pack scopes is for the host it asks
    /// (#2901). That fails the run. Not serialized: `why` names both hosts.
    #[serde(skip)]
    mismatched: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct EntryOutcome {
    pub(crate) entry: String,
    obtained: Vec<Obtained>,
    skipped: Vec<Skipped>,
    /// Locations the publisher refused. Any one fails the run.
    refused: Vec<Declined>,
    /// What `--archive` found. Empty without it.
    archived: Vec<Archived>,
    /// Absent when nothing changed, which is the ordinary result of a re-run.
    pub(crate) commit: Option<Commit>,
    /// Nodes citing this entry that were read against an earlier version of it, when this run
    /// recorded a new one (#1200). Repo-relative and sorted; empty on every other run.
    ///
    /// Every node citing the entry, and not a subset, because the version did not exist until
    /// this run: nothing can have been written against it yet. `yidam due` keeps the list after
    /// this report is gone, and drops a node once a commit touches it.
    superseded: Vec<String>,
}

/// `fetched`, and deliberately not `entries`.
///
/// The report contract already declares `entries` — as `log`'s commits, with a required
/// `hash`/`verb`/`subject` shape — and a second meaning under one key is how a consumer comes
/// to decode one report as another. `report.schema.json` refused this before it shipped,
/// which is the gate doing exactly what it is for.
impl EntryOutcome {
    /// Whether a publisher refused any location of this entry, or this run refused to ask one
    /// whose host no scoped credential names.
    pub(crate) fn was_refused(&self) -> bool {
        !self.refused.is_empty() || self.skipped.iter().any(|s| s.mismatched)
    }

    fn of(entry: String, skipped: Vec<Skipped>) -> Self {
        Self {
            entry,
            obtained: vec![],
            skipped,
            refused: vec![],
            archived: vec![],
            commit: None,
            superseded: vec![],
        }
    }
}

#[derive(serde::Serialize)]
struct FetchReport {
    fetched: Vec<EntryOutcome>,
}

/// Today as `YYYY-MM-DD`, for the `retrieved:` a record carries.
fn today_iso() -> String {
    let (y, m, d) = crate::dates::civil_from_days(crate::dates::today_days());
    format!("{y:04}-{m:02}-{d:02}")
}

/// The entries this run is about.
pub(crate) fn select(catalog: &Path, filter: Option<&str>) -> Result<Vec<PathBuf>> {
    let all = walk_md_files(catalog);
    let Some(want) = filter else {
        // README.md is the REGEN target `catalog-audit` writes, not a source. Excluded here
        // rather than in `walk_md_files`, which several other readers depend on including it.
        return Ok(all
            .into_iter()
            .filter(|p| p.file_name().is_some_and(|n| n != "README.md"))
            .collect());
    };
    let want = want.trim().trim_end_matches(".md");
    let hit: Vec<PathBuf> = all
        .into_iter()
        .filter(|p| {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy();
            if stem == want {
                return true;
            }
            let text = std::fs::read_to_string(p).unwrap_or_default();
            parse_frontmatter(&text).name.as_deref() == Some(want)
        })
        .collect();
    if hit.is_empty() {
        anyhow::bail!(
            "no catalog entry named `{want}`. `yidam catalog audit` lists what this corpus \
             holds."
        );
    }
    Ok(hit)
}

/// Stage bytes somewhere they can be hashed before they are given a name.
///
/// In the cache's own directory rather than a system temp: the file is about to be renamed
/// into place under its digest, and `rename` is atomic only within a filesystem. This is the
/// same reasoning `Cache::put_file` states about its `.part` files, and staging across a
/// filesystem boundary would silently undo it.
///
/// The file goes with the guard, on every way out: what a refused or failed fetch leaves is
/// the bytes that were too many to keep.
pub(super) fn staging(cache: &Cache, n: usize) -> Staged {
    Staged(staging_dir(cache).join(format!("{}-{n}", std::process::id())))
}

fn staging_dir(cache: &Cache) -> PathBuf {
    cache.root().join("staging")
}

/// A staged file, removed when this goes out of scope.
pub(super) struct Staged(PathBuf);

impl std::ops::Deref for Staged {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Staged {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Remove what an interrupted run left staged: every `<pid>-<n>` file, `.partial` or not, whose
/// process has exited. Best-effort, since a leftover costs disk and nothing else.
fn sweep_staging(cache: &Cache) {
    let Ok(entries) = std::fs::read_dir(staging_dir(cache)) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(pid) = name.split_once('-').and_then(|(pid, _)| pid.parse().ok()) else {
            continue;
        };
        if pid != std::process::id() && !crate::staged::alive(pid, &path) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Where one run's requests go and what they carry.
struct Network<'a> {
    session: Session,
    /// What a plain `url` or `url_template` sends: the contact, and nothing a pack declares.
    plain: Policy,
    vaults: &'a crate::vault::Vaults,
}

/// Follow one location and file the bytes under their digest, or the publisher's refusal.
fn obtain(
    plan: &Plan,
    index: usize,
    cache: &Cache,
    n: usize,
    net: &mut Network,
) -> Result<std::result::Result<Obtained, Declined>> {
    let staged = staging(cache, n);
    let declined = |followed: String, status: u16, why: String| Declined {
        location: index,
        declared: plan.declared().to_string(),
        followed,
        status,
        why,
    };
    let refusal = |r: transport::Refused| {
        if r.reason.is_empty() {
            format!("HTTP {}", r.status)
        } else {
            format!("HTTP {} {}", r.status, r.reason)
        }
    };
    let mut pages = None;
    let answer = match plan {
        Plan::File { path, .. } => Ok(transport::read_local(path, &staged)?),
        Plan::Url { url, .. } => net.session.get(url, &net.plain, &staged)?,
        Plan::Identifier {
            url,
            policy,
            paginate: None,
            ..
        } => net.session.get(url, policy, &staged)?,
        Plan::Identifier {
            url,
            policy,
            paginate: Some(p),
            ..
        } => match obtain_pages(url, p, policy, &staged, net)? {
            Ok((fetched, n)) => {
                pages = Some(n);
                Ok(fetched)
            }
            Err((followed, status, why)) => return Ok(Err(declined(followed, status, why))),
        },
    };
    let fetched = match answer {
        Ok(f) => f,
        Err(r) => {
            let why = refusal(r.clone());
            return Ok(Err(declined(plan.followed(), r.status, why)));
        }
    };
    // A page that says it was cut short is not the source. Recorded, its digest would stand for
    // a dataset it holds the first thousand rows of. A paged read has refused its own.
    let cut = if pages.is_some() || matches!(plan, Plan::File { .. }) {
        None
    } else if paging::truncated(&staged).with_context(|| format!("reading {}", staged.display()))? {
        Some(format!("`{}: true`", paging::TRUNCATED))
    } else if fetched.next != Next::None && !paging::is_html(fetched.media_type.as_deref()) {
        Some("a `Link` header naming a next page".to_string())
    } else {
        None
    };
    if let Some(cut) = cut {
        let how = match plan {
            Plan::Identifier { .. } => "its scheme declares no `paginate`",
            _ => "a `url` is fetched in one request; cite it by an identifier whose scheme declares `paginate`",
        };
        return Ok(Err(declined(
            plan.followed(),
            200,
            format!(
                "HTTP 200 with {cut}: the publisher sent one page of a longer answer, and {how}"
            ),
        )));
    }

    let hash =
        ContentHash::of_file(&staged).with_context(|| format!("hashing {}", staged.display()))?;
    let bytes = std::fs::metadata(&staged)
        .with_context(|| format!("sizing {}", staged.display()))?
        .len();
    let cached = cache.contains(&hash);
    cache.put_file(&staged, &hash)?;

    // Routed but not recorded — see `artifact_for`. Reported so a person can see where
    // `vault push` would send it before they run it.
    let route = match net.vaults.route(crate::vault::CATALOG_KIND, None) {
        Route::To(name, cfg) => format!("{name} ({})", cfg.url),
        Route::Local => "the local cache only".to_string(),
        Route::Unroutable(why) => format!("nowhere yet — {why}"),
    };

    Ok(Ok(Obtained {
        location: index,
        declared: plan.declared().to_string(),
        followed: plan.followed(),
        sha256: hash.as_str().to_string(),
        bytes,
        media_type: fetched.media_type,
        cached,
        route,
        pack: pack_of(plan),
        pages,
        same_text_as: None,
        charset: fetched.charset,
    }))
}

/// A page's finding: the address asked, the status it answered, and why.
type PageRefused = (String, u16, String);

/// Ask each page of a paged address in turn, and stage the one document they make (#1341).
///
/// A page the publisher refuses, or one that is not the shape `paginate` declares, is the
/// location's finding: the page's address, its status, and why.
fn obtain_pages(
    url: &str,
    p: &Paginate,
    policy: &Policy,
    staged: &Path,
    net: &mut Network,
) -> Result<std::result::Result<(transport::Fetched, usize), PageRefused>> {
    let mut pager = paging::Pager::new(p, url).map_err(anyhow::Error::msg)?;
    let mut first = None;
    let (mut held, most) = (0, net.session.max_paged());
    loop {
        let asked = pager.url();
        let fetched = match net.session.get(&asked, policy, staged)? {
            Ok(f) => f,
            Err(r) => {
                let why = format!(
                    "{} on page {}",
                    format!("HTTP {} {}", r.status, r.reason).trim_end(),
                    pager.pages() + 1
                );
                return Ok(Err((asked, r.status, why)));
            }
        };
        held += std::fs::metadata(staged)
            .with_context(|| format!("sizing {}", staged.display()))?
            .len();
        if held > most {
            let why = format!(
                "page {} brings the pages to more than {most} bytes, a quarter of {}, which is the most one paged read holds",
                pager.pages() + 1,
                crate::env::FETCH_MAX_BYTES.name
            );
            return Ok(Err((asked, 200, why)));
        }
        let bytes =
            std::fs::read(staged).with_context(|| format!("reading {}", staged.display()))?;
        let step = pager.take(bytes, &fetched.next);
        first.get_or_insert(fetched);
        match step {
            Ok(paging::Step::More) => continue,
            Ok(paging::Step::Done) => break,
            Err(why) => return Ok(Err((asked, 200, why))),
        }
    }
    let n = pager.pages();
    let bytes = pager.into_bytes().map_err(anyhow::Error::msg)?;
    std::fs::write(staged, bytes).with_context(|| format!("writing {}", staged.display()))?;
    Ok(Ok((first.unwrap_or_default(), n)))
}

/// `, in 3 pages` for bytes a paged read made, and nothing for one request's.
fn in_pages(pages: Option<usize>) -> String {
    match pages {
        Some(n) if n > 1 => format!(", in {n} pages"),
        _ => String::new(),
    }
}

fn pack_of(plan: &Plan) -> Option<String> {
    match plan {
        Plan::Identifier { pack, .. } => Some(pack.clone()),
        _ => None,
    }
}

/// `20240102030405` as `2024-01-02`.
fn capture_date(ts: &str) -> String {
    match (ts.get(..4), ts.get(4..6), ts.get(6..8)) {
        (Some(y), Some(m), Some(d)) => format!("{y}-{m}-{d}"),
        _ => ts.to_string(),
    }
}

/// The date a lookup of `origin` asks for the capture nearest, `YYYY-MM-DD` (#1366).
///
/// The date of the bytes the entry holds for the location after this run. `fresh` is the
/// digest this run obtained there, and `None` where the publisher declined.
///
/// - Bytes the entry already held keep their record, since [`record::append_artifacts`] drops
///   a digest it holds, so the date is that record's `retrieved:`. The record from this
///   location is preferred where the same digest is held from more than one. A held record
///   with no usable `retrieved:` asks for none: when those bytes were taken is not known, and
///   no other record of the location dates them.
/// - Bytes it did not hold were retrieved today, and today is what the archive answers without
///   a date, so none is asked.
/// - Where the publisher declined, the latest record for the location is what the entry holds.
fn asked_date(
    held: &[CatalogArtifact],
    origin: &ArtifactOrigin,
    fresh: Option<&str>,
) -> Option<String> {
    let record = match fresh {
        Some(sha) => {
            let same = |a: &&CatalogArtifact| a.sha256.as_deref() == Some(sha);
            held.iter()
                .filter(same)
                .filter(|a| a.from.as_ref() == Some(origin))
                .next_back()
                .or_else(|| held.iter().filter(same).next_back())?
        }
        None => prior_for(held, origin)?,
    };
    let date = record.retrieved.as_deref()?.trim().get(..10)?;
    let digits: String = date.chars().filter(|c| *c != '-').collect();
    (digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_digit())).then(|| date.to_string())
}

/// `2024-01-05` as the availability API's `20240105`.
fn compact(date: &str) -> String {
    date.replace('-', "")
}

/// The location `--archive` adds for a capture of location `index`, nearest `asked`.
fn archived_location(index: usize, url: &str, ts: &str, asked: Option<&str>) -> CatalogLocation {
    CatalogLocation {
        members: None,
        commit: None,
        repo: None,
        symbol: None,
        kind: Some("identifier".into()),
        value: Some(format!("{WAYBACK}:{ts}/{url}")),
        description: Some(match asked {
            Some(a) => format!(
                "Location {index} as the Wayback Machine captured it on {}, the capture \
                 nearest {a}, when its bytes were retrieved.",
                capture_date(ts)
            ),
            None => format!(
                "Location {index} as the Wayback Machine captured it on {}.",
                capture_date(ts)
            ),
        }),
    }
}

/// The index a capture's location has, or will have once appended.
///
/// The list is built exactly as [`record::append_locations`] builds it: the entry's
/// locations, then each of `added` that neither they nor an earlier one of `added` lists by
/// kind and value. `added` may name locations the entry already holds, and repeats.
fn capture_index(
    locations: &[CatalogLocation],
    added: &[CatalogLocation],
    loc: &CatalogLocation,
) -> usize {
    let same = |a: &CatalogLocation, b: &CatalogLocation| a.kind == b.kind && a.value == b.value;
    let mut listed: Vec<&CatalogLocation> = locations.iter().collect();
    for a in added {
        if !listed.iter().any(|h| same(h, a)) {
            listed.push(a);
        }
    }
    listed
        .iter()
        .position(|h| same(h, loc))
        .unwrap_or(listed.len())
}

/// The digest a capture at index `j` is already known by, and whether it is recorded there.
///
/// This run's read comes first; then the entry's record from that location. `None` means it
/// has to be read: a capture is never assumed to be what nothing has read.
fn known_digest(j: usize, read: &[Obtained], held: &[CatalogArtifact]) -> Option<(String, bool)> {
    if let Some(o) = read.iter().find(|o| o.location == j) {
        return Some((o.sha256.clone(), recordable(held, &o.sha256)));
    }
    prior_for(held, &ArtifactOrigin::Location(j))
        .and_then(|r| r.sha256.clone())
        .map(|h| (h, true))
}

/// Whether [`record::append_artifacts`] will write a record of `sha` under a new location: a
/// held record of the same bytes with no `from:` stands for every location, and blocks it.
fn recordable(held: &[CatalogArtifact], sha: &str) -> bool {
    !held
        .iter()
        .any(|a| a.from.is_none() && a.sha256.as_deref() == Some(sha))
}

/// Whether a plan's bytes are several pages joined, so one page's capture cannot equal them.
fn paginates(plan: &Plan) -> bool {
    matches!(
        plan,
        Plan::Identifier {
            paginate: Some(_),
            ..
        }
    )
}

/// Read a capture's `id_` bytes through the pack that declares `wayback`, as location `index`.
///
/// A capture that cannot be read is still added, unverified: the lookup found it, and a
/// failure here says nothing about the source. So the reason goes to stderr, not the run's
/// refusals, and never fails the run (#1589).
fn read_capture(
    loc: &CatalogLocation,
    index: usize,
    ctx: &location::Context,
    cache: &Cache,
    n: usize,
    net: &mut Network,
) -> Option<Obtained> {
    let value = loc.value.as_deref().unwrap_or_default();
    let why = match location::resolve(loc, ctx) {
        Err(u) => u.message(),
        Ok(plan) => match obtain(&plan, index, cache, n, net) {
            Ok(Ok(o)) => return Some(o),
            Ok(Err(d)) => d.why,
            Err(e) => format!("{e:#}"),
        },
    };
    crate::stderr::log_line!("--archive: {value} was added unread — {why}");
    None
}

/// Whether two digests name the same bytes; unknown when either is absent.
fn same_bytes(capture: Option<&str>, source: Option<&str>) -> Option<bool> {
    Some(capture? == source?)
}

/// What the commit body and the report say about a capture's bytes against its source's.
fn compared(a: &Archived) -> Option<String> {
    a.added.as_ref()?;
    let said = match (a.matches, &a.sha256) {
        (Some(true), _) => format!("its bytes match location {}'s", a.location),
        (Some(false), _) => format!("its bytes differ from location {}'s", a.location),
        (None, Some(_)) if a.paged => format!(
            "location {} is paginated and its capture is one page, so they are not compared",
            a.location
        ),
        (None, Some(_)) => format!("location {} holds no bytes to compare with", a.location),
        (None, None) => return Some("its bytes were not read".to_string()),
    };
    Some(if a.recorded {
        said
    } else {
        format!("{said}; not recorded, as the entry holds these bytes with no `from:`")
    })
}

/// The record an entry already holds for this same location, if any — the one whose
/// decisions a new capture continues.
///
/// **The last such record wins, whatever it says.** The list is chronological, because
/// [`record::append_artifacts`] appends, so the last entry naming this origin is the most
/// recent statement about it. An operator who wrote `redistributable: true` for one edition
/// and `false` for the next has changed their answer, and a third edition must carry the
/// second one; a rule that reached for any `true` in the history would be a ratchet that
/// only ever opens.
///
/// **Keyed on the origin, and only the origin.** A licence and a routing override are facts
/// about the publisher at one address. An entry commonly lists a human-facing page beside a
/// machine endpoint, and carrying the endpoint's permissions onto the page would assert one
/// publisher's terms about another's bytes.
///
/// **A record with no `from:` is no origin, and matches nothing.** Every record
/// [`artifact_for`] writes carries one, so this only skips records written by hand or by a
/// bulk importer — for which the origin genuinely is not known, and guessing it would be
/// lending one publisher's permissions to whatever location a later fetch happens to follow.
/// Measured: a derived corpus holding 35 vault-imported entries and 19 records in one of them
/// has `from:` on none of them, and declares no `location:` either, so a fetch skips all 35
/// before this is reached.
///
/// A record that says nothing is still the most recent record, and nothing is what it
/// carries. Reaching past it to an older one that did speak would be guessing: a silent
/// record written by a person who no longer asserts the field and a silent record written by
/// a machine that never could are the same four lines in the file, and this cannot tell them
/// apart. Entries already carrying a machine-written silence are repaired by an operator
/// editing the latest record once; from there it carries.
fn prior_for<'a>(
    held: &'a [CatalogArtifact],
    origin: &ArtifactOrigin,
) -> Option<&'a CatalogArtifact> {
    held.iter()
        .filter(|a| a.from.as_ref() == Some(origin))
        .next_back()
}

/// The record that lands in the entry's frontmatter.
///
/// **`vault:` and `redistributable:` are never this command's answer — but they are not
/// dropped either.** On a first capture both are absent, for the reasons below. On a
/// re-capture of a location an entry already holds a record for, both are carried forward
/// from that record: they are the operator's own statement about that source, and this
/// command reproduces it rather than either inventing or discarding it.
///
/// `vault:` on a record is an override of what the config's `holds` already decides, and the
/// config is the place that decision belongs: a corpus reorganising its storage edits one
/// file, not every record it has ever written. Stamping the *current route* into each record
/// would freeze a routing answer at fetch time and make the config's own routing dead — and
/// carrying a prior record's override forward is not that. `vault: none` is a decision to
/// keep particular bytes in the local cache and nowhere else, which RFC-0023 relies on being
/// durable where it says `gc` must warn about *"the artifact recorded `vault: none` — the
/// local cache and nowhere else, by decision — for which the cache is the only copy there
/// will ever be."* Letting that lapse at the next edition would
/// route to a store the operator held the previous edition back from, which is the failing
/// direction that loses bytes to a third party rather than merely inconveniencing someone.
///
/// `redistributable:` is a licensing fact about the source — whether these bytes may leave
/// this machine at all — and nothing a fetch observes can establish it. Its own field note
/// says a route is edited casually and a licence is not something that edit may undo. A
/// machine writing a *default* here would be a machine asserting a licence, in a committed
/// file, on the strength of an HTTP 200. Carrying a prior record's value is a different act:
/// the assertion is still the operator's, about the same publisher, and #1074 is what its
/// absence cost — an entry whose earlier records were cleared for redistribution had every
/// re-capture silently refused by `vault push`, one licensing decision re-entered by hand per
/// edition. What a carried value is not is unreviewed: [`message`] names every field it
/// carried and which digest it came from, so the `refresh:` commit a person reads says that a
/// licence was continued and not established.
fn artifact_for(o: &Obtained, prior: Option<&CatalogArtifact>) -> CatalogArtifact {
    CatalogArtifact {
        sha256: Some(o.sha256.clone()),
        bytes: Some(o.bytes),
        media_type: o.media_type.clone(),
        retrieved: Some(today_iso()),
        from: Some(ArtifactOrigin::Location(o.location)),
        // A fetch reads the location's own bytes, not one of several resources behind it.
        resource: None,
        same_text_as: o.same_text_as.clone(),
        vault: prior.and_then(|p| p.vault.clone()),
        redistributable: prior.and_then(|p| p.redistributable),
        // A reading is of these bytes, and a prior record's were of others.
        text: None,
        readings: None,
    }
}

/// The digest of the record `o` would supersede, where a reader would read the same in both
/// (#2838). `None` where it supersedes nothing, reads differently, or cannot be compared: the
/// earlier bytes are not in this cache, or either artifact has no reading.
fn same_text(
    cache: &Cache,
    held: &[CatalogArtifact],
    o: &Obtained,
    ignore: &[String],
) -> Option<String> {
    let new = artifact_for(o, None);
    if !superseded::supersedes(held, &new) {
        return None;
    }
    if o.charset.as_deref().is_some_and(|c| !reading::is_utf8(c)) {
        return None;
    }
    let before = superseded::latest_of(held, &new)?;
    let read = |a: &CatalogArtifact| {
        let kind = reading::Kind::of(a.media_type.as_deref()?)?;
        let hash = ContentHash::parse(a.sha256.as_deref()?).ok()?;
        // Re-hashed, so a damaged cache cannot settle what a committed record says.
        if !matches!(cache.verify(&hash), Ok(crate::vault::Verdict::Intact)) {
            return None;
        }
        let path = cache.path_of(&hash);
        if std::fs::metadata(&path).ok()?.len() > reading::MAX_READ {
            return None;
        }
        Some((kind, reading::of(kind, &std::fs::read(path).ok()?, ignore)?))
    };
    (read(before)? == read(&new)?)
        .then(|| before.sha256.as_deref().map(|h| h.trim().to_string()))
        .flatten()
}

/// What the report and the commit body say of bytes that changed and text that did not.
fn unchanged_text(o: &Obtained) -> Option<String> {
    o.same_text_as
        .as_ref()
        .map(|h| format!("bytes changed, text did not: it reads the same as sha256:{h}"))
}

/// Which locations to follow, and why the others were passed over.
fn plan_locations(
    locations: &[CatalogLocation],
    ctx: &location::Context,
    opts: &FetchOptions,
) -> (Vec<(usize, Plan)>, Vec<Skipped>) {
    let mut plans = Vec::new();
    let mut skipped = Vec::new();
    for (i, loc) in locations.iter().enumerate() {
        if opts.location.is_some_and(|want| want != i) {
            continue;
        }
        match location::resolve(loc, ctx) {
            Ok(plan) => plans.push((i, plan)),
            Err(u) => {
                // A benign outcome is reported only when it was asked for by index. An entry
                // listing a records office beside a URL should fetch the URL and say nothing
                // about the office; an entry whose only address is the office should say so,
                // and it will, because `plans` comes back empty.
                if !u.is_benign() || opts.location.is_some() {
                    skipped.push(Skipped {
                        location: i,
                        declared: declared_of(loc),
                        mismatched: matches!(u, location::Unfollowable::Mismatched { .. }),
                        why: u.message(),
                    });
                }
            }
        }
    }
    (plans, skipped)
}

fn declared_of(loc: &CatalogLocation) -> String {
    loc.value.clone().unwrap_or_default()
}

/// The subject line the run authors, and the body under it.
///
/// The body names every digest and where it came from, because the subject cannot and because
/// this is the record RFC-0026 asks a run to leave: *what ran, against what, producing which
/// bytes.* A commit saying only `refresh: usgs-nwis` is the thing that RFC opens by objecting
/// to — a person's account of what a tool did, checkable against nothing.
///
/// **And it names every field carried forward, with the digest it came from.** A licence in a
/// committed file is the one value here a person must be able to see arrive. [`artifact_for`]
/// reproduces the operator's own assertion rather than establishing one, and this line is what
/// makes that reviewable: the diff alone shows `redistributable: true` on a new record and
/// cannot show whose claim it is or which record it continues.
fn message(
    entry: &str,
    obtained: &[Obtained],
    held: &[CatalogArtifact],
    records: &[CatalogArtifact],
    archived: &[Archived],
) -> (String, String) {
    let added = archived.iter().filter(|a| a.added.is_some()).count();
    let subject = match obtained.len() {
        0 => format!("refresh: {entry} with {added} archived capture(s)"),
        1 => format!("refresh: {entry} from {}", obtained[0].declared),
        n => format!("refresh: {entry} from {n} of its locations"),
    };
    let mut body = String::new();
    for a in archived {
        use std::fmt::Write;
        if let (Some(v), Some(d)) = (&a.added, &a.captured) {
            let _ = writeln!(
                body,
                "location {} as the Wayback Machine captured it on {d}{} — {v}",
                a.location,
                nearest(a.asked.as_deref())
            );
            if let Some(c) = compared(a) {
                let digest = a
                    .sha256
                    .as_deref()
                    .map(|h| format!(" (sha256:{h})"))
                    .unwrap_or_default();
                let _ = writeln!(body, "  {c}{digest}");
            }
        }
    }
    for o in obtained {
        use std::fmt::Write;
        let _ = writeln!(
            body,
            "sha256:{} ({} bytes{}{}) from location {} — {}",
            o.sha256,
            o.bytes,
            o.media_type
                .as_deref()
                .map(|m| format!(", {m}"))
                .unwrap_or_default(),
            in_pages(o.pages),
            o.location,
            o.followed
        );
        if let Some(said) = unchanged_text(o) {
            let _ = writeln!(body, "  {said}");
        }
        // Matched by digest rather than by position: `append_artifacts` drops a record whose
        // digest the entry already holds, so `records` and `obtained` are not index-aligned
        // on a run that refreshed one location and found another unchanged.
        let Some(r) = records
            .iter()
            .find(|r| r.sha256.as_deref() == Some(&o.sha256))
        else {
            continue;
        };
        let origin = ArtifactOrigin::Location(o.location);
        let Some(p) = prior_for(held, &origin) else {
            continue;
        };
        let mut carried: Vec<String> = Vec::new();
        if let Some(v) = &r.vault {
            carried.push(format!("vault: {v}"));
        }
        if let Some(d) = r.redistributable {
            carried.push(format!("redistributable: {d}"));
        }
        if carried.is_empty() {
            continue;
        }
        let _ = writeln!(
            body,
            "  carried forward from sha256:{}: {}",
            p.sha256.as_deref().unwrap_or("(no digest)"),
            carried.join(", ")
        );
    }
    (subject, body)
}

/// `, nearest 2024-01-05` where a lookup asked for a date, and nothing where it did not.
fn nearest(asked: Option<&str>) -> String {
    asked.map(|a| format!(", nearest {a}")).unwrap_or_default()
}

/// What `--archive` says on stderr when no location in the run is one it looks up (#1366).
///
/// Before, such a run succeeded and said nothing, and a corpus whose every location is a url
/// could not tell that `--archive` had passed all of them over.
fn nothing_to_archive(planned: usize, looked: usize, urls: bool, waiting: usize) -> Option<String> {
    (looked == 0).then(|| match (urls, waiting) {
        (true, _) => format!(
            "--archive=url: 0 of {planned} location(s) are identifiers whose pack archives or \
             url locations"
        ),
        (false, 0) => {
            format!("--archive: 0 of {planned} location(s) are identifiers whose pack archives")
        }
        (false, k) => format!(
            "--archive: 0 of {planned} location(s) are identifiers whose pack archives; {k} \
             url location(s) are looked up only with --archive=url"
        ),
    })
}

pub fn fetch(opts: &FetchOptions) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    let out = fetch_in(&root, opts, &mut Writer::WorkingTree, &Env::process())?;
    // A refusal is a finding: recorded, not retried, and the run says so in its exit code.
    let passed = !out.iter().any(EntryOutcome::was_refused);
    crate::report::gate(
        &root,
        opts.format,
        FetchReport { fetched: out },
        passed,
        |r| print!("{}", render(&r.fetched, opts.dry_run)),
    )
}

/// [`fetch`] against `root`, committing through `writer` — the working tree on a laptop, a
/// detached index in a pod (RFC-0026, the 2026-09-30 amendment).
pub(crate) fn fetch_in(
    root: &Path,
    opts: &FetchOptions,
    writer: &mut Writer,
    env: &Env,
) -> Result<Vec<EntryOutcome>> {
    let root = root.to_path_buf();
    let catalog = yidam_catalog_dir(&root);
    let entries = select(&catalog, opts.entry.as_deref())?;
    let vaults = crate::vault::resolve(&crate::config::Config::at(&root).strict()?.vault, &root)?;
    let cache = Cache::resolve(env)?;
    sweep_staging(&cache);
    let contact = transport::contact(env).map_err(anyhow::Error::msg)?;
    let packs = Enabled::load(&root)?;
    // The archive's own spacing and contact come from the pack that declares `wayback:`, so a
    // run with `--archive` and no such pack is refused before it asks anything.
    let archive_policy = if opts.archive {
        let Some((_, t)) = packs.transport_of(WAYBACK) else {
            anyhow::bail!(
                "--archive adds `{WAYBACK}:` locations, and no enabled source pack declares the \
                 `{WAYBACK}` scheme. Pin one in prelude_sources, or write one in {}",
                crate::sources::AUTHORED
            );
        };
        Some(Policy {
            contact: contact.clone(),
            credentials: vec![],
            min_interval: t
                .min_interval
                .as_deref()
                .and_then(crate::sources::manifest::parse_interval),
        })
    } else {
        None
    };
    let ctx = location::Context {
        root: &root,
        bindings: &opts.bind,
        packs: &packs,
        contact: contact.as_deref(),
        env,
    };
    let mut net = Network {
        session: Session::from_env(env)?,
        plain: Policy {
            contact: contact.clone(),
            ..Policy::default()
        },
        vaults: &vaults,
    };

    let mut out: Vec<EntryOutcome> = Vec::new();
    let mut n = 0usize;
    // Every location the run would follow, and how many of them `--archive` looks up.
    // `waiting` counts the url locations a bare `--archive` passes over, so the note can name
    // the opt-in that would look them up.
    let (mut planned, mut looked, mut waiting) = (0usize, 0usize, 0usize);
    // Read once, and only if some entry records a new version: a corpus walk to answer a
    // question no entry in this run is asking would be the ordinary run's whole cost.
    let mut citing: Option<std::collections::HashMap<PathBuf, Vec<String>>> = None;
    for path in &entries {
        let rel = crate::paths::rel_to(&root, path);
        let name = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let locations = parse_frontmatter(&text).location.unwrap_or_default();
        if locations.is_empty() {
            continue;
        }

        let (plans, skipped) = plan_locations(&locations, &ctx, opts);
        planned += plans.len();
        looked += plans
            .iter()
            .filter(|(i, p)| archived_url(p, &locations[*i], opts.archive_urls).is_some())
            .count();
        waiting += plans
            .iter()
            .filter(|(i, p)| !opts.archive_urls && archived_page(p, &locations[*i]).is_some())
            .count();
        if plans.is_empty() {
            if !skipped.is_empty() {
                out.push(EntryOutcome::of(name, skipped));
            }
            continue;
        }

        // Checked before a byte moves, so the refusal names a person's uncommitted work
        // rather than the edit this command is about to make.
        if !opts.dry_run {
            writer.require_clean(&root, std::slice::from_ref(&rel))?;
        }

        // The entry as it was before this run, so a carry, and the date a lookup asks for,
        // consult the operator's records and never one this same run appended.
        let held = parse_frontmatter(&text).artifacts.unwrap_or_default();
        let mut obtained = Vec::new();
        let mut refused = Vec::new();
        let mut archived = Vec::new();
        let mut captures: Vec<CatalogLocation> = Vec::new();
        // The bytes of each capture added, recorded under the capture's own location.
        let mut read: Vec<Obtained> = Vec::new();
        // The capture indexes this run tried to read, whether or not the read succeeded.
        let mut tried: Vec<usize> = Vec::new();
        for (i, plan) in &plans {
            if opts.dry_run {
                obtained.push(Obtained {
                    location: *i,
                    declared: plan.declared().to_string(),
                    followed: plan.followed(),
                    sha256: String::new(),
                    bytes: 0,
                    media_type: None,
                    cached: false,
                    route: String::new(),
                    pack: pack_of(plan),
                    pages: None,
                    same_text_as: None,
                    charset: None,
                });
                continue;
            }
            n += 1;
            let fresh = match obtain(plan, *i, &cache, n, &mut net)? {
                Ok(o) => {
                    let sha = o.sha256.clone();
                    obtained.push(o);
                    Some(sha)
                }
                Err(d) => {
                    refused.push(d);
                    None
                }
            };
            // Looked up whatever the publisher answered: a capture is most use where the
            // source now refuses.
            if let (Some(policy), Some(url)) = (
                &archive_policy,
                archived_url(plan, &locations[*i], opts.archive_urls),
            ) {
                n += 1;
                let scratch = staging(&cache, n);
                let asked = asked_date(&held, &ArtifactOrigin::Location(*i), fresh.as_deref());
                let at = asked.as_deref().map(compact);
                match net.session.closest_capture(
                    transport::AVAILABILITY,
                    url,
                    at.as_deref(),
                    policy,
                    &scratch,
                )? {
                    Ok(capture) => {
                        let added = capture
                            .as_deref()
                            .map(|ts| archived_location(*i, url, ts, asked.as_deref()));
                        // A paginated source's digest is of every page, and its capture is of
                        // the first: comparing them would report a difference every run.
                        let paged = paginates(plan);
                        let source = (!paged)
                            .then(|| {
                                fresh.clone().or_else(|| {
                                    prior_for(&held, &ArtifactOrigin::Location(*i))
                                        .and_then(|r| r.sha256.clone())
                                })
                            })
                            .flatten();
                        let (sha, recorded) = match &added {
                            None => (None, true),
                            Some(loc) => {
                                let j = capture_index(&locations, &captures, loc);
                                match known_digest(j, &read, &held) {
                                    Some(known) => (Some(known.0), known.1),
                                    // Read once a run: a second location finding the same
                                    // capture after a failed read would only fail again.
                                    None if tried.contains(&j) => (None, true),
                                    // New, or listed with no record yet: a capture added
                                    // before #1589, or one whose read failed last run.
                                    None => {
                                        tried.push(j);
                                        n += 1;
                                        match read_capture(loc, j, &ctx, &cache, n, &mut net) {
                                            Some(o) => {
                                                let h = o.sha256.clone();
                                                let r = recordable(&held, &h);
                                                read.push(o);
                                                (Some(h), r)
                                            }
                                            None => (None, true),
                                        }
                                    }
                                }
                            }
                        };
                        archived.push(Archived {
                            location: *i,
                            followed: url.to_string(),
                            asked,
                            captured: capture.as_deref().map(capture_date),
                            added: added.as_ref().and_then(|l| l.value.clone()),
                            matches: same_bytes(sha.as_deref(), source.as_deref()),
                            sha256: sha,
                            paged,
                            recorded,
                        });
                        captures.extend(added);
                    }
                    Err(r) => refused.push(Declined {
                        location: *i,
                        declared: plan.declared().to_string(),
                        followed: transport::availability_url(
                            transport::AVAILABILITY,
                            url,
                            at.as_deref(),
                        ),
                        status: r.status,
                        why: format!(
                            "the Wayback availability API answered HTTP {} {}",
                            r.status, r.reason
                        ),
                    }),
                }
            }
        }

        let mut written = None;
        let mut owed: Vec<String> = Vec::new();
        if !opts.dry_run {
            for o in obtained.iter_mut().chain(&mut read) {
                o.same_text_as = same_text(&cache, &held, o, packs.ignore_of(&o.declared));
            }
            let records: Vec<CatalogArtifact> = obtained
                .iter()
                .chain(&read)
                .map(|o| artifact_for(o, prior_for(&held, &ArtifactOrigin::Location(o.location))))
                .collect();
            let updated = record::append_artifacts(&text, &records)
                .with_context(|| format!("recording what {rel} obtained"))?;
            let updated = record::append_locations(&updated, &captures)
                .with_context(|| format!("adding archived captures to {rel}"))?;
            if updated != text {
                if records.iter().any(|r| superseded::supersedes(&held, r)) {
                    owed = citing
                        .get_or_insert_with(|| superseded::citing_nodes(&root))
                        .get(&crate::corpus::normalize(path))
                        .cloned()
                        .unwrap_or_default();
                    owed.sort();
                }
                let (subject, mut body) = message(&name, &obtained, &held, &records, &archived);
                body.push_str(&owed_lines(&owed));
                written = writer.commit(
                    &root,
                    super::who().pair(),
                    &subject,
                    &body,
                    &[(rel.clone(), updated)],
                )?;
            }
        }

        out.push(EntryOutcome {
            entry: name,
            obtained,
            skipped,
            refused,
            archived,
            commit: written,
            superseded: owed,
        });
    }
    if opts.archive {
        if let Some(note) = nothing_to_archive(planned, looked, opts.archive_urls, waiting) {
            crate::stderr::log_line!("{note}");
        }
    }
    Ok(out)
}

/// The address `--archive` looks up for this plan, if it looks this one up at all: an
/// identifier whose pack archives, and with `--archive=url` a url location as well.
fn archived_url<'a>(plan: &'a Plan, loc: &CatalogLocation, urls: bool) -> Option<&'a str> {
    match plan {
        Plan::Identifier {
            url, archive: true, ..
        } => Some(url),
        _ if urls => archived_page(plan, loc),
        _ => None,
    }
}

/// The address of a `kind: url` location `--archive=url` would look up. [`Plan::Url`] also
/// carries a filled `url_template`, so the kind is read off the location, trimmed as
/// [`location::resolve`] reads it: a capture written for one binding would stand for all of
/// them. An address already on the archive is a capture, and is not looked up again.
fn archived_page<'a>(plan: &'a Plan, loc: &CatalogLocation) -> Option<&'a str> {
    match plan {
        Plan::Url { url, .. }
            if loc.kind.as_deref().map(str::trim) == Some("url") && !on_the_archive(url) =>
        {
            Some(url)
        }
        _ => None,
    }
}

/// Whether `url` is served by the Wayback Machine, under either host it answers on.
fn on_the_archive(url: &str) -> bool {
    matches!(
        crate::sources::endpoint::host_of(url).as_deref(),
        Some("web.archive.org" | "wayback.archive.org")
    )
}

/// The paragraph a `refresh:` commit carries when it records a new version of a cited source.
///
/// In the commit and not only in the report, because the commit is what outlives the run: a
/// person reading `git log` for why a node was re-read finds the list where the version
/// arrived. Empty when nothing is owed, so an ordinary refresh reads as it always did.
fn owed_lines(owed: &[String]) -> String {
    use std::fmt::Write as _;
    if owed.is_empty() {
        return String::new();
    }
    let mut s = format!(
        "\nA new version of a source {} node(s) cite, each read against an earlier one:\n",
        owed.len()
    );
    for n in owed {
        let _ = writeln!(s, "  - {n}");
    }
    s
}

/// Indent a message's continuation lines to sit under the line that introduced it.
///
/// `Route::Unroutable` and [`Unfollowable::message`] are both written for someone reading a
/// terminal, and both run to more than one line when they have a repair to suggest. Printed
/// raw under an indented heading their second line starts at column zero, which reads as a
/// new entry rather than as the rest of a sentence.
fn hang(message: &str, indent: &str) -> String {
    message
        .lines()
        .enumerate()
        .map(|(i, l)| {
            if i == 0 {
                l.to_string()
            } else {
                format!("{indent}{}", l.trim_start())
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn render(entries: &[EntryOutcome], dry_run: bool) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    if entries.is_empty() {
        return "No catalog entry declares an address anything can follow.\n".to_string();
    }
    for e in entries {
        let _ = writeln!(s, "{}", e.entry);
        for o in &e.obtained {
            if dry_run {
                let _ = writeln!(s, "  would fetch location {} — {}", o.location, o.followed);
                continue;
            }
            let _ = writeln!(
                s,
                "  location {} — {}\n    sha256:{} ({} bytes{}{}){}\n    push route: {}",
                o.location,
                o.followed,
                o.sha256,
                o.bytes,
                o.media_type
                    .as_deref()
                    .map(|m| format!(", {m}"))
                    .unwrap_or_default(),
                in_pages(o.pages),
                if o.cached { " — already held" } else { "" },
                hang(&o.route, "      ")
            );
            if let Some(said) = unchanged_text(o) {
                let _ = writeln!(s, "    {said}");
            }
        }
        for k in &e.skipped {
            let _ = writeln!(
                s,
                "  location {} skipped — {}",
                k.location,
                hang(&k.why, "    ")
            );
        }
        for r in &e.refused {
            let _ = writeln!(
                s,
                "  location {} refused — {}: {}\n    recorded and not retried",
                r.location, r.followed, r.why
            );
        }
        for a in &e.archived {
            let _ = match (&a.captured, &a.added) {
                (Some(d), Some(v)) => writeln!(
                    s,
                    "  location {} captured {d}{} — added {v}{}",
                    a.location,
                    nearest(a.asked.as_deref()),
                    compared(a).map(|c| format!("; {c}")).unwrap_or_default()
                ),
                _ => writeln!(
                    s,
                    "  location {} — the Wayback Machine holds no successful capture of {}",
                    a.location, a.followed
                ),
            };
        }
        match &e.commit {
            Some(c) => {
                let _ = writeln!(s, "  {} {}", c.sha, c.subject);
                if !e.superseded.is_empty() {
                    let _ = writeln!(
                        s,
                        "  a new version — {} node(s) cite an earlier one, and `yidam due` \
                         holds them until each is re-read:",
                        e.superseded.len()
                    );
                    for n in &e.superseded {
                        let _ = writeln!(s, "    {n}");
                    }
                }
            }
            None if !dry_run && !e.obtained.is_empty() => {
                let _ = writeln!(s, "  nothing new to record");
            }
            None => {}
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loc(kind: &str, value: &str) -> CatalogLocation {
        CatalogLocation {
            members: None,
            commit: None,
            repo: None,
            symbol: None,
            kind: Some(kind.into()),
            value: Some(value.into()),
            description: None,
        }
    }

    fn opts() -> FetchOptions {
        FetchOptions {
            entry: None,
            location: None,
            bind: vec![],
            dry_run: false,
            archive: false,
            archive_urls: false,
            format: crate::report::Format::Text,
        }
    }

    /// Plan against `/repo` with no packs and an empty environment.
    fn plan(locs: &[CatalogLocation], o: &FetchOptions) -> (Vec<(usize, Plan)>, Vec<Skipped>) {
        let ctx = location::Context {
            root: Path::new("/repo"),
            bindings: &o.bind,
            packs: &Enabled::default(),
            contact: None,
            env: &Env::default(),
        };
        plan_locations(locs, &ctx, o)
    }

    /// The streamflow entry's shape: a human-facing page and a machine endpoint. Without a
    /// binding the template is skipped and reported; the plain URL is still followed.
    #[test]
    fn an_unbindable_template_is_reported_and_its_sibling_is_still_planned() {
        let locs = vec![
            loc("url", "https://waterdata.usgs.gov/nwis"),
            loc("url_template", "https://x/?sites={site}"),
        ];
        let (plans, skipped) = plan(&locs, &opts());
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].0, 0);
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].why.contains("--bind site="), "{skipped:?}");
    }

    /// An address is passed over in silence when it sits beside something followable.
    #[test]
    fn an_address_beside_a_url_is_not_reported_as_a_problem() {
        let locs = vec![
            loc("address", "County Recorder, 14 Court St"),
            loc("url", "https://x/y"),
        ];
        let (plans, skipped) = plan(&locs, &opts());
        assert_eq!(plans.len(), 1);
        assert!(skipped.is_empty(), "{skipped:?}");
    }

    /// But an entry whose only address is a physical one produces no plans, which is how the
    /// caller knows to say so.
    #[test]
    fn an_entry_with_only_an_address_plans_nothing() {
        let locs = vec![loc("address", "County Recorder, 14 Court St")];
        let (plans, skipped) = plan(&locs, &opts());
        assert!(plans.is_empty());
        assert!(skipped.is_empty());
    }

    /// Asking for one location by index means being told why that one cannot be followed,
    /// even when the reason is benign — a silent no-op to an explicit request is worse than a
    /// refusal.
    #[test]
    fn naming_a_benign_location_explicitly_reports_it() {
        let locs = vec![loc("address", "County Recorder")];
        let mut o = opts();
        o.location = Some(0);
        let (plans, skipped) = plan(&locs, &o);
        assert!(plans.is_empty());
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].why.contains("place rather than an endpoint"));
    }

    #[test]
    fn a_location_index_restricts_the_run_to_that_one() {
        let locs = vec![loc("url", "https://a/"), loc("url", "https://b/")];
        let mut o = opts();
        o.location = Some(1);
        let (plans, _) = plan(&locs, &o);
        assert_eq!(plans.len(), 1);
        assert_eq!(plans[0].0, 1);
    }

    fn obtained(sha: &str, at: usize) -> Obtained {
        Obtained {
            location: at,
            declared: "d".into(),
            followed: "f".into(),
            sha256: sha.into(),
            bytes: 12,
            media_type: Some("application/json".into()),
            cached: false,
            route: "sources (s3://x)".into(),
            pack: None,
            pages: None,
            same_text_as: None,
            charset: None,
        }
    }

    /// A record carrying a licence and a route, as an operator would have written it.
    fn decided(sha: &str, at: usize, vault: Option<&str>, r: Option<bool>) -> CatalogArtifact {
        CatalogArtifact {
            sha256: Some(sha.into()),
            bytes: Some(1),
            media_type: None,
            retrieved: Some("2026-01-01".into()),
            from: Some(ArtifactOrigin::Location(at)),
            resource: None,
            same_text_as: None,
            vault: vault.map(str::to_string),
            redistributable: r,
            text: None,
            readings: None,
        }
    }

    /// The record is what a person reviews in the `refresh:` commit, so what it omits matters
    /// as much as what it carries. On a first capture it omits both decisions.
    #[test]
    fn a_first_capture_asserts_no_licence_and_freezes_no_route() {
        let a = artifact_for(&obtained("aa", 0), None);
        assert_eq!(a.sha256.as_deref(), Some("aa"));
        assert_eq!(a.bytes, Some(12));
        assert!(matches!(a.from, Some(ArtifactOrigin::Location(0))));
        assert!(
            a.redistributable.is_none(),
            "a licence is not something an HTTP 200 establishes"
        );
        assert!(
            a.vault.is_none(),
            "routing is the config's decision, not a value frozen per record"
        );
    }

    /// #1074. An operator cleared a source for redistribution and held its bytes local; the
    /// next edition of the same source keeps both, or they re-enter them once per edition.
    #[test]
    fn a_re_capture_carries_the_decisions_the_entry_already_made() {
        let held = vec![decided("aa", 0, Some("none"), Some(true))];
        let a = artifact_for(
            &obtained("bb", 0),
            prior_for(&held, &ArtifactOrigin::Location(0)),
        );
        assert_eq!(a.redistributable, Some(true));
        assert_eq!(a.vault.as_deref(), Some("none"));
        assert_eq!(
            a.sha256.as_deref(),
            Some("bb"),
            "the new bytes, not the old"
        );
    }

    /// `false` is carried exactly as `true` is. A rule that forwarded only permission would be
    /// a ratchet that never closes, and `redistributable: false` is the value that has to hold.
    #[test]
    fn a_refusal_is_carried_as_readily_as_a_permission() {
        let held = vec![decided("aa", 0, None, Some(false))];
        let a = artifact_for(
            &obtained("bb", 0),
            prior_for(&held, &ArtifactOrigin::Location(0)),
        );
        assert_eq!(a.redistributable, Some(false));
    }

    /// The operator's latest answer, not their first. A publisher that tightened its terms
    /// between editions was recorded once, and every edition after it inherits that.
    #[test]
    fn the_most_recent_record_for_the_location_is_the_one_carried() {
        let held = vec![
            decided("aa", 0, Some("sources"), Some(true)),
            decided("bb", 0, Some("none"), Some(false)),
        ];
        let a = artifact_for(
            &obtained("cc", 0),
            prior_for(&held, &ArtifactOrigin::Location(0)),
        );
        assert_eq!(a.redistributable, Some(false));
        assert_eq!(a.vault.as_deref(), Some("none"));
    }

    /// A permission belongs to one publisher at one address. An entry listing a cleared
    /// endpoint beside an uncleared page must not lend the first's licence to the second.
    #[test]
    fn a_decision_does_not_cross_between_locations() {
        let held = vec![decided("aa", 0, Some("none"), Some(true))];
        assert!(prior_for(&held, &ArtifactOrigin::Location(1)).is_none());
        let a = artifact_for(
            &obtained("bb", 1),
            prior_for(&held, &ArtifactOrigin::Location(1)),
        );
        assert!(a.redistributable.is_none(), "location 1 was never cleared");
        assert!(a.vault.is_none());
    }

    /// A record naming a literal URL is a different origin from the index that happens to
    /// resolve to it, because nothing here can tell whether it still does.
    #[test]
    fn a_url_origin_is_not_the_same_source_as_a_location_index() {
        let mut held = vec![decided("aa", 0, None, Some(true))];
        held[0].from = Some(ArtifactOrigin::Url("https://x/y".into()));
        assert!(prior_for(&held, &ArtifactOrigin::Location(0)).is_none());
    }

    /// A silent record is still the most recent one. Reaching past it to an older record that
    /// did speak would be this command guessing which silences were a person's.
    #[test]
    fn a_silent_latest_record_carries_nothing_forward() {
        let held = vec![
            decided("aa", 0, Some("none"), Some(true)),
            decided("bb", 0, None, None),
        ];
        let a = artifact_for(
            &obtained("cc", 0),
            prior_for(&held, &ArtifactOrigin::Location(0)),
        );
        assert!(a.redistributable.is_none());
        assert!(a.vault.is_none());
    }

    /// A two-line repair suggestion has to read as one message, not as two entries.
    #[test]
    fn a_multi_line_message_hangs_under_its_first_line() {
        assert_eq!(
            hang(
                "no vault holds `catalog`.\n  Add it to a vault's `holds`",
                "    "
            ),
            "no vault holds `catalog`.\n    Add it to a vault's `holds`"
        );
        assert_eq!(hang("one line", "    "), "one line");
    }

    fn at_location(sha: &str, at: usize) -> Obtained {
        Obtained {
            location: at,
            declared: format!("https://x/{at}"),
            followed: format!("https://x/{at}"),
            sha256: sha.into(),
            bytes: 3,
            media_type: None,
            cached: false,
            route: String::new(),
            pack: None,
            pages: None,
            same_text_as: None,
            charset: None,
        }
    }

    #[test]
    fn the_subject_names_the_entry_and_the_body_names_every_digest() {
        let o = at_location;
        let (subject, body) = message("usgs-nwis", &[o("aa", 0)], &[], &[], &[]);
        assert_eq!(subject, "refresh: usgs-nwis from https://x/0");
        assert!(body.contains("sha256:aa (3 bytes) from location 0"));

        let (subject, body) = message("usgs-nwis", &[o("aa", 0), o("bb", 1)], &[], &[], &[]);
        assert_eq!(subject, "refresh: usgs-nwis from 2 of its locations");
        assert!(body.contains("sha256:aa") && body.contains("sha256:bb"));
    }

    /// A carried licence is reviewable only if the commit says it was carried and from where.
    /// The diff shows `redistributable: true` on a new record and cannot show whose claim it is.
    #[test]
    fn the_body_names_what_it_carried_and_which_record_it_came_from() {
        let held = vec![decided("aa", 0, Some("none"), Some(true))];
        let o = at_location("bb", 0);
        let records = vec![artifact_for(
            &o,
            prior_for(&held, &ArtifactOrigin::Location(0)),
        )];
        let (_, body) = message("usgs-nwis", &[o], &held, &records, &[]);
        assert!(
            body.contains("carried forward from sha256:aa: vault: none, redistributable: true"),
            "{body}"
        );
    }

    /// A first capture has nothing to disclose, and a line saying so would make every
    /// ordinary `refresh:` commit longer for no reader.
    #[test]
    fn a_first_capture_adds_no_carry_line() {
        let o = at_location("bb", 0);
        let records = vec![artifact_for(&o, None)];
        let (_, body) = message("usgs-nwis", &[o], &[], &records, &[]);
        assert!(!body.contains("carried forward"), "{body}");
    }

    /// A prior record that decided nothing is not a carry. The line is about a decision
    /// travelling, not about a previous record existing.
    #[test]
    fn a_prior_record_with_no_decisions_adds_no_carry_line() {
        let held = vec![decided("aa", 0, None, None)];
        let o = at_location("bb", 0);
        let records = vec![artifact_for(
            &o,
            prior_for(&held, &ArtifactOrigin::Location(0)),
        )];
        let (_, body) = message("usgs-nwis", &[o], &held, &records, &[]);
        assert!(!body.contains("carried forward"), "{body}");
    }

    /// `append_artifacts` drops a record whose digest the entry already holds, so a run that
    /// refreshed location 1 and found location 0 unchanged hands `message` a `records` list
    /// shorter than `obtained`. Matched by digest, the carry line still lands on the right one.
    #[test]
    fn a_carry_line_follows_the_digest_and_not_the_position() {
        let held = vec![
            decided("aa", 0, None, Some(true)),
            decided("cc", 1, None, Some(false)),
        ];
        let unchanged = at_location("aa", 0);
        let fresh = at_location("dd", 1);
        // Only location 1 produced a new record; location 0's digest was already held.
        let records = vec![artifact_for(
            &fresh,
            prior_for(&held, &ArtifactOrigin::Location(1)),
        )];
        let (_, body) = message("usgs-nwis", &[unchanged, fresh], &held, &records, &[]);
        assert!(
            body.contains("carried forward from sha256:cc: redistributable: false"),
            "{body}"
        );
        assert_eq!(body.matches("carried forward").count(), 1, "{body}");
    }

    /// The subject has to survive the invariant check the commit writer applies, or the
    /// command would fail at the last step of a fetch that already moved bytes.
    #[test]
    fn every_subject_this_writes_is_operational() {
        let o = Obtained {
            location: 0,
            declared: "d".into(),
            followed: "f".into(),
            sha256: "aa".into(),
            bytes: 1,
            media_type: None,
            cached: false,
            route: String::new(),
            pack: None,
            pages: None,
            same_text_as: None,
            charset: None,
        };
        for obtained in [vec![o.clone()], vec![o.clone(), o.clone()]] {
            let (subject, _) = message("e", &obtained, &[], &[], &[]);
            assert_eq!(
                yidam_core::git::classify_commit("", &subject).kind,
                yidam_core::git::CommitKind::Operational,
                "{subject}"
            );
        }
    }

    /// A record with digest `sha` for location `at`, retrieved on `on`.
    fn on(sha: &str, at: usize, on: &str) -> CatalogArtifact {
        CatalogArtifact {
            retrieved: Some(on.into()),
            ..decided(sha, at, None, None)
        }
    }

    /// The bytes the entry holds date the lookup (#1366): an unchanged re-fetch keeps the
    /// record it matched, even an older one than the location's latest.
    #[test]
    fn a_lookup_asks_for_the_date_of_the_bytes_the_entry_holds() {
        let held = vec![on("aa", 0, "2024-01-05"), on("bb", 0, "2025-03-01")];
        let at = ArtifactOrigin::Location(0);
        assert_eq!(
            asked_date(&held, &at, Some("aa")).as_deref(),
            Some("2024-01-05"),
            "these bytes were first held on the 5th"
        );
        assert_eq!(
            asked_date(&held, &at, Some("cc")),
            None,
            "new bytes were retrieved today, which the archive answers without a date"
        );
        assert_eq!(
            asked_date(&held, &at, None).as_deref(),
            Some("2025-03-01"),
            "a declined fetch leaves the latest record standing"
        );
        assert_eq!(asked_date(&held, &ArtifactOrigin::Location(1), None), None);
        assert_eq!(compact("2024-01-05"), "20240105");
    }

    /// A date that is not one asks for nothing, rather than sending a malformed timestamp.
    #[test]
    fn a_retrieved_that_is_not_a_date_asks_for_none() {
        let at = ArtifactOrigin::Location(0);
        for bad in ["soon", "2024-1-5", ""] {
            assert_eq!(asked_date(&[on("aa", 0, bad)], &at, None), None, "{bad}");
        }
        assert_eq!(
            asked_date(&[on("aa", 0, "2024-01-05T10:00:00Z")], &at, None).as_deref(),
            Some("2024-01-05")
        );
    }

    #[test]
    fn the_added_location_names_the_date_asked_for_beside_the_capture() {
        let l = archived_location(2, "https://x/", "20240102030405", Some("2024-01-05"));
        assert_eq!(
            l.value.as_deref(),
            Some("wayback:20240102030405/https://x/")
        );
        assert_eq!(
            l.description.as_deref(),
            Some(
                "Location 2 as the Wayback Machine captured it on 2024-01-02, the capture \
                 nearest 2024-01-05, when its bytes were retrieved."
            )
        );
        let l = archived_location(2, "https://x/", "20240102030405", None);
        assert_eq!(
            l.description.as_deref(),
            Some("Location 2 as the Wayback Machine captured it on 2024-01-02.")
        );
    }

    #[test]
    fn archive_says_so_when_it_finds_nothing_to_look_up() {
        assert_eq!(
            nothing_to_archive(103, 0, false, 103).as_deref(),
            Some(
                "--archive: 0 of 103 location(s) are identifiers whose pack archives; 103 url \
                 location(s) are looked up only with --archive=url"
            )
        );
        assert_eq!(
            nothing_to_archive(2, 0, false, 0).as_deref(),
            Some("--archive: 0 of 2 location(s) are identifiers whose pack archives")
        );
        assert_eq!(
            nothing_to_archive(2, 0, true, 0).as_deref(),
            Some(
                "--archive=url: 0 of 2 location(s) are identifiers whose pack archives or url \
                 locations"
            )
        );
        assert_eq!(nothing_to_archive(103, 1, false, 0), None);
    }

    fn at(kind: &str) -> CatalogLocation {
        CatalogLocation {
            kind: Some(kind.into()),
            ..Default::default()
        }
    }

    fn get(url: &str) -> Plan {
        Plan::Url {
            url: url.into(),
            declared: url.into(),
        }
    }

    /// A url location is looked up only on request; a filled template and an address already
    /// on the archive never are (#1366).
    #[test]
    fn a_url_location_is_looked_up_only_with_archive_url() {
        let page = get("https://www.co.allen.oh.us/");
        assert_eq!(archived_url(&page, &at("url"), false), None);
        assert_eq!(
            archived_url(&page, &at("url"), true),
            Some("https://www.co.allen.oh.us/")
        );
        assert_eq!(archived_url(&page, &at("url_template"), true), None);
        let capture = get("https://web.archive.org/web/20240102030405id_/https://x/");
        assert_eq!(archived_url(&capture, &at("url"), true), None);
        let capture = get("https://wayback.archive.org/web/20240102030405/https://x/");
        assert_eq!(archived_url(&capture, &at("url"), true), None);
        assert_eq!(
            archived_url(&page, &at(" url "), true),
            Some("https://www.co.allen.oh.us/"),
            "the kind is trimmed, as resolve trims it"
        );
    }

    /// The same digest held from two locations: the date is this location's record of it.
    #[test]
    fn a_held_digest_is_dated_by_this_locations_record() {
        let held = vec![on("aa", 0, "2024-01-05"), on("aa", 1, "2025-03-01")];
        assert_eq!(
            asked_date(&held, &ArtifactOrigin::Location(0), Some("aa")).as_deref(),
            Some("2024-01-05")
        );
        assert_eq!(
            asked_date(&held, &ArtifactOrigin::Location(2), Some("aa")).as_deref(),
            Some("2025-03-01"),
            "no record from this location: the entry's record of the digest"
        );
    }

    fn archived(matches: Option<bool>, sha256: Option<&str>) -> Archived {
        Archived {
            location: 0,
            followed: "https://x/".into(),
            asked: None,
            captured: Some("2024-01-02".into()),
            added: Some("wayback:20240102030405/https://x/".into()),
            sha256: sha256.map(str::to_string),
            matches,
            paged: false,
            recorded: true,
        }
    }

    #[test]
    fn a_new_capture_takes_the_next_free_index() {
        let held = [loc("url", "https://x/"), loc("url", "https://y/")];
        let a = archived_location(0, "https://x/", "20240102030405", None);
        let b = archived_location(1, "https://y/", "20240102030405", None);
        assert_eq!(capture_index(&held, &[], &a), 2);
        assert_eq!(capture_index(&held, std::slice::from_ref(&a), &b), 3);
        // The same capture found twice in one run takes one index.
        assert_eq!(capture_index(&held, &[a.clone(), b.clone()], &b), 3);
    }

    #[test]
    fn a_capture_the_entry_already_lists_keeps_its_index() {
        let a = archived_location(0, "https://x/", "20240102030405", None);
        let held = [loc("url", "https://x/"), a.clone()];
        assert_eq!(capture_index(&held, &[], &a), 1);
        // An earlier capture this run, already listed, takes no new index.
        let b = archived_location(0, "https://x/", "20250102030405", None);
        assert_eq!(capture_index(&held, &[a, b.clone()], &b), 2);
    }

    /// `added` carries a location the entry holds, then one new capture twice: the repeat is
    /// not a second new index, as [`record::append_locations`] writes it once.
    #[test]
    fn a_repeat_after_a_held_capture_takes_no_index_of_its_own() {
        let x = archived_location(0, "https://x/", "20240102030405", None);
        let held = [
            loc("url", "https://x/"),
            loc("url", "https://y/"),
            x.clone(),
        ];
        let a = archived_location(1, "https://y/", "20240102030405", None);
        let b = archived_location(1, "https://y/", "20250102030405", None);
        let added = [x, a.clone(), a.clone()];
        assert_eq!(capture_index(&held, &added, &a), 3);
        assert_eq!(capture_index(&held, &added, &b), 4);
        let appended = record::append_locations(
            "---\nname: e\nlocation:\n  - kind: url\n    value: https://x/\n  - kind: url\n    \
             value: https://y/\n  - kind: identifier\n    value: \"wayback:20240102030405/https://x/\"\n---\n",
            &[added.to_vec(), vec![b.clone()]].concat(),
        )
        .unwrap();
        let listed = crate::parse::parse_frontmatter(&appended).location.unwrap();
        assert_eq!(listed.len(), 5, "{appended}");
        assert_eq!(listed[4].value, b.value);
    }

    /// A capture listed with no record from its location is read again; one with a record is
    /// known by it. Captures added before #1589, or whose read failed, still get a record.
    #[test]
    fn a_listed_capture_is_known_only_by_a_record_from_its_location() {
        assert_eq!(known_digest(2, &[], &[]), None);
        assert_eq!(known_digest(2, &[], &[decided("aa", 0, None, None)]), None);
        assert_eq!(
            known_digest(2, &[], &[decided("aa", 2, None, None)]),
            Some(("aa".into(), true))
        );
        assert_eq!(
            known_digest(2, &[at_location("bb", 2)], &[decided("aa", 2, None, None)]),
            Some(("bb".into(), true)),
            "this run's read first"
        );
    }

    #[test]
    fn a_held_record_with_no_origin_blocks_the_capture_record() {
        let unplaced = CatalogArtifact {
            from: None,
            ..decided("aa", 0, None, None)
        };
        assert!(!recordable(std::slice::from_ref(&unplaced), "aa"));
        assert!(recordable(std::slice::from_ref(&unplaced), "bb"));
        assert!(recordable(&[decided("aa", 0, None, None)], "aa"));
        assert_eq!(
            known_digest(2, &[at_location("aa", 2)], &[unplaced]),
            Some(("aa".into(), false))
        );
    }

    #[test]
    fn bytes_compare_only_when_both_digests_are_known() {
        assert_eq!(same_bytes(Some("aa"), Some("aa")), Some(true));
        assert_eq!(same_bytes(Some("aa"), Some("bb")), Some(false));
        assert_eq!(same_bytes(None, Some("aa")), None);
        assert_eq!(same_bytes(Some("aa"), None), None);
    }

    #[test]
    fn the_comparison_reads_as_match_differ_or_unknown() {
        assert_eq!(
            compared(&archived(Some(true), Some("aa"))).as_deref(),
            Some("its bytes match location 0's")
        );
        assert_eq!(
            compared(&archived(Some(false), Some("aa"))).as_deref(),
            Some("its bytes differ from location 0's")
        );
        assert_eq!(
            compared(&archived(None, Some("aa"))).as_deref(),
            Some("location 0 holds no bytes to compare with")
        );
        assert_eq!(
            compared(&archived(None, None)).as_deref(),
            Some("its bytes were not read")
        );
        let paged = Archived {
            paged: true,
            ..archived(None, Some("aa"))
        };
        assert_eq!(
            compared(&paged).as_deref(),
            Some("location 0 is paginated and its capture is one page, so they are not compared")
        );
        let blocked = Archived {
            recorded: false,
            ..archived(Some(true), Some("aa"))
        };
        assert_eq!(
            compared(&blocked).as_deref(),
            Some(
                "its bytes match location 0's; not recorded, as the entry holds these bytes with \
                 no `from:`"
            )
        );
        let none = Archived {
            added: None,
            captured: None,
            ..archived(None, None)
        };
        assert_eq!(compared(&none), None, "no capture: nothing to compare");
    }

    #[test]
    fn the_commit_body_says_whether_the_capture_matches() {
        let (_, body) = message(
            "e",
            &[at_location("aa", 0)],
            &[],
            &[],
            &[archived(Some(true), Some("aa"))],
        );
        assert!(
            body.contains("  its bytes match location 0's (sha256:aa)"),
            "{body}"
        );
        let (_, body) = message(
            "e",
            &[at_location("aa", 0)],
            &[],
            &[],
            &[archived(None, None)],
        );
        assert!(body.contains("  its bytes were not read\n"), "{body}");
    }
}
