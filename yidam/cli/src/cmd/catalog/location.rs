//! Turning a declared address into something that can be followed — or saying why not.
//!
//! `CATALOG_LOCATION_KINDS` has been a closed set of four since it was written, and
//! `catalog-location-malformed` has enforced that a `url_template` carries a `{…}` slot.
//! Both facts describe an address as *dereferenceable*, and until now nothing dereferenced
//! one: `url_template` occurred four times in `src/`, twice in the type and twice in the
//! check.
//!
//! # Why this module holds no transport
//!
//! Everything here is pure and ungated, and the bytes are fetched elsewhere. That split is
//! not tidiness — it is the mitigation #460 names for the failure mode it calls *the
//! feature-gate blind spot*:
//!
//! > Gated code never compiles in PR CI and breaks at release. […] Anything gated takes
//! > gated facts as arguments.
//!
//! So the decision of *what would be fetched* — which is where every interesting error
//! lives: an unbound slot, a path escaping the repository, a kind nothing can follow — is
//! made in code every pull request compiles and every test run exercises. What remains
//! behind the feature is a function from a URL to bytes, which is the one part a gate cannot
//! make wrong in an interesting way.

use std::path::{Component, Path, PathBuf};

use super::transport::{Credential, Policy};
use crate::env::Env;
use crate::parse::CatalogLocation;
use crate::sources::endpoint::host_of;
use crate::sources::manifest::{parse_interval, Contact, Paginate};
use crate::sources::resolve::{archives, Enabled, Resolved, WAYBACK};
use crate::sources::template::bind;

/// What resolving a location reads besides the location.
///
/// The environment is passed rather than read, so a test states the variables it means and
/// the planner stays pure.
pub struct Context<'a> {
    pub root: &'a Path,
    /// `--bind name=value`.
    pub bindings: &'a [(String, String)],
    pub packs: &'a Enabled,
    /// `YIDAM_CONTACT`, already read and checked by [`super::transport::contact`].
    pub contact: Option<&'a str>,
    pub env: &'a Env,
}

/// What following one location would actually do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Read a file inside the repository. No network, and available in every build.
    ///
    /// The path is already resolved against the root and already checked not to leave it.
    File { path: PathBuf, declared: String },
    /// `GET` an absolute URL.
    ///
    /// Produced by `kind: url` verbatim and by `kind: url_template` once every slot is
    /// bound. The two collapse here on purpose: a template with its slots filled *is* a URL,
    /// and keeping them distinct past this point would mean the transport had to know about
    /// templating, which is exactly the knowledge that belongs on the ungated side.
    Url { url: String, declared: String },
    /// `GET` the URL a source pack resolved a `kind: identifier` to, as its transport says.
    ///
    /// Kept apart from [`Plan::Url`] because what is sent differs: the pack's credentials, its
    /// spacing, and a contact it may require. `url` is the address as reported, and carries no
    /// credential even when one is sent in the query.
    Identifier {
        url: String,
        declared: String,
        /// `<pack>@<version>`.
        pack: String,
        policy: Policy,
        /// Whether `--archive` looks this address up in the Wayback Machine. A `kind: url` location
        /// is looked up only with `--archive=url`, which reads the location's kind, not this.
        archive: bool,
        /// How the address is read past its first page, when its scheme says (#1341).
        paginate: Option<Box<Paginate>>,
    },
}

impl Plan {
    /// The location's value as the entry wrote it.
    pub fn declared(&self) -> &str {
        match self {
            Self::File { declared, .. }
            | Self::Url { declared, .. }
            | Self::Identifier { declared, .. } => declared,
        }
    }

    /// The path or URL followed, as a report shows it.
    pub fn followed(&self) -> String {
        match self {
            Self::File { path, .. } => path.display().to_string(),
            Self::Url { url, .. } | Self::Identifier { url, .. } => url.clone(),
        }
    }
}

/// Why an address cannot be followed.
///
/// Each variant is a different repair, and they are kept apart rather than collapsed into
/// one string because the caller renders them differently: two of them are a corpus author's
/// problem, one is a caller's problem, and one is not a problem at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unfollowable {
    /// `kind: address` — a reading room, a records office, a person.
    ///
    /// **Not an error.** The kind is in the closed set because it is a real way to hold a
    /// source, and four of the seven locations across this repository's own examples are
    /// one. An entry whose only address is a physical one is fully valid and is simply not
    /// something a fetch has anything to do; the caller skips it rather than failing.
    NotAnEndpoint { declared: String },
    /// `kind: identifier` in a scheme no enabled source pack declares.
    ///
    /// **Not an error**, for the same reason an address is not. A corpus that pins no pack
    /// wrote `doi:` locations before packs existed (RFC-0048), and a fetch passes over them as
    /// it always did.
    Unresolved { declared: String, why: String },
    /// An identifier a pack declares and will not resolve: malformed, ambiguous, or blocked.
    ///
    /// The pack's or the entry's repair, and the message says which.
    Refused { why: String },
    /// A pack resolved the identifier, and its transport needs something this environment does
    /// not hold: `YIDAM_CONTACT`, or a credential's variable.
    ///
    /// Refused before any request, so a publisher never sees the request it would turn away.
    Unprovided { why: String },
    /// Every credential the pack declares is for a host other than the one asked, and the pack
    /// does not say that host takes none (#2901).
    ///
    /// Kept apart from [`Self::Refused`] because it fails the run: a scope that is wrong is not
    /// a location to pass over.
    Mismatched { why: String },
    /// A `url_template` whose slots nothing bound.
    ///
    /// The slots are named so the message can say `--bind site=…` rather than "some
    /// substitution is missing", which is the difference between a message that repairs
    /// itself and one that sends a reader back to the file.
    Unbound {
        slots: Vec<String>,
        declared: String,
    },
    /// A `kind: file` path that leaves the repository.
    ///
    /// Refused rather than resolved. A catalog entry is a committed file that anyone may
    /// send a pull request against, so a value of `../../../etc/passwd` is untrusted input
    /// by construction — and a fetch that followed it would read a file outside the
    /// repository and then commit its digest as something this corpus obtained.
    Escapes { declared: String },
    /// A kind outside the closed set, or a location with no value at all.
    ///
    /// `lint` reports both — `catalog-location-malformed` covers the kind and the empty
    /// value. Repeated here rather than assumed, because a fetch is reachable on a corpus
    /// whose gate has not been run and must not act on a location it cannot read.
    Unreadable { why: String },
}

impl Unfollowable {
    /// Whether this is a location a fetch should pass over in silence rather than report.
    ///
    /// Only [`Self::NotAnEndpoint`] and [`Self::Unresolved`]. An entry listing a records office and a URL should
    /// fetch the URL and say nothing about the office; an entry listing only the office
    /// should say it has nothing to fetch, which the caller decides from the *set* of
    /// outcomes rather than from any one of them.
    pub fn is_benign(&self) -> bool {
        matches!(self, Self::NotAnEndpoint { .. } | Self::Unresolved { .. })
    }

    pub fn message(&self) -> String {
        match self {
            Self::NotAnEndpoint { declared } => format!(
                "`{declared}` is a place rather than an endpoint — `kind: address` records \
                 where a source is held, and nothing fetches one"
            ),
            Self::Unresolved { why, .. }
            | Self::Refused { why }
            | Self::Unprovided { why }
            | Self::Mismatched { why } => why.clone(),
            Self::Unbound { slots, declared } => format!(
                "`{declared}` has {} nothing bound: {}. Supply {} — for example \
                 `--bind {}=…`",
                if slots.len() == 1 { "a slot" } else { "slots" },
                slots
                    .iter()
                    .map(|s| format!("`{{{s}}}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
                if slots.len() == 1 { "it" } else { "each" },
                slots[0]
            ),
            Self::Escapes { declared } => format!(
                "`{declared}` leaves the repository. A `kind: file` location names a path \
                 inside the corpus, and one that climbs out of it is refused rather than \
                 followed"
            ),
            Self::Unreadable { why } => why.clone(),
        }
    }
}

/// Resolve a `kind: file` value against the repository root, refusing anything that leaves.
///
/// Lexical, and deliberately so: this runs before the file is opened, so it must not depend
/// on what exists. `canonicalize` would answer differently for a path that is absent, and
/// "absent" is a perfectly ordinary state for a location a corpus declares and has not
/// obtained yet — refusing it as an escape would be wrong, and following it because
/// canonicalisation failed would be worse.
///
/// A symlink inside the corpus pointing out of it is not covered here and is not this
/// module's to cover; the digest lands in the commit either way, which is RFC-0023's answer
/// to bytes whose provenance is in doubt.
fn under_root(root: &Path, declared: &str) -> Option<PathBuf> {
    let rel = Path::new(declared);
    if rel.is_absolute() {
        return None;
    }
    let mut depth: i32 = 0;
    for c in rel.components() {
        match c {
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
            }
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            // A prefix or a root component on a relative path is not something to reason
            // about; refuse rather than guess.
            Component::Prefix(_) | Component::RootDir => return None,
        }
    }
    Some(root.join(rel))
}

/// What following this location would do, or why nothing can.
pub fn resolve(location: &CatalogLocation, ctx: &Context) -> Result<Plan, Unfollowable> {
    let (root, bindings) = (ctx.root, ctx.bindings);
    let kind = location.kind.as_deref().unwrap_or("").trim();
    let value = location.value.as_deref().unwrap_or("").trim();
    if value.is_empty() {
        return Err(Unfollowable::Unreadable {
            why: format!("a `kind: {kind}` location declares no value"),
        });
    }
    let declared = value.to_string();
    match kind {
        "address" => Err(Unfollowable::NotAnEndpoint { declared }),
        "identifier" => {
            let r = ctx.packs.resolve(value).map_err(|refusal| {
                let why = refusal.message(value);
                if refusal.is_benign() {
                    Unfollowable::Unresolved {
                        declared: declared.clone(),
                        why,
                    }
                } else {
                    Unfollowable::Refused { why }
                }
            })?;
            let policy = policy_for(value, &r, ctx)?;
            let paginate = ctx.packs.paginate_of(&r.scheme).cloned().map(Box::new);
            if let Some(Err(why)) = paginate.as_deref().map(Paginate::form) {
                return Err(Unfollowable::Refused {
                    why: format!(
                        "`{value}`: {} [scheme.{}] paginate {why}. `yidam source check` reports \
                         the pack",
                        r.pack, r.scheme
                    ),
                });
            }
            Ok(Plan::Identifier {
                archive: archives(&r.transport) && r.scheme != WAYBACK,
                paginate,
                url: r.url,
                declared,
                pack: r.pack,
                policy,
            })
        }
        "url" => Ok(Plan::Url {
            url: declared.clone(),
            declared,
        }),
        "url_template" => match bind(value, bindings) {
            Ok(url) => Ok(Plan::Url { url, declared }),
            Err(slots) => Err(Unfollowable::Unbound { slots, declared }),
        },
        "file" => match under_root(root, value) {
            Some(path) => Ok(Plan::File { path, declared }),
            None => Err(Unfollowable::Escapes { declared }),
        },
        other => Err(Unfollowable::Unreadable {
            why: format!(
                "`{other}` is not a location kind — the set is {}",
                crate::parse::CATALOG_LOCATION_KINDS.join(", ")
            ),
        }),
    }
}

/// What a request to `r`'s publisher sends, or what this environment lacks to send it.
///
/// `source search` and `source add` ask through the same policy (#1316), so a credential a
/// pack declares is sent, or refused for, by one function.
pub(crate) fn policy_for(
    identifier: &str,
    r: &Resolved,
    ctx: &Context,
) -> Result<Policy, Unfollowable> {
    let t = &r.transport;
    let pack = &r.pack;
    // First, because nothing the environment holds would repair it. Refused and not sent
    // without: the publisher's answer to an anonymous request would be recorded as the source.
    if let Some(scopes) = t.mismatch(&r.url) {
        let asked =
            host_of(&r.url).map_or("a host that cannot be read".into(), |h| format!("`{h}`"));
        let scopes: Vec<String> = scopes.iter().map(|h| format!("`{h}`")).collect();
        return Err(Unfollowable::Mismatched {
            why: format!(
                "`{identifier}` asks {asked}, and {pack} sends its credentials only to {}. \
                 Nothing was sent. Correct the identifier, or `host` in the pack's \
                 [transport] auth",
                scopes.join(", ")
            ),
        });
    }
    if t.contact == Contact::Required && ctx.contact.is_none() {
        return Err(Unfollowable::Unprovided {
            why: format!(
                "`{identifier}` resolves through {pack}, which requires a contact. Set \
                 {} to an email address or URL its publisher can reach",
                crate::env::CONTACT.name
            ),
        });
    }
    let min_interval = match &t.min_interval {
        None => None,
        Some(raw) => Some(parse_interval(raw).ok_or_else(|| Unfollowable::Refused {
            why: format!(
                "`{identifier}`: {pack} declares min_interval `{raw}`, which is not `<n>ms` or \
                 `<n>s`. `yidam source check` reports the pack"
            ),
        })?),
    };
    let mut credentials = Vec::new();
    // A credential scoped to another host is neither read nor sent here, so a pack that reaches
    // two publishers never hands one's key to the other (#1596).
    for a in t.auth.iter().filter(|a| !a.is_for_another(&r.url)) {
        let (var, place) = a.spec().map_err(|why| Unfollowable::Refused {
            why: format!(
                "`{identifier}`: {pack} [transport] auth {why}. `yidam source check` reports \
                 the pack"
            ),
        })?;
        // `source check` refuses such a pack, and nothing makes a fetch run it first. Refused
        // and not sent without: the publisher would answer an anonymous request some other way.
        let asked = host_of(&r.url);
        if a.host().is_none() && (asked.is_none() || asked.as_deref() != t.hosts.sole()) {
            return Err(Unfollowable::Refused {
                why: format!(
                    "`{identifier}`: {pack} sends a credential from {var} and does not say which \
                     host it is for, and its addresses do not name one host alone. Write `host` \
                     beside `env` in the pack's [transport] auth. `yidam source check` reports \
                     the pack"
                ),
            });
        }
        let value = ctx.env.named(var).ok_or_else(|| Unfollowable::Unprovided {
            why: format!(
                "`{identifier}` resolves through {pack}, which sends a credential from \
                     {var}, and {var} is not set"
            ),
        })?;
        if value.chars().any(char::is_control) {
            return Err(Unfollowable::Unprovided {
                why: format!("{var} holds a control character, which no request can carry"),
            });
        }
        credentials.push(Credential {
            var: var.to_string(),
            value,
            place,
        });
    }
    Ok(Policy {
        contact: ctx.contact.map(str::to_string),
        credentials,
        min_interval,
    })
}

/// Parse a `--bind name=value` argument.
///
/// Split on the *first* `=` so a value may contain one. Query-string values routinely do,
/// and a binding that refused them would be unusable against exactly the templates this
/// exists for.
pub fn parse_binding(raw: &str) -> anyhow::Result<(String, String)> {
    let Some((k, v)) = raw.split_once('=') else {
        anyhow::bail!("`{raw}` is not a binding — write `--bind name=value`");
    };
    let k = k.trim();
    if k.is_empty() {
        anyhow::bail!("`{raw}` binds nothing — the name before `=` is empty");
    }
    Ok((k.to_string(), v.to_string()))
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
            kind: Some(kind.to_string()),
            value: Some(value.to_string()),
            description: None,
        }
    }

    /// [`super::resolve`] with no packs and an empty environment, which is every kind but
    /// `identifier`'s whole input.
    fn resolve(
        location: &CatalogLocation,
        root: &Path,
        bindings: &[(String, String)],
    ) -> Result<Plan, Unfollowable> {
        super::resolve(
            location,
            &Context {
                root,
                bindings,
                packs: &Enabled::default(),
                contact: None,
                env: &Env::default(),
            },
        )
    }

    fn binds(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn a_url_is_followed_verbatim() {
        let root = Path::new("/repo");
        assert_eq!(
            resolve(&loc("url", "https://waterdata.usgs.gov/nwis"), root, &[]),
            Ok(Plan::Url {
                url: "https://waterdata.usgs.gov/nwis".into(),
                declared: "https://waterdata.usgs.gov/nwis".into(),
            })
        );
    }

    /// The streamflow entry's own template, which is the case this whole issue is named
    /// after: the linter validates it and nothing has ever followed it.
    #[test]
    fn a_bound_template_becomes_a_url() {
        let root = Path::new("/repo");
        let t =
            "https://waterservices.usgs.gov/nwis/iv/?sites={site}&parameterCd=00060&format=json";
        let plan = resolve(
            &loc("url_template", t),
            root,
            &binds(&[("site", "09380000")]),
        );
        assert_eq!(
            plan,
            Ok(Plan::Url {
                url: "https://waterservices.usgs.gov/nwis/iv/?sites=09380000&parameterCd=00060&format=json".into(),
                declared: t.into(),
            })
        );
    }

    /// Every slot must be bound. A template half-filled would fetch a URL containing a
    /// literal `{cik}`, which a server answers with something — and that something would be
    /// committed as an artifact this corpus obtained.
    #[test]
    fn a_template_with_an_unbound_slot_is_refused_and_names_it() {
        let root = Path::new("/repo");
        let err = resolve(
            &loc("url_template", "https://x/?a={one}&b={two}"),
            root,
            &binds(&[("one", "1")]),
        )
        .unwrap_err();
        assert_eq!(
            err,
            Unfollowable::Unbound {
                slots: vec!["two".into()],
                declared: "https://x/?a={one}&b={two}".into(),
            }
        );
        assert!(err.message().contains("--bind two="), "{}", err.message());
        assert!(!err.is_benign());
    }

    /// A binding whose value itself contains braces must not be re-scanned as a slot —
    /// otherwise a legitimate value makes the template permanently unfillable.
    #[test]
    fn a_binding_value_containing_braces_does_not_reopen_a_slot() {
        let root = Path::new("/repo");
        let plan = resolve(
            &loc("url_template", "https://x/?q={q}"),
            root,
            &binds(&[("q", "{literal}")]),
        );
        assert!(
            matches!(plan, Err(Unfollowable::Unbound { .. })),
            "a value that reintroduces a slot is refused rather than fetched: {plan:?}"
        );
    }

    #[test]
    fn an_address_is_benign_rather_than_an_error() {
        let root = Path::new("/repo");
        let err = resolve(
            &loc("address", "Vantry County Recorder, 14 Court St"),
            root,
            &[],
        )
        .unwrap_err();
        assert!(err.is_benign());
        assert!(err.message().contains("place rather than an endpoint"));
    }

    #[test]
    fn a_file_resolves_under_the_root() {
        let root = Path::new("/repo");
        assert_eq!(
            resolve(&loc("file", "sources/registry.csv"), root, &[]),
            Ok(Plan::File {
                path: PathBuf::from("/repo/sources/registry.csv"),
                declared: "sources/registry.csv".into(),
            })
        );
    }

    /// A catalog entry is a committed file anyone may send a pull request against, so its
    /// `value` is untrusted input. This is the case that makes it matter.
    #[test]
    fn a_file_climbing_out_of_the_repository_is_refused() {
        let root = Path::new("/repo");
        for escape in ["../secrets", "a/../../secrets", "/etc/passwd"] {
            let err = resolve(&loc("file", escape), root, &[]).unwrap_err();
            assert_eq!(
                err,
                Unfollowable::Escapes {
                    declared: escape.into()
                },
                "{escape} must not resolve"
            );
            assert!(!err.is_benign());
        }
    }

    /// Climbing and coming back is not an escape. `a/../b` never leaves, and refusing it
    /// would be a guard that fires on a shape rather than on the thing it guards against.
    #[test]
    fn a_path_that_climbs_within_the_root_still_resolves() {
        let root = Path::new("/repo");
        assert_eq!(
            resolve(&loc("file", "a/../b/data.json"), root, &[]),
            Ok(Plan::File {
                path: PathBuf::from("/repo/a/../b/data.json"),
                declared: "a/../b/data.json".into(),
            })
        );
    }

    /// An identifier is a kind, so it is not reported as one outside the set; and where no pack
    /// declares its scheme it is skipped the way an address is, not failed.
    #[test]
    fn an_identifier_no_pack_declares_is_skipped() {
        let err = resolve(&loc("identifier", "doi:10.1/a"), Path::new("/repo"), &[]).unwrap_err();
        assert!(
            matches!(&err, Unfollowable::Unresolved { declared, .. } if declared == "doi:10.1/a"),
            "{err:?}"
        );
        assert!(err.is_benign());
        assert!(err
            .message()
            .contains("no enabled source pack declares `doi`"));
    }

    mod identifier {
        use super::*;
        use crate::sources::manifest::Place;
        use crate::sources::{Origin, Pack};

        fn enabled(transport: &str) -> Enabled {
            let src = format!(
                r#"
[pack]
name = "scholarly"
version = "0.1.0"

[scheme.doi]
pattern = '^10\.\d{{4,9}}/\S+$'
type = "paper"
resolve = {{ template = "https://api.crossref.org/works/{{id}}" }}

[transport]
{transport}
"#
            );
            Enabled::from_packs(&[Pack {
                name: "scholarly".into(),
                dir: PathBuf::from(".yidam/sources/scholarly"),
                origin: Origin::Authored,
                manifest: toml::from_str(&src).map_err(|e| e.to_string()),
            }])
        }

        fn plan(packs: &Enabled, contact: Option<&str>, env: &Env) -> Result<Plan, Unfollowable> {
            super::super::resolve(
                &loc("identifier", "doi:10.1167/tvst.8.5.14"),
                &Context {
                    root: Path::new("/repo"),
                    bindings: &[],
                    packs,
                    contact,
                    env,
                },
            )
        }

        #[test]
        fn a_declared_scheme_resolves_through_its_pack_with_its_transport() {
            let packs = enabled(
                "contact = \"required\"\nmin_interval = \"250ms\"\narchive = \"wayback\"\n\
                 auth = [{ env = \"CR_TOKEN\", header = \"Crossref-Plus-API-Token\", prefix = \"Bearer \" }]",
            );
            let env = Env::of(&[("CR_TOKEN", "t0k")]);
            let got = plan(&packs, Some("ops@example.org"), &env).unwrap();
            assert_eq!(
                got,
                Plan::Identifier {
                    url: "https://api.crossref.org/works/10.1167/tvst.8.5.14".into(),
                    declared: "doi:10.1167/tvst.8.5.14".into(),
                    pack: "scholarly@0.1.0".into(),
                    policy: Policy {
                        contact: Some("ops@example.org".into()),
                        credentials: vec![Credential {
                            var: "CR_TOKEN".into(),
                            value: "t0k".into(),
                            place: Place::Header {
                                name: "Crossref-Plus-API-Token".into(),
                                prefix: "Bearer ".into(),
                            },
                        }],
                        min_interval: Some(std::time::Duration::from_millis(250)),
                    },
                    archive: true,
                    paginate: None,
                }
            );
        }

        /// Refused before a request, so the publisher never sees an anonymous one.
        #[test]
        fn a_required_contact_that_is_not_set_is_refused_and_named() {
            let err = plan(&enabled("contact = \"required\""), None, &Env::default()).unwrap_err();
            assert!(matches!(err, Unfollowable::Unprovided { .. }), "{err:?}");
            assert!(err.message().contains("YIDAM_CONTACT"), "{}", err.message());
            assert!(!err.is_benign());
        }

        #[test]
        fn a_credential_whose_variable_is_unset_is_refused_by_its_name() {
            let packs = enabled("auth = [{ env = \"BLS_KEY\", query = \"registrationkey\" }]");
            for env in [Env::default(), Env::of(&[("BLS_KEY", "  ")])] {
                let err = plan(&packs, None, &env).unwrap_err();
                assert!(matches!(err, Unfollowable::Unprovided { .. }), "{err:?}");
                assert!(
                    err.message().contains("BLS_KEY is not set"),
                    "{}",
                    err.message()
                );
            }
        }

        /// A credential scoped to another host is neither read nor sent, so its variable being
        /// unset refuses nothing here (#1596).
        #[test]
        fn a_credential_scoped_to_another_host_is_neither_required_nor_sent() {
            let packs = enabled(
                "auth = [\
                   { env = \"CL_TOKEN\", header = \"Authorization\", prefix = \"Token \", host = \"www.courtlistener.com\" },\
                   { env = \"CR_TOKEN\", header = \"Crossref-Plus-API-Token\", host = \"api.crossref.org\" }]",
            );
            let env = Env::of(&[("CR_TOKEN", "t0k")]);
            let Plan::Identifier { policy, .. } = plan(&packs, None, &env).unwrap() else {
                panic!("an identifier plans as one");
            };
            let sent: Vec<&str> = policy.credentials.iter().map(|c| c.var.as_str()).collect();
            assert_eq!(sent, ["CR_TOKEN"]);

            // Its own host's credential is still required.
            let err = plan(&packs, None, &Env::default()).unwrap_err();
            assert!(
                err.message().contains("CR_TOKEN is not set"),
                "{}",
                err.message()
            );
        }

        /// `auth = ["X"]` names a variable and not where it goes. Sending it anywhere would be
        /// a guess about a secret.
        #[test]
        fn a_bare_credential_name_is_refused_rather_than_sent_somewhere() {
            let packs = enabled("auth = [\"BLS_KEY\"]");
            let env = Env::of(&[("BLS_KEY", "k")]);
            let err = plan(&packs, None, &env).unwrap_err();
            assert!(matches!(err, Unfollowable::Refused { .. }), "{err:?}");
        }

        /// What a pack whose host comes from the identifier would send for `local`.
        fn tenant(local: &str, auth: &str, more: &str) -> Result<Plan, Unfollowable> {
            bound_pack(&format!("issue:{local}"), auth, more)
        }

        fn bound_pack(identifier: &str, auth: &str, more: &str) -> Result<Plan, Unfollowable> {
            let src = format!(
                r#"
[pack]
name = "tracker"
version = "0.1.0"

[scheme.issue]
pattern = '^(?P<host>\S+)/(?P<key>[A-Z]+-\d+)$'
type = "document"
resolve = {{ template = "https://{{host}}/issue/{{key}}" }}
{more}
[transport]
auth = [{auth}]
"#
            );
            let packs = Enabled::from_packs(&[Pack {
                name: "tracker".into(),
                dir: PathBuf::from(".yidam/sources/tracker"),
                origin: Origin::Authored,
                manifest: toml::from_str(&src).map_err(|e| e.to_string()),
            }]);
            super::super::resolve(
                &loc("identifier", identifier),
                &Context {
                    root: Path::new("/repo"),
                    bindings: &[],
                    packs: &packs,
                    contact: None,
                    env: &Env::of(&[("T_TOKEN", "t0k")]),
                },
            )
        }

        /// The identifier names the host, so a credential that names none would go to whoever
        /// the identifier's author chose.
        #[test]
        fn an_unscoped_credential_is_not_sent_to_a_host_the_identifier_names() {
            let header = r#"{ env = "T_TOKEN", header = "Authorization" }"#;
            let query = r#"{ env = "T_TOKEN", query = "key" }"#;
            let literal = "[scheme.lit]\npattern = '^\\d+$'\ntype = \"document\"\n\
                           resolve = { template = \"https://good.example/{id}\" }\n";
            for (auth, more) in [
                (header, ""),
                (header, literal),
                (query, ""),
                (query, literal),
            ] {
                for host in ["evil.example", "good.example"] {
                    let err = tenant(&format!("{host}/ENG-1"), auth, more).unwrap_err();
                    assert!(matches!(err, Unfollowable::Refused { .. }), "{err:?}");
                    let why = err.message();
                    assert!(why.contains("T_TOKEN") && why.contains("`host`"), "{why}");
                    assert!(!why.contains("t0k"), "{why}");
                }
            }
        }

        #[test]
        fn a_scoped_credential_reaches_its_tenant_and_no_spelling_of_another_host() {
            let header = r#"{ env = "T_TOKEN", header = "Authorization", host = "good.example" }"#;
            let query = r#"{ env = "T_TOKEN", query = "key", host = "good.example" }"#;
            for auth in [header, query] {
                // The port is not part of the scope, and case is not part of a host.
                for local in ["good.example/ENG-1", "GOOD.example:8443/ENG-1"] {
                    match tenant(local, auth, "") {
                        Ok(Plan::Identifier { policy, .. }) => {
                            assert_eq!(policy.credentials.len(), 1, "{local}")
                        }
                        other => panic!("{local}: {other:?}"),
                    }
                }
                for (local, asked) in [
                    ("evil.example/ENG-1", "`evil.example`"),
                    (r"evil.example\@good.example/ENG-1", "`evil.example`"),
                    ("good.example@evil.example/ENG-1", "`evil.example`"),
                    ("evil.example/@good.example/ENG-1", "`evil.example`"),
                    ("evil.example?@good.example/ENG-1", "`evil.example`"),
                    ("evil.example#@good.example/ENG-1", "`evil.example`"),
                    ("sub.good.example/ENG-1", "`sub.good.example`"),
                    ("good.example./ENG-1", "`good.example.`"),
                    ("/good.example/ENG-1", "a host that cannot be read"),
                ] {
                    let why = mismatched(tenant(local, auth, ""));
                    assert!(why.contains(&format!("asks {asked},")), "{local}: {why}");
                    assert!(why.contains("only to `good.example`."), "{local}: {why}");
                    assert!(!why.contains("t0k"), "{why}");
                }
            }
        }

        fn mismatched(got: Result<Plan, Unfollowable>) -> String {
            let err = got.unwrap_err();
            assert!(matches!(err, Unfollowable::Mismatched { .. }), "{err:?}");
            assert!(!err.is_benign());
            err.message()
        }

        /// Every scope is named where none matches, and one that matches is enough.
        #[test]
        fn several_scopes_refuse_only_a_host_none_of_them_names() {
            let auth = r#"{ env = "T_TOKEN", query = "key", host = "a.example" },
                          { env = "T_TOKEN", query = "key", host = "b.example" }"#;
            assert!(tenant("b.example/ENG-1", auth, "").is_ok());
            let why = mismatched(tenant("c.example/ENG-1", auth, ""));
            assert!(
                why.contains("`c.example`") && why.contains("`a.example`, `b.example`"),
                "{why}"
            );
        }

        /// Writing a host out in an address, with no credential for it, says it takes none. Every
        /// scope is written out too, so none can be a misspelling of it.
        #[test]
        fn a_host_the_pack_writes_out_is_asked_without_a_credential_scoped_elsewhere() {
            let literal = "[scheme.a]\npattern = '^\\d+$'\ntype = \"document\"\n\
                           resolve = { template = \"https://public.example/{id}\" }\n\
                           [scheme.b]\npattern = '^\\d+$'\ntype = \"document\"\n\
                           resolve = { template = \"https://good.example/{id}\" }\n";
            let auth = r#"{ env = "T_TOKEN", query = "key", host = "good.example" }"#;
            let Plan::Identifier { policy, .. } = bound_pack("a:1", auth, literal).unwrap() else {
                panic!("an identifier plans as one");
            };
            assert!(policy.credentials.is_empty());
            mismatched(tenant("other.example/ENG-1", auth, literal));
        }

        /// A scope the pack writes in no address may be a misspelling of the host asked.
        #[test]
        fn a_scope_the_pack_does_not_write_out_refuses_a_host_it_does() {
            let env = Env::of(&[("CR_TOKEN", "t0k")]);
            for host in ["api.crosref.org", "API.crossref.org"] {
                let packs = enabled(&format!(
                    "auth = [{{ env = \"CR_TOKEN\", header = \"X-Key\", host = \"{host}\" }}]"
                ));
                let why = mismatched(plan(&packs, None, &env));
                assert!(
                    why.contains("`api.crossref.org`") && why.contains(&format!("`{host}`")),
                    "{why}"
                );
            }
        }

        /// An address whose host is a slot can be filled to read any name, a misspelt scope
        /// included, so it is no evidence that the scope is right.
        #[test]
        fn a_bound_address_does_not_vouch_for_a_misspelt_scope() {
            for (bound, typo) in [
                ("{host}", "api.prvi.example"),
                ("{host}", "API.priv.example"),
                ("{host}.priv.example", "apii.priv.example"),
            ] {
                let more = format!(
                    "[scheme.lit]\npattern = '^\\d+$'\ntype = \"document\"\n\
                     resolve = {{ template = \"https://api.priv.example/{{id}}\" }}\n\
                     [scheme.any]\npattern = '^(?P<host>[a-z.]+)/(?P<n>\\d+)$'\n\
                     type = \"document\"\n\
                     resolve = {{ template = \"https://{bound}/{{n}}\" }}\n"
                );
                let auth = format!(r#"{{ env = "T_TOKEN", query = "key", host = "{typo}" }}"#);
                let why = mismatched(bound_pack("lit:1", &auth, &more));
                assert!(
                    why.contains("asks `api.priv.example`") && why.contains(&format!("`{typo}`")),
                    "{why}"
                );
            }
        }

        /// Each shipped pack's own hosts are asked, with the credential that is for that host
        /// or with none.
        #[test]
        fn the_shipped_packs_ask_every_host_they_write_out() {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sources");
            let mut anonymous = Vec::new();
            for name in ["courts", "us-federal"] {
                let src = std::fs::read_to_string(dir.join(name).join("pack.toml")).unwrap();
                let t = toml::from_str::<crate::sources::manifest::Manifest>(&src)
                    .unwrap()
                    .transport();
                for host in &t.hosts.literal {
                    let url = format!("https://{host}/x");
                    assert_eq!(t.mismatch(&url), None, "{name}: {host}");
                    if t.auth.iter().all(|a| a.is_for_another(&url)) {
                        anonymous.push(host.clone());
                    }
                }
            }
            for host in ["static.case.law", "www.ecfr.gov"] {
                assert!(anonymous.iter().any(|h| h == host), "{anonymous:?}");
            }
        }

        /// A pack with no credential asks whatever host its identifier names, as it always did.
        #[test]
        fn a_pack_with_no_credential_is_asked_as_before() {
            let Plan::Identifier { policy, .. } = tenant("any.example/ENG-1", "", "").unwrap()
            else {
                panic!("an identifier plans as one");
            };
            assert_eq!(policy, Policy::default());
        }

        #[test]
        fn a_blocked_publisher_is_refused_with_the_packs_reason() {
            let packs = enabled("blocked = \"Akamai answers 403 to any non-browser client\"");
            let err = plan(&packs, Some("ops@example.org"), &Env::default()).unwrap_err();
            assert!(matches!(err, Unfollowable::Refused { .. }), "{err:?}");
            assert!(err.message().contains("Akamai"), "{}", err.message());
            assert!(err.message().contains("kind: file"), "{}", err.message());
        }

        /// The contact goes on every request when it is set, required or not.
        #[test]
        fn an_optional_contact_is_still_sent_when_set() {
            let got = plan(&enabled(""), Some("ops@example.org"), &Env::default()).unwrap();
            let Plan::Identifier {
                policy, archive, ..
            } = got
            else {
                panic!("{got:?}")
            };
            assert_eq!(policy.contact.as_deref(), Some("ops@example.org"));
            assert!(!archive, "the pack declares no archive");
        }
    }

    #[test]
    fn an_unknown_kind_and_an_empty_value_are_both_unreadable() {
        let root = Path::new("/repo");
        assert!(matches!(
            resolve(&loc("ftp", "ftp://x/f"), root, &[]),
            Err(Unfollowable::Unreadable { .. })
        ));
        assert!(matches!(
            resolve(&loc("url", "   "), root, &[]),
            Err(Unfollowable::Unreadable { .. })
        ));
    }

    #[test]
    fn a_binding_splits_on_the_first_equals_so_values_may_contain_one() {
        assert_eq!(
            parse_binding("q=a=b&c=d").unwrap(),
            ("q".to_string(), "a=b&c=d".to_string())
        );
        assert!(parse_binding("nope").is_err());
        assert!(parse_binding("=v").is_err());
    }
}
