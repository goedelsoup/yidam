//! The one place an outbound HTTP client is built (#2212, RFC-0081 §2).
//!
//! # Why one
//!
//! Seven sites each called `reqwest::Client::builder()`: the vault's S3 transport and its web
//! identity exchange, the S3 Vectors transport, the catalog fetcher, `tonpa`'s downloads, the
//! `serve --oauth` key set and the GitHub App's token. Each got a TLS config reqwest assembled
//! for it, from a crypto provider rustls inferred from the features compiled in. So no line of
//! this crate said which key exchanges a connection offers, and there was nowhere to say it.
//! [`client`] is that place, and `tests/gates/outbound_client.rs` holds the builder to this file.
//!
//! What a site chooses is [`Options`]: its user agent, its timeouts and its redirect rule. What
//! every connection shares is built here: the crypto provider, the protocol versions, the root
//! store and ALPN. Anything a site checks about the URL itself, such as `serve`'s https-only
//! rule for a key set, stays at the site, which is the one that knows why.
//!
//! # What it reproduces
//!
//! The config is the one reqwest 0.12 built for `rustls-tls-native-roots` before this module,
//! constructed in the open. No connection offers anything it did not offer then:
//!
//! - **Provider:** `ring`'s, as rustls builds it, named rather than inferred. reqwest took
//!   rustls's process default and fell back to `ring`; nothing here installs a default and no
//!   other provider is in the graph, so it was always `ring`'s. Inference is also what would
//!   panic the day a second provider arrived through a dependency.
//! - **Versions:** TLS 1.3 and 1.2, `rustls::ALL_VERSIONS`, as reqwest passed with no minimum
//!   or maximum set.
//! - **Roots:** the operating system's store, through `rustls-native-certs`, which honours
//!   `SSL_CERT_FILE` and `SSL_CERT_DIR` before the platform store. See [`roots`].
//! - **ALPN:** `h2` then `http/1.1`. A preconfigured config is used as given, so this module
//!   sets what reqwest would have set; without it every connection would speak HTTP/1.1.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Result};
use rustls::crypto::CryptoProvider;
use rustls::RootCertStore;

/// What a call site decides about its client. Every field left `None` is reqwest's default.
#[derive(Default)]
pub struct Options {
    /// The `User-Agent` header. `None` sends none, which is reqwest's default.
    pub user_agent: Option<&'static str>,
    /// A bound on the whole request, connect to last byte.
    pub timeout: Option<Duration>,
    /// A bound on each read: how long the peer may go silent.
    pub read_timeout: Option<Duration>,
    /// `None` is reqwest's default, which follows up to ten redirects.
    pub redirect: Option<reqwest::redirect::Policy>,
}

/// An HTTP client for a connection that leaves this process.
///
/// Loads the native root store on every call, as reqwest did on every build: the store is read
/// where the client is made, so a certificate an operator adds is seen by the next client.
pub fn client(options: Options) -> Result<reqwest::Client> {
    build(options, roots(rustls_native_certs::load_native_certs())?)
}

fn build(options: Options, roots: RootCertStore) -> Result<reqwest::Client> {
    let mut b = reqwest::Client::builder().use_preconfigured_tls(tls(roots)?);
    if let Some(agent) = options.user_agent {
        b = b.user_agent(agent);
    }
    if let Some(timeout) = options.timeout {
        b = b.timeout(timeout);
    }
    if let Some(idle) = options.read_timeout {
        b = b.read_timeout(idle);
    }
    if let Some(redirect) = options.redirect {
        b = b.redirect(redirect);
    }
    Ok(b.build()?)
}

/// The crypto provider every outbound connection uses.
///
/// `ring`'s default, so the groups offered are X25519, P-256 and P-384, in that order: the ones
/// offered before #2212. RFC-0081 §4's hybrid group is prepended to `kx_groups` here, and only
/// here, when it lands (#2211).
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn tls(roots: RootCertStore) -> Result<rustls::ClientConfig> {
    let mut config = rustls::ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(rustls::ALL_VERSIONS)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(config)
}

/// The root store, from what `rustls-native-certs` found.
///
/// The rule is reqwest's, kept so the same stores pass and fail: a certificate rustls cannot
/// parse is skipped, because platform stores hold ancient and malformed roots; a store where
/// every certificate was unparseable is refused, with the loader's errors if it had any; and a
/// store that yielded nothing at all is not an error here; every connection then fails to verify
/// and says so.
fn roots(loaded: rustls_native_certs::CertificateResult) -> Result<RootCertStore> {
    let mut store = RootCertStore::empty();
    let (mut valid, mut invalid) = (0usize, 0usize);
    for cert in loaded.certs {
        match store.add(cert) {
            Ok(()) => valid += 1,
            Err(_) => invalid += 1,
        }
    }
    if valid == 0 && invalid > 0 {
        if loaded.errors.is_empty() {
            bail!("zero valid certificates found in native root store");
        }
        let errors: Vec<String> = loaded.errors.iter().map(ToString::to_string).collect();
        bail!("{}", errors.join("\n"));
    }
    Ok(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::CertificateDer;

    fn private_ca() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/private-ca/ca.pem")
    }

    #[test]
    fn a_client_builds_with_the_preconfigured_tls() {
        // A `ClientConfig` from a rustls other than reqwest's is not recognised by
        // `use_preconfigured_tls`, and the build fails with "unknown TLS backend".
        build(Options::default(), RootCertStore::empty()).unwrap();
    }

    #[test]
    fn a_ca_named_by_path_becomes_a_root() {
        let loaded = rustls_native_certs::load_certs_from_paths(Some(&private_ca()), None);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert_eq!(roots(loaded).unwrap().len(), 1);
    }

    #[test]
    fn the_offered_groups_are_rings_defaults() {
        let names: Vec<_> = provider().kx_groups.iter().map(|g| g.name()).collect();
        assert_eq!(
            names,
            [
                rustls::NamedGroup::X25519,
                rustls::NamedGroup::secp256r1,
                rustls::NamedGroup::secp384r1
            ]
        );
    }

    #[test]
    fn a_store_of_only_unparseable_certificates_is_refused() {
        let mut loaded = rustls_native_certs::CertificateResult::default();
        loaded.certs.push(CertificateDer::from(vec![0u8; 4]));
        let err = roots(loaded).unwrap_err().to_string();
        assert!(err.contains("zero valid certificates"), "{err}");
    }

    #[test]
    fn an_unparseable_certificate_beside_a_good_one_is_skipped() {
        let mut loaded = rustls_native_certs::load_certs_from_paths(Some(&private_ca()), None);
        loaded.certs.push(CertificateDer::from(vec![0u8; 4]));
        assert_eq!(roots(loaded).unwrap().len(), 1);
    }

    #[test]
    fn an_empty_store_is_not_an_error() {
        let loaded = rustls_native_certs::CertificateResult::default();
        assert!(roots(loaded).unwrap().is_empty());
    }
}
