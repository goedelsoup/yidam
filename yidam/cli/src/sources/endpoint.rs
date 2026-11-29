//! The parts of a pack's addresses that a manifest and the command layer both read (#1635).
//!
//! The variable a fetch's contact comes from, the host a URL names, and the array a paged
//! response's `items` names. They are plain string readings with nothing of the transport in
//! them, and they sit here, below `cmd/`, because the manifest and the pack resolver need them
//! and a core module does not reach up into the command layer.

/// The variable a fetch's contact is read from.
pub const CONTACT_VAR: &str = "YIDAM_CONTACT";

/// The host a URL names, lowercased, without user info or port.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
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

    #[test]
    fn items_names_an_array_by_a_trailing_star() {
        assert_eq!(array_path("features/*"), Some(vec!["features"]));
        assert_eq!(array_path("*"), Some(vec![]));
        assert_eq!(array_path("features"), None);
        assert_eq!(array_path("*/rows/*"), None);
    }
}
