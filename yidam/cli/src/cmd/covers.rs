//! `yidam covers` — whether the corpus has words for a question, before it is asked (#1906).
//!
//! The terminal twin of the MCP tool `covers`. It builds the same [`ServerState`] and calls
//! [`crate::cmd::serve::tools::call`] by tool name, as `retrieve` does, so `--format json` is
//! the tool's answer by construction and not a second implementation that could drift.
//!
//! **Advisory, so it exits 0 whether or not the question is covered.** A word the corpus does
//! not name is the useful output, not a failure; only a failed call (an unreadable corpus)
//! is an error.
//!
//! `--across` passes the tool's `across` (RFC-0100 §3.1): each word is looked up in this corpus
//! and in each installed dependency on its own, and every matched line names the corpora that
//! matched. Without the flag the argument is not sent at all, so the call is the one this
//! command has always made.

use anyhow::Result;

use crate::report::Format;

/// Ask the corpus's vocabulary about `question`.
pub fn covers(
    root: Option<&std::path::Path>,
    question: &str,
    across: bool,
    format: Format,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let mut state = crate::cmd::serve::ServerState::load(&root)?;

    let mut args = serde_json::json!({ "question": question });
    if across {
        args["across"] = true.into();
    }
    let envelope = crate::cmd::serve::tools::call(&mut state, "covers", &args);
    if envelope["isError"].as_bool().unwrap_or(false) {
        anyhow::bail!(
            "{}",
            envelope["content"][0]["text"]
                .as_str()
                .unwrap_or("covers failed")
        );
    }
    let payload: serde_json::Value = envelope["content"][0]["text"]
        .as_str()
        .and_then(|t| serde_json::from_str(t).ok())
        .ok_or_else(|| anyhow::anyhow!("the covers envelope carried no JSON payload"))?;

    crate::report::finish(&root, format, payload, |p| {
        print!("{}", render(question, p))
    })
}

/// The human rendering: one line per content word, a summary line, the advisory sentence.
///
/// Pure and taking the payload, so what a person sees is held against a fixture.
fn render(question: &str, payload: &serde_json::Value) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    // Present only on an `--across` answer, so a plain one renders as it always has.
    let across = payload["across"].as_object();
    match across {
        None => {
            let _ = writeln!(out, "covers {question:?}");
        }
        Some(across) => {
            let read: Vec<String> = across["corpora"]
                .as_array()
                .into_iter()
                .flatten()
                .map(named)
                .collect();
            let _ = writeln!(
                out,
                "covers {question:?} across {} {}: {}{}",
                read.len(),
                match read.len() {
                    1 => "corpus",
                    _ => "corpora",
                },
                read.join(", "),
                // One corpus read is a corpus with nothing installed. Said, because the
                // rows below are then the rows a plain run gives and would read as a miss
                // across a dependency set that was never there.
                match read.len() {
                    1 => " (no dependency is installed, so only this corpus was read)",
                    _ => "",
                }
            );
        }
    }

    for w in payload["words"].as_array().into_iter().flatten() {
        let word = w["word"].as_str().unwrap_or("");
        if w["matched"] == true {
            let kinds: Vec<&str> = w["kinds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|k| k.as_str())
                .collect();
            let found = w["as"].as_str().unwrap_or(word);
            let within: Vec<String> = w["corpora"]
                .as_array()
                .into_iter()
                .flatten()
                .map(named)
                .collect();
            let _ = writeln!(
                out,
                "  matched    {word} (as {found}; {}){}",
                kinds.join(", "),
                match across {
                    Some(_) => format!(" in {}", within.join(", ")),
                    None => String::new(),
                }
            );
        } else {
            let _ = writeln!(out, "  unmatched  {word}");
        }
    }

    if let Some(absence) = payload["absence"].as_object() {
        let _ = writeln!(
            out,
            "  nothing: {} — {}",
            absence["code"].as_str().unwrap_or(""),
            absence["message"].as_str().unwrap_or("")
        );
    } else {
        let matched = payload["matched"].as_u64().unwrap_or(0);
        let unmatched = payload["unmatched"].as_u64().unwrap_or(0);
        let share = payload["share"].as_f64().unwrap_or(0.0);
        let verdict = if payload["covered"] == true {
            "covered"
        } else {
            "not covered"
        };
        let _ = writeln!(
            out,
            "{matched} of {} words matched ({:.0}%) — {verdict}",
            matched + unmatched,
            share * 100.0
        );
    }
    if let Some(across) = across {
        let spans: Vec<String> = across["spans"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|name| {
                // `spans` holds names; the mark is on the corpus's own row.
                across["corpora"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|c| c["corpus"] == *name)
                    .map(named)
            })
            .collect();
        let _ = writeln!(
            out,
            "spans: {}",
            match spans.is_empty() {
                true => "none".to_string(),
                false => spans.join(", "),
            }
        );
    }
    let _ = writeln!(out, "{}", payload["advisory"].as_str().unwrap_or(""));
    out
}

/// A corpus as a line names it: its name, and `(unpinned)` for a live path dependency, whose
/// words were read from a working tree and not from a commit.
fn named(corpus: &serde_json::Value) -> String {
    let name = corpus["corpus"].as_str().unwrap_or("");
    match corpus["unpinned"] == true {
        true => format!("{name} (unpinned)"),
        false => name.to_string(),
    }
}

/// `yidam covers`'s arguments.
#[derive(clap::Args, Debug)]
pub struct CoversArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// The question, in plain language
    question: String,
    /// Look each word up in every installed dependency as well, and name the corpora that
    /// matched it. `spans` lists the corpora a fully covered answer would need
    #[arg(long)]
    across: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl CoversArgs {
    /// Run `yidam covers` as these arguments ask.
    pub fn run(self) -> Result<()> {
        covers(
            self.root.as_deref(),
            &self.question,
            self.across,
            self.format.value,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use serde_json::json;

    #[test]
    fn a_partial_answer_names_each_word_and_the_share() {
        let p = json!({
            "words": [
                {"word": "hospitals", "matched": true, "kinds": ["class"], "as": "hospital"},
                {"word": "zebra", "matched": false, "kinds": [], "as": null},
            ],
            "matched": 1, "unmatched": 1, "share": 0.5, "covered": false,
            "advisory": "A pass does not mean the question is answerable.",
            "rejected": null, "absence": null,
        });
        let out = render("hospitals zebra", &p);
        assert!(
            out.contains("matched    hospitals (as hospital; class)"),
            "{out}"
        );
        assert!(out.contains("unmatched  zebra"), "{out}");
        assert!(
            out.contains("1 of 2 words matched (50%) — not covered"),
            "{out}"
        );
        assert!(out.ends_with("answerable.\n"), "{out}");
    }

    /// A plain answer renders to exactly these bytes: what the command printed before
    /// `--across` existed, with no line naming a corpus.
    #[test]
    fn a_plain_answer_renders_as_it_always_has() {
        let p = json!({
            "words": [
                {"word": "hospitals", "matched": true, "kinds": ["class", "label"], "as": "hospital"},
                {"word": "zebra", "matched": false, "kinds": [], "as": null},
            ],
            "matched": 1, "unmatched": 1, "share": 0.5, "covered": false,
            "advisory": "A pass does not mean the question is answerable.",
            "rejected": null, "absence": null,
        });
        assert_eq!(
            render("hospitals zebra", &p),
            "covers \"hospitals zebra\"\n  matched    hospitals (as hospital; class, label)\n  \
             unmatched  zebra\n1 of 2 words matched (50%) — not covered\nA pass does not mean \
             the question is answerable.\n"
        );
    }

    /// An `--across` answer names the corpora read, the corpora on each matched line, and
    /// `spans`. A live path dependency is marked wherever it is named.
    #[test]
    fn an_across_answer_names_the_corpora_on_every_matched_line() {
        let p = json!({
            "words": [
                {"word": "parcel", "matched": true, "kinds": ["class"], "as": "parcel",
                 "corpora": [{"corpus": "property", "unpinned": true, "as": "parcel", "kinds": ["class"]}]},
                {"word": "document", "matched": true, "kinds": ["class"], "as": "document",
                 "corpora": [
                    {"corpus": ".", "unpinned": false, "as": "document", "kinds": ["class"]},
                    {"corpus": "property", "unpinned": true, "as": "document", "kinds": ["label"]},
                 ]},
                {"word": "zebra", "matched": false, "kinds": [], "as": null, "corpora": []},
            ],
            "matched": 2, "unmatched": 1, "share": 2.0 / 3.0, "covered": false,
            "advisory": "adv", "rejected": null, "absence": null,
            "across": {
                "corpora": [
                    {"corpus": ".", "unpinned": false, "matched": 1},
                    {"corpus": "property", "unpinned": true, "matched": 2},
                ],
                "spans": ["property"],
            },
        });
        assert_eq!(
            render("parcel document zebra", &p),
            "covers \"parcel document zebra\" across 2 corpora: ., property (unpinned)\n  \
             matched    parcel (as parcel; class) in property (unpinned)\n  \
             matched    document (as document; class) in ., property (unpinned)\n  \
             unmatched  zebra\n2 of 3 words matched (67%) — not covered\n\
             spans: property (unpinned)\nadv\n"
        );
    }

    /// One corpus read is said in words, and a question nothing matched spans none.
    #[test]
    fn an_across_answer_with_nothing_installed_says_only_this_corpus_was_read() {
        let p = json!({
            "words": [{"word": "zebra", "matched": false, "kinds": [], "as": null, "corpora": []}],
            "matched": 0, "unmatched": 1, "share": 0.0, "covered": false,
            "advisory": "adv", "rejected": null, "absence": null,
            "across": {
                "corpora": [{"corpus": ".", "unpinned": false, "matched": 0}],
                "spans": [],
            },
        });
        let out = render("zebra", &p);
        assert!(
            out.starts_with(
                "covers \"zebra\" across 1 corpus: . (no dependency is installed, so only \
                 this corpus was read)\n"
            ),
            "{out}"
        );
        assert!(out.contains("\nspans: none\n"), "{out}");
    }

    #[test]
    fn no_content_words_says_so_instead_of_a_share() {
        let p = json!({
            "words": [], "matched": 0, "unmatched": 0, "share": null, "covered": false,
            "advisory": "adv", "rejected": null,
            "absence": {"code": "query-no-terms", "message": "none"},
        });
        let out = render("the of", &p);
        assert!(out.contains("nothing: query-no-terms — none"), "{out}");
        assert!(!out.contains("words matched"), "{out}");
    }
}
