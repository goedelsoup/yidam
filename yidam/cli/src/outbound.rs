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
//!   `SSL_CERT_FILE` and `SSL_CERT_DIR` before the platform store. See [`roots`]. Read once a
//!   run, where reqwest read it for each client (#2716). See [`Native`].
//! - **ALPN:** `h2` then `http/1.1`. A preconfigured config is used as given, so this module
//!   sets what reqwest would have set; without it every connection would speak HTTP/1.1.
//!
//! # What it adds
//!
//! One key exchange, offered first: `X25519MLKEM768` (#2213, RFC-0081 §4), built in [`hybrid`]
//! from `ring`'s X25519 and RustCrypto's ML-KEM-768. Every cipher suite, signature algorithm
//! and classical group is still `ring`'s, in `ring`'s order, after it. A server with the hybrid
//! negotiates it; a server without it picks the X25519 share sent beside it, which reuses the
//! hybrid's own X25519 key pair, and the connection completes as it did before. Nothing fails
//! for want of the hybrid: `api.github.com` turns it down and the GitHub App path still works.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{bail, Result};
use reqwest::redirect::Policy;
use rustls::crypto::CryptoProvider;
use rustls::RootCertStore;

mod hybrid;

/// What a call site decides about its client.
///
/// There is no `Default`, so a site states every field. reqwest's own default is no timeout at
/// all, and four sites had it by leaving the fields out (#2696): a peer that accepted the
/// connection and never answered held the caller for ever.
pub struct Options {
    /// The `User-Agent` header. `None` sends none, which is reqwest's default.
    pub user_agent: Option<&'static str>,
    /// A bound on opening the connection: the name lookup, TCP and the TLS handshake.
    pub connect_timeout: Duration,
    /// A bound on the request after that.
    pub limit: Limit,
    /// `None` is reqwest's default, which follows up to ten redirects to any address. A client
    /// that signs or authenticates its requests states one, and so does `serve`'s key set:
    /// `Policy::none()`, or [`same_origin`]. [`unfollowed`] is what such a site reports.
    pub redirect: Option<Policy>,
}

/// How long a request may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// The whole request, connect to last byte. For an answer whose size is known to be small.
    Total(Duration),
    /// How long the peer may go silent, before its answer or during it. For a download whose
    /// size is not known.
    ///
    /// Not for a large upload. reqwest starts this clock when the request starts and only an
    /// answer resets it, so it is a bound on the whole of the sending.
    Idle(Duration),
}

/// An HTTP client for a connection that leaves this process.
///
/// The first call reads the native root store and the rest of the run uses what it found, so a
/// certificate an operator adds is seen by the next run and not by a `serve` already running.
pub fn client(options: Options) -> Result<reqwest::Client> {
    build(options, native_roots()?)
}

/// The native root store, as this run first found it.
fn native_roots() -> Result<Arc<RootCertStore>> {
    static NATIVE: Native = Native(Mutex::new(None));
    NATIVE.get(rustls_native_certs::load_native_certs)
}

/// The root store once it has been read (#2716). Reading it opens the operating system's
/// keychain or parses its whole bundle, and a command may build several clients.
///
/// A store that was refused, or that yielded nothing, is not kept: under `serve` that would make
/// one bad read last until a restart. The lock is held while reading, so two first calls read
/// once.
struct Native(Mutex<Option<Arc<RootCertStore>>>);

impl Native {
    fn get(
        &self,
        load: impl FnOnce() -> rustls_native_certs::CertificateResult,
    ) -> Result<Arc<RootCertStore>> {
        let mut held = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(read) = held.as_ref() {
            return Ok(Arc::clone(read));
        }
        let read = Arc::new(roots(load())?);
        if !read.is_empty() {
            *held = Some(Arc::clone(&read));
        }
        Ok(read)
    }
}

fn build(options: Options, roots: impl Into<Arc<RootCertStore>>) -> Result<reqwest::Client> {
    let mut b = reqwest::Client::builder().use_preconfigured_tls(tls(roots)?);
    // reqwest's default adds the address before a redirect to the request after it.
    b = b.referer(false);
    b = b.connect_timeout(options.connect_timeout);
    b = match options.limit {
        Limit::Total(total) => b.timeout(total),
        Limit::Idle(idle) => b.read_timeout(idle),
    };
    if let Some(agent) = options.user_agent {
        b = b.user_agent(agent);
    }
    if let Some(redirect) = options.redirect {
        b = b.redirect(redirect);
    }
    Ok(b.build()?)
}

/// Follow a redirect only where its scheme, host and port are those of the address asked. Any
/// other is not followed, and the 3xx is the answer. [`unfollowed`] says where it pointed.
///
/// A default port equals the same port written out, and a host's case is not compared.
pub fn same_origin() -> Policy {
    Policy::custom(|attempt| {
        let asked = attempt.previous().first();
        let stays = asked.is_some_and(|asked| one_origin(asked, attempt.url()));
        if attempt.previous().len() > 10 {
            attempt.error("too many redirects")
        } else if stays {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}

fn one_origin(asked: &reqwest::Url, to: &reqwest::Url) -> bool {
    asked.origin() == to.origin()
}

/// Whether `url` holds a user name or a password, which reqwest sends as `Authorization`. The
/// request then follows redirects as one with any other credential does: [`same_origin`].
pub fn has_userinfo(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| !u.username().is_empty() || u.password().is_some())
}

/// What to say of an answer that is a redirect the client did not follow, or `None` for any
/// other answer.
///
/// Names the scheme, host and port it points at and no more of the address. An answer with no
/// `Location` points nowhere and is the caller's to describe, as any failing status is.
pub fn unfollowed(resp: &reqwest::Response) -> Option<String> {
    let status = resp.status();
    if !status.is_redirection() {
        return None;
    }
    let to = resp
        .headers()
        .get(reqwest::header::LOCATION)?
        .to_str()
        .ok()
        .and_then(|l| resp.url().join(l).ok())
        .filter(|u| u.origin().is_tuple())
        .map_or_else(
            || "an address that cannot be read".to_string(),
            |u| u.origin().ascii_serialization(),
        );
    Some(format!(
        "HTTP {status}, a redirect to {to}, which is not followed"
    ))
}

/// The crypto provider every outbound connection uses.
///
/// `ring`'s default with the key exchange groups of RFC-0081 §4: `X25519MLKEM768`, then `ring`'s
/// X25519, P-256 and P-384, the ones offered before #2213. The first `ClientHello` carries two
/// key shares, the hybrid's and its X25519 half, about 1.2 kB more than before.
///
/// The order is written out and not `ring`'s own. rustls 0.23.48 moved P-384 to the front of
/// that one, and 0.23.49 sends a share for the first classical group. X25519 is the only group
/// whose share the hybrid already carries, so with it first the second share costs nothing.
fn provider() -> Arc<CryptoProvider> {
    #[expect(
        deprecated,
        reason = "deprecated for having no post-quantum group, which the groups below add"
    )]
    let mut provider = rustls::crypto::ring::default_provider();
    provider.kx_groups = vec![
        hybrid::X25519MLKEM768,
        rustls::crypto::ring::kx_group::X25519,
        rustls::crypto::ring::kx_group::SECP256R1,
        rustls::crypto::ring::kx_group::SECP384R1,
    ];
    Arc::new(provider)
}

fn tls(roots: impl Into<Arc<RootCertStore>>) -> Result<rustls::ClientConfig> {
    let mut config = rustls::ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(rustls::ALL_VERSIONS)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(config)
}

/// What one handshake settled on (#2215, RFC-0081 §7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Negotiated {
    /// The key exchange group's name as rustls spells it: `X25519MLKEM768`, `X25519`, `secp256r1`.
    pub group: String,
    /// Whether it is the hybrid, `X25519MLKEM768` (0x11ec).
    pub hybrid: bool,
    /// Whether the connection is TLS 1.3. The hybrid is defined for 1.3 alone, so a 1.2 server
    /// reports a classical group however it is configured.
    pub tls13: bool,
}

/// Open a connection to `host:port` and complete a TLS handshake with the config every client
/// here uses, then report the key exchange it settled on. Nothing is sent after the handshake.
///
/// reqwest does not expose the rustls connection, so a request cannot say. The roots are the
/// native store, as [`client`] has them: a server whose certificate does not verify has no
/// answer to give and the error says why.
pub fn negotiated_group(host: &str, port: u16, timeout: Duration) -> Result<Negotiated> {
    let config = Arc::new(tls(native_roots()?)?);
    probe(config, host, port, timeout)
}

fn probe(
    config: Arc<rustls::ClientConfig>,
    host: &str,
    port: u16,
    timeout: Duration,
) -> Result<Negotiated> {
    let addr = (host, port)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| anyhow::anyhow!("{host} resolves to no address"))?;
    let mut sock = TcpStream::connect_timeout(&addr, timeout)?;
    sock.set_read_timeout(Some(timeout))?;
    sock.set_write_timeout(Some(timeout))?;
    handshake_over(config, host, &mut sock)
}

fn handshake_over(
    config: Arc<rustls::ClientConfig>,
    host: &str,
    io: &mut (impl Read + Write),
) -> Result<Negotiated> {
    let name = rustls::pki_types::ServerName::try_from(host.to_string())?;
    let mut conn = rustls::ClientConnection::new(config, name)?;
    while conn.is_handshaking() {
        conn.complete_io(io)?;
    }
    let group = conn
        .negotiated_key_exchange_group()
        .map(|g| g.name())
        .ok_or_else(|| anyhow::anyhow!("the handshake settled on no key exchange group"))?;
    Ok(Negotiated {
        group: format!("{group:?}"),
        hybrid: group == rustls::NamedGroup::X25519MLKEM768,
        tls13: conn.protocol_version() == Some(rustls::ProtocolVersion::TLSv1_3),
    })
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

/// Local listeners for the tests of each client's redirect rule.
#[cfg(test)]
pub(crate) mod listening {
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex};

    /// A listener on a port of its own, and every request it was sent, head and body.
    pub(crate) struct Listening {
        pub(crate) origin: String,
        seen: Arc<Mutex<Vec<String>>>,
    }

    impl Listening {
        pub(crate) fn seen(&self) -> Vec<String> {
            self.seen.lock().unwrap().clone()
        }
    }

    /// Answer every request with what `answer` makes of it, until the test process ends. A
    /// request is recorded before it is answered, so a client that has its answer is in `seen`.
    pub(crate) fn listen(answer: impl Fn(&str) -> String + Send + 'static) -> Listening {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let mut sock = sock.unwrap();
                let request = read_request(&mut sock);
                record.lock().unwrap().push(request.clone());
                let _ = sock.write_all(answer(&request).as_bytes());
            }
        });
        Listening { origin, seen }
    }

    /// One request, head and body, as far as its `Content-Length` says.
    pub(crate) fn read_request(from: &mut impl Read) -> String {
        let mut got = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let text = String::from_utf8_lossy(&got).to_string();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let declared = head.lines().find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                });
                if body.len() >= declared.unwrap_or(0) {
                    return text;
                }
            }
            match from.read(&mut buf) {
                Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                _ => return text,
            }
        }
    }

    pub(crate) fn ok(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    pub(crate) fn redirect(status: u16, location: &str) -> String {
        format!(
            "HTTP/1.1 {status} Moved\r\nlocation: {location}\r\ncontent-length: 0\r\n\
             connection: close\r\n\r\n"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::listening::{listen, ok, read_request, redirect};
    use super::*;
    use rustls::pki_types::CertificateDer;

    fn private_ca() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/private-ca/ca.pem")
    }

    #[test]
    fn a_client_builds_with_the_preconfigured_tls() {
        // A `ClientConfig` from a rustls other than reqwest's is not recognised by
        // `use_preconfigured_tls`, and the build fails with "unknown TLS backend".
        build(
            within(Limit::Total(Duration::from_secs(1))),
            RootCertStore::empty(),
        )
        .unwrap();
    }

    fn within(limit: Limit) -> Options {
        Options {
            user_agent: None,
            connect_timeout: Duration::from_secs(5),
            limit,
            redirect: None,
        }
    }

    /// Both limits end a request to a peer that accepts and says nothing (#2696). The wait
    /// around the request is the test's own bound, so a limit that is not applied fails here
    /// and does not hang.
    #[test]
    fn either_limit_ends_a_request_nobody_answers() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", silent.local_addr().unwrap());
        let short = Duration::from_millis(200);
        for limit in [Limit::Total(short), Limit::Idle(short)] {
            let client = build(within(limit), RootCertStore::empty()).unwrap();
            let sent = crate::runtime::block_on(async {
                tokio::time::timeout(Duration::from_secs(10), client.get(&url).send()).await
            });
            let err = sent
                .unwrap_or_else(|_| panic!("{limit:?} did not end the request"))
                .unwrap_err();
            assert!(err.is_timeout(), "{limit:?}: {err:?}");
        }
    }

    fn get(url: &str, roots: RootCertStore) -> reqwest::Response {
        let options = Options {
            redirect: Some(same_origin()),
            ..within(Limit::Total(Duration::from_secs(10)))
        };
        let client = build(options, roots).unwrap();
        crate::runtime::block_on(async { client.get(url).bearer_auth("SENTINEL").send().await })
            .unwrap()
    }

    #[test]
    fn a_redirect_on_the_origin_asked_is_followed() {
        for absolute in [false, true] {
            let server = listen(move |request| {
                let host = request
                    .lines()
                    .find_map(|l| l.strip_prefix("host: "))
                    .unwrap();
                match (request.starts_with("GET /moved "), absolute) {
                    (true, _) => ok("here"),
                    (false, true) => redirect(307, &format!("http://{host}/moved")),
                    (false, false) => redirect(307, "/moved"),
                }
            });
            let resp = get(&format!("{}/x", server.origin), RootCertStore::empty());
            assert_eq!(resp.status(), 200, "absolute: {absolute}");
            assert_eq!(unfollowed(&resp), None);
            assert_eq!(server.seen().len(), 2);
        }
    }

    #[test]
    fn a_redirect_to_another_port_is_the_answer_and_names_only_the_origin() {
        let other = listen(|_| ok(""));
        let to = other.origin.replace("http://", "http://user:pass@");
        let server = listen(move |_| redirect(302, &format!("{to}/path?key=value")));
        let resp = get(&server.origin, RootCertStore::empty());
        assert_eq!(resp.status(), 302);
        assert_eq!(
            unfollowed(&resp).unwrap(),
            format!(
                "HTTP 302 Found, a redirect to {}, which is not followed",
                other.origin
            )
        );
        assert_eq!(other.seen(), Vec::<String>::new());
    }

    #[test]
    fn a_redirect_that_names_no_host_is_not_quoted() {
        let server = listen(|_| redirect(302, "data:text/plain,value"));
        let resp = get(&server.origin, RootCertStore::empty());
        let said = unfollowed(&resp).unwrap();
        assert!(said.contains("an address that cannot be read"), "{said}");
        assert!(!said.contains("value"), "{said}");
    }

    #[test]
    fn an_origin_is_one_only_where_scheme_host_and_port_agree() {
        for (asked, to, stays) in [
            ("https://a.example/x", "https://a.example/y?z=1", true),
            ("https://a.example/x", "https://a.example:443/x", true),
            ("https://a.example:443/x", "https://a.example/x", true),
            ("http://a.example/x", "http://a.example:80/x", true),
            ("https://a.example/x", "https://A.Example/x", true),
            ("https://a.example:8443/x", "https://a.example:8443/y", true),
            ("https://a.example/x", "http://a.example/x", false),
            ("https://a.example/x", "http://a.example:443/x", false),
            ("https://a.example:8443/x", "http://a.example:8443/x", false),
            ("http://a.example/x", "https://a.example/x", false),
            ("https://a.example/x", "https://a.example:8443/x", false),
            ("https://a.example/x", "https://b.example/x", false),
            ("https://a.example/x", "https://sub.a.example/x", false),
        ] {
            let url = |u: &str| reqwest::Url::parse(u).unwrap();
            assert_eq!(one_origin(&url(asked), &url(to)), stays, "{asked} -> {to}");
        }
    }

    #[test]
    fn a_user_name_or_a_password_is_userinfo_and_an_at_sign_elsewhere_is_not() {
        for (url, has) in [
            ("https://user:pass@a.example/x", true),
            ("https://user@a.example/x", true),
            ("https://:pass@a.example/x", true),
            ("https://a.example/x", false),
            ("https://a.example/x@y?to=u:p@b.example", false),
            ("https://a.example/web/https://u:p@b.example/", false),
            ("not an address", false),
        ] {
            assert_eq!(has_userinfo(url), has, "{url}");
        }
    }

    /// Under each redirect rule a site may state, and with a query in the address asked.
    #[test]
    fn a_followed_redirect_sends_no_referer() {
        for rule in [None, Some(same_origin()), Some(Policy::default())] {
            let server = listen(|request| match request.starts_with("GET /moved ") {
                true => ok("here"),
                false => redirect(302, "/moved"),
            });
            let options = Options {
                redirect: rule,
                ..within(Limit::Total(Duration::from_secs(10)))
            };
            let client = build(options, RootCertStore::empty()).unwrap();
            let url = format!("{}/x?key=value", server.origin);
            let resp = crate::runtime::block_on(async { client.get(&url).send().await }).unwrap();
            assert_eq!(resp.status(), 200);
            let seen = server.seen();
            assert_eq!(seen.len(), 2);
            assert!(
                !seen[1].to_ascii_lowercase().contains("referer"),
                "{seen:?}"
            );
        }
    }

    /// One port that answers both schemes: over TLS with a redirect to itself under `http`, and
    /// in plain text with a 200. Only the scheme differs, and that is enough.
    #[test]
    fn a_redirect_from_https_to_http_on_one_port_is_not_followed() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let plain = Arc::new(std::sync::Mutex::new(Vec::new()));
        let record = Arc::clone(&plain);
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let mut sock = sock.unwrap();
                let mut first = [0u8; 1];
                sock.peek(&mut first).unwrap();
                // 0x16 opens a TLS handshake record.
                if first[0] == 0x16 {
                    let tls = server(classical_groups(), rustls::ALL_VERSIONS);
                    let mut tls = rustls::StreamOwned::new(tls, sock);
                    read_request(&mut tls);
                    let _ = tls.write_all(redirect(307, &format!("http://{at}/")).as_bytes());
                    tls.conn.send_close_notify();
                    let _ = tls.flush();
                } else {
                    record.lock().unwrap().push(read_request(&mut sock));
                    let _ = sock.write_all(ok("").as_bytes());
                }
            }
        });
        let loaded = rustls_native_certs::load_certs_from_paths(Some(&private_ca()), None);
        let resp = get(&format!("https://{at}/"), roots(loaded).unwrap());
        assert_eq!(*plain.lock().unwrap(), Vec::<String>::new());
        assert_eq!(resp.status(), 307);
        let said = unfollowed(&resp).unwrap();
        assert!(
            said.contains(&format!("a redirect to http://{at},")),
            "{said}"
        );
    }

    #[test]
    fn a_ca_named_by_path_becomes_a_root() {
        let loaded = rustls_native_certs::load_certs_from_paths(Some(&private_ca()), None);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert_eq!(roots(loaded).unwrap().len(), 1);
    }

    #[test]
    fn the_hybrid_is_offered_first_then_x25519() {
        let names: Vec<_> = provider().kx_groups.iter().map(|g| g.name()).collect();
        assert_eq!(
            names,
            [
                rustls::NamedGroup::X25519MLKEM768,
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

    /// Every client of a run shares one reading of the store (#2716), and a reading that failed
    /// or found nothing is not the one shared.
    #[test]
    fn the_root_store_is_read_once_and_a_bad_reading_is_not_kept() {
        let native = Native(Mutex::new(None));
        let good = || rustls_native_certs::load_certs_from_paths(Some(&private_ca()), None);
        let mut unparseable = rustls_native_certs::CertificateResult::default();
        unparseable.certs.push(CertificateDer::from(vec![0u8; 4]));
        native.get(|| unparseable).unwrap_err();
        assert!(native.get(Default::default).unwrap().is_empty());
        let first = native.get(good).unwrap();
        assert_eq!(first.len(), 1);
        let again = native.get(|| panic!("the store was read again")).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
    }

    /// The reading [`client`] uses is shared, where this machine has a root store to read.
    #[test]
    fn the_native_roots_are_one_reading_for_the_whole_run() {
        let (first, again) = (native_roots().unwrap(), native_roots().unwrap());
        assert!(first.is_empty() || Arc::ptr_eq(&first, &again));
    }

    #[test]
    fn an_empty_store_is_not_an_error() {
        let loaded = rustls_native_certs::CertificateResult::default();
        assert!(roots(loaded).unwrap().is_empty());
    }

    /// A local rustls server, in memory, for the handshakes below: the committed loopback leaf
    /// from `tests/fixtures/private-ca`, and only the key exchanges named.
    fn server(
        groups: Vec<&'static dyn rustls::crypto::SupportedKxGroup>,
        versions: &[&'static rustls::SupportedProtocolVersion],
    ) -> rustls::ServerConnection {
        use rustls::pki_types::pem::PemObject;
        use rustls::pki_types::PrivateKeyDer;
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/private-ca");
        let chain = vec![CertificateDer::from_pem_file(dir.join("leaf.pem")).unwrap()];
        let key = PrivateKeyDer::from_pem_file(dir.join("leaf.key")).unwrap();
        #[expect(deprecated, reason = "the server's groups are the test's own")]
        let mut provider = rustls::crypto::ring::default_provider();
        provider.kx_groups = groups;
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(versions)
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .unwrap();
        rustls::ServerConnection::new(Arc::new(config)).unwrap()
    }

    /// What a handshake between this module's config and `server` settled on.
    #[derive(Debug, PartialEq)]
    struct Handshake {
        group: rustls::NamedGroup,
        version: rustls::ProtocolVersion,
        /// How many flights the client sent: 2 is `ClientHello` then `Finished`; 3 means the
        /// server asked for another key share with a `HelloRetryRequest`.
        client_flights: usize,
    }

    fn handshake(mut server: rustls::ServerConnection) -> Handshake {
        let loaded = rustls_native_certs::load_certs_from_paths(Some(&private_ca()), None);
        let config = Arc::new(tls(roots(loaded).unwrap()).unwrap());
        let name = rustls::pki_types::ServerName::try_from("127.0.0.1").unwrap();
        let mut client = rustls::ClientConnection::new(config, name).unwrap();

        fn deliver(
            from: &mut impl std::ops::DerefMut<Target = rustls::ConnectionCommon<impl Sized>>,
            to: &mut impl std::ops::DerefMut<Target = rustls::ConnectionCommon<impl Sized>>,
        ) -> bool {
            let mut bytes = Vec::new();
            while from.wants_write() {
                from.write_tls(&mut bytes).unwrap();
            }
            let mut rest = &bytes[..];
            while !rest.is_empty() {
                to.read_tls(&mut rest).unwrap();
                to.process_new_packets().unwrap();
            }
            !bytes.is_empty()
        }

        let mut client_flights = 0;
        for _ in 0..8 {
            if !client.is_handshaking() && !server.is_handshaking() {
                break;
            }
            if deliver(&mut client, &mut server) {
                client_flights += 1;
            }
            deliver(&mut server, &mut client);
        }
        assert!(
            !client.is_handshaking() && !server.is_handshaking(),
            "handshake did not finish"
        );
        Handshake {
            group: client.negotiated_key_exchange_group().unwrap().name(),
            version: client.protocol_version().unwrap(),
            client_flights,
        }
    }

    /// The groups of a classical server that takes X25519. `ring`'s P-384 is left out: a rustls
    /// server from 0.23.49 picks it over X25519 wherever the client offers both, and asks for
    /// its share with a `HelloRetryRequest`.
    fn classical_groups() -> Vec<&'static dyn rustls::crypto::SupportedKxGroup> {
        use rustls::crypto::ring::kx_group::{SECP256R1, X25519};
        vec![X25519, SECP256R1]
    }

    #[test]
    fn a_server_with_the_hybrid_negotiates_it() {
        let mut groups = vec![hybrid::X25519MLKEM768];
        groups.extend(classical_groups());
        assert_eq!(
            handshake(server(groups, rustls::ALL_VERSIONS)),
            Handshake {
                group: rustls::NamedGroup::X25519MLKEM768,
                version: rustls::ProtocolVersion::TLSv1_3,
                client_flights: 2,
            }
        );
    }

    /// The probe RFC-0081 §3 made, from the server's side: a server offering the hybrid alone.
    #[test]
    fn a_server_with_only_the_hybrid_negotiates_it() {
        let h = handshake(server(vec![hybrid::X25519MLKEM768], rustls::ALL_VERSIONS));
        assert_eq!(h.group, rustls::NamedGroup::X25519MLKEM768);
    }

    /// The fallback RFC-0081 §1 requires, and the reuse RFC-0081 §4 left to confirm: a server
    /// without the hybrid takes the X25519 share sent beside it, with no `HelloRetryRequest`.
    #[test]
    fn a_classical_server_completes_on_the_reused_x25519_share() {
        assert_eq!(
            handshake(server(classical_groups(), rustls::ALL_VERSIONS)),
            Handshake {
                group: rustls::NamedGroup::X25519,
                version: rustls::ProtocolVersion::TLSv1_3,
                client_flights: 2,
            }
        );
    }

    /// A server whose only group was not among the shares sent asks for it, and gets it.
    #[test]
    fn a_server_with_only_p256_completes_after_a_retry() {
        let groups = vec![rustls::crypto::ring::kx_group::SECP256R1];
        assert_eq!(
            handshake(server(groups, rustls::ALL_VERSIONS)),
            Handshake {
                group: rustls::NamedGroup::secp256r1,
                version: rustls::ProtocolVersion::TLSv1_3,
                client_flights: 3,
            }
        );
    }

    /// The hybrid is TLS 1.3's; a TLS 1.2 server, even one that has it, negotiates X25519.
    #[test]
    fn a_tls_1_2_server_completes_on_x25519() {
        let mut groups = vec![hybrid::X25519MLKEM768];
        groups.extend(classical_groups());
        let h = handshake(server(groups, &[&rustls::version::TLS12]));
        assert_eq!(h.group, rustls::NamedGroup::X25519);
        assert_eq!(h.version, rustls::ProtocolVersion::TLSv1_2);
    }

    /// `negotiated_group` over a real loopback socket against the local server: what `doctor`
    /// reports (#2215), without the network.
    fn probed(server: rustls::ServerConnection) -> Negotiated {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let thread = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut server = server;
            while server.is_handshaking() {
                if server.complete_io(&mut sock).is_err() {
                    break;
                }
            }
        });
        let loaded = rustls_native_certs::load_certs_from_paths(Some(&private_ca()), None);
        let config = Arc::new(tls(roots(loaded).unwrap()).unwrap());
        let got = probe(config, "127.0.0.1", port, Duration::from_secs(10)).unwrap();
        thread.join().unwrap();
        got
    }

    #[test]
    fn a_probe_names_the_hybrid_a_server_negotiated() {
        let mut groups = vec![hybrid::X25519MLKEM768];
        groups.extend(classical_groups());
        assert_eq!(
            probed(server(groups, rustls::ALL_VERSIONS)),
            Negotiated {
                group: "X25519MLKEM768".into(),
                hybrid: true,
                tls13: true
            }
        );
    }

    #[test]
    fn a_probe_names_the_classical_group_a_server_fell_back_to() {
        assert_eq!(
            probed(server(classical_groups(), rustls::ALL_VERSIONS)),
            Negotiated {
                group: "X25519".into(),
                hybrid: false,
                tls13: true
            }
        );
    }

    #[test]
    fn a_probe_of_a_tls_1_2_server_says_so() {
        let mut groups = vec![hybrid::X25519MLKEM768];
        groups.extend(classical_groups());
        let got = probed(server(groups, &[&rustls::version::TLS12]));
        assert_eq!((got.hybrid, got.tls13), (false, false));
        assert_eq!(got.group, "X25519");
    }

    /// The interoperability check: rustls agreeing with itself shows the glue is consistent,
    /// and only an independent implementation shows it is RFC 10024's. Needs the network, so
    /// it runs only when asked:
    ///
    /// ```sh
    /// cargo test --lib outbound::tests::live -- --ignored
    /// ```
    ///
    /// Probed with OpenSSL on 2026-12-04 (RFC-0081 §3): S3, STS and S3 Vectors take the hybrid;
    /// `api.github.com` turns it down, and must still complete.
    #[test]
    #[ignore = "reaches AWS and GitHub over the network"]
    fn live_endpoints_negotiate_the_hybrid_or_fall_back() {
        fn negotiate(host: &str) -> rustls::NamedGroup {
            let config = Arc::new(tls(native_roots().unwrap()).unwrap());
            let name = rustls::pki_types::ServerName::try_from(host.to_string()).unwrap();
            let mut conn = rustls::ClientConnection::new(config, name).unwrap();
            let mut sock = std::net::TcpStream::connect((host, 443)).unwrap();
            sock.set_read_timeout(Some(Duration::from_secs(20)))
                .unwrap();
            while conn.is_handshaking() {
                conn.complete_io(&mut sock)
                    .unwrap_or_else(|e| panic!("{host}: {e}"));
            }
            conn.negotiated_key_exchange_group().unwrap().name()
        }
        for host in [
            "s3.us-east-1.amazonaws.com",
            "sts.amazonaws.com",
            "s3vectors.us-east-1.api.aws",
        ] {
            assert_eq!(
                negotiate(host),
                rustls::NamedGroup::X25519MLKEM768,
                "{host}"
            );
        }
        assert_eq!(negotiate("api.github.com"), rustls::NamedGroup::X25519);
    }
}
