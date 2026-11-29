//! What a `cites:` entry is found to say — the pieces every reader of a citation shares.
//!
//! Below the command layer (#1635). `lint`'s citation checks are filters over these, and
//! `derive` reads a local citation through [`local`] without going through `lint` at all, so a
//! citation the gate accepts in a node is accepted in an artifact on the same terms and in the
//! same words.

pub(crate) mod local;

use crate::severity::Severity;

/// One check's verdict on one citation.
#[derive(Debug, Clone)]
pub struct Finding {
    /// The check id that would fire — the same string `lint` prints and a baseline keys on.
    pub check: &'static str,
    pub severity: Severity,
    /// That check's own message, unchanged. It names the repair, and a caller asking
    /// *before* writing needs the repair more than a caller reading a report afterwards.
    pub message: String,
}

/// Whitespace-flattened, for a containment test that survives YAML folding.
pub(crate) fn flatten(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A span short enough to sit in a finding, with the elision visible.
pub(crate) fn truncate(span: &str) -> String {
    let flat = flatten(span);
    match flat.chars().count() > 60 {
        true => format!("{}…", flat.chars().take(60).collect::<String>()),
        false => flat,
    }
}

#[cfg(test)]
mod tests {
    use super::truncate;

    #[test]
    fn a_span_of_exactly_sixty_characters_comes_back_whole() {
        let span = "a".repeat(60);
        assert_eq!(truncate(&span), span);
    }

    #[test]
    fn a_span_of_sixty_one_characters_is_cut_to_its_first_sixty_and_an_ellipsis() {
        let span = format!("{}b", "a".repeat(60));
        assert_eq!(truncate(&span), format!("{}…", "a".repeat(60)));
    }
}
