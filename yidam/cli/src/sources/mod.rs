//! Source packs (RFC-0048): a directory that names a family of sources by identifier.
//!
//! ```text
//! <pack>/
//!   pack.toml          # schemes, resolution, transport, entry defaults, fixtures
//!   entry.md           # the body a new catalog entry starts from
//!   transforms/*.glu   # optional; pure, under the closed prelude (#1318)
//!   fixtures/          # recorded responses; nothing here touches the network
//! ```
//!
//! # Where packs are read from
//!
//! A corpus reads its own packs in `.yidam/sources/` before the vendored ones in
//! `.yidam/.vendor/sources/`. So a corpus can carry a pack for a publisher the template will
//! never ship, and an authored pack with a vendored pack's name is the one that counts. The
//! vendored copy it shadows stays on disk under its pin, and is reported as shadowed.
//!
//! A vendored pack arrives only through `yidam-vendor-update`, which copies each pin in
//! `prelude_sources` ([`pin`]) wholesale and writes `[vendored]` onto the copy. Vendoring is the
//! only step that reaches another repository, and it lands as a reviewed commit.
//!
//! # What [`check`] holds a pack to
//!
//! It runs offline and reads nothing outside the repository. [`check`], `check_pack` and the
//! helpers they call refuse these kinds of thing. Each kind is a group of rules, and the
//! functions are the rule; this is the outline:
//!
//! - the manifest: it parses; the `[pack]` name is the directory's name, which is itself a pack
//!   name; the version is `MAJOR.MINOR.PATCH`; `entry.md` exists; an authored pack carries no
//!   `[vendored]` and a vendored one has it
//! - each scheme: the pack declares at least one; its name is a scheme name other than `http` or
//!   `https`; its `type` is a catalog type; its pattern is anchored with `^…$` and compiles; its
//!   `resolve` is well formed and its templates bind (`check_resolve`); its `[pin]` read
//!   (`check_pin_read`), `paginate` (`check_paginate`) and `ignore` (`check_ignore`) are well
//!   formed; `describe` and
//!   `extract` are `transforms/<name>.glu` paths to files that exist; each `then` names a scheme
//!   the pack declares and reads `describe.<field>` from a scheme that has a `describe`
//! - `[transport]`: `min_interval` is `<n>ms` or `<n>s`, each `auth` entry is one of its two
//!   forms, and each auth `host` is one a pack address reaches (`check_auth_hosts`)
//! - fixtures: each is claimed by a scheme, exists, and matches its pattern, and every file
//!   under `fixtures/` is named by one
//! - `[search]`: it names a scheme of its own, binds only `{query}` and `{limit}`, and every one
//!   of its fixtures answers with candidates that scheme's pattern admits (#1316)
//! - transforms: each is admitted by the closed prelude, runs over each of its scheme's
//!   fixtures, and yields every identifier a `then.from` reads from it (#1318)
//! - across packs: no scheme is declared by two enabled packs, and every vendored pack is the
//!   one its pin asked for (`check_pins`)
//!
//! `docs/source-packs.md` ("Check a pack") writes the pack format for an author.
//!
//! The transform check needs the gluon engine, which is behind `source-transforms`. A build
//! without it says so once per pack that declares a transform, as an info finding, and checks
//! the rest.

pub(crate) mod bibliography;
pub(crate) mod bibtex;
pub mod draft;
pub mod endpoint;
pub mod lookup;
pub mod manifest;
#[cfg(feature = "source-transforms")]
pub mod parsed;
pub mod pin;
pub mod pinning;
pub(crate) mod reading;
pub mod resolve;
pub mod search;
pub(crate) mod template;
pub mod transform;
pub mod version;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use manifest::Manifest;
use pin::Pin;
use version::Version;

/// Packs this corpus wrote. Tracked, linted, and read first.
pub const AUTHORED: &str = ".yidam/sources";
/// Packs `yidam-vendor-update` copied in from a pin.
pub const VENDORED: &str = ".yidam/.vendor/sources";
/// Where `prelude_sources` is declared.
pub const PROPOSALS: &str = ".yidam/decisions/proposals.yml";

/// Where a pack came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Authored,
    Vendored,
}

/// One pack directory, and its manifest or why it has none.
#[derive(Debug)]
pub struct Pack {
    /// The directory's name.
    pub name: String,
    /// Relative to the repository root.
    pub dir: PathBuf,
    pub origin: Origin,
    pub manifest: Result<Manifest, String>,
}

/// Every pack directory, authored ones first, each set in name order.
///
/// A file beside the pack directories (a README) is not a pack and is skipped.
pub fn load(root: &Path) -> Result<Vec<Pack>> {
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    let mut packs = Vec::new();
    for (base, origin) in [(AUTHORED, Origin::Authored), (VENDORED, Origin::Vendored)] {
        let abs = root.join(base);
        if !abs.is_dir() {
            continue;
        }
        let mut names: Vec<String> = std::fs::read_dir(&abs)
            .with_context(|| format!("reading {base}"))?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        for name in names {
            let dir = Path::new(base).join(&name);
            let manifest = std::fs::read_to_string(root.join(&dir).join("pack.toml"))
                .map_err(|e| format!("pack.toml: {e}"))
                .and_then(|text| {
                    Manifest::parse(&text).map_err(|e| {
                        // A vendored pack too: the pin names the release it was copied from.
                        let newer = crate::newer::cause(&e, &pin);
                        crate::newer::explain_text(format!("pack.toml: {e}"), newer)
                    })
                });
            packs.push(Pack {
                name,
                dir,
                origin,
                manifest,
            });
        }
    }
    Ok(packs)
}

/// Whether a finding fails the check. Two of the contract's three severity words: nothing
/// here warns without failing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Info,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: Severity,
    /// The pack, or the pin, the finding is about.
    pub pack: String,
    /// The file to open, relative to the repository root.
    pub path: String,
    pub message: String,
}

/// One pack as `source check` read it.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub name: String,
    /// `None` when the manifest did not parse.
    pub version: Option<String>,
    pub origin: Origin,
    pub path: String,
    pub schemes: Vec<String>,
    pub fixtures: usize,
    /// A vendored pack an authored pack of the same name replaces. It is not enabled.
    pub shadowed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub packs: Vec<Summary>,
    pub findings: Vec<Finding>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.findings.iter().all(|f| f.severity != Severity::Error)
    }
}

/// Hold every pack, and every pin, to the rules in the module note.
pub fn check(root: &Path) -> Result<Report> {
    let packs = load(root)?;
    let mut findings = Vec::new();
    let authored: BTreeSet<&str> = packs
        .iter()
        .filter(|p| p.origin == Origin::Authored)
        .map(|p| p.name.as_str())
        .collect();

    // scheme -> the packs that declare it, among the enabled ones.
    let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut summaries = Vec::new();
    for pack in &packs {
        let shadowed = pack.origin == Origin::Vendored && authored.contains(pack.name.as_str());
        let mut out = Findings {
            pack: &pack.name,
            dir: &pack.dir,
            findings: &mut findings,
        };
        let manifest = match &pack.manifest {
            Ok(m) => m,
            Err(e) => {
                out.error("pack.toml", e.clone());
                summaries.push(summary(pack, None, shadowed));
                continue;
            }
        };
        check_pack(root, pack, manifest, &mut out);
        check_transforms(root, pack, manifest, &mut out);
        if shadowed {
            out.info(
                "pack.toml",
                format!(
                    "shadowed by {AUTHORED}/{}, which is read first; this copy is not enabled",
                    pack.name
                ),
            );
        } else {
            for scheme in manifest.scheme.keys() {
                owners
                    .entry(scheme.clone())
                    .or_default()
                    .push(pack.name.clone());
            }
        }
        summaries.push(summary(pack, Some(manifest), shadowed));
    }

    for (scheme, by) in owners.iter().filter(|(_, by)| by.len() > 1) {
        for name in by {
            let dir = packs
                .iter()
                .find(|p| {
                    &p.name == name
                        && !(p.origin == Origin::Vendored && authored.contains(name.as_str()))
                })
                .map(|p| p.dir.clone())
                .unwrap_or_default();
            Findings {
                pack: name,
                dir: &dir,
                findings: &mut findings,
            }
            .error(
                "pack.toml",
                format!(
                    "scheme `{scheme}` is declared by {}; an identifier `{scheme}:…` would not say which pack resolves it",
                    by.join(" and ")
                ),
            );
        }
    }

    check_pins(root, &packs, &mut findings)?;

    Ok(Report {
        packs: summaries,
        findings,
    })
}

fn summary(pack: &Pack, manifest: Option<&Manifest>, shadowed: bool) -> Summary {
    Summary {
        name: pack.name.clone(),
        version: manifest.map(|m| m.pack.version.clone()),
        origin: pack.origin,
        path: slash(&pack.dir),
        schemes: manifest
            .map(|m| m.scheme.keys().cloned().collect())
            .unwrap_or_default(),
        fixtures: manifest.map_or(0, |m| m.fixtures.len()),
        shadowed,
    }
}

/// Collects findings against one pack, with paths relative to its directory.
struct Findings<'a> {
    pack: &'a str,
    dir: &'a Path,
    findings: &'a mut Vec<Finding>,
}

impl Findings<'_> {
    fn push(&mut self, severity: Severity, file: &str, message: String) {
        self.findings.push(Finding {
            severity,
            pack: self.pack.to_string(),
            path: slash(&self.dir.join(file)),
            message,
        });
    }
    fn error(&mut self, file: &str, message: String) {
        self.push(Severity::Error, file, message);
    }
    fn info(&mut self, file: &str, message: String) {
        self.push(Severity::Info, file, message);
    }
}

fn check_pack(root: &Path, pack: &Pack, m: &Manifest, out: &mut Findings<'_>) {
    let abs = root.join(&pack.dir);

    if m.pack.name != pack.name {
        out.error(
            "pack.toml",
            format!(
                "[pack] name is `{}` but the directory is `{}`; a pin names the directory",
                m.pack.name, pack.name
            ),
        );
    }
    if !pin::is_pack_name(&pack.name) {
        out.error(
            "pack.toml",
            format!(
                "`{}` is not a pack name: lowercase letters, digits and `-`, starting with a letter",
                pack.name
            ),
        );
    }
    if Version::parse(&m.pack.version).is_none() {
        out.error(
            "pack.toml",
            format!(
                "[pack] version `{}` is not MAJOR.MINOR.PATCH; a pin cannot be checked against it",
                m.pack.version
            ),
        );
    }
    if !abs.join("entry.md").is_file() {
        out.error(
            "entry.md",
            "missing; it is the body a new catalog entry from this pack starts from".into(),
        );
    }
    match (pack.origin, &m.vendored) {
        (Origin::Authored, Some(_)) => out.error(
            "pack.toml",
            "carries [vendored], which yidam-vendor-update writes on a copy; an authored pack has none"
                .into(),
        ),
        (Origin::Vendored, None) => out.error(
            "pack.toml",
            "has no [vendored] record, so nothing says which pin it satisfies; re-run `mise run yidam-vendor-update`"
                .into(),
        ),
        _ => {}
    }

    if m.scheme.is_empty() {
        out.error(
            "pack.toml",
            "declares no [scheme.*]; it resolves nothing".into(),
        );
    }
    let mut compiled: BTreeMap<&str, regex::Regex> = BTreeMap::new();
    for (name, s) in &m.scheme {
        let at = |what: &str| format!("[scheme.{name}] {what}");
        if !is_scheme_name(name) {
            out.error(
                "pack.toml",
                format!(
                    "scheme `{name}` is not lowercase letters, digits and `-` starting with a letter, or is `http`/`https`"
                ),
            );
        }
        if !crate::parse::CATALOG_TYPES.contains(&s.kind.as_str()) {
            out.error(
                "pack.toml",
                format!(
                    "{} `{}` is not a catalog type: {}",
                    at("type"),
                    s.kind,
                    crate::parse::CATALOG_TYPES.join(", ")
                ),
            );
        }
        if !(s.pattern.starts_with('^') && s.pattern.ends_with('$')) {
            out.error(
                "pack.toml",
                format!(
                    "{} is not anchored with `^…$`, so it would accept an id that only contains a match",
                    at("pattern")
                ),
            );
        }
        let names: Vec<String> = match regex::Regex::new(&s.pattern) {
            Ok(re) => {
                let names = re.capture_names().flatten().map(str::to_string).collect();
                compiled.insert(name.as_str(), re);
                names
            }
            Err(e) => {
                out.error(
                    "pack.toml",
                    format!("{} does not compile: {e}", at("pattern")),
                );
                Vec::new()
            }
        };
        check_resolve(name, s, &names, out);
        check_ignore(name, s, out);
        if let Some(pin) = &s.pin {
            check_pin_read(name, s, pin, &names, out);
        }
        if let Some(p) = &s.paginate {
            check_paginate(name, s, p, out);
        }
        for (field, path) in [("describe", &s.describe), ("extract", &s.extract)] {
            let Some(path) = path else { continue };
            let inside = path.starts_with("transforms/")
                && path.ends_with(".glu")
                && crate::paths::foreign_path(path).is_none()
                && !path.split('/').any(|c| c == ".." || c.is_empty());
            if !inside {
                out.error(
                    "pack.toml",
                    format!(
                        "{} `{path}` is not a `transforms/<name>.glu` path",
                        at(field)
                    ),
                );
            } else if !abs.join(path).is_file() {
                out.error(path, format!("named by {} and missing", at(field)));
            }
        }
        for then in &s.then {
            if !m.scheme.contains_key(&then.scheme) {
                out.error(
                    "pack.toml",
                    format!(
                        "{} names scheme `{}`, which this pack does not declare",
                        at("then"),
                        then.scheme
                    ),
                );
            }
            match then.from.strip_prefix("describe.") {
                Some(field) if !field.is_empty() => {
                    if s.describe.is_none() {
                        out.error(
                            "pack.toml",
                            format!(
                                "{} takes `{}` from describe, and the scheme declares no describe",
                                at("then"),
                                then.from
                            ),
                        );
                    }
                }
                _ => out.error(
                    "pack.toml",
                    format!(
                        "{} from `{}` is not `describe.<field>`",
                        at("then"),
                        then.from
                    ),
                ),
            }
        }
    }

    let t = &m.transport;
    if let Some(raw) = &t.min_interval {
        if manifest::parse_interval(raw).is_none() {
            out.error(
                "pack.toml",
                format!("[transport] min_interval `{raw}` is not `<n>ms` or `<n>s`"),
            );
        }
    }
    for a in &t.auth {
        if let Err(why) = a.spec() {
            out.error("pack.toml", format!("[transport] auth {why}"));
        }
    }
    check_auth_hosts(m, out);

    // Fixtures: every identifier claimed by a scheme and resolvable, every file claimed.
    let mut claimed: BTreeSet<String> = BTreeSet::new();
    let own = resolve::Enabled::from_manifest(m);
    for (id, file) in &m.fixtures {
        let Some((scheme, local)) = id.split_once(':') else {
            out.error(
                "pack.toml",
                format!("[fixtures] `{id}` is not `scheme:local-id`"),
            );
            continue;
        };
        if !inside_fixtures(file) {
            out.error(
                "pack.toml",
                format!("[fixtures] `{id}` names `{file}`, which is not a path inside fixtures/"),
            );
            claimed.insert(without_dot_segments(file));
        } else {
            claimed.insert(file.clone());
            if !abs.join("fixtures").join(file).is_file() {
                out.error(
                    &format!("fixtures/{file}"),
                    format!("named by [fixtures] `{id}` and missing"),
                );
            }
        }
        let Some(s) = m.scheme.get(scheme) else {
            out.error(
                "pack.toml",
                format!("[fixtures] `{id}`: this pack declares no scheme `{scheme}`"),
            );
            continue;
        };
        if s.resolve.form().is_ok_and(|f| f.looks_up()) {
            check_lookup_fixture(&abs, &own, m, id, file, out);
            continue;
        }
        if own.is_mutable(id) {
            check_pin_fixture(&abs, &own, id, file, out);
            continue;
        }
        let Some(re) = compiled.get(scheme) else {
            continue;
        };
        let Some(caps) = re.captures(local) else {
            out.error(
                "pack.toml",
                format!("[fixtures] `{id}`: `{local}` does not match [scheme.{scheme}] pattern"),
            );
            continue;
        };
        let mut bindings = vec![("id".to_string(), local.to_string())];
        for group in re.capture_names().flatten() {
            if let Some(v) = caps.name(group) {
                bindings.push((group.to_string(), v.as_str().to_string()));
            }
        }
        let template = s.resolve.template.as_deref().unwrap_or_default();
        if let Err(unbound) = template::bind(template, &bindings) {
            out.error(
                "pack.toml",
                format!(
                    "[fixtures] `{id}` leaves {} unbound in [scheme.{scheme}] resolve.template",
                    unbound
                        .iter()
                        .map(|s| format!("`{{{s}}}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
    }
    if let Some(search) = &m.search {
        check_search(&abs, m, search, &compiled, &mut claimed, out);
    }
    let fixtures = abs.join("fixtures");
    for file in files_under(&fixtures) {
        if !claimed.contains(&file) {
            out.error(
                &format!("fixtures/{file}"),
                "no [fixtures] identifier names this file, so no scheme claims it".into(),
            );
        }
    }
}

/// A lookup scheme's fixture. A pinned identifier names the file it read, and resolves. An
/// unpinned one names the page it was read off, and the page picks a pin that resolves.
fn check_lookup_fixture(
    abs: &Path,
    own: &resolve::Enabled,
    m: &Manifest,
    id: &str,
    file: &str,
    out: &mut Findings<'_>,
) {
    // A blocked publisher resolves nothing, and its fixtures record what it once answered.
    if m.transport.blocked.is_some() {
        return;
    }
    let refused = |r: resolve::Refusal, out: &mut Findings<'_>| {
        out.error("pack.toml", format!("[fixtures] {}", r.message(id)));
    };
    if own.source_of(id) != id {
        if let Err(r) = own.resolve(id) {
            refused(r, out);
        }
        return;
    }
    let l = match own.lookup(id) {
        Ok(Some(l)) => l,
        Ok(None) => return,
        Err(r) => return refused(r, out),
    };
    // A file `inside_fixtures` refused, or found missing, is already reported.
    let Ok(bytes) = std::fs::read(abs.join("fixtures").join(file)) else {
        return;
    };
    let at = format!("fixtures/{file}");
    match l.pick(&bytes) {
        Err(u) => out.error(&at, format!("`{id}`: {}", u.message(&l))),
        Ok(pin) => {
            let pinned = l.pinned(&pin);
            if let Err(r) = own.resolve(&pinned) {
                out.error(&at, format!("`{id}` picks `{pin}`: {}", r.message(&pinned)));
            }
        }
    }
}

/// A mutable identifier's fixture is what its pin read answered (#1343). The answer has a value
/// at the path, and the identifier it pins resolves.
fn check_pin_fixture(
    abs: &Path,
    own: &resolve::Enabled,
    id: &str,
    file: &str,
    out: &mut Findings<'_>,
) {
    let p = match own.pinning(id) {
        Ok(Some(p)) => p,
        Ok(None) => return,
        Err(r) => return out.error("pack.toml", format!("[fixtures] {}", r.message(id))),
    };
    // A file `inside_fixtures` refused, or found missing, is already reported.
    let Ok(bytes) = std::fs::read(abs.join("fixtures").join(file)) else {
        return;
    };
    let at = format!("fixtures/{file}");
    match p.pin(&bytes) {
        Err(why) if !transform::AVAILABLE && !search::is_json(&p.media) => {
            out.info(&at, format!("not read: {why}"));
        }
        Err(why) => out.error(&at, format!("`{id}`: {why}")),
        Ok((value, pinned)) => {
            if let Err(r) = own.resolve(&pinned) {
                out.error(
                    &at,
                    format!("`{id}` pins `{value}`: {}", r.message(&pinned)),
                );
            }
        }
    }
}

/// A scheme's `ignore` (#2838): paths to an element, a key or an index, in a format that has
/// them.
fn check_ignore(name: &str, s: &manifest::Scheme, out: &mut Findings<'_>) {
    let mut error = |m: String| out.error("pack.toml", format!("[scheme.{name}] ignore {m}"));
    // In JSON an `@` begins a key like any other, as `@id` does in JSON-LD.
    let of_xml = s.resolve.media.as_deref().and_then(reading::Kind::of) == Some(reading::Kind::Xml);
    for path in &s.ignore {
        let segments: Vec<&str> = path.split('/').collect();
        if segments.iter().any(|s| s.trim().is_empty()) {
            error(format!(
                "`{path}` has an empty segment: write names from the root joined by `/`, with none before the first"
            ));
        } else if segments.iter().all(|s| *s == "*") {
            error(format!(
                "`{path}` names nothing, so it would ignore a whole level"
            ));
        } else if of_xml && segments.contains(&"@") {
            error(format!("`{path}` names no attribute after its `@`"));
        } else if of_xml && segments.iter().rev().skip(1).any(|s| s.starts_with('@')) {
            error(format!(
                "`{path}` goes on past an attribute, which holds nothing: put `@name` last"
            ));
        }
    }
    if let (false, Some(media)) = (s.ignore.is_empty(), &s.resolve.media) {
        if !reading::takes_paths(media) {
            error(format!(
                "names paths, and the scheme answers in `{media}`: only XML and JSON have them"
            ));
        }
    }
}

/// A scheme's `paginate` (#1341, #2837): the one way its next page is asked for, the records a
/// page holds, and what says a page is the last.
fn check_paginate(
    name: &str,
    s: &manifest::Scheme,
    p: &manifest::Paginate,
    out: &mut Findings<'_>,
) {
    let at = |what: &str| format!("[scheme.{name}] paginate.{what}");
    let mut error = |m: String| out.error("pack.toml", m);
    // Socrata's parameters begin with `$`, which a query carries as it is.
    let param = |v: &str| {
        let v = v.strip_prefix('$').unwrap_or(v);
        !v.is_empty() && v.bytes().all(manifest::is_unreserved)
    };
    match p.form() {
        Err(why) => error(format!("[scheme.{name}] paginate {why}")),
        Ok(manifest::Paging::Offset(offset)) => {
            if !param(offset) {
                error(format!(
                    "{} `{offset}` is not a query parameter name",
                    at("offset")
                ));
            }
            check_page_size(name, p, offset, param, &mut error);
        }
        Ok(manifest::Paging::Link) => {}
        Ok(manifest::Paging::Cursor { param: cursor, .. }) => {
            if !param(cursor) {
                error(format!(
                    "{} `{cursor}` is not a query parameter name",
                    at("cursor")
                ));
            }
        }
    }
    if endpoint::array_path(&p.items).is_none() {
        error(format!(
            "{} `{}` does not name an array: write the path to it ending in `/*`, or `*` for a page that is one",
            at("items"),
            p.items
        ));
    }
    if let Some(media) = &s.resolve.media {
        if !search::is_json(media) {
            error(format!(
                "[scheme.{name}] answers in `{media}`, and only JSON is paged"
            ));
        }
    }
}

/// How an offset-paged scheme knows its last page: `until`, or a `limit` and `size`.
fn check_page_size(
    name: &str,
    p: &manifest::Paginate,
    offset: &str,
    param: impl Fn(&str) -> bool,
    error: &mut impl FnMut(String),
) {
    let at = |what: &str| format!("[scheme.{name}] paginate.{what}");
    match (&p.limit, p.size) {
        (Some(limit), Some(size)) => {
            if !param(limit) {
                error(format!(
                    "{} `{limit}` is not a query parameter name",
                    at("limit")
                ));
            }
            if size == 0 {
                error(format!(
                    "{} is 0, so no page would hold a record",
                    at("size")
                ));
            }
            if limit == offset {
                error(format!(
                    "{} and `offset` name one parameter, `{limit}`",
                    at("limit")
                ));
            }
        }
        (None, None) => {
            if p.until.is_none() {
                error(format!(
                    "[scheme.{name}] paginate names neither `until` nor a `limit` and `size`, so nothing says which page is the last"
                ));
            }
        }
        (Some(_), None) => error(format!(
            "{} names a parameter and no `size` to send in it",
            at("limit")
        )),
        (None, Some(_)) => error(format!(
            "{} names a page size and no `limit` parameter to ask for it",
            at("size")
        )),
    }
}

/// A scheme's `[scheme.<name>.pin]` (#1343): a read bound by the mutable form, whose value
/// fills the pinned form the scheme's pattern admits.
fn check_pin_read(
    name: &str,
    s: &manifest::Scheme,
    pin: &manifest::PinRead,
    names: &[String],
    out: &mut Findings<'_>,
) {
    let at = |what: &str| format!("[scheme.{name}] pin.{what}");
    let mut error = |m: String| out.error("pack.toml", m);
    if s.resolve.form().is_ok_and(|f| f.looks_up()) {
        error(format!(
            "{} pins a scheme that reads its address off a page, which `source add` already pins to the file it picked",
            at("read")
        ));
    }
    if !names.iter().any(|n| n == "pin") {
        error(format!(
            "[scheme.{name}] pattern has no group `(?P<pin>…)`, so nothing says where in the pinned identifier the value read sits"
        ));
    }
    if !(pin.mutable.starts_with('^') && pin.mutable.ends_with('$')) {
        error(format!(
            "{} is not anchored with `^…$`, so it would read a pin for an id that only contains a match",
            at("mutable")
        ));
    }
    let groups: Vec<String> = match regex::Regex::new(&pin.mutable) {
        Ok(re) => re.capture_names().flatten().map(str::to_string).collect(),
        Err(e) => {
            error(format!("{} does not compile: {e}", at("mutable")));
            return;
        }
    };
    let bound = |slot: &str| slot == "id" || groups.iter().any(|g| g == slot);
    if !(pin.read.starts_with("https://") || pin.read.starts_with("http://")) {
        error(format!(
            "{} `{}` is not an http(s) address",
            at("read"),
            pin.read
        ));
    }
    for slot in template::slots(&pin.read) {
        if !bound(&slot) {
            error(format!(
                "{} slot `{{{slot}}}` is bound by nothing: it is not `{{id}}` and `mutable` has no group `(?P<{slot}>…)`",
                at("read")
            ));
        }
    }
    let slots = template::slots(&pin.pinned);
    if !slots.iter().any(|s| s == "pin") {
        error(format!(
            "{} has no `{{pin}}` slot, so the value read is written nowhere",
            at("pinned")
        ));
    }
    for slot in slots.iter().filter(|s| *s != "pin" && !bound(s)) {
        error(format!(
            "{} slot `{{{slot}}}` is bound by nothing: it is not `{{id}}`, `{{pin}}`, or a group of `mutable`",
            at("pinned")
        ));
    }
    if pin.value.split('/').all(str::is_empty) {
        error(format!("{} is an empty path", at("value")));
    }
}

/// A scheme's `resolve`: one form, bound by what the pattern captures, and naming one file.
///
/// A lookup form (#1342) reads a page for a name. Its scheme has no describe, because what it
/// resolves to is a file somebody chose off the page, and the file is read by `extract`.
fn check_resolve(name: &str, s: &manifest::Scheme, names: &[String], out: &mut Findings<'_>) {
    use manifest::Form;
    let at = |what: &str| format!("[scheme.{name}] {what}");
    let http = |url: &str, key: &str, out: &mut Findings<'_>| {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            out.error(
                "pack.toml",
                format!("{} `{url}` is not an http(s) address", at(key)),
            );
        }
        // A location names the bytes fetched; a member inside them is a reading's (RFC-0048
        // decision 9).
        if url.contains('#') {
            out.error(
                "pack.toml",
                format!(
                    "{} carries a `#`, and a location names the bytes fetched, never a member inside them",
                    at(key)
                ),
            );
        }
    };
    let unbound = |url: &str, key: &str, out: &mut Findings<'_>| {
        let slots = template::slots(url);
        for slot in slots.iter().filter(|s| *s != "id" && !names.contains(s)) {
            out.error(
                "pack.toml",
                format!(
                    "{} slot `{{{slot}}}` is bound by nothing: it is not `{{id}}` and the pattern has no group `(?P<{slot}>…)`",
                    at(key)
                ),
            );
        }
        slots
    };
    // `{id}` and each named group, bound to a stand-in, so what remains is the regex's own.
    let identifier_slots: Vec<String> = std::iter::once("id".to_string())
        .chain(names.iter().cloned())
        .collect();
    let matches = |m: &str, out: &mut Findings<'_>| -> bool {
        if !(m.starts_with('^') && m.ends_with('$')) {
            out.error(
                "pack.toml",
                format!(
                    "{} is not anchored with `^…$`, so it would pick a name that only contains a match",
                    at("resolve.match")
                ),
            );
        }
        let stand_in: Vec<(String, String)> = identifier_slots
            .iter()
            .map(|n| (n.clone(), "x".to_string()))
            .collect();
        if let Err(e) = regex::Regex::new(&lookup::bind_match(m, &stand_in)) {
            out.error(
                "pack.toml",
                format!(
                    "{} does not compile once `{{id}}` and the pattern's groups are bound: {e}",
                    at("resolve.match")
                ),
            );
        }
        identifier_slots
            .iter()
            .any(|n| m.contains(&format!("{{{n}}}")))
    };
    let looks_up = match s.resolve.form() {
        Err(why) => {
            out.error("pack.toml", format!("{} {why}", at("resolve")));
            return;
        }
        Ok(Form::Template(template)) => {
            http(template, "resolve.template", out);
            if unbound(template, "resolve.template", out).is_empty() {
                out.error(
                    "pack.toml",
                    format!(
                        "{} has no slot, so every identifier would resolve to the same address",
                        at("resolve.template")
                    ),
                );
            }
            false
        }
        Ok(Form::Listing {
            listing,
            matches: m,
            ..
        }) => {
            http(listing, "resolve.listing", out);
            let slotted = !unbound(listing, "resolve.listing", out).is_empty();
            if !matches(m, out) && !slotted {
                out.error(
                    "pack.toml",
                    format!(
                        "{} binds no slot in `listing` or `match`, so every identifier would pick the same file",
                        at("resolve")
                    ),
                );
            }
            true
        }
        Ok(Form::Dcat {
            host, matches: m, ..
        }) => {
            let bare = !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
            if !bare {
                out.error(
                    "pack.toml",
                    format!(
                        "{} `{host}` is not a bare host; the catalog read is `https://<host>/data.json`",
                        at("resolve.dcat")
                    ),
                );
            }
            if let Some(m) = m {
                matches(m, out);
            }
            true
        }
    };
    if looks_up && s.describe.is_some() {
        out.error(
            "pack.toml",
            format!(
                "{} is read off a page, and a describe has nothing to read until a file is picked; `extract` reads the file",
                at("describe")
            ),
        );
    }
}

/// Whether `file` names a path inside `fixtures/` in the one form the walk of that
/// directory yields: relative, and with no empty, `.` or `..` segment. A `./` path
/// resolves, but would be claimed under a name the walk never produces (#1332).
fn inside_fixtures(file: &str) -> bool {
    !file.is_empty()
        && !file.starts_with('/')
        && crate::paths::foreign_path(file).is_none()
        && !file
            .split('/')
            .any(|c| c == ".." || c == "." || c.is_empty())
}

/// `file` as the walk of `fixtures/` would name it, were it inside: a refused `./x.json`
/// still names `x.json`, and claiming that keeps one mistake to one finding.
fn without_dot_segments(file: &str) -> String {
    file.split('/')
        .filter(|c| *c != "." && !c.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// The slots a `[search]` template may carry.
pub const SEARCH_SLOTS: &[&str] = &["query", "limit"];

fn check_search(
    abs: &Path,
    m: &Manifest,
    search: &manifest::Search,
    compiled: &BTreeMap<&str, regex::Regex>,
    claimed: &mut BTreeSet<String>,
    out: &mut Findings<'_>,
) {
    let scheme = &search.scheme;
    if !m.scheme.contains_key(scheme) {
        out.error(
            "pack.toml",
            format!("[search] scheme `{scheme}` is not one this pack declares"),
        );
    }
    let template = &search.template;
    if !(template.starts_with("https://") || template.starts_with("http://")) {
        out.error(
            "pack.toml",
            format!("[search] template `{template}` is not an http(s) address"),
        );
    }
    let slots = template::slots(template);
    if !slots.iter().any(|s| s == "query") {
        out.error(
            "pack.toml",
            "[search] template has no `{query}` slot, so every query would ask the same thing"
                .into(),
        );
    }
    for slot in slots.iter().filter(|s| !SEARCH_SLOTS.contains(&s.as_str())) {
        out.error(
            "pack.toml",
            format!("[search] template slot `{{{slot}}}` is bound by nothing: a search binds `{{query}}` and `{{limit}}`"),
        );
    }
    for (field, path) in [("items", &search.items), ("id", &search.id)] {
        if path.split('/').all(str::is_empty) {
            out.error("pack.toml", format!("[search] {field} is an empty path"));
        }
    }
    for (query, file) in &search.fixtures {
        if !inside_fixtures(file) {
            out.error(
                "pack.toml",
                format!("[search] fixture `{query}` names `{file}`, which is not a path inside fixtures/"),
            );
            claimed.insert(without_dot_segments(file));
            continue;
        }
        claimed.insert(file.clone());
        let at = format!("fixtures/{file}");
        let Ok(bytes) = std::fs::read(abs.join("fixtures").join(file)) else {
            out.error(
                &at,
                format!("named by [search] fixture `{query}` and missing"),
            );
            continue;
        };
        let found = match search::candidates(search, &bytes) {
            Ok(found) => found,
            Err(why) if !transform::AVAILABLE && !search::is_json(&search.media) => {
                out.info(&at, format!("not read: {why}"));
                continue;
            }
            Err(why) => {
                out.error(&at, format!("[search] fixture `{query}`: {why}"));
                continue;
            }
        };
        if found.is_empty() {
            out.error(
                &at,
                format!(
                    "[search] fixture `{query}` yields no candidate: nothing at `{}` has an `{}`",
                    search.items, search.id
                ),
            );
        }
        let Some(re) = compiled.get(scheme.as_str()) else {
            continue;
        };
        for c in &found {
            let local = c.identifier.split_once(':').map_or("", |(_, l)| l);
            if !re.is_match(local) {
                out.error(
                    &at,
                    format!(
                        "[search] fixture `{query}` yields `{}`, which [scheme.{scheme}] pattern does not admit",
                        c.identifier
                    ),
                );
            }
        }
    }
}

/// Admit each transform, run it over its scheme's fixtures, and check that every `then.from`
/// a scheme declares is an identifier its describe yields for at least one of them.
///
/// At least one and not every one: a DOI's metadata names a PMCID only when there is one, so
/// a fixture without it is a fact about that paper. A key no fixture yields is a misspelling or
/// a transform that never sets it, and either way the `then` resolves nothing.
fn check_transforms(root: &Path, pack: &Pack, m: &Manifest, out: &mut Findings<'_>) {
    use transform::{Kind, Transform};

    let declared = m
        .scheme
        .values()
        .any(|s| s.describe.is_some() || s.extract.is_some());
    if !declared {
        return;
    }
    if !transform::AVAILABLE {
        out.info(
            "pack.toml",
            format!("transforms not checked: {}", transform::UNAVAILABLE),
        );
        return;
    }
    for (name, s) in &m.scheme {
        // A lookup scheme's unpinned fixture is the page it was read off, not the file.
        let own = resolve::Enabled::from_manifest(m);
        let looks_up = s.resolve.form().is_ok_and(|f| f.looks_up());
        let fixtures: Vec<(&String, &String)> = m
            .fixtures
            .iter()
            .filter(|(id, _)| id.split_once(':').is_some_and(|(sc, _)| sc == name))
            .filter(|(id, _)| !looks_up || own.source_of(id) != id.as_str())
            // A mutable identifier's fixture is its pin read's answer, not the file.
            .filter(|(id, _)| !own.is_mutable(id))
            .collect();
        let mut yielded: BTreeSet<String> = BTreeSet::new();
        let mut described = false;
        for (path, kind) in [(&s.describe, Kind::Describe), (&s.extract, Kind::Extract)] {
            let Some(path) = path else { continue };
            // A path `check_pack` refused, or a file it found missing, is already reported.
            let Ok(t) = Transform::read(root, pack, m, path) else {
                continue;
            };
            if let Err(why) = transform::admit(&t, kind) {
                out.error(path, why);
                continue;
            }
            if fixtures.is_empty() {
                continue;
            }
            let Some(media) = &s.resolve.media else {
                out.error(
                    "pack.toml",
                    format!(
                        "[scheme.{name}] resolve declares no media, so its fixtures cannot be parsed for {path}"
                    ),
                );
                continue;
            };
            for (id, file) in &fixtures {
                let Ok(bytes) = std::fs::read(root.join(&pack.dir).join("fixtures").join(file))
                else {
                    continue;
                };
                let at = format!("fixtures/{file}");
                match kind {
                    Kind::Describe => match transform::describe(root, pack, m, s, media, &bytes) {
                        Ok(d) if d.by.is_some() => {
                            described = true;
                            yielded.extend(d.identifiers.into_iter().map(|(k, _)| k));
                        }
                        Ok(d) => out.error(&at, format!("`{id}`: {}", d.why.unwrap_or_default())),
                        Err(e) => out.error(&at, format!("`{id}`: {e:#}")),
                    },
                    Kind::Extract => {
                        if let Err(why) = transform::extract(&t, media, &bytes) {
                            out.error(&at, format!("`{id}`: {why}"));
                        }
                    }
                }
            }
        }
        if !described {
            continue;
        }
        for then in &s.then {
            let Some(key) = then.from.strip_prefix("describe.") else {
                continue;
            };
            if !yielded.contains(key) {
                out.error(
                    "pack.toml",
                    format!(
                        "[scheme.{name}] then takes `{}`, and its describe yields no identifier `{key}` for any fixture",
                        then.from
                    ),
                );
            }
        }
    }
}

/// Every vendored pack has a pin, and every pin a vendored pack that satisfies it.
fn check_pins(root: &Path, packs: &[Pack], findings: &mut Vec<Finding>) -> Result<()> {
    let record = root.join(PROPOSALS);
    let declared = if record.is_file() {
        let text =
            std::fs::read_to_string(&record).with_context(|| format!("reading {PROPOSALS}"))?;
        match pin::declared(&text) {
            Ok(d) => d.unwrap_or_default(),
            Err(e) => {
                findings.push(Finding {
                    severity: Severity::Error,
                    pack: "prelude_sources".into(),
                    path: PROPOSALS.into(),
                    message: e,
                });
                return Ok(());
            }
        }
    } else {
        Vec::new()
    };

    let at_record = |pack: &str, message: String| Finding {
        severity: Severity::Error,
        pack: pack.to_string(),
        path: PROPOSALS.into(),
        message,
    };

    let mut pins: BTreeMap<String, Pin> = BTreeMap::new();
    for pin in declared {
        match pin {
            Err(e) => findings.push(at_record("prelude_sources", e)),
            Ok(pin) if pins.contains_key(&pin.pack) => findings.push(at_record(
                &pin.pack,
                format!("`{}` is pinned twice; one pin per pack", pin.pack),
            )),
            Ok(pin) => {
                pins.insert(pin.pack.clone(), pin);
            }
        }
    }

    let vendored: BTreeMap<&str, &Pack> = packs
        .iter()
        .filter(|p| p.origin == Origin::Vendored)
        .map(|p| (p.name.as_str(), p))
        .collect();

    for (name, pin) in &pins {
        let Some(pack) = vendored.get(name.as_str()) else {
            findings.push(at_record(
                name,
                format!("`{pin}` is pinned and {VENDORED}/{name} does not exist; run `mise run yidam-vendor-update`"),
            ));
            continue;
        };
        let Ok(m) = &pack.manifest else { continue };
        let manifest = slash(&pack.dir.join("pack.toml"));
        if let Some(v) = Version::parse(&m.pack.version) {
            if !pin.range.admits(v) {
                findings.push(Finding {
                    severity: Severity::Error,
                    pack: name.clone(),
                    path: manifest.clone(),
                    message: format!(
                        "vendored at {v}, which `{pin}` does not admit; re-vendor, or change the pin"
                    ),
                });
            }
        }
        if let Some(record) = &m.vendored {
            if record.pin != pin.to_string() {
                findings.push(Finding {
                    severity: Severity::Error,
                    pack: name.clone(),
                    path: manifest,
                    message: format!(
                        "vendored for `{}`, and {PROPOSALS} now pins `{pin}`; run `mise run yidam-vendor-update`",
                        record.pin
                    ),
                });
            }
        }
    }
    for (name, pack) in &vendored {
        if !pins.contains_key(*name) {
            findings.push(Finding {
                severity: Severity::Error,
                pack: name.to_string(),
                path: slash(&pack.dir),
                message: "vendored and not pinned in prelude_sources; pin it, or let `mise run yidam-vendor-update` remove it"
                        .to_string(),
            });
        }
    }
    Ok(())
}

/// A scheme is the prefix of an identifier. `http` and `https` are refused for the reason
/// `catalog-location-malformed` refuses them: such a value is a URL, not an identifier.
fn is_scheme_name(s: &str) -> bool {
    pin::is_pack_name(s) && s != "http" && s != "https"
}

/// Files under `dir`, as `/`-separated paths relative to it, sorted.
fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.filter_map(|e| e.ok()) {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(rel) = p.strip_prefix(dir) {
                out.push(slash(rel));
            }
        }
    }
    out.sort();
    out
}

fn slash(p: &Path) -> String {
    crate::paths::slash(p)
}

/// A credential goes where its pack says, and only there (#1596). A `host` must be one this
/// pack's addresses can reach. A pack that reaches more than one host scopes every credential,
/// or each would be sent to publishers that never asked for it. So does a pack that binds a
/// host from the identifier, or whoever writes the identifier chooses who receives it.
fn check_auth_hosts(m: &Manifest, out: &mut Findings<'_>) {
    let auth = &m.transport.auth;
    if auth.is_empty() {
        return;
    }
    let hosts = m.hosts();
    for a in auth {
        if let Some(h) = a.host() {
            if !hosts.reach(h) {
                out.error(
                    "pack.toml",
                    format!(
                        "[transport] auth `{}` is sent only to `{h}`, which no address in this \
                         pack reaches; it reaches {}",
                        a.env(),
                        list_hosts(&hosts)
                    ),
                );
            }
        } else if !hosts.bound.is_empty() {
            out.error(
                "pack.toml",
                format!(
                    "[transport] auth `{}` names no `host`, and this pack takes a host from the \
                     identifier ({}); a credential without one would go to whatever host an \
                     identifier names. Write the host it is for",
                    a.env(),
                    list(&hosts.bound)
                ),
            );
        } else if hosts.literal.len() > 1 {
            out.error(
                "pack.toml",
                format!(
                    "[transport] auth `{}` names no `host`, and this pack reaches {}; a \
                     credential without one is sent to all of them. Write the host it is for",
                    a.env(),
                    list_hosts(&hosts)
                ),
            );
        }
    }
}

fn list_hosts(hosts: &manifest::Hosts) -> String {
    let all: BTreeSet<String> = hosts.literal.union(&hosts.bound).cloned().collect();
    if all.is_empty() {
        return "no host".to_string();
    }
    list(&all)
}

fn list(hosts: &BTreeSet<String>) -> String {
    hosts
        .iter()
        .map(|h| format!("`{h}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
