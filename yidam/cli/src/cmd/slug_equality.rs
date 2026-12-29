//! #2703, the proof before the deletion: `crate::slug::slug` against each of the five functions
//! it replaces, over a generated set. The next commit deletes the five and this file, and pins
//! the table this prints beside the one function.

use super::{backfill, gather, migrate, phase, source};
use crate::slug::{slug, Cap};

/// Strings built to disagree with a careless rewrite: every short string over an alphabet of
/// letters, digits, separators and non-ASCII; runs and words that end just short of, at and
/// just past each cap; and a seeded spread of long ones.
fn generated() -> Vec<String> {
    const PIECES: [&str; 12] = [
        "a",
        "B",
        "9",
        " ",
        "-",
        "_",
        "/",
        "!",
        "é",
        "日",
        "\u{1f600}",
        "\n",
    ];
    let mut out = vec![String::new()];
    // Every string of up to four pieces.
    let mut last = vec![String::new()];
    for _ in 0..4 {
        last = last
            .iter()
            .flat_map(|s| PIECES.iter().map(move |p| format!("{s}{p}")))
            .collect();
        out.extend(last.iter().cloned());
    }
    // At and around each cap: one run, and words of every length whose `-` lands there.
    for cap in [40usize, 60] {
        for len in cap - 2..=cap + 2 {
            let run = "x".repeat(len);
            out.push(run.clone());
            for (lead, trail) in [("", ""), ("-", ""), ("", "-"), ("  ", "!!"), ("é", "日")] {
                out.push(format!("{lead}{run}{trail}"));
                out.push(format!("{lead}{run}{trail}tail"));
            }
            for word in 1..=len {
                let words = format!("{} ", "w".repeat(word)).repeat(len / word + 2);
                out.push(words.clone());
                out.push(format!("{}{}", "x".repeat(len - word), words));
                out.push(format!(" {words}"));
                out.push(words.replace(' ', " — "));
            }
        }
    }
    // A seeded spread, long enough to pass both caps.
    let mut state = 0x2703_2703_2703_2703u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..20_000 {
        let len = next() % 140;
        out.push(
            (0..len)
                .map(|_| PIECES[(next() % PIECES.len() as u64) as usize])
                .collect(),
        );
    }
    out
}

/// #2703: before any of the five is deleted, the one function gives each caller's answer
/// for every generated input.
#[test]
fn the_one_function_is_each_of_the_five_it_replaces() {
    let inputs = generated();
    assert!(inputs.len() > 40_000, "{}", inputs.len());
    for text in &inputs {
        assert_eq!(
            slug(text, Cap::Hard(40), "untitled"),
            backfill::slugify(text),
            "backfill {text:?}"
        );
        assert_eq!(
            slug(text, Cap::Word(60), ""),
            source::slug(text),
            "source {text:?}"
        );
        assert_eq!(
            slug(text, Cap::None, "key"),
            gather::slug(text),
            "gather {text:?}"
        );
        assert_eq!(
            slug(text, Cap::None, ""),
            migrate::slug(text),
            "migrate {text:?}"
        );
        assert_eq!(
            slug(text, Cap::None, ""),
            phase::kebab(text),
            "phase {text:?}"
        );
    }
}

/// The table the next commit pins, printed from the five old functions.
#[test]
#[ignore = "prints the table; run with --ignored --nocapture"]
fn print_the_table() {
    for text in TABLE_INPUTS {
        println!(
            "ROW ({:?}, {:?}, {:?}, {:?}, {:?}, {:?}),",
            text,
            backfill::slugify(text),
            source::slug(text),
            gather::slug(text),
            migrate::slug(text),
            phase::kebab(text)
        );
    }
}

const TABLE_INPUTS: &[&str] = &[
    "",
    " ",
    "???",
    "--- / ---",
    "Hello, World!",
    "establish: A/B testing!",
    "  --Leading and trailing--  ",
    "snake_case and CamelCase",
    "Ünï cödé",
    "日本語",
    "naïve café №9",
    "θ_H,ref",
    "a\u{1f600}b\nc\td",
    "v0.38.0",
    // 39, 40 and 41 characters in one run.
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    // A separator as the 40th character, and as the 41st.
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
    // 59, 60 and 61 characters in one run.
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
    // A separator as the 60th character, as the 61st, and 60 characters then a separator at the end.
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx yyy",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx!",
    "The quick brown fox jumps over the lazy dog and then keeps on running far away",
    "a b c d e f g h i j k l m n o p q r s t u v w x y z a b c d e f g h i j k l m n o p",
];
