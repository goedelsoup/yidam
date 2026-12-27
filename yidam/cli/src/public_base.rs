//! The public base a corpus declares for others to cite it under (RFC-0027 §5, #2568).
//!
//! A server's own base comes from its operator, and `cmd::serve::profile` reads it. This is the
//! other one: the base a corpus's owner committed, carried to whoever installs that corpus so
//! that its nodes are cited where the owner publishes them. It is held to more than an operator's
//! is, because the person it is shown to chose neither the address nor the corpus.

use std::path::Path;

use anyhow::{bail, Result};

/// Where a base is declared. Declaring this file private withholds it.
pub(crate) const DECLARED_IN: &str = ".yidam/config.toml";

/// The base as an absolute `http` or `https` URL with no trailing `/`, or why it is not one.
pub(crate) fn normalise_base(base: &str) -> Result<String> {
    let trimmed = base.trim().trim_end_matches('/');
    let host = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"));
    match host {
        Some(rest) if !rest.is_empty() && !rest.contains(char::is_whitespace) => {
            Ok(trimmed.to_string())
        }
        _ => anyhow::bail!(
            "the public base `{base}` is not an absolute http or https URL. A `url` rendered \
             under it has to be one a reader can follow."
        ),
    }
}

/// `base` as an address another corpus may cite under, or why it is not one.
///
/// An absolute `http` or `https` URL that a path can be appended to: no user name, query or
/// fragment, and nothing that would need escaping where it is written. No trailing `/`.
pub(crate) fn citable(base: &str) -> Result<String> {
    let base = normalise_base(base)?;
    let after_scheme = base.split_once("://").map_or("", |(_, rest)| rest);
    let authority = after_scheme.split('/').next().unwrap_or_default();
    let host = authority.split(':').next().unwrap_or_default();
    if host.is_empty() {
        bail!("the public base `{base}` names no host");
    }
    if authority.contains('@') {
        // Not quoted: what precedes the `@` may be a password.
        bail!("the public base carries a user name");
    }
    if after_scheme.contains(['?', '#']) {
        bail!("the public base `{base}` has a query or a fragment, so no path can follow it");
    }
    if base.contains(|c: char| c.is_control() || "\"\\<>`{}|^".contains(c)) {
        bail!("the public base {base:?} holds a character a URL cannot");
    }
    Ok(base)
}

/// The base the corpus at `root` declares, for a bundle's manifest. `Ok(None)` when it declares
/// none, or declares the file holding it private.
pub(crate) fn of_corpus(root: &Path) -> Result<Option<String>> {
    let config = crate::config::Config::at(root);
    let Some(base) = config.lenient().public_base.as_deref() else {
        return Ok(None);
    };
    if crate::vault::is_private(DECLARED_IN, &crate::vault::read_private_paths(root)?) {
        return Ok(None);
    }
    citable(base).map(Some)
}

/// Say that a bundle of `root` will carry no base though the corpus declares one.
pub(crate) fn warn_if_unusable(root: &Path) {
    if let Err(why) = of_corpus(root) {
        crate::stderr::log_line!(
            "warning: {why:#}. The bundle carries no public base, so a corpus that installs it \
             cites none of these nodes."
        );
    }
}

/// The base in a config file's text, read from its one key alone.
///
/// For a config read out of a pinned commit, on `projection::parse_mode`'s reasoning: every
/// other key is the shape that commit's binary accepted, not this one's.
#[cfg(feature = "tonpa")]
pub(crate) fn in_config(text: &str) -> Result<Option<String>> {
    use anyhow::Context as _;

    let table: toml::Table =
        toml::from_str(text).with_context(|| format!("parsing {DECLARED_IN}"))?;
    match table.get("public_base") {
        None => Ok(None),
        Some(toml::Value::String(base)) => citable(base).map(Some),
        Some(other) => bail!("the public base `{other}` is not a string"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_is_normalised_and_a_non_url_is_refused() {
        assert_eq!(
            normalise_base("https://c.example.org/").unwrap(),
            "https://c.example.org"
        );
        assert_eq!(
            normalise_base("http://localhost:8787").unwrap(),
            "http://localhost:8787"
        );
        assert!(normalise_base("c.example.org").is_err());
        assert!(normalise_base("https://").is_err());
    }

    #[test]
    fn a_base_another_corpus_may_cite_under_is_an_address_a_path_can_follow() {
        for (given, held) in [
            ("https://c.example.org/", "https://c.example.org"),
            ("https://c.example.org/a/b//", "https://c.example.org/a/b"),
            ("http://localhost:8000", "http://localhost:8000"),
            ("http://[::1]:8000", "http://[::1]:8000"),
        ] {
            assert_eq!(citable(given).unwrap(), held);
        }
        for refused in [
            "",
            "c.example.org",
            "yidam://c/node/a/b",
            "file:///srv/site",
            "javascript:alert(1)",
            "https://",
            "https:///node",
            "https://:8000",
            "https://c.example.org/?q=1",
            "https://c.example.org/#top",
            "https://c.example.org/a b",
            "https://c.example.org/\"x",
            "https://c.example.org/<x>",
        ] {
            assert!(citable(refused).is_err(), "{refused:?} was accepted");
        }
        let secret = format!(
            "{:#}",
            citable("https://me:hunter2@c.example.org").unwrap_err()
        );
        assert!(!secret.contains("hunter2"), "{secret}");
    }

    #[test]
    fn a_corpus_that_keeps_its_config_private_carries_no_base() {
        let tmp = tempfile::tempdir().unwrap();
        let yidam = tmp.path().join(".yidam");
        std::fs::create_dir_all(&yidam).unwrap();
        assert_eq!(of_corpus(tmp.path()).unwrap(), None);
        std::fs::write(
            yidam.join("config.toml"),
            "public_base = \"https://c.example.org/\"\n",
        )
        .unwrap();
        assert_eq!(
            of_corpus(tmp.path()).unwrap().as_deref(),
            Some("https://c.example.org")
        );
        std::fs::write(yidam.join("private-paths"), ".yidam/corpus/secret\n").unwrap();
        assert!(of_corpus(tmp.path()).unwrap().is_some());
        std::fs::write(yidam.join("private-paths"), ".yidam/config.toml\n").unwrap();
        assert_eq!(of_corpus(tmp.path()).unwrap(), None);
    }
}
