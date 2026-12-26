//! The parts of a pack's addresses that a manifest and the command layer both read (#1635).
//!
//! The variable a fetch's contact comes from, the host a URL names, and the array a paged
//! response's `items` names. They are plain string readings with nothing of the transport in
//! them, and they sit here, below `cmd/`, because the manifest and the pack resolver need them
//! and a core module does not reach up into the command layer.

/// The host a URL names, lowercased, without user info or port.
///
/// A `\` ends the authority, as it does for the client that sends the request. Read otherwise,
/// `https://a.example\@b.example/` names `b.example` here and is sent to `a.example`, and a
/// credential scoped to the one reaches the other.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '\\', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = if let Some(v6) = host.strip_prefix('[') {
        v6.split(']').next()?
    } else {
        host.split(':').next()?
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

pub(crate) fn segments(path: &str) -> Vec<&str> {
    path.split('/').filter(|s| !s.is_empty()).collect()
}

/// The path of the array `items` names: `features/*` is `features`, and `*` the document.
/// `None` when `items` does not end in `*`, or has one anywhere else.
pub(crate) fn array_path(items: &str) -> Option<Vec<&str>> {
    let mut s = segments(items);
    (s.pop() == Some("*") && !s.contains(&"*")).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_is_read_without_user_info_or_port() {
        assert_eq!(
            host_of("https://u:p@API.Example.org:8443/x?y#z").as_deref(),
            Some("api.example.org")
        );
        assert_eq!(host_of("http://[::1]:80/").as_deref(), Some("::1"));
        assert_eq!(host_of("not a url"), None);
    }

    /// The host here is the one a request goes to, whatever an identifier put in the address.
    #[cfg(feature = "catalog-fetch")]
    #[test]
    fn a_host_is_the_one_the_client_would_ask() {
        for url in [
            r"https://evil.example\@good.example/x",
            r"https://evil.example\good.example/x",
            "https://good.example@evil.example/x",
            "https://good.example:443@evil.example/x",
            "https://evil.example/@good.example/x",
            "https://evil.example?@good.example/x",
            "https://evil.example#@good.example/x",
            "https://good.example:8443/x",
        ] {
            let sent = reqwest::Url::parse(url).unwrap();
            assert_eq!(host_of(url).as_deref(), sent.host_str(), "{url}");
        }
    }

    #[test]
    fn items_names_an_array_by_a_trailing_star() {
        assert_eq!(array_path("features/*"), Some(vec!["features"]));
        assert_eq!(array_path("*"), Some(vec![]));
        assert_eq!(array_path("features"), None);
        assert_eq!(array_path("*/rows/*"), None);
    }
}
