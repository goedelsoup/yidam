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

#[cfg(test)]
mod tests {
    use super::*;

    /// What each caller passes, in the order of the table's columns: `backfill`'s record names,
    /// `source` and `import notes`' entry and node names, `gather`'s question files,
    /// `migrate`'s record stems, and `phase`'s suggested branch name.
    const CALLERS: [(Cap, &str); 5] = [
        (Cap::Hard(40), "untitled"),
        (Cap::Word(60), ""),
        (Cap::None, "key"),
        (Cap::None, ""),
        (Cap::None, ""),
    ];

    /// Each input, and what the five functions this replaced answered for it, printed from them
    /// before they were deleted (#2703). These name files and branches that already exist, so a
    /// row that changes is a file some repository can no longer find.
    ///
    /// The commit before the deletion compared the one function with each of the five over
    /// 44,731 generated strings; this is what stays of that comparison.
    const TABLE: &[(&str, [&str; 5])] = &[
        (
            "",
            [
                "untitled",
                "",
                "key",
                "",
                "",
            ],
        ),
        (
            " ",
            [
                "untitled",
                "",
                "key",
                "",
                "",
            ],
        ),
        (
            "???",
            [
                "untitled",
                "",
                "key",
                "",
                "",
            ],
        ),
        (
            "--- / ---",
            [
                "untitled",
                "",
                "key",
                "",
                "",
            ],
        ),
        (
            "Hello, World!",
            [
                "hello-world",
                "hello-world",
                "hello-world",
                "hello-world",
                "hello-world",
            ],
        ),
        (
            "establish: A/B testing!",
            [
                "establish-a-b-testing",
                "establish-a-b-testing",
                "establish-a-b-testing",
                "establish-a-b-testing",
                "establish-a-b-testing",
            ],
        ),
        (
            "  --Leading and trailing--  ",
            [
                "leading-and-trailing",
                "leading-and-trailing",
                "leading-and-trailing",
                "leading-and-trailing",
                "leading-and-trailing",
            ],
        ),
        (
            "snake_case and CamelCase",
            [
                "snake-case-and-camelcase",
                "snake-case-and-camelcase",
                "snake-case-and-camelcase",
                "snake-case-and-camelcase",
                "snake-case-and-camelcase",
            ],
        ),
        (
            "Ünï cödé",
            [
                "n-c-d",
                "n-c-d",
                "n-c-d",
                "n-c-d",
                "n-c-d",
            ],
        ),
        (
            "日本語",
            [
                "untitled",
                "",
                "key",
                "",
                "",
            ],
        ),
        (
            "naïve café №9",
            [
                "na-ve-caf-9",
                "na-ve-caf-9",
                "na-ve-caf-9",
                "na-ve-caf-9",
                "na-ve-caf-9",
            ],
        ),
        (
            "θ_H,ref",
            [
                "h-ref",
                "h-ref",
                "h-ref",
                "h-ref",
                "h-ref",
            ],
        ),
        (
            "a😀b\nc\td",
            [
                "a-b-c-d",
                "a-b-c-d",
                "a-b-c-d",
                "a-b-c-d",
                "a-b-c-d",
            ],
        ),
        (
            "v0.38.0",
            [
                "v0-38-0",
                "v0-38-0",
                "v0-38-0",
                "v0-38-0",
                "v0-38-0",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-yyy",
            ],
        ),
        (
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx!",
            [
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            ],
        ),
        (
            "The quick brown fox jumps over the lazy dog and then keeps on running far away",
            [
                "the-quick-brown-fox-jumps-over-the-lazy",
                "the-quick-brown-fox-jumps-over-the-lazy-dog-and-then-keeps",
                "the-quick-brown-fox-jumps-over-the-lazy-dog-and-then-keeps-on-running-far-away",
                "the-quick-brown-fox-jumps-over-the-lazy-dog-and-then-keeps-on-running-far-away",
                "the-quick-brown-fox-jumps-over-the-lazy-dog-and-then-keeps-on-running-far-away",
            ],
        ),
        (
            "a b c d e f g h i j k l m n o p q r s t u v w x y z a b c d e f g h i j k l m n o p",
            [
                "a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p-q-r-s-t",
                "a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p-q-r-s-t-u-v-w-x-y-z-a-b-c-d",
                "a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p-q-r-s-t-u-v-w-x-y-z-a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p",
                "a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p-q-r-s-t-u-v-w-x-y-z-a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p",
                "a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p-q-r-s-t-u-v-w-x-y-z-a-b-c-d-e-f-g-h-i-j-k-l-m-n-o-p",
            ],
        ),
    ];

    #[test]
    fn every_caller_gets_the_name_it_always_got() {
        for (text, answers) in TABLE {
            for ((cap, fallback), answer) in CALLERS.iter().zip(answers) {
                assert_eq!(slug(text, *cap, fallback), *answer, "{text:?} {cap:?}");
            }
        }
    }

    /// The table holds each case the cuts turn on: a run and a separator at, one short of and
    /// one past each cap.
    #[test]
    fn the_table_reaches_both_sides_of_each_cap() {
        for cap in [40, 60] {
            for len in [cap - 1, cap, cap + 1] {
                let run = "x".repeat(len);
                assert!(TABLE.iter().any(|(text, _)| *text == run), "{len}");
            }
            for len in [cap - 1, cap] {
                let spaced = format!("{} yyy", "x".repeat(len));
                assert!(TABLE.iter().any(|(text, _)| *text == spaced), "{len}");
            }
        }
    }

    /// Whatever goes in, what comes out is a name: lowercase letters, digits and single `-`s,
    /// none at either end, and no longer than the cap.
    #[test]
    fn a_slug_is_a_name_within_its_cap() {
        let pieces = ["a", "B", "9", " ", "-", "_", "/", "é", "日", "\n"];
        let mut state = 0x2703_2703_2703_2703u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..2_000 {
            let len = next() % 140;
            let text: String = (0..len)
                .map(|_| pieces[(next() % pieces.len() as u64) as usize])
                .collect();
            for (cap, most) in [
                (Cap::None, usize::MAX),
                (Cap::Hard(40), 40),
                (Cap::Word(60), 60),
            ] {
                let out = slug(&text, cap, "");
                assert!(out.len() <= most, "{text:?} {cap:?} {out}");
                assert!(!out.starts_with('-') && !out.ends_with('-') && !out.contains("--"));
                assert!(out
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
            }
        }
    }
}
