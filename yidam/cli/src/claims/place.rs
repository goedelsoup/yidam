//! Where in a node's bytes each declared claim value is written (#3177).
//!
//! The parser gives a value and not its position, and a value such as `open` is also a word of
//! the prose, so a search of the text finds whichever comes first. Two claims were confused that
//! way: the property was placed at a word of the description, and the tagged sentence after that
//! word was dropped as if it were the property.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use super::fields::{declared_values, Declared};

/// What each place is marked with before the node is read again. No document writes it.
const MARK: &str = "yidam-place-";

/// One declared value, and the places it may be written: byte offsets of its first character.
pub(super) struct Sought {
    pub(super) bracketed: bool,
    pub(super) candidates: Vec<usize>,
}

impl Sought {
    /// For a value that spells no standing, and so is no claim to place.
    pub(super) fn none() -> Self {
        Self {
            bracketed: false,
            candidates: Vec::new(),
        }
    }

    /// `tags` holds the offset of each bracketed tag of this value's standing.
    pub(super) fn new(text: &str, value: &str, tags: Vec<usize>) -> Self {
        let value = value.trim();
        let bracketed = value.starts_with('[');
        let candidates = if bracketed { tags } else { words(text, value) };
        Self {
            bracketed,
            candidates,
        }
    }
}

/// The offset of each of `declared` in `text`, or `None` for one that could not be placed.
///
/// A value with one candidate that no other value shares is there. Otherwise every candidate is
/// marked with its own number and the node is read once more: the number a value comes back with
/// is its place. That holds for each spelling YAML has, quoted, flow or block, because the parser
/// is what answers.
pub(super) fn places(
    text: &str,
    fields: &[String],
    declared: &[Declared],
    sought: &[Sought],
) -> Vec<Option<usize>> {
    let mut seen = BTreeSet::new();
    let certain = sought.iter().all(|s| match s.candidates[..] {
        [] => true,
        [only] => seen.insert(only),
        _ => false,
    });
    if certain {
        return sought
            .iter()
            .map(|s| s.candidates.first().copied())
            .collect();
    }

    // A mark goes inside the bracket, so that the value is still a bracketed one.
    let marks: Vec<usize> = sought
        .iter()
        .flat_map(|s| s.candidates.iter().map(|at| at + usize::from(s.bracketed)))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut marked = String::with_capacity(text.len() + marks.len() * (MARK.len() + 4));
    let mut from = 0;
    for (n, at) in marks.iter().enumerate() {
        marked.push_str(&text[from..*at]);
        let _ = write!(marked, "{MARK}{n}-");
        from = *at;
    }
    marked.push_str(&text[from..]);

    let again = yidam_core::yaml::from_str(&marked)
        .map(|doc| declared_values(&doc, fields))
        .unwrap_or_default();
    // A mark that landed in a key, or in an anchor's name, can change what the node declares.
    if again.len() != declared.len() {
        return vec![None; declared.len()];
    }
    again
        .iter()
        .zip(sought)
        .map(|(d, s)| {
            let value = d.value.trim();
            let value = if s.bracketed {
                value.strip_prefix('[')?
            } else {
                value
            };
            let (n, _) = value.strip_prefix(MARK)?.split_once('-')?;
            let at = marks.get(n.parse::<usize>().ok()?)?;
            Some(at - usize::from(s.bracketed))
        })
        .collect()
}

/// Every place the first word of `value` stands as a word of its own, and not as a key.
///
/// The first word and not the whole value, which YAML may fold over two lines.
fn words(text: &str, value: &str) -> Vec<usize> {
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let word = value.split(|c| !part(c)).next().unwrap_or_default();
    if word.is_empty() {
        return Vec::new();
    }
    text.match_indices(word)
        .map(|(at, _)| at)
        .filter(|at| {
            let after = text[at + word.len()..].chars().next();
            !text[..*at].ends_with(part) && !after.is_some_and(|c| part(c) || c == ':')
        })
        .collect()
}
