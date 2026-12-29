//! One file builds an outbound HTTP client (#2212, RFC-0081 §2).
//!
//! Seven sites each called `reqwest::Client::builder()`, and each got a TLS config reqwest
//! assembled from a crypto provider rustls inferred from the features compiled in. No line said
//! which key exchanges a connection offers, so a preference for one had nowhere to live.
//! `src/outbound.rs` now builds the provider, the root store and the config, and every site asks
//! it for a client. An eighth site that builds its own would quietly offer whatever reqwest's
//! defaults offer, and nothing about the connection would say so; this holds the count at one.
//!
//! What it refuses is any way to get a configured reqwest client without passing through
//! `outbound.rs`: `Client::builder`, `ClientBuilder`, `reqwest::Client::new` and the one-shot
//! `reqwest::get`, in code anywhere under `src/`, tests included. A comment may name them.
//!
//! It also holds the reading of the operating system's root store to one line, because that line
//! is the one whose result a run keeps (#2716).
//!
//! The one builder also turns off reqwest's automatic `Referer`, which is on by default, and no
//! other line may set it.

use std::path::{Path, PathBuf};

use walkdir::WalkDir;

/// The ways to a reqwest client that do not go through `src/outbound.rs`.
const ROUTES: &[&str] = &[
    "Client::builder",
    "ClientBuilder",
    "reqwest::Client::new",
    "reqwest::get(",
    "reqwest::blocking",
];

const HOME: &str = "outbound.rs";

fn src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// `(file, line, text)` for each line of code under `src/` naming one of `names`. Lines that are
/// only a comment are skipped, and so is the tail of a line after `//`.
fn sightings(names: &[&str]) -> Vec<(String, usize, String)> {
    let root = src();
    let mut out = Vec::new();
    for entry in WalkDir::new(&root).sort_by_file_name() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("{} unreadable: {e}", path.display()));
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or("");
            if names.iter().any(|r| code.contains(r)) {
                out.push((rel(&root, path), i + 1, line.trim().to_string()));
            }
        }
    }
    out
}

fn rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn one_file_builds_an_outbound_client() {
    let seen = sightings(ROUTES);
    let elsewhere: Vec<_> = seen.iter().filter(|(f, _, _)| f != HOME).collect();
    assert!(
        elsewhere.is_empty(),
        "a reqwest client is built outside src/{HOME}, so its TLS provider and root store are \
         reqwest's defaults rather than the ones every other connection uses (#2212). Ask \
         `crate::outbound::client` for it, with what the site varies in `Options`:\n{}",
        elsewhere
            .iter()
            .map(|(f, n, l)| format!("  src/{f}:{n}: {l}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let home: Vec<_> = seen.iter().filter(|(f, _, _)| f == HOME).collect();
    assert_eq!(
        home.len(),
        1,
        "src/{HOME} should build the client in exactly one place; it reads:\n{home:?}"
    );
}

#[test]
fn the_one_builder_takes_a_preconfigured_tls() {
    let path = src().join(HOME);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} unreadable: {e}", path.display()));
    let line = text
        .lines()
        .find(|l| {
            l.split("//")
                .next()
                .unwrap_or("")
                .contains("Client::builder")
        })
        .unwrap_or_else(|| panic!("src/{HOME} no longer builds a client — this reads nothing"));
    assert!(
        line.contains(".use_preconfigured_tls("),
        "the builder in src/{HOME} must be handed the config built there, on the same line, or \
         reqwest infers a provider again: {line}"
    );
}

#[test]
fn the_one_builder_sends_no_referer() {
    let seen = sightings(&[".referer("]);
    let read: Vec<_> = seen
        .iter()
        .map(|(f, _, l)| (f.as_str(), l.as_str()))
        .collect();
    assert_eq!(
        read,
        [(HOME, "b = b.referer(false);")],
        "src/{HOME} turns reqwest's automatic `Referer` off once, for every client, and nothing \
         else sets it; it reads:\n{seen:?}"
    );
}

/// On macOS a reading takes about a tenth of a second, and a vault push once made one for each
/// request (#2716). A second line that reads it is a reading the run does not share.
#[test]
fn one_line_reads_the_native_root_store() {
    let seen = sightings(&["load_native_certs"]);
    let read: Vec<_> = seen
        .iter()
        .map(|(f, _, l)| (f.as_str(), l.as_str()))
        .collect();
    assert_eq!(
        read,
        [(HOME, "NATIVE.get(rustls_native_certs::load_native_certs)")],
        "src/{HOME} reads the operating system's root store in `native_roots`, once a run; use \
         that. It is read at:\n{seen:?}"
    );
}
