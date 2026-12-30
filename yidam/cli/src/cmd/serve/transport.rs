//! What `serve --http` answers before a request reaches a tool: its paths, and its refusals.
//!
//! The contract's `transport` section declares both (#2603). They are enums here, and
//! [`super::http`] can route to no path and refuse with no status that is not one of their
//! variants, so what the tests below compare with the section is all there is to compare.

use hyper::{Method, StatusCode};

use super::oauth;

/// The one endpoint path. The spec asks for a single one, so there is a single one; a request
/// to any other path is told which it wanted rather than 404'd blankly.
pub(crate) const ENDPOINT: &str = "/mcp";

/// Liveness: the process is up and its accept loop is running.
pub(crate) const HEALTHZ: &str = "/healthz";

/// Readiness: the corpus is loaded and a trivial read of it answers.
pub(crate) const READYZ: &str = "/readyz";

/// An enum and the list of its variants, written once, so a variant cannot be left off the list.
macro_rules! listed {
    (
        $(#[$on_enum:meta])*
        enum $name:ident { $($(#[$on_variant:meta])* $variant:ident,)+ }
        $(#[$on_all:meta])*
        const ALL;
    ) => {
        $(#[$on_enum])*
        #[derive(Debug, PartialEq, Eq, Clone, Copy)]
        pub(crate) enum $name { $($(#[$on_variant])* $variant,)+ }

        impl $name {
            $(#[$on_all])*
            pub(crate) const ALL: &'static [Self] = &[$(Self::$variant,)+];
        }
    };
}

listed! {
    /// A path this server answers.
    enum Route {
        /// [`ENDPOINT`].
        Mcp,
        /// [`HEALTHZ`].
        Live,
        /// [`READYZ`].
        Ready,
        /// [`oauth::METADATA_PATH`], under `--oauth` only.
        Metadata,
    }
    const ALL;
}

impl Route {
    pub(crate) fn path(self) -> &'static str {
        match self {
            Self::Mcp => ENDPOINT,
            Self::Live => HEALTHZ,
            Self::Ready => READYZ,
            Self::Metadata => oauth::METADATA_PATH,
        }
    }

    /// The methods this path accepts. Any other is refused.
    fn methods(self) -> &'static [Method] {
        match self {
            Self::Mcp => &[Method::POST],
            Self::Live | Self::Ready | Self::Metadata => &[Method::GET, Method::HEAD],
        }
    }

    pub(crate) fn accepts(self, method: &Method) -> bool {
        self.methods().contains(method)
    }

    /// The route at `path`. `oauth` is whether the server has a metadata document to give;
    /// without one that path is like any other it does not have.
    pub(crate) fn at(path: &str, oauth: bool) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .filter(|route| oauth || *route != Self::Metadata)
            .find(|route| route.path() == path)
    }
}

listed! {
    /// A status that refuses nothing.
    enum Success {
        /// The answer is the body.
        Ok,
        /// A notification was taken, and there is no answer to it.
        Accepted,
    }
    #[cfg(test)]
    const ALL;
}

impl Success {
    pub(crate) fn status(self) -> StatusCode {
        match self {
            Self::Ok => StatusCode::OK,
            Self::Accepted => StatusCode::ACCEPTED,
        }
    }
}

listed! {
    /// Why a request was refused before it reached a tool.
    ///
    /// A token rather than a sentence because a client acts on it: `origin-not-allowed` is a
    /// deployment fix and `no-sse-stream` is not a fix at all — it is the server saying it has
    /// no server-initiated messages to stream, which the spec allows in as many words. The
    /// token and its status are the contract's; the words after the colon are for a person.
    enum Refusal {
        /// The `Origin` header names a site that was not allowed.
        OriginNotAllowed,
        /// The server requires a bearer token and this request carried none it accepts.
        Unauthorized,
        /// `MCP-Protocol-Version` was not a protocol version.
        MalformedProtocolVersion,
        /// GET: this server offers no server-initiated SSE stream. The spec's own answer.
        NoSseStream,
        /// DELETE: this server assigns no session, so there is none to end.
        NoSessionToDelete,
        /// Any other method on the endpoint.
        MethodNotAllowed,
        /// A path that is not the endpoint.
        UnknownEndpoint,
        /// The body is longer than the server reads.
        BodyTooLarge,
        /// The body did not arrive in time.
        BodyTimeout,
        /// The body broke off, or its framing did not parse.
        BodyUnreadable,
        /// The corpus is still loading. Nothing about the request is wrong, and the same one
        /// will be served once the load is done.
        Loading,
        /// The corpus loaded, and a read of it failed.
        Unready,
        /// The server was told to stop. It answers the calls in progress and takes no other.
        Stopping,
    }
    #[cfg(test)]
    const ALL;
}

impl Refusal {
    /// The typed status, not a `u16`. `StatusCode::from_u16` is fallible and every call to it
    /// here would be an `expect` on a constant — a panic path in production code to express
    /// something the type system already knows.
    pub(crate) fn status(self) -> StatusCode {
        match self {
            Self::OriginNotAllowed => StatusCode::FORBIDDEN,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::MalformedProtocolVersion | Self::BodyUnreadable => StatusCode::BAD_REQUEST,
            Self::NoSseStream | Self::NoSessionToDelete | Self::MethodNotAllowed => {
                StatusCode::METHOD_NOT_ALLOWED
            }
            Self::UnknownEndpoint => StatusCode::NOT_FOUND,
            Self::BodyTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::BodyTimeout => StatusCode::REQUEST_TIMEOUT,
            Self::Loading | Self::Unready | Self::Stopping => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    /// The code a client matches: the word before the colon.
    pub(crate) fn token(self) -> &'static str {
        match self {
            Self::OriginNotAllowed => "origin-not-allowed",
            Self::Unauthorized => "unauthorized",
            Self::MalformedProtocolVersion => "malformed-protocol-version",
            Self::NoSseStream => "no-sse-stream",
            Self::NoSessionToDelete => "no-session-to-delete",
            Self::MethodNotAllowed => "method-not-allowed",
            Self::UnknownEndpoint => "unknown-endpoint",
            Self::BodyTooLarge => "body-too-large",
            Self::BodyTimeout => "body-timeout",
            Self::BodyUnreadable => "body-unreadable",
            Self::Loading => "loading",
            Self::Unready => "unready",
            Self::Stopping => "stopping",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::serve::tools;
    use serde_json::Value;
    use std::collections::{BTreeMap, BTreeSet};

    fn declared(section: &str) -> serde_json::Map<String, Value> {
        let section = &tools::contract()["transport"][section];
        section.as_object().expect("an object").clone()
    }

    /// The paths and their methods are the contract's, no more and no fewer.
    #[test]
    fn the_paths_and_methods_are_the_ones_the_contract_declares() {
        let ours: BTreeMap<String, BTreeSet<String>> = Route::ALL
            .iter()
            .map(|r| {
                let methods = r.methods().iter().map(Method::to_string).collect();
                (r.path().to_string(), methods)
            })
            .collect();
        let theirs: BTreeMap<String, BTreeSet<String>> = declared("paths")
            .into_iter()
            .map(|(path, entry)| {
                let methods = entry["methods"].as_array().unwrap();
                let methods = methods.iter().map(|m| m.as_str().unwrap().to_string());
                (path, methods.collect())
            })
            .collect();
        assert_eq!(ours, theirs);
    }

    /// So are the codes, each with its status. None holds the colon a client splits on.
    #[test]
    fn the_refusals_are_the_ones_the_contract_declares() {
        let ours: BTreeMap<String, u64> = Refusal::ALL
            .iter()
            .map(|r| (r.token().to_string(), r.status().as_u16().into()))
            .collect();
        assert_eq!(ours.len(), Refusal::ALL.len(), "two refusals share a code");
        let theirs: BTreeMap<String, u64> = declared("refusals")
            .into_iter()
            .map(|(code, entry)| (code, entry["status"].as_u64().unwrap()))
            .collect();
        assert_eq!(ours, theirs);
        assert!(ours.keys().all(|code| !code.contains(':')), "{ours:?}");
    }

    /// And the statuses that refuse nothing, over every path that answers one.
    #[test]
    fn the_successes_are_the_ones_the_contract_declares() {
        let ours: BTreeSet<String> = Success::ALL
            .iter()
            .map(|s| s.status().as_str().to_string())
            .collect();
        let theirs: BTreeSet<String> = declared("paths")
            .values()
            .flat_map(|entry| entry["answers"].as_object().unwrap().keys().cloned())
            .collect();
        assert_eq!(ours, theirs);
    }
}
