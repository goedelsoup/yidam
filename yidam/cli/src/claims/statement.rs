//! Where a statement begins and ends in a node's bytes.
//!
//! A tag marks a sentence, and the sentence is found here: what ends one, what a wrapped line
//! looks like, and which full stops end nothing. What a tag spells is `tags`' question.

/// The line `at` sits at the end of, and the one that follows it.
///
/// `at` is the index of a `\n`, so `at + 1` is always a char boundary and always in range.
fn line_before(text: &str, at: usize) -> &str {
    let from = text[..at].rfind('\n').map(|i| i + 1).unwrap_or(0);
    &text[from..at]
}

fn line_after(text: &str, at: usize) -> &str {
    let rest = &text[at + 1..];
    rest.split('\n').next().unwrap_or(rest)
}

/// One bare word usable as a YAML key: `description`, `state_share`, `note.2`.
fn is_key_token(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// `description: |`, `notes: >-` — the line that *opens* a block scalar and holds none of it.
///
/// The prose starts on the next line, so the break after this one ends a statement even
/// though what follows is ordinary wrapped prose. Without this arm a claim in the first
/// sentence of a `description:` block reaches back over the header and serves `class: gage
/// label: Riffle description: |` as part of what the corpus asserted.
fn is_block_scalar_header(line: &str) -> bool {
    line.trim().split_once(':').is_some_and(|(key, rest)| {
        is_key_token(key) && matches!(rest.trim(), "|" | "|-" | "|+" | ">" | ">-" | ">+")
    })
}

/// A list marker at the head of a line: `- `, `* `, `+ `.
///
/// **Numbered markers are not here, and were.** `1. ` is indistinguishable from a wrapped line
/// beginning with a year, and the corpora are full of sentences that end in one: reading the
/// marker cost 26 of 12,739 served claims, each truncated to the four digits and the stop —
/// *"adopted 29 September\n2023. [verified]"* served as `2023.`. Nothing is lost by leaving them
/// out, because `1. ` already ends the item above it as an ordinary full stop; the `1)` spelling
/// occurs in none of the seven corpora measured.
fn starts_with_list_marker(line: &str) -> bool {
    line.strip_prefix(['-', '*', '+'])
        .is_some_and(|rest| rest.starts_with(char::is_whitespace))
}

/// `key:` or `key: value` — the shape of a YAML mapping key.
///
/// A shape and not a fact: wrapped prose has it too, which is what [`continues_prose`] is for.
fn has_key_shape(line: &str) -> bool {
    line.split_once(':').is_some_and(|(key, rest)| {
        is_key_token(key) && (rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

/// A line's leading whitespace, in bytes.
///
/// Bytes rather than columns, and they are the same number here: YAML forbids a tab in
/// indentation, so every byte this counts is one space.
pub(super) fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// Whether the key-shaped `next` is a sentence wrapped onto this line rather than a new key.
///
/// **Prose wraps, and a wrapped line is often exactly the shape of a key.** Reading
/// `decades:` below as a key ends the statement at the wrap and serves the claim without its
/// subject:
///
/// ```text
///   The oats outlasted the horses by
///   decades: there were still 22,498 acres of them in 1954. [verified]
/// ```
///
/// That is the defect [`ends_statement`] was rewritten to remove — *a wrap column is not a
/// sentence length* — surviving in the one case where the break carries a colon with it.
/// Across sixteen derived corpora, 2,765 nodes and 16,297 served claims, **125 claims (0.77%)
/// are truncated this way**, and every repair is a claim getting longer: not one served claim
/// in the population loses text.
///
/// **Deleting the arm instead is not available.** It changes 1,559 of the 16,297 (9.57%),
/// nearly all by letting a statement run back over a real key — `class: gage label: Riffle
/// description: |` served as part of what the corpus asserted. So the job is to tell the two
/// apart, and the answer is that a wrapped line is known by **what stands above it and where**.
///
/// Ground truth for that is the YAML tokenizer, which says exactly which lines carry a real
/// key. Of 41,248 key-shaped lines in the population, **404 are not keys**; the two tests
/// below leave 35, and misread **no real key as prose**:
///
/// - **Structure above means structure here.** A sentence can only wrap onto this line if the
///   line above it was prose. A blank line, a key, a list item and a `#` comment are each a
///   line no sentence continues from. This alone takes 404 down to 31 — and calls 6,209 real
///   keys prose, because a key's predecessor is often a plain multi-line scalar.
/// - **A dedent is a key.** Block-scalar content is indented past the header that opened it,
///   so a line standing to the left of the one above it has left the block the prose was in.
///   That is what separates a wrap from `still_in_force:` returning to the mapping, and it
///   costs 4 of the 35: 31 to 35, and 6,209 real keys misread to none.
///
/// A third rule was measured and dropped: vetoing a predecessor that ends in `.`, `!` or `?`
/// on the ground that its sentence is already over. It is sound and it is redundant — the
/// scan in [`statement_around`] stops at that stop anyway — and it costs 19 of the 35 repairs
/// for no served claim either way.
///
/// The residue is 35 lines, and it is one shape: a paragraph that genuinely opens
/// `Sources: […]` or `Corollary: …`, below a blank line or below a display equation indented
/// further than it is. Both predecessors are the ones that say "structure", and a rule that
/// read them as prose would give back the 6,209.
fn continues_prose(prev: &str, next: &str) -> bool {
    let above = prev.trim();
    if above.is_empty()
        || has_key_shape(above)
        || starts_with_list_marker(above)
        || above.starts_with('#')
    {
        return false;
    }
    indent_of(next) >= indent_of(prev)
}

/// Whether `next` opens a new block rather than continuing the one above it.
///
/// **A heading, a table row and a block quote are deliberately not here.** They were, and
/// measurement removed them: across seven derived corpora the arm changed 12 of 12,739 served
/// claims, and in most of those it was wrong. A wrapped block quote prefixes *every* one of its
/// lines with `>`, and a wrapped comment every line with `#`, so those characters mark a
/// continuation at least as often as a start — the arm cut sentences in half mid-clause
/// (`> and equipment sufficient for all students…`). What made it nearly inert is that a real
/// heading or table almost always has a blank line above it, which the arm below already reads.
///
/// **`prev` is read, and only for the key arm.** A list marker is decidable from its own line;
/// a key is not. See [`continues_prose`].
fn starts_a_block(prev: &str, next: &str) -> bool {
    let line = next.trim_start();
    starts_with_list_marker(line) || (has_key_shape(line) && !continues_prose(prev, next))
}

/// Whether the stop at `at` is part of a word rather than the end of a sentence.
///
/// #562 recorded this residue as blocked: "fixing it means a word list." Measurement
/// overturned that. Across 18 derived corpora — 16,096 served claims — 179 statements were
/// truncated at a stop that ends no sentence, and **146 of the 179 (82%) are decidable from
/// the text alone**, no dictionary of English abbreviations required. Four rules, in the
/// order of how much each one bought:
///
/// - **A period between single letters is not a terminator.** `U.S.` and `A.B.L.E.` are
///   `(letter .)+`: the letter before the stop is single — its own predecessor is a stop —
///   so the stop closes the initialism, not the sentence. 129 of the 179, and it reads
///   `e.g.` and `i.e.` for free because the shape carries no case.
/// - **An ellipsis is not a terminator.** Three stops in a row are one mark; only the last
///   ever sees following whitespace, so two stops behind this one veto it. 21 of 179.
/// - **A stop inside a Markdown link target is not a terminator.** `](…/orc/3317.)` — the
///   stop lives inside `](…)`. A target contains no whitespace, so scanning back to the
///   nearest whitespace and finding `](` still open means the stop is part of the URL.
///   9 of 179, and the same argument holds for a `?` in a query string.
/// - **A single capital before the stop, and a capitalised word after it, is an initial in
///   a name.** `Saul E. Allen`. 6 of 179.
///
/// The remaining 14 — `Supp.`, `Jr.`, `No.`, `Corp.` — are short capitalised abbreviations
/// that **only a word list can tell from a sentence end, and there deliberately is none.**
/// A word list is English compiled into the binary and applied to every corpus in every
/// domain; it is wrong for the first corpus written in another register or another
/// language. That residue is 0.09% of all served claims, is pinned by a test below as a
/// recorded boundary, and stays.
fn stop_is_lexical(text: &str, at: usize) -> bool {
    let before = &text[..at];
    if text.as_bytes()[at] == b'.' {
        if before.ends_with("..") {
            return true;
        }
        let mut rev = before.chars().rev();
        let prev = rev.next();
        let second = rev.next();
        if prev.is_some_and(char::is_alphabetic) && second == Some('.') {
            return true;
        }
        if prev.is_some_and(char::is_uppercase)
            && second.is_none_or(|c| !c.is_alphanumeric())
            && text[at + 1..]
                .trim_start()
                .starts_with(|c: char| c.is_uppercase())
        {
            return true;
        }
    }
    // Backwards to the nearest whitespace: a `](` still open at the stop puts it inside a
    // link target. A `)` on the way closes any target the token opened.
    let bytes = before.as_bytes();
    let mut i = before.len();
    while i > 0 {
        match bytes[i - 1] {
            b')' => return false,
            b'(' if i >= 2 && bytes[i - 2] == b']' => return true,
            b if b.is_ascii_whitespace() => return false,
            _ => i -= 1,
        }
    }
    false
}

/// Where the sentence ends if the terminator at `at` ends one, and `None` if it does not.
///
/// A full stop only does when what follows it closes rather than continues. `agent-conduct.md)`
/// and `3.5` are one token each, and reading the dot inside them as a boundary starts a served
/// claim at `md) says it exists to catch …` — a fragment beginning mid-word. Rare while
/// statements were clipped at every line break, because a nearer `\n` usually won; common once
/// they are not.
///
/// Closing markup does not continue it. This prose ends emphasised sentences `**like this.**`
/// and parenthesised ones `(like this.)`, and a rule that demanded whitespace immediately after
/// the stop read a whole paragraph as one unterminated sentence — which is how a served claim
/// reached 1,586 characters before this arm existed.
///
/// And what follows is not the whole story: a stop that closes an abbreviation rather than a
/// sentence — `U.S. Census` — is followed by exactly the whitespace this test asks for. See
/// [`stop_is_lexical`] for the four shapes that veto it.
fn sentence_end(text: &str, at: usize) -> Option<usize> {
    let rest = &text[at + 1..];
    let trimmed = rest.trim_start_matches(['*', '_', '`', ')', ']', '"', '\'']);
    let closes = trimmed.chars().next().is_none_or(char::is_whitespace);
    (closes && !stop_is_lexical(text, at))
        // Past the markup, not merely past the stop: it closed the sentence before, and
        // leaving it in front of the next one serves `** The gauge is read weekly.`
        .then_some(at + 1 + (rest.len() - trimmed.len()))
}

/// Whether the line break at `at` ends the statement before it.
///
/// **A bare line break does not.** Corpus prose lives in `description: |` blocks and is hard
/// wrapped at whatever column its author writes to, so a `\n` inside a paragraph is a soft
/// wrap that no one chose the position of. Treating it as a sentence boundary — which this
/// did — truncated **8,565 of 14,250 claims (60%)** across twelve derived corpora to whatever
/// happened to fall on the tag's own line, and gave the same claim two different texts in two
/// nodes that wrapped it differently. The tell is in the shape of the old distribution: its
/// 95th percentile was 87 characters and its longest was 206, which is a wrap column and not
/// a sentence length.
///
/// What ends a statement is a **block** boundary, in the sense markdown already means: a blank
/// line, a new list item, a heading, a table row, a block quote, a new YAML key — or, looking
/// backwards, the block-scalar header that opened the block this statement is in.
///
/// **A new YAML key is not decidable from its own line**, because wrapped prose is shaped like
/// one, so the line above is read too. That is [`continues_prose`], and it is where the wrap
/// column was still deciding 125 of the population's claims after the rewrite above.
fn ends_statement(text: &str, at: usize) -> bool {
    let prev = line_before(text, at);
    if is_block_scalar_header(prev) {
        return true;
    }
    let next = line_after(text, at);
    next.trim_start().is_empty() || starts_a_block(prev, next)
}

/// Where the block containing `from` ends: the first line break that closes it, or the end
/// of the text.
///
/// **The bound a forward scan needs, in the same terms as the backward one.** A scanner that
/// crosses lines to find a construct's end has to stop somewhere, and an unbounded scan is a
/// worse bug than the line-scoped one it replaces: a single unbalanced `[` anywhere in a file
/// then blinds the scanner for everything below it, with the finding count going *down* as a
/// corpus grows. One derived corpus has exactly that, in quoted source text —
/// `as_written: "against 37 on the [Cupp"`.
///
/// The boundary is [`ends_statement`]'s, unchanged and for the same measured reasons, so a
/// construct may cross a soft wrap and may not cross into the next list item, YAML key or
/// paragraph. [`crate::cmd::lint::checks`] is the second caller.
pub(crate) fn block_end(text: &str, from: usize) -> usize {
    let mut at = from;
    while let Some(rel) = text[at..].find('\n') {
        let nl = at + rel;
        if ends_statement(text, nl) {
            return nl;
        }
        at = nl + 1;
    }
    text.len()
}

/// Drop what introduces a statement rather than being part of it.
///
/// The block boundary above stops *at* a list marker or a YAML key rather than skipping over
/// it, which is what makes it a boundary; both then have to come off the front.
/// One line of prose.
///
/// A statement that spans a wrapped paragraph carries the file's line breaks and its block
/// indentation, and neither is part of what the corpus asserted — without this the same
/// sentence wrapped at two columns is two different strings, which is the defect one layer
/// down from the one this function exists to fix.
pub(crate) fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending = false;
    for c in s.chars() {
        if c.is_whitespace() {
            pending = !out.is_empty();
        } else {
            if pending {
                out.push(' ');
            }
            pending = false;
            out.push(c);
        }
    }
    out
}

/// `out` less a list marker or YAML key at its front.
///
/// A suffix of `out`, uncollapsed, so a caller can tell how many bytes of the source the
/// lead-in took.
fn strip_lead_in(out: &str) -> &str {
    let out = match out.strip_prefix(['-', '*', '+']) {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start(),
        _ => out,
    };
    // A claim written on the same line as its YAML key — `description: Finding a node. [open]`
    // — starts at the line boundary, so the key comes with it. The key is not part of what
    // the corpus asserted. Stripped only for a real key: one token, no spaces, then `: `.
    let key_len = out
        .find(": ")
        .filter(|i| !out[..*i].contains(char::is_whitespace) && *i > 0);
    match key_len {
        Some(i) => out[i + 2..].trim(),
        None => out,
    }
}

/// The sentence a marker sits in, with the marker removed.
///
/// Two shapes occur and both are in the corpus. A tag usually *follows* a completed
/// sentence — `"…converted by a rating curve. [verified]"` — and sometimes sits inside one:
/// `"Whether the money and the vote are connected is `[open]`"`. Reading only the first
/// would truncate every mid-sentence claim to its opening clause.
///
/// See [`ends_statement`] for what a sentence is bounded by, which is not the line it is
/// written on.
///
/// Also returns where that sentence's words sit in `text` — see [`ServedClaim::wording`](super::serve::ServedClaim::wording).
pub(super) fn statement_around(
    text: &str,
    start: usize,
    end: usize,
) -> (String, [std::ops::Range<usize>; 2]) {
    // A tag is often written `[open]`, and *those* backticks belong to the marker rather than
    // to the sentence. Both sides are required before either is taken: a lone backtick before
    // the tag usually closes a code span — `the `reach` [verified]` — and eating it corrupts
    // the text. Where the pair is real, taking it is what uncovers the full stop underneath;
    // leaving it hidden made the sentence read as unterminated, and **191 of those 14,250
    // claims were served as the empty string** because the only thing after the last full stop
    // was the marker's own opening backtick.
    let wrapped = text[..start].ends_with('`') && text[end..].starts_with('`');
    let (start, end) = if wrapped {
        (start - 1, end + 1)
    } else {
        (start, end)
    };

    let before = text[..start].trim_end();
    // A terminator immediately before the marker belongs to the claim's own sentence, so the
    // search for where that sentence began has to start behind it.
    //
    // **Under closing markup too.** This prose ends emphasised sentences `**like this.**`, and
    // reading only the last byte of `before` called them unterminated — so the scan looked for
    // the sentence's start *behind* a full stop it had already passed, landed just after the
    // `**`, and returned nothing. 68 of 14,250 real claims came back as the empty string.
    let stem = before
        .trim_end_matches(['*', '_', '`', ')', ']', '"', '\''])
        .trim_end();
    let terminated = stem.ends_with(['.', '!', '?']);
    // Only the *search* starts behind the stop. The text keeps the markup that closed it, or a
    // statement opening `**` would be served without the `**` that shuts it.
    let head_end = if terminated {
        stem.len() - 1
    } else {
        before.len()
    };
    let head_start = text[..head_end]
        .char_indices()
        .rev()
        .find_map(|(i, c)| match c {
            '.' | '!' | '?' => sentence_end(text, i),
            '\n' if ends_statement(text, i) => Some(i + 1),
            _ => None,
        })
        .unwrap_or(0);
    let head = &text[head_start..before.len()];
    let mut out = head.trim().to_string();
    let mut tail = end..end;
    if !terminated {
        let stop = text[end..]
            .char_indices()
            .find_map(|(i, c)| match c {
                '.' | '!' | '?' => sentence_end(text, end + i).map(|e| e - end),
                '\n' if ends_statement(text, end + i) => Some(i + 1),
                _ => None,
            })
            .unwrap_or(text.len() - end);
        out.push_str(&text[end..end + stop]);
        tail = end..end + stop;
    }
    let full = out.trim();
    let kept = strip_lead_in(full);
    // Where the words are in `text`: the head less its lead-in, and the rest of the sentence
    // when the marker sat inside it. The marker itself is in neither.
    let words = head_start + (head.len() - head.trim_start().len()) + (full.len() - kept.len());
    let wording = [words.min(before.len())..before.len(), tail];
    (collapse_whitespace(kept), wording)
}

#[cfg(test)]
mod tests {
    use super::super::serve::claims_in_node;
    use super::*;

    /// A tag written mid-sentence carries the whole sentence, not the half before it.
    #[test]
    fn a_mid_sentence_tag_keeps_the_rest_of_the_sentence() {
        let c = claims_in_node(
            "description: |\n  Whether the two are connected is `[open]` and nobody has checked.\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert!(
            c[0].text.contains("nobody has checked"),
            "truncated at the tag: {:?}",
            c[0].text
        );
    }

    /// **A line break inside a paragraph is a soft wrap and not a sentence end.**
    ///
    /// The case the whole rule exists for. Corpus prose is hard wrapped, so before this the
    /// served text was whatever fell on the tag's own line — here, four words of a
    /// twenty-word sentence. Measured across twelve derived corpora, 8,565 of 14,250 claims
    /// were cut this way.
    #[test]
    fn a_claim_wrapped_across_lines_is_served_whole() {
        let c = claims_in_node(
            "description: |\n  The journal prints the whole membership beside both tallies, so the\n  \
             figure is computed rather than supplied. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The journal prints the whole membership beside both tallies, so the figure is \
             computed rather than supplied."
        );
    }

    /// The same claim, wrapped at two different columns, is the same text.
    ///
    /// This is the property that made claim *text* unusable as an identity — see RFC-0008 —
    /// and the one a rule keyed on line breaks cannot have.
    #[test]
    fn where_the_line_breaks_fall_does_not_change_the_claim() {
        let early = claims_in_node(
            "description: |\n  The reach is regulated and the gauge\n  is read weekly. [verified]\n",
            &[],
        );
        let late = claims_in_node(
            "description: |\n  The reach is regulated\n  and the gauge is read weekly. [verified]\n",
            &[],
        );
        assert_eq!(early[0].text, late[0].text, "wrapping changed the claim");
        assert_eq!(
            early[0].text,
            "The reach is regulated and the gauge is read weekly."
        );
    }

    /// A statement stops at the block above it, and never reaches into a sibling key.
    ///
    /// `description: |` holds none of the prose it opens, so the break after it bounds the
    /// first sentence of the block. Without that arm the first claim in every node reached
    /// back over the header and served the node's scalar fields as part of the assertion.
    #[test]
    fn a_statement_does_not_reach_past_the_key_that_opened_it() {
        let c = claims_in_node(
            "class: gage\nlabel: Riffle station\ndescription: |\n  A gauge sits at the riffle. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "A gauge sits at the riffle.");
    }

    /// A blank line ends a statement.
    ///
    /// **One boundary only.** An earlier version of this test put a blank line *and* a list
    /// marker in front of the claim, so either arm could bound it and neither was pinned:
    /// disabling one on purpose left the test green. The paragraph below is ordinary prose,
    /// so the blank line is the only thing that can stop the scan.
    #[test]
    fn a_blank_line_ends_a_statement() {
        let c = claims_in_node(
            "description: |\n  An earlier paragraph runs on\n  for two lines\n\n  the gauge sits at the riffle [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the gauge sits at the riffle");
    }

    /// A new list item ends the one above it, and the marker is not part of what was
    /// asserted. No blank line here, so the item boundary is the only one available.
    #[test]
    fn a_list_item_ends_the_item_above_it() {
        let c = claims_in_node(
            "description: |\n  - an earlier item with no full stop\n  - the gauge sits at the riffle [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the gauge sits at the riffle");
    }

    /// **A colon in prose is not a key.** `for that is simple: nobody funds…` splits on a colon
    /// like any YAML line does, and a rule that took the left half for a key would end the
    /// statement there — cutting a sentence in half at a piece of ordinary punctuation. What
    /// distinguishes them is that a key is one bare token.
    #[test]
    fn a_colon_in_prose_does_not_end_a_statement() {
        let c = claims_in_node(
            "description: |\n  The gauge is read weekly and the reason\n  for that is simple: nobody funds a second visit. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The gauge is read weekly and the reason for that is simple: nobody funds a second visit."
        );
    }

    /// **A wrapped prose line beginning `word:` is not a key**, and reading it as one served
    /// this claim without its subject — `there were still 22,498 acres of them in 1954`, with
    /// *the oats* on the line above. 125 of 16,297 claims in sixteen corpora were cut here.
    ///
    /// The fixture is the shape and not merely the text: the line above `decades:` is prose
    /// that stops mid-clause, and no rule that reads `decades:` alone can tell it from a key.
    #[test]
    fn a_wrapped_line_beginning_with_a_word_and_a_colon_is_not_a_key() {
        let c = claims_in_node(
            "description: |\n  The oats outlasted the horses by\n  decades: there were still 22,498 acres of them in 1954. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The oats outlasted the horses by decades: there were still 22,498 acres of them in 1954."
        );
    }

    /// The counterweight, and the one the arm exists for: a key standing to the *left* of the
    /// prose above it has left the block, so it still ends the statement.
    ///
    /// Without this the fix above misreads 6,209 real keys as wrapped prose, and a served
    /// claim runs back over the structure of the node it came from.
    #[test]
    fn a_key_that_dedents_out_of_a_block_still_ends_it() {
        let c = claims_in_node(
            "properties:\n  finding: |\n    the reach is regulated and the gauge is read\n    weekly by the district [verified]\n  standing: open\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "the reach is regulated and the gauge is read weekly by the district"
        );
    }

    /// A key is a key below anything that is **not** prose: a blank line, another key, a list
    /// item, a comment.
    ///
    /// Each of the four is load-bearing, and what each is worth was measured over the
    /// population's 41,248 key-shaped lines by asking a YAML tokenizer which of them carry a
    /// real key. Dropping one arm misreads that many real keys as wrapped prose:
    ///
    /// | arm | real keys misread without it |
    /// |---|---|
    /// | another key above | 20,974 |
    /// | a list item above | 12,219 — a `- target:` item's own `relationship:` |
    /// | a blank line above | 207 |
    /// | a comment above | 2 |
    ///
    /// **Pinned at the boundary and not through a served claim**, because the mistake each
    /// one prevents is at a break no marker sits near: every one of these fixtures serves the
    /// same claim under a rule that gets the boundary wrong, and a test that passes under
    /// both rules pins neither.
    #[test]
    fn a_key_is_a_key_below_anything_that_is_not_prose() {
        for (above, text, key) in [
            (
                "a key",
                "first: a gauge sits at the riffle\nsecond: the reach is regulated\n",
                "\nsecond:",
            ),
            (
                "a list item",
                "links:\n  - target: ../place/lima.yml\n    relationship: nested-in\n",
                "\n    relationship:",
            ),
            (
                "a blank line",
                "description: |\n  the reach is regulated\n\nproperties:\n",
                "\nproperties:",
            ),
            (
                "a comment",
                "properties:\n  # `measured` names the property that carries the total.\n  property: measured\n",
                "\n  property:",
            ),
        ] {
            let at = text.find(key).unwrap();
            assert!(
                ends_statement(text, at),
                "a key below {above} did not end the statement above it"
            );
        }

        // And the counterexample the four are held against: the same key shape, at the same
        // indent, below prose — a wrap, and not a boundary.
        let wrapped = "properties:\n  the total is carried by the\n  property: measured\n";
        let at = wrapped.find("\n  property").unwrap();
        assert!(!ends_statement(wrapped, at));
    }

    /// A sibling key ends the value above it. Neither line carries a full stop, so the key is
    /// the only boundary in reach.
    #[test]
    fn a_sibling_key_ends_the_value_above_it() {
        let c = claims_in_node(
            "first: a gauge sits at the riffle\nsecond: the reach is regulated [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the reach is regulated");
    }

    /// **A backticked tag after a completed sentence used to serve nothing at all.**
    ///
    /// The opening backtick hid the full stop, so the statement read as unterminated and the
    /// text became everything after the previous stop — which was the backtick, and then
    /// nothing. 191 of 14,250 real claims were served as the empty string.
    #[test]
    fn a_backticked_tag_after_a_sentence_serves_the_sentence() {
        let c = claims_in_node("description: The reach is regulated. `[verified]`\n", &[]);
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "The reach is regulated.");
    }

    /// Both sides or neither: a lone backtick before the tag is closing a code span, and
    /// taking it corrupts the text rather than uncovering a full stop.
    ///
    /// The second case is the one that pins the rule. In the first the backtick is a word
    /// away from the tag and no rule would reach it; in the second it is flush against the
    /// marker, which is exactly where a one-sided rule would eat it.
    #[test]
    fn a_code_span_ending_beside_a_tag_keeps_its_backtick() {
        let spaced = claims_in_node("description: The `reach` is regulated [verified]\n", &[]);
        assert_eq!(spaced.len(), 1, "{spaced:#?}");
        assert_eq!(spaced[0].text, "The `reach` is regulated");

        let flush = claims_in_node("description: The gauge reads `stage`[verified] here\n", &[]);
        assert_eq!(flush.len(), 1, "{flush:#?}");
        assert_eq!(flush[0].text, "The gauge reads `stage` here");
    }

    /// **A sentence that ends under emphasis is terminated.**
    ///
    /// `…for seventy years.** [inference]` does not end with a stop as its last byte, so the
    /// scan treated it as mid-sentence and looked for its start *behind* the stop it had
    /// already passed — landing just after the `**` and serving nothing. 68 of 14,250 claims
    /// in twelve corpora came back empty this way.
    #[test]
    fn a_sentence_ending_under_emphasis_is_terminated() {
        let c = claims_in_node(
            "description: |\n  The gauge is read weekly. **A place and its corporation can carry\n  different names for seventy years.** [inference]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "**A place and its corporation can carry different names for seventy years.**"
        );
    }

    /// A numbered item is bounded by its own full stop rather than by a marker rule — which is
    /// why there is no marker rule for it.
    #[test]
    fn a_numbered_list_item_ends_the_item_above_it() {
        let c = claims_in_node(
            "description: |\n  1. an earlier item\n  2. the gauge sits at the riffle [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "the gauge sits at the riffle");
    }

    /// **A year at the head of a wrapped line is not a numbered list.**
    ///
    /// `2023. ` matches `<digits>. ` exactly, and reading it as a marker truncated 26 of the
    /// 12,739 claims in seven corpora to the year and its full stop. The sentence below is the
    /// shape that did it: a date carried onto the next line by the wrap, with the tag after it.
    #[test]
    fn a_year_ending_a_wrapped_line_is_not_a_list_marker() {
        let c = claims_in_node(
            "description: |\n  The district votes under the map now in force, adopted 29 September\n  2023. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The district votes under the map now in force, adopted 29 September 2023."
        );
    }

    /// A dot inside a token is not a sentence end, and a dot under closing markup is.
    #[test]
    fn a_terminator_is_read_by_what_follows_it() {
        let filename = claims_in_node(
            "description: |\n  The rule in agent-conduct.md says so, and this corpus follows it. [verified]\n",
            &[],
        );
        assert!(
            filename[0].text.starts_with("The rule in"),
            "started mid-token: {:?}",
            filename[0].text
        );

        let emphasised = claims_in_node(
            "description: |\n  **The earlier finding stands.** The gauge is read weekly. [verified]\n",
            &[],
        );
        assert_eq!(
            emphasised[0].text, "The gauge is read weekly.",
            "a stop under `**` did not end the sentence before it"
        );
    }

    /// **An initialism's period does not end a sentence.** `U.S.` is `(letter .)+`, and its
    /// last stop is followed by exactly the whitespace a terminator wants — so before this
    /// rule the claim below served as `Census count of each district.` 129 of the 179 false
    /// terminators measured across 18 corpora were this one shape.
    #[test]
    fn an_initialisms_period_does_not_end_a_sentence() {
        let c = claims_in_node(
            "description: |\n  Funding follows the U.S. Census count of each district. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "Funding follows the U.S. Census count of each district."
        );

        let long = claims_in_node(
            "description: |\n  The A.B.L.E. account shields the deposit from the asset test. [verified]\n",
            &[],
        );
        assert_eq!(
            long[0].text, "The A.B.L.E. account shields the deposit from the asset test.",
            "an initialism longer than two letters was read as a sentence end"
        );
    }

    /// **An ellipsis is not a terminator.** Three stops are one mark: only the last of them
    /// sees whitespace, and reading it as a full stop served the claim below from
    /// `exclusive` onward — the elision itself became a sentence boundary.
    #[test]
    fn an_ellipsis_is_not_a_terminator() {
        let c = claims_in_node(
            "description: |\n  The boundary of a county ... exclusive of islands follows the shore. [open]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "The boundary of a county ... exclusive of islands follows the shore."
        );
    }

    /// **A stop inside a Markdown link target is not a terminator.** A target holds no
    /// whitespace, so a stop with `](` still open behind it is part of the URL — here a
    /// statute path that ends in its own citation dot, which the whitespace test alone
    /// read as a sentence end and served `for the amounts.` as the whole claim.
    #[test]
    fn a_stop_inside_a_link_target_is_not_a_terminator() {
        let c = claims_in_node(
            "description: |\n  See [the funding statute](https://codes.ohio.gov/orc/3317.) for the amounts. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(
            c[0].text,
            "See [the funding statute](https://codes.ohio.gov/orc/3317.) for the amounts."
        );
    }

    /// **An initial in a personal name is not a terminator.** A single capital before the
    /// stop and a capitalised word after it — `Saul E. Allen` — is the one shape where a
    /// name reads as a sentence end, and it served `Allen sponsored the amendment.`
    #[test]
    fn an_initial_in_a_name_is_not_a_terminator() {
        let c = claims_in_node(
            "description: |\n  Senator Saul E. Allen sponsored the amendment. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "Senator Saul E. Allen sponsored the amendment.");
    }

    /// **A short capitalised abbreviation still ends the sentence, and that is the recorded
    /// boundary.** `Supp.` and `No.` are multi-letter, lowercase after their capital, and
    /// followed by whitespace — every structural rule passes them by, and only a word list
    /// could catch them. There deliberately is none: a list of English abbreviations
    /// compiled into the binary is wrong for the first corpus in another language or
    /// register, and this residue is 14 of 16,096 served claims (0.09%). This test pins the
    /// truncation so the boundary is a decision, not a surprise; whoever changes the served
    /// text below is adding the word list and owes the argument #568 asked for.
    #[test]
    fn a_short_abbreviations_stop_still_ends_the_sentence() {
        let c = claims_in_node(
            "description: |\n  The rate table sits in Supp. No. 4 of the code. [verified]\n",
            &[],
        );
        assert_eq!(c.len(), 1, "{c:#?}");
        assert_eq!(c[0].text, "4 of the code.");
    }
}
