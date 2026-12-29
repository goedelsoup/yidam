//! A name made from text: the one rule every command that names a file or a branch goes by.
//!
//! `backfill`, `source`, `gather`, `migrate` and `phase` each carried this loop (#2703). The
//! loop was the same in all five; where they cut a long name and what they called an empty one
//! were not, and those differences are in the names of files and branches that derived
//! repositories already hold. So the cut and the empty name are arguments, each caller passes
//! what it always did, and the table in this module's tests pins every caller's answer.

/// Where a long slug is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cap {
    /// Never.
    None,
    /// At this many characters, wherever that falls.
    Hard(usize),
    /// At the last `-` within this many characters, so no word is cut in two; at this many
    /// where there is no `-` to cut at.
    Word(usize),
}

/// `text` lowercased, with each run of anything but ASCII letters and digits as one `-`, none at
/// either end, cut as `cap` says; or `fallback` where that leaves nothing.
pub(crate) fn slug(text: &str, cap: Cap, fallback: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    // ASCII from here on, so a byte index is a character index.
    out.truncate(out.trim_end_matches('-').len());
    match cap {
        Cap::None => {}
        Cap::Hard(most) => out.truncate(most),
        Cap::Word(most) if out.len() > most => {
            let cut = out[..most].rfind('-').unwrap_or(most);
            out.truncate(cut);
        }
        Cap::Word(_) => {}
    }
    out.truncate(out.trim_end_matches('-').len());
    if out.is_empty() {
        fallback.to_string()
    } else {
        out
    }
}
