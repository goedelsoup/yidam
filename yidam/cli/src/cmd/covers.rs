//! `yidam covers` — whether the corpus has words for a question, before it is asked (#1906).
//!
//! The terminal twin of the MCP tool `covers`. It builds the same [`ServerState`] and calls
//! [`crate::cmd::serve::tools::call`] by tool name, as `retrieve` does, so `--format json` is
//! the tool's answer by construction and not a second implementation that could drift.
//!
//! **Advisory, so it exits 0 whether or not the question is covered.** A word the corpus does
//! not name is the useful output, not a failure; only a failed call (an unreadable corpus)
//! is an error.

use anyhow::Result;

use crate::report::Format;

/// Ask the corpus's vocabulary about `question`.
pub fn covers(root: Option<&std::path::Path>, question: &str, format: Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let mut state = crate::cmd::serve::ServerState::load(&root)?;

    let args = serde_json::json!({ "question": question });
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
    let _ = writeln!(out, "covers {question:?}");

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
            let _ = writeln!(
                out,
                "  matched    {word} (as {found}; {})",
                kinds.join(", ")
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
    let _ = writeln!(out, "{}", payload["advisory"].as_str().unwrap_or(""));
    out
}

/// `yidam covers`'s arguments.
#[derive(clap::Args, Debug)]
pub struct CoversArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// The question, in plain language
    question: String,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl CoversArgs {
    /// Run `yidam covers` as these arguments ask.
    pub fn run(self) -> Result<()> {
        covers(self.root.as_deref(), &self.question, self.format.value)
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
