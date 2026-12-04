//! The fold two names are compared by: a label against a label (`label-shared`, #1911), and an
//! alias against a label, a slug, a class name or another alias (RFC-0076). One function, so the
//! two questions cannot get two answers.

/// Prose punctuation that separates words and tells no two labels apart.
const SEPARATORS: &[char] = &[
    ',', ';', ':', '!', '"', '(', ')', '[', ']', '{', '}', '/', '_', '\u{201C}', '\u{201D}',
];

/// A full stop, an apostrophe, or a single quote: `.`, `'`, `‘`, `’`. Dropped, and not read as
/// a space, because inside a name it joins: `U.A.W.` is `UAW` and `O'Brien` is `OBrien`. This is
/// the rule RFC-0076 §2 states for an alias, and a label and an alias are compared by this one
/// function. Around a word, as a quote or a closing stop, dropping and spacing give one answer.
const DROPPED: &[char] = &['.', '\'', '\u{2018}', '\u{2019}'];

/// A hyphen or dash: `-`, `‐`, `‑`, `–`, `—`. Not U+2212, which is only ever a minus sign.
const HYPHENS: &[char] = &['-', '\u{2010}', '\u{2011}', '\u{2013}', '\u{2014}'];

/// A label as `label-shared` compares it, and an alias as the alias checks do: lowercased, a full stop or apostrophe dropped, and
/// other prose punctuation and runs of whitespace read as one space.
///
/// **Keep by default, fold a short named set** (#1911). The obvious fold drops everything that
/// is not a letter or a digit, and measured over 11,372 instances in 19 corpora it invents four
/// pairs and finds none: two labels that differ only by `+` against `−`, and two that differ
/// only by a superscript. Those are opposite effects and different quantities, so a fold that
/// equates them reports the corpus's most careful distinctions as its duplicates. Every
/// character this function does not name is therefore kept:
///
/// - a letter or digit of any script, superscripts included;
/// - `+` and `−`, and a hyphen or dash that is not between two letters or digits, which is
///   where a sign sits;
/// - a `.` or `,` between two digits, so `1.5` is not `15`;
/// - every other symbol (`=`, `%`, `°`, `&`), and a `?`, so an open question (`? Label`) never
///   pairs with the node it asks about.
///
/// What is folded is what two people typing one name disagree about: case, the full stop after
/// `Inc` or inside an initialism, an apostrophe, a comma, straight against typographic quotes,
/// and a hyphen against a space inside a compound. A stop or apostrophe is dropped where the
/// rest become a space (see [`DROPPED`]), so `O'Brien` is `OBrien` and is not `O Brien`. No
/// Unicode normalisation is applied, so a composed and a decomposed accent are two labels; the
/// cost is a pair this check misses, never one it invents.
pub(crate) fn fold_label(label: &str) -> String {
    let chars: Vec<char> = label.to_lowercase().chars().collect();
    let around = |i: usize, is: fn(&char) -> bool| {
        i.checked_sub(1).and_then(|p| chars.get(p)).is_some_and(is)
            && chars.get(i + 1).is_some_and(is)
    };
    let mut out = String::with_capacity(label.len());
    for (i, &c) in chars.iter().enumerate() {
        let in_a_number = (c == '.' || c == ',') && around(i, |c| c.is_numeric());
        if DROPPED.contains(&c) && !in_a_number {
            continue;
        }
        let separates = if c.is_whitespace() {
            true
        } else if HYPHENS.contains(&c) {
            around(i, |c| c.is_alphanumeric())
        } else {
            SEPARATORS.contains(&c) && !in_a_number
        };
        if !separates {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What two people typing one name disagree about is folded.
    #[test]
    fn case_and_prose_punctuation_fold() {
        assert_eq!(
            fold_label("Lima-Locomotive Works, Inc."),
            "lima locomotive works inc"
        );
        assert_eq!(
            fold_label("  lima   locomotive works inc "),
            "lima locomotive works inc"
        );
        assert_eq!(fold_label("O’Brien (elder)"), fold_label("o'brien elder"));
        assert_eq!(fold_label("1990–1995"), fold_label("1990-1995"));
    }

    /// RFC-0076 §2: a full stop or an apostrophe is dropped, so it joins what it sits between.
    /// Any other separator is a space, and a character that is not a separator is kept, so
    /// `AT&T` is neither `ATT` nor `AT T`.
    #[test]
    fn a_full_stop_and_an_apostrophe_join_what_they_sit_between() {
        assert_eq!(fold_label("U.A.W."), "uaw");
        assert_eq!(fold_label("U.A.W. Local 12"), fold_label("UAW local 12"));
        assert_eq!(fold_label("O'Brien"), fold_label("OBrien"));
        assert_eq!(fold_label("O’Brien"), fold_label("obrien"));
        assert_ne!(fold_label("O'Brien"), fold_label("O Brien"));
        assert_eq!(fold_label("the ‘old’ mill"), fold_label("The old mill."));
        assert_ne!(fold_label("AT&T"), fold_label("ATT"));
        assert_ne!(fold_label("AT&T"), fold_label("AT T"));
    }

    /// The two hazards measured in #1911: a crude fold equates a positive effect with a
    /// negative one, and a squared quantity with the quantity.
    #[test]
    fn a_sign_and_a_superscript_are_kept() {
        assert_ne!(fold_label("e = +0.02"), fold_label("e = −0.02"));
        assert_ne!(fold_label("e = -0.02"), fold_label("e = 0.02"));
        assert_ne!(fold_label("e = –0.02"), fold_label("e = 0.02"));
        assert_ne!(fold_label("Spearman ρ²"), fold_label("Spearman ρ"));
        assert_ne!(fold_label("R2"), fold_label("R"));
    }

    /// A separator between two digits is part of the number.
    #[test]
    fn a_decimal_point_and_a_thousands_comma_are_kept() {
        assert_ne!(fold_label("1.5 cfs"), fold_label("15 cfs"));
        assert_ne!(fold_label("1,000"), fold_label("1 000"));
        assert_eq!(fold_label("Rule 4."), fold_label("rule 4"));
    }

    /// An open question's `?` is kept, so it does not pair with the node it asks about.
    #[test]
    fn a_question_does_not_fold_onto_its_subject() {
        assert_ne!(fold_label("? Traversal"), fold_label("Traversal"));
        assert_eq!(fold_label("?  traversal"), fold_label("? Traversal"));
    }

    #[test]
    fn punctuation_alone_folds_to_nothing() {
        assert_eq!(fold_label(" ... "), "");
        assert_eq!(fold_label(""), "");
    }

    // ── label-shared: instances ───────────────────────────────────────────────
}
