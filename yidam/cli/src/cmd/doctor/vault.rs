use super::*;

/// Are the vaults configured, and is everything they need in place — **without asking them**.
///
/// `doctor` is documented read-only and offline, and this does not change that. Whether a
/// store is *reachable* is `yidam vault status --remote`'s question, and answering it here
/// would put a network call in the one command a person runs when the network is what they
/// suspect.
///
/// So what is checked is everything that can be settled locally: that the declared vaults
/// resolve, that each says who can read it, that each has its credentials in the environment,
/// that no artifact the corpus names has been left without a route, and that the artifacts are
/// cached. Each of those fails in a way that produces an unhelpful error much later — a `403`
/// names no variable, and a missing artifact surfaces as a broken citation.
///
/// # The one warning that is not about a failure
///
/// Two vaults resolving to the same credentials is **legal** — a corpus may genuinely use one
/// account and two buckets, and this repository is not in a position to say otherwise. It is
/// also exactly what a half-finished isolation setup looks like: somebody declared `sources`,
/// exported nothing for it, and it is quietly running on the account meant for public output.
/// The two are indistinguishable from here, so this reports the shape and lets the reader
/// decide, which is the only honest thing available.
pub(super) fn check_vault(root: &Path, config: &crate::config::Config) -> Answer {
    let config = config.lenient();
    let vaults =
        match crate::vault::resolve(&config.vault, root) {
            Err(e) => return Answer::fail(
                first_line(&e.to_string()),
                Some(
                    "Fix `[vault.…]` in `.yidam/config.toml`; `yidam vault list` shows the shape.",
                ),
            ),
            Ok(v) => v,
        };

    let named = crate::vault::named_artifacts(root);
    if vaults.is_empty() {
        // No vault is the common case and is not a defect — unless the corpus has already
        // started recording artifacts, which means it is relying on somewhere to keep them.
        return if named.is_empty() {
            Answer::ok("none declared")
        } else {
            Answer::warn(
                format!("{} artifact(s) recorded and no vault declared", named.len()),
                Some(
                    "Declare `[vault.default]` in `.yidam/config.toml`, or the bytes live \
                      only in whichever caches happen to hold them.",
                ),
            )
        };
    }

    // A record the config cannot place. Reported here rather than by `lint`, because the
    // defect is in `.yidam/config.toml` and lint's subject is the corpus — blaming a catalog
    // entry for a store nobody declared would point at the wrong file.
    let stranded: Vec<&crate::vault::Named> = named
        .iter()
        .filter(|a| {
            matches!(
                vaults.route(&a.kind, a.vault.as_deref()),
                crate::vault::Route::Unroutable(_)
            )
        })
        .collect();
    if let Some(first) = stranded.first() {
        let why = match vaults.route(&first.kind, first.vault.as_deref()) {
            crate::vault::Route::Unroutable(w) => first_line(&w),
            _ => unreachable!("filtered to unroutable"),
        };
        return Answer::warn(
            format!("{} artifact(s) have no route — {why}", stranded.len()),
            Some(
                "Add the kind to a vault's `holds` in `.yidam/config.toml`, or route the \
                  record itself with `vault:`.",
            ),
        );
    }

    // Credentials, for the stores that need them. A `file://` vault needs none, and demanding
    // them would report a healthy setup as broken.
    let mut principals: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    // Where each vault's credentials came from (#1234). With static keys, a role and an ambient
    // fallback all possible, "has credentials" no longer says which ones a vault will sign with.
    let mut origins: Vec<String> = Vec::new();
    let env = crate::env::Env::process();
    for (name, cfg) in vaults.iter() {
        if !cfg.url.trim().starts_with("s3://") {
            continue;
        }
        match crate::vault::credentials_available(name, &env) {
            Err(e) => {
                return Answer::warn(
                    first_line(&e.to_string()),
                    Some(
                        "Credentials come from the environment only — `.yidam/config.toml` is \
                          committed and must never carry one.",
                    ),
                );
            }
            Ok(origin) if !origin.is_empty() => origins.push(format!("`{name}` {origin}")),
            Ok(_) => {}
        }
        if let Some(id) = crate::vault::credential_principal(name, &env) {
            principals.entry(id).or_default().push(name);
        }
    }
    // The access key id is compared and never printed: it identifies the account, and naming
    // it in a report that gets pasted into an issue helps nobody.
    if let Some((_, shared)) = principals.iter().find(|(_, v)| v.len() > 1) {
        return Answer::warn(
            format!(
                "{} resolve to the same credentials",
                shared
                    .iter()
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ),
            Some(
                "Legal — one account can own two buckets. It is also what an unfinished \
                  isolation setup looks like; export YIDAM_VAULT_<NAME>_ACCESS_KEY_ID, or \
                  YIDAM_VAULT_<NAME>_ROLE_ARN, per vault if they were meant to differ.",
            ),
        );
    }

    let cache = match crate::vault::Cache::resolve(&env) {
        Ok(c) => c,
        Err(e) => {
            return Answer::warn(
                first_line(&e.to_string()),
                Some("Set YIDAM_CACHE_DIR to say where artifacts should live."),
            )
        }
    };
    let configured = format!(
        "{} vault{} configured{}",
        vaults.len(),
        if vaults.len() == 1 { "" } else { "s" },
        match origins.is_empty() {
            true => String::new(),
            false => format!(" ({})", origins.join(", ")),
        }
    );
    let uncached = named.iter().filter(|a| !cache.contains(&a.hash)).count();
    if uncached > 0 {
        return Answer::warn(
            format!(
                "{configured}; {uncached} of {} recorded artifact(s) not cached",
                named.len()
            ),
            Some(
                "`yidam vault pull` fetches them. Reachability is `yidam vault status \
                  --remote`; this check makes no network call.",
            ),
        );
    }
    Answer::ok(format!("{configured}; {} artifact(s) cached", named.len()))
}

/// The first line of an error, for a one-line verdict.
pub(super) fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or_default().trim().to_string()
}

/// Which key exchange does each `s3://` vault's connection negotiate? A fact and not a verdict
/// (#2215, RFC-0081 §7).
///
/// The only `doctor` question that opens a connection, so it is asked under `--remote` and
/// reported `skipped` without it: the "no network" rule in this module's header stands for the
/// default run. It answers `ok` whatever it finds. A store without the hybrid group is a fact
/// about the store's operator, not a defect here and not one the reader can fix from this
/// repository, so it is not a `warn` (which `--strict` would turn into a failure), and a store
/// that cannot be reached is `vault status --remote`'s question, so it is not one either.
pub(super) fn check_vault_kx(root: &Path, config: &crate::config::Config, remote: bool) -> Answer {
    if !remote {
        return Answer::skipped("opens a connection to each vault; pass `--remote` to ask");
    }
    #[cfg(feature = "vault-s3")]
    {
        kx_report(root, config, &|host, port| {
            crate::outbound::negotiated_group(host, port, std::time::Duration::from_secs(10))
        })
    }
    #[cfg(not(feature = "vault-s3"))]
    {
        let _ = (root, config);
        Answer::skipped("this build has no S3 transport (feature `vault-s3`)")
    }
}

/// The report, over `probe` so a test can stand in for the network.
#[cfg(any(feature = "vault-s3", test))]
fn kx_report(
    root: &Path,
    config: &crate::config::Config,
    probe: &dyn Fn(&str, u16) -> anyhow::Result<crate::outbound::Negotiated>,
) -> Answer {
    let config = config.lenient();
    // A vault that does not resolve is `vault`'s finding, and is not repeated here.
    let Ok(vaults) = crate::vault::resolve(&config.vault, root) else {
        return Answer::ok("no vault resolves; see `vault`");
    };
    let mut lines = Vec::new();
    for (name, cfg) in vaults.iter() {
        let Some(rest) = cfg.url.trim().strip_prefix("s3://") else {
            continue;
        };
        let bucket = rest.split('/').next().unwrap_or_default();
        lines.push(format!("`{name}` {}", describe_kx(cfg, bucket, probe)));
    }
    match lines.is_empty() {
        true => Answer::ok("no s3:// vault declared"),
        false => Answer::ok(lines.join("; ")),
    }
}

#[cfg(any(feature = "vault-s3", test))]
fn describe_kx(
    cfg: &crate::vault::VaultConfig,
    bucket: &str,
    probe: &dyn Fn(&str, u16) -> anyhow::Result<crate::outbound::Negotiated>,
) -> String {
    let place = cfg.s3_place();
    let (scheme, authority) = match place.authority(bucket) {
        Ok(a) => a,
        Err(e) => return format!("endpoint unreadable: {}", first_line(&e.to_string())),
    };
    if scheme == "http" {
        return format!("{authority}: plain http, so no key exchange to report");
    }
    let (host, port) = split_host_port(&authority);
    match probe(&host, port) {
        Err(e) => format!(
            "{authority}: no handshake ({}); `yidam vault status --remote` asks whether the store answers",
            first_line(&format!("{e:#}"))
        ),
        Ok(n) if n.hybrid => format!("{authority}: {} (hybrid)", n.group),
        Ok(n) if !n.tls13 => format!(
            "{authority}: {} (classical; TLS 1.2, which the hybrid group does not cover)",
            n.group
        ),
        Ok(n) => format!(
            "{authority}: {} (classical fallback; this store offers no hybrid group)",
            n.group
        ),
    }
}

/// `host`, `host:port` or `[v6]:port` as the endpoint's authority spells it; 443 when no port.
#[cfg(any(feature = "vault-s3", test))]
fn split_host_port(authority: &str) -> (String, u16) {
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some((host, tail)) = rest.split_once(']') {
            let port = tail.strip_prefix(':').and_then(|p| p.parse().ok());
            return (host.to_string(), port.unwrap_or(443));
        }
    }
    match authority
        .rsplit_once(':')
        .and_then(|(h, p)| Some((h, p.parse::<u16>().ok()?)))
    {
        Some((h, port)) => (h.to_string(), port),
        None => (authority.to_string(), 443),
    }
}

#[cfg(test)]
mod kx_tests {
    use super::*;
    use crate::outbound::Negotiated;

    fn config(toml: &str) -> (tempfile::TempDir, crate::config::Config) {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
        std::fs::write(tmp.path().join(".yidam/config.toml"), toml).unwrap();
        let config = crate::config::Config::at(tmp.path());
        (tmp, config)
    }

    fn n(group: &str, hybrid: bool, tls13: bool) -> anyhow::Result<Negotiated> {
        Ok(Negotiated {
            group: group.into(),
            hybrid,
            tls13,
        })
    }

    fn report(toml: &str, probe: &dyn Fn(&str, u16) -> anyhow::Result<Negotiated>) -> Answer {
        let (tmp, config) = config(toml);
        kx_report(tmp.path(), &config, probe)
    }

    const TWO: &str = "[vault.default]\nurl = \"s3://b/p\"\naudience = \"x\"\nholds = [\"catalog\"]\n\
        [vault.old]\nurl = \"s3://c\"\naudience = \"y\"\nholds = [\"index\"]\nendpoint = \"https://minio.local:9000\"\n";

    #[test]
    fn it_is_skipped_without_remote_so_doctor_stays_offline() {
        let a = {
            let (t, c) = config(TWO);
            check_vault_kx(t.path(), &c, false)
        };
        assert_eq!(a.verdict, Verdict::Skipped);
        assert!(a.detail.contains("--remote"));
    }

    #[test]
    fn a_vault_with_the_hybrid_and_one_without_are_each_named() {
        let a = report(TWO, &|host, port| match (host, port) {
            ("b.s3.us-east-1.amazonaws.com", 443) => n("X25519MLKEM768", true, true),
            ("minio.local", 9000) => n("X25519", false, true),
            other => panic!("{other:?}"),
        });
        assert_eq!(a.verdict, Verdict::Ok);
        assert!(a.remedy.is_none());
        assert!(a
            .detail
            .contains("`default` b.s3.us-east-1.amazonaws.com: X25519MLKEM768 (hybrid)"));
        assert!(a.detail.contains(
            "`old` minio.local:9000: X25519 (classical fallback; this store offers no hybrid group)"
        ));
    }

    #[test]
    fn a_tls_1_2_server_is_a_clear_row() {
        let a = report(TWO, &|_, _| n("X25519", false, false));
        assert!(a
            .detail
            .contains("TLS 1.2, which the hybrid group does not cover"));
    }

    #[test]
    fn a_plain_http_endpoint_has_no_group_and_is_not_probed() {
        let t =
            "[vault.d]\nurl = \"s3://b\"\naudience = \"x\"\nendpoint = \"http://localhost:9000\"\n";
        let a = report(t, &|_, _| panic!("probed a plain http endpoint"));
        assert_eq!(a.verdict, Verdict::Ok);
        assert!(a
            .detail
            .contains("localhost:9000: plain http, so no key exchange to report"));
    }

    #[test]
    fn an_unreachable_store_is_a_row_and_not_a_failure() {
        let a = report(TWO, &|_, _| Err(anyhow::anyhow!("connection refused")));
        assert_eq!(a.verdict, Verdict::Ok);
        assert!(a.detail.contains("no handshake (connection refused)"));
    }

    #[test]
    fn authorities_split_into_host_and_port() {
        assert_eq!(split_host_port("a.b"), ("a.b".into(), 443));
        assert_eq!(split_host_port("a.b:9000"), ("a.b".into(), 9000));
        assert_eq!(split_host_port("[::1]:9000"), ("::1".into(), 9000));
        assert_eq!(split_host_port("[::1]"), ("::1".into(), 443));
    }
}
