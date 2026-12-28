//! What a tool answers when it refuses: a code the contract freezes, and the words after it.
//!
//! **The code is chosen where the refusal is raised** (#2704). It used to be read back off the
//! front of a `String`, so rewording a message could change the code a client branches on, and
//! only a `debug_assert!` said so. [`Code::refuse`] is the one way to make a [`Refusal`], and
//! nothing converts a `String` into one, so a refusal with no code does not compile.
//!
//! An error from outside the tool path (`anyhow`, a `String`, a serialiser) carries no code.
//! The tool that called out names one in its `map_err`, at that call.

use std::fmt;

/// The codes, written once: the variant a raise site names and the text a client reads.
macro_rules! codes {
    ($($variant:ident => $text:literal,)+) => {
        /// A code from the contract's `refusals` map (#2455).
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum Code {
            $($variant,)+
        }

        impl Code {
            /// Every code, with its variant's name as a raise site spells it.
            #[cfg(test)]
            const ALL: &'static [(Code, &'static str)] =
                &[$((Code::$variant, stringify!($variant)),)+];

            pub(crate) fn as_str(self) -> &'static str {
                match self {
                    $(Code::$variant => $text,)+
                }
            }
        }
    };
}

codes! {
    CapabilityNotSupported => "capability-not-supported",
    NotInProfile => "not-in-profile",
    UnknownTool => "unknown-tool",
    InvalidArgument => "invalid-argument",
    UnknownNode => "unknown-node",
    UnknownClass => "unknown-class",
    ClassUnreadable => "class-unreadable",
    CrossesCorpus => "crosses-corpus",
    SourceFailed => "source-failed",
    ProposeRefused => "propose-refused",
    DoubtRefused => "doubt-refused",
    CycleUnreadable => "cycle-unreadable",
    ProposeWroteButReloadFailed => "propose-wrote-but-reload-failed",
    DoubtWroteButReloadFailed => "doubt-wrote-but-reload-failed",
    InternalError => "internal-error",
}

impl Code {
    /// Refuse with this code, for the reason given. The reason does not repeat the code.
    pub(crate) fn refuse(self, why: impl fmt::Display) -> Refusal {
        Refusal {
            code: self,
            why: why.to_string(),
        }
    }
}

/// A tool's refusal. The fields are private, so [`Code::refuse`] is the only way to make one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refusal {
    code: Code,
    why: String,
}

/// The text a client reads: the code, a colon, and the reason.
impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.why)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::serve::tools;
    use serde_json::{json, Value};

    /// The codes a refusal can carry are the contract's, no more and no fewer, and none holds
    /// the colon a client splits on.
    #[test]
    fn the_codes_are_the_ones_the_contract_freezes() {
        let mut ours: Vec<&str> = Code::ALL.iter().map(|(code, _)| code.as_str()).collect();
        ours.sort_unstable();
        let mut frozen: Vec<&str> = tools::contract()["refusals"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        frozen.sort_unstable();
        assert_eq!(ours, frozen);
        assert!(ours.iter().all(|code| !code.contains(':')), "{ours:?}");
    }

    /// No words can change the code: not a reworded reason, nor one that opens with another's.
    #[test]
    fn the_reason_cannot_change_the_code() {
        for (code, _) in Code::ALL {
            for why in ["", "reworded", "unknown-node: `x` names no node", ": x"] {
                let text = code.refuse(why).to_string();
                assert_eq!(text.split_once(':').unwrap().0, code.as_str(), "{text}");
            }
        }
    }

    /// A refusal raised without a code does not compile, and this keeps it so: an impl of
    /// `From<String>` or `From<&str>` for `Refusal`, which would let `?` turn text into one,
    /// makes the matching line below ambiguous.
    #[test]
    fn text_alone_does_not_become_a_refusal() {
        trait Uncoded<Marker> {
            fn holds() {}
        }
        struct Owned;
        struct Borrowed;
        struct Any;
        impl<T> Uncoded<()> for T {}
        impl<T: From<String>> Uncoded<Owned> for T {}
        impl<T: From<&'static str>> Uncoded<Borrowed> for T {}
        impl<T: From<anyhow::Error>> Uncoded<Any> for T {}
        <Refusal as Uncoded<_>>::holds();
    }

    /// How many places name each code, by module. Moving one raise site to another code moves
    /// two of these numbers, so sites that share a code cannot come apart unnoticed, including
    /// the ones no test can reach (a failed reload, a report that will not serialise).
    ///
    /// A new refusal changes a number here. Check that its code is the one its neighbours use
    /// for the same mistake, then change the number.
    #[test]
    fn each_code_is_named_where_it_was() {
        let mut named = Vec::new();
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cmd/serve");
        // This module is private to `serve`, so these files are every place a refusal can be
        // raised. This file is the one that defines the codes, and refuses nothing.
        for entry in std::fs::read_dir(here).unwrap() {
            let path = entry.unwrap().path();
            let module = path.file_stem().unwrap().to_str().unwrap().to_string();
            if module == "refusal" {
                continue;
            }
            let source = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            let source = source.split("\n#[cfg(test)]\nmod ").next().unwrap();
            // The one spelling, so the count below misses nothing.
            assert!(!source.contains("Code::*"), "{module} imports the codes");
            for (code, variant) in Code::ALL {
                let sites = source.matches(&format!("Code::{variant}.refuse(")).count();
                assert_eq!(
                    sites,
                    source.matches(&format!("Code::{variant}")).count(),
                    "{module} names Code::{variant} without refusing with it"
                );
                if sites > 0 {
                    named.push(format!("{} {module} {sites}", code.as_str()));
                }
            }
        }
        named.sort_unstable();
        assert_eq!(
            named,
            [
                "capability-not-supported drafts 1",
                "capability-not-supported tools 1",
                "class-unreadable claims 1",
                "crosses-corpus graph 1",
                "cycle-unreadable tools 1",
                "doubt-refused doubt 1",
                "doubt-wrote-but-reload-failed doubt 1",
                "internal-error profile 1",
                "internal-error tools 1",
                "invalid-argument claims 3",
                "invalid-argument covers 1",
                "invalid-argument drafts 1",
                "invalid-argument graph 7",
                "invalid-argument profile 3",
                "invalid-argument retrieve 4",
                "invalid-argument sources 1",
                "invalid-argument tools 4",
                "not-in-profile profile 1",
                "not-in-profile tools 1",
                "propose-refused drafts 1",
                "propose-refused tools 3",
                "propose-wrote-but-reload-failed tools 1",
                "source-failed sources 4",
                "unknown-class claims 2",
                "unknown-node profile 1",
                "unknown-node tools 1",
                "unknown-tool profile 1",
                "unknown-tool tools 1",
            ]
        );
    }

    /// Calls that reach the raise sites a fixture can, grouped by the code they share.
    #[test]
    fn sites_that_share_a_code_answer_with_it() {
        let deps = "upstream::concept/knowledge-graph";
        let cases: &[(Code, &[(&str, Value)])] = &[
            (Code::UnknownTool, &[("no_such_tool", json!({}))]),
            (
                Code::InvalidArgument,
                &[
                    ("retrieve", json!([])),
                    ("retrieve", json!({"query": "x", "kk": 1})),
                    ("retrieve", json!({"query": "x", "k": "5"})),
                    ("retrieve", json!({"query": "x", "text": "nope"})),
                    ("retrieve", json!({})),
                    ("retrieve", json!({"class": "nope"})),
                    ("get_node", json!({})),
                    ("neighbors", json!({})),
                    ("licensed_edges", json!({})),
                    ("check_subject", json!({})),
                    ("covers", json!({})),
                ],
            ),
            (
                Code::UnknownNode,
                &[
                    ("get_node", json!({"id": "nothing/here"})),
                    ("neighbors", json!({"id": "nothing/here"})),
                ],
            ),
            (Code::CrossesCorpus, &[("neighbors", json!({ "id": deps }))]),
            (
                Code::UnknownClass,
                &[("licensed_edges", json!({"class": "nope"}))],
            ),
            (
                Code::ClassUnreadable,
                &[("licensed_edges", json!({"class": "broken"}))],
            ),
            (
                Code::CapabilityNotSupported,
                &[("propose", json!({})), ("doubt", json!({}))],
            ),
        ];
        let mut state = crate::cmd::serve::tests::test_state();
        for (code, calls) in cases {
            for (tool, args) in *calls {
                let answer = tools::call(&mut state, tool, args);
                assert_eq!(answer["isError"], true, "{tool} {args}: {answer}");
                let text = answer["content"][0]["text"].as_str().unwrap();
                assert!(
                    text.starts_with(&format!("{}: ", code.as_str())),
                    "{tool} {args}: {text}"
                );
            }
        }
    }

    /// The vector search fails in words of its own, with no code. `retrieve` names one where it
    /// calls out, so a client is not sent free text.
    #[cfg(feature = "vector-read")]
    #[test]
    fn a_failed_vector_search_is_an_internal_error() {
        let mut state = crate::cmd::serve::tests::test_state();
        state.retrieval =
            crate::retrieval::Retrieval::Vector(Box::new(crate::retrieval::vector::IndexState {
                rows: Vec::new(),
                model_id: "no-such-model".to_string(),
                embed_config: None,
                embedder: std::cell::RefCell::new(None),
                space: std::cell::RefCell::new(None),
                properties_indexed: false,
                runtime: crate::embedding::Runtime::default(),
            }));
        let answer = tools::call(&mut state, "retrieve", &json!({"query": "graph"}));
        assert_eq!(answer["isError"], true, "{answer}");
        let text = answer["content"][0]["text"].as_str().unwrap();
        assert!(
            text.starts_with("internal-error: resolving embedding model: "),
            "{text}"
        );
    }
}
