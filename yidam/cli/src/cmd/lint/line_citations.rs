//! Citations that name a line, and whether the line still says it.
//!
//! `broken-prose-link` resolves a link's file and deliberately drops the anchor: a
//! `#some-heading` fragment is a rendering concern, and headings are not ours to verify.
//! `#L42` is one character away and a different thing entirely — it names a line range in
//! a file this repository owns, it moves whenever anything above it is edited, and it is
//! decidable. The two were treated as one, and the result was documented in #563: twelve
//! constitution citations in four RFCs were stale at once, off by the length of a
//! blockquote added long after they were written, and two of them briefly pointed at text
//! written *that morning* as if it were the passage they were arguing about. Nothing went
//! red at any point.
//!
//! Four checks, one partition — every line citation lands in exactly one, and which one it
//! lands in is decided by what the document says about the target beside the link:
//!
//! - **`dead-line-citation`** — the range is past the end of the file, backwards, or
//!   entirely blank. The cheapest strength, and the only one an unanchored citation gets.
//! - **`slid-line-citation`** — the document quotes the passage beside the citation, and
//!   the quoted words do not appear in the cited lines. This is the strength worth having:
//!   a citation that slid ten lines still lands on *some* text, and only the quote can
//!   tell that it is the wrong text.
//! - **`citation-label-not-cited`** — nothing quotes the passage, but the label names a
//!   symbol — `[`unknown-class`](checks.rs#L749)`, the house form for citing code — and the
//!   cited lines do not say it. The weaker anchor, read only where there is no quote.
//! - **`unverified-line-citation`** — neither anchor is present, so nothing beyond
//!   existence can be checked. Reported rather than passed, at Info, because a reader
//!   meeting `file.rs:42` will assume somebody verified it and nobody can.
//!
//! A fifth check stands outside that partition because it never opens the target file.
//! The house style states the range twice — `[`file.rs:12-19`](../file.rs#L12-L19)` — and
//! **`citation-range-stated-twice`** holds the two copies to each other. A citation in the
//! house style writes both, and nothing had ever read the left-hand one, so half a
//! repair would have shipped silently (#622).
//!
//! # The anchor, and why the label is one
//!
//! A quote is the strong anchor and a citation need not carry one: a
//! citation that quotes nothing was, for as long as that was the whole story, checked for
//! existence and nothing else. A range that slides
//! onto lines that are neither blank nor quoted is invisible to the two enforcing halves
//! at once — it exists, so it is not dead; nothing quotes it, so nothing can say it slid.
//! Seven citations had already rotted through that gap when a person found them by hand
//! while looking at something else (#627, #632).
//!
//! Six of the seven were labelled with the check they cited. That is the second anchor, and
//! it was there all along: the house writes a citation of code with its symbol as the label
//! and the coordinate in the fragment, so the label is a claim about the target that a
//! check can decide. It is read only where nothing quotes the passage, because a quote is
//! better evidence and should decide alone. See [`label_symbols`] for what counts, and what
//! deliberately does not — a label that restates the line number is
//! the other house form, and a label that restates the coordinate anchors nothing.
//!
//! # Naming the repair
//!
//! A slid citation is reported with the range its passage moved to, when that range is
//! decidable. Deciding it is the same word-matching that found the slide, run over every
//! window of the target instead of the cited one — see [`relocate`]. The suggestion is
//! withheld unless exactly one window matches: a passage that now appears twice, or not
//! at all, is a judgement about the document.
//!
//! **The range named is where the quoted words are, and nothing wider.** A citation often
//! spans a whole comment block while quoting two of its lines, and the tight window is
//! the only part of that a check can measure — the extra lines were the author's
//! judgement and are not recoverable from the file. So the suggestion is a floor: take it
//! as written, or widen it back out to whatever the citation was covering.
//!
//! This is the whole reason the check exists in the form it does. RFC-0030 cites a
//! comment in `astro.config.mjs` whose `const sidebar` array sits 180 lines above it, and
//! adding an entry there is a required step for every new docs page. The citation slid
//! three times in five days, and three times the answer was re-derived by hand from
//! information the check already held.
//!
//! **Writing it** is [`LineCitation::rewrite`], and it writes less than it suggests (#1633).
//! A suggestion is a floor a person widens; a rewrite has nobody to widen it, so it is
//! made only where the floor is the whole answer — every anchor agrees on one window and
//! the citation is exactly that wide. Anywhere else the citation is left as written and
//! the finding stands.
//!
//! # What counts as a quote
//!
//! The citations are written in one house style: the document quotes the passage and then
//! cites it. The quote is found **beside** the link, never merely near it —
//!
//! - in quotation marks (or italics) immediately before the link: `"…" ([cite])`;
//! - immediately after it, introduced by a colon or dash: `([cite]): "…"`;
//! - as the body of a blockquote whose attribution line carries the link: `> — [cite]`;
//! - as a fenced block the citation introduces, where the fence's tag names the cited
//!   file's language: ``([cite]):`` and then ```` ```rust ```` (#758);
//! - as a blockquote the citation introduces: `([cite]):` and then `> the quoted words`
//!   (#899).
//!
//! Adjacency is what makes the pairing trustworthy. An early version adopted the nearest
//! quoted span in the paragraph and promptly paired one citation's quote with its
//! neighbour's link; requiring the gap between quote and link to be pure punctuation
//! removed every mispairing in the measured population without losing a real quote.
//!
//! The last two are the *set-off* forms — the passage is introduced and then shown — and
//! each was invisible for as long as the inline three were readable, because `is_boundary`
//! ends the paragraph at the blank line before the block. A document that had written its
//! quote down in the most explicit way available fell to `unverified-line-citation`,
//! checked for existence and nothing else.
//!
//! Four citations under `docs/` wrote a fence that way and three of them had already
//! rotted, one arriving by a merge of two branches that were each green (#723, #758,
//! #760). The tag is what separates a transcription from a rendering; see [`fence_names`],
//! which is also why the fourth is still not read.
//!
//! Four more wrote a blockquote, which is what the house reaches for when the passage is
//! prose rather than code, and two of those had rotted — one by **255 lines**, onto code
//! with nothing to do with the sentence citing it, with every gate green (#899). A
//! blockquote carries no tag, so adjacency is the whole of the rule there; the fourth is
//! out of the set because it says something in words before its quote, which is the
//! decision the fence case had already made.
//!
//! # How a quote is compared
//!
//! On words, not characters: both sides are lowercased and every non-alphanumeric byte
//! becomes a space. A quotation restates emphasis, comment markers, wrapping and
//! punctuation in its own voice — `//!` continuation markers in a quoted doc comment, `>`
//! markers in a quoted blockquote, an em-dash where the original had a colon — and every
//! one of those was a false drift in the measured population. Words are what rot. An
//! ellipsis in the quote is an elision: each piece must appear in the cited lines, in
//! order.
//!
//! # No history is read
//!
//! Every check here decides a citation against the working tree as it stands. Nothing asks
//! git what a file was called before, so a rename cannot be followed or missed (#1171). A
//! citation whose target has moved away names a file that does not resolve. [`collect`]
//! leaves that to `broken-prose-link`.

use std::collections::BTreeMap;
use std::path::Path;

use super::checks::ProseLink;
use super::model::{Check, CheckSpec, FixEdit, Severity, Violation};
use crate::prose_link::parse_fragment;
pub use crate::prose_link::LineFragment;

/// One line-anchored citation, with everything the four checks need to decide it.
///
/// Built by [`collect`], which does the reading; the checks stay pure.
pub struct LineCitation {
    /// The citing file, repo-relative, and the line the link sits on.
    pub file: String,
    pub line: usize,
    /// The link target as written, for the message.
    pub target: String,
    pub fragment: LineFragment,
    /// Line count of the target file.
    pub target_lines: usize,
    /// The cited lines, joined; empty when the range is out of bounds.
    pub range: String,
    /// Quote candidates found beside the link. Empty means no strong anchor.
    pub quotes: Vec<String>,
    /// The symbols the label names, when it names any — the weak anchor, and the only one
    /// most citations of code carry. See [`label_symbols`].
    pub symbols: Vec<String>,
    /// The link's label exactly as written, `astro.config.mjs:243-246` backticks and all.
    /// The house style states the cited range here as well as in the fragment, and
    /// [`citation_range_stated_twice`] is what holds the two together.
    pub label: String,
    /// Where the quoted passage actually is now, for a citation that no longer holds it.
    ///
    /// `None` covers three different situations and deliberately does not distinguish
    /// them, because the advice is the same in all three: the citation is fine, the
    /// passage is gone, or the passage now appears more than once. Only a single
    /// unambiguous window earns a suggestion — see [`relocate`].
    pub moved_to: Option<LineFragment>,
    /// The range [`LineCitation::rewrite`] may write in place of the fragment: `moved_to`,
    /// kept only where it is a measurement rather than a floor. See [`repair_of`].
    pub repair: Option<LineFragment>,
    /// Byte columns of the whole `[label](target)` on the citing line, as [`ProseLink`]
    /// found it — the bytes a rewrite edits.
    pub span: (usize, usize),
    /// [`LineCitation::repair`] as the edits it makes to the citing line. Empty without one,
    /// and where the line does not read back as the link that was found.
    pub fix: Vec<FixEdit>,
}

/// `L4` / `L4-L7`, the fragment without its file.
fn render_fragment(f: LineFragment) -> String {
    match f.start == f.end {
        true => format!("L{}", f.start),
        false => format!("L{}-L{}", f.start, f.end),
    }
}

impl LineCitation {
    /// `path#L4` / `path#L4-L7`, as a reader would write it.
    pub fn anchor(&self) -> String {
        format!("{}#{}", self.target, render_fragment(self.fragment))
    }

    /// Which citation a finding is about: the lines it names, and the words it quotes of them.
    /// Neither changes when the cited file grows, as the clauses below do.
    fn about(&self) -> String {
        format!("{} {}", self.anchor(), words(&self.quotes.join(" ")))
    }

    /// ` — the passage is now at L255-L258`, or nothing when it cannot be located.
    ///
    /// Written as a clause so a message reads the same with and without it: the check
    /// says what is wrong first, and where to put it only when it knows.
    fn moved_clause(&self) -> String {
        match self.moved_to {
            Some(f) => format!(" — the passage is now at {}", render_fragment(f)),
            None => String::new(),
        }
    }

    /// Live, and holding neither a quote nor a symbol label: the population
    /// [`unverified_line_citation`] reports, and the one only existence was checked for.
    pub fn is_unanchored(&self) -> bool {
        self.dead_reason().is_none() && self.quotes.is_empty() && self.symbols.is_empty()
    }

    fn dead_reason(&self) -> Option<String> {
        let LineFragment { start, end } = self.fragment;
        if start == 0 || end < start {
            return Some(format!("`{}` is not a line range", self.anchor()));
        }
        if start > self.target_lines || end > self.target_lines {
            return Some(format!(
                "`{}` points past the end of the file ({} lines)",
                self.anchor(),
                self.target_lines
            ));
        }
        if self.range.chars().all(char::is_whitespace) {
            return Some(format!("`{}` is blank", self.anchor()));
        }
        None
    }
}

/// Every line-anchored citation among `links`, decided against the files as `read` sees
/// them.
///
/// A link whose file does not resolve is skipped — that is `broken-prose-link`'s finding,
/// and reporting the line of a file that is not there would be blaming the fragment for
/// the path.
pub fn collect<'l>(
    root: &Path,
    links: impl IntoIterator<Item = &'l ProseLink>,
    read: &dyn Fn(&Path) -> String,
) -> Vec<LineCitation> {
    // The citing files, each read once: several citations per document is the norm.
    let mut sources: BTreeMap<&'l str, Vec<String>> = BTreeMap::new();
    let mut out = Vec::new();
    for link in links {
        let Some(fragment) = link.fragment else {
            continue;
        };
        if !link.resolved.is_file() {
            continue;
        }
        let target_text = read(&link.resolved);
        let target_lines: Vec<&str> = target_text.lines().collect();
        let total = target_lines.len();
        let range = match fragment.start >= 1 && fragment.start <= fragment.end {
            true => target_lines
                .get(fragment.start - 1..fragment.end.min(total))
                .unwrap_or(&[])
                .join("\n"),
            false => String::new(),
        };
        let citing = sources
            .entry(link.file.as_str())
            .or_insert_with(|| {
                read(&root.join(&link.file))
                    .lines()
                    .map(str::to_string)
                    .collect()
            })
            .clone();
        let on_line = match link.line >= 1 && link.line <= citing.len() {
            true => citing[link.line - 1].as_str(),
            false => "",
        };
        let quotes = match link.line >= 1 && link.line <= citing.len() {
            true => quotes_beside(&citing, link.line - 1, link.span, &link.resolved),
            false => Vec::new(),
        };
        let label = label_of(on_line, link.span);
        let symbols = label_symbols(&label, &link.target);
        // The quote decides alone where there is one; the label is consulted only in its
        // absence, so a citation carrying both is judged exactly as it was before the label
        // became readable.
        let anchors: &[String] = match quotes.is_empty() {
            true => &symbols,
            false => &quotes,
        };
        // The passage is looked for only when it is not where the citation says it is:
        // relocation reads every window of the target, and the overwhelming majority of
        // citations are correct and cost nothing.
        let adrift = !anchors.is_empty() && !anchors.iter().any(|q| quote_matches(q, &range));
        let relocations: Vec<Relocation> = match adrift {
            true => anchors.iter().map(|q| relocate(q, &target_text)).collect(),
            false => Vec::new(),
        };
        let moved_to = relocations.iter().find_map(|r| match r {
            Relocation::Found(f) => Some(*f),
            Relocation::Absent | Relocation::Ambiguous => None,
        });
        let repair = repair_of(fragment, &relocations);
        let mut cite = LineCitation {
            file: link.file.clone(),
            line: link.line,
            target: link.target.clone(),
            fragment,
            target_lines: total,
            range,
            quotes,
            symbols,
            label,
            moved_to,
            repair,
            span: link.span,
            fix: Vec::new(),
        };
        if let Some(new) = repair {
            cite.fix = repair_edits(on_line, &cite, new)
                .into_iter()
                .map(|(start, end, replacement)| FixEdit {
                    path: link.file.clone(),
                    line: link.line,
                    start,
                    end,
                    found: on_line[start..end].to_string(),
                    replacement,
                })
                .collect();
        }
        out.push(cite);
    }
    out
}

/// The `[label]` of the link occupying `span` on `line`, brackets stripped.
///
/// The span is the whole `[label](target)`, measured on the masked copy of the line that
/// found the link; masking preserves byte offsets, so it slices the raw line unchanged —
/// which matters, because the label's own backticks are exactly what masking removes.
fn label_of(line: &str, span: (usize, usize)) -> String {
    let Some(whole) = line.get(span.0..span.1) else {
        return String::new();
    };
    let Some(rest) = whole.strip_prefix('[') else {
        return String::new();
    };
    match rest.rfind("](") {
        Some(i) => rest[..i].to_string(),
        None => String::new(),
    }
}

// ── Finding the quote ────────────────────────────────────────────────────────

/// Leading blockquote markers stripped: `> > text` → `text`.
fn strip_blockquote(line: &str) -> &str {
    let mut s = line;
    loop {
        let t = s.trim_start();
        match t.strip_prefix('>') {
            Some(rest) => s = rest,
            None => return t,
        }
    }
}

fn is_blockquote(line: &str) -> bool {
    line.trim_start().starts_with('>')
}

/// Whether a line ends the paragraph a link sits in.
fn is_boundary(line: &str) -> bool {
    let t = line.trim();
    t.is_empty() || t.starts_with('#') || t.starts_with("```") || t.starts_with("~~~")
}

/// Every character a quote may be separated from its citation by.
///
/// Words in the gap are what disqualify a span: `"renaming severs edges" — [cite]` is a
/// quote and its citation, `"…". The next sentence ([cite])` is two sentences. A full stop
/// is excluded for exactly that case.
fn is_gap_char(c: char) -> bool {
    c.is_whitespace() || "()*_—–-:;,'\"".contains(c)
}

/// A quoted span: where it starts and ends in the haystack, and its content.
struct Span {
    start: usize,
    end: usize,
    text: String,
}

/// Delimited spans in `text`: `"…"`, `“…”`, and `*…*` (italics long enough to be a quoted
/// sentence rather than a stressed word).
fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    for (open, close, min) in [('"', '"', 8), ('“', '”', 8), ('*', '*', 25)] {
        let mut at = 0;
        while let Some(rel) = text[at..].find(open) {
            let start = at + rel;
            let body_at = start + open.len_utf8();
            let Some(rel_close) = text[body_at..].find(close) else {
                break;
            };
            let end = body_at + rel_close + close.len_utf8();
            let body = &text[body_at..body_at + rel_close];
            if body.len() >= min
                && body.len() <= 600
                && !body.starts_with(open)
                && !body.starts_with('\n')
            {
                out.push(Span {
                    start,
                    end,
                    text: body.to_string(),
                });
                at = end;
            } else {
                at = body_at;
            }
        }
    }
    out.sort_by_key(|s| s.start);
    out
}

/// The info string of a line that opens a fence — `rust` for ```` ```rust ````, `""` for a
/// bare fence — or `None` for a line that opens none.
fn fence_info(line: &str) -> Option<&str> {
    let t = line.trim();
    let rest = t.strip_prefix("```").or_else(|| t.strip_prefix("~~~"))?;
    Some(rest.trim_start_matches(['`', '~']).trim())
}

/// Whether a fence's info string says its body is a transcription of `target`.
///
/// The tag has to name the target's language, and that is the whole of the rule. The house
/// tags every fence, and it uses `text` and `console` for what a program *printed* — where
/// a format string's `{}` has become a value, and the words are legitimately not the words
/// in the file. RFC-0020 shows `3 question(s) opened by this update` against a source line
/// reading `"{} question(s) opened by this update`; adopting that as a quote would report a
/// drift that no repair could clear. A rendering is evidence about behaviour, not about the
/// lines it was rendered from.
///
/// Unknown tags are not quotations. This decides whether a citation is *held to* something,
/// so failing closed leaves it exactly where it was — at `unverified-line-citation`, Info.
fn fence_names(info: &str, target: &Path) -> bool {
    let Some(ext) = target.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    // Only the tags this repository writes, and only where the tag names a language a file
    // is written in. `text`, `console` and `output` are deliberately absent.
    let exts: &[&str] = match info.split_whitespace().next().unwrap_or("") {
        "rust" | "rs" => &["rs"],
        "toml" => &["toml"],
        "yaml" | "yml" => &["yml", "yaml"],
        "json" => &["json"],
        "jsonc" => &["json", "jsonc"],
        "js" | "javascript" => &["js", "mjs", "cjs"],
        "ts" | "typescript" => &["ts", "mts", "cts"],
        "python" | "py" => &["py"],
        "sh" | "bash" | "zsh" => &["sh", "bash", "zsh"],
        "markdown" | "md" => &["md"],
        "lua" => &["lua"],
        "rego" => &["rego"],
        "astro" => &["astro"],
        _ => return false,
    };
    exts.contains(&ext)
}

/// The body of the fence opened at `open_idx`, or `None` when nothing closes it.
fn fence_body(lines: &[String], open_idx: usize) -> Option<String> {
    let mut fences = crate::markdown::Fences::default();
    if !fences.shows(&lines[open_idx]) {
        return None;
    }
    let mut body = Vec::new();
    for line in &lines[open_idx + 1..] {
        fences.shows(line);
        if !fences.is_open() {
            return Some(body.join("\n"));
        }
        body.push(line.as_str());
    }
    None
}

/// The quote candidates beside the link at `(line_idx, span)` — see the module doc for
/// what "beside" means and why nearness is not enough.
///
/// `target` decides only the fenced form: a fence is read as a quotation of the file it
/// cites when its tag names that file's language. See [`fence_names`].
fn quotes_beside(
    lines: &[String],
    line_idx: usize,
    span: (usize, usize),
    target: &Path,
) -> Vec<String> {
    let mut out = Vec::new();
    let line = &lines[line_idx];

    // A blockquote attribution: the link's own line reads as `> — [cite]`, and the quote
    // is the block above it. A link merely mentioned inside an aside blockquote is not an
    // attribution, and the aside above it is not a quotation.
    if is_blockquote(line)
        && strip_blockquote(line)
            .trim_start()
            .starts_with(['—', '–', '-'])
    {
        let mut lo = line_idx;
        while lo > 0 && is_blockquote(&lines[lo - 1]) {
            lo -= 1;
        }
        let q = lines[lo..line_idx]
            .iter()
            .map(|l| strip_blockquote(l))
            .collect::<Vec<_>>()
            .join(" ");
        if !q.trim().is_empty() {
            out.push(q);
        }
    }

    let mut lo = line_idx;
    while lo > 0 && !is_boundary(&lines[lo - 1]) {
        lo -= 1;
    }
    let mut hi = line_idx;
    while hi + 1 < lines.len() && !is_boundary(&lines[hi + 1]) {
        hi += 1;
    }
    let (col, end_col) = span;

    // Before the link: the last quoted span, separated from it by punctuation alone.
    let mut before: Vec<&str> = lines[lo..line_idx].iter().map(String::as_str).collect();
    before.push(line.get(..col).unwrap_or(""));
    let before = before.join("\n");
    if let Some(s) = spans(&before).into_iter().next_back() {
        if before[s.end..].chars().all(is_gap_char) {
            out.push(s.text);
        }
    }

    // After the link: the first quoted span, introduced by a colon or a dash. A bare
    // punctuation gap is not enough on this side — `([cite]). "Term" is…` opens a new
    // sentence, not a quotation of the cited lines.
    let mut after: Vec<&str> = vec![line.get(end_col..).unwrap_or("")];
    after.extend(lines[line_idx + 1..=hi].iter().map(String::as_str));
    let after = after.join("\n");
    if let Some(s) = spans(&after).into_iter().next() {
        let gap = &after[..s.start];
        if gap.chars().all(is_gap_char) && gap.contains([':', '—', '–']) {
            out.push(s.text);
        }
    }

    // The two set-off forms: a passage the citation introduces and then *shows*, rather
    // than quoting inline. `is_boundary` ends the paragraph at the blank line before it, so
    // these are the quote candidates that have to be looked for past a boundary — which is
    // exactly how each of them came to be unread until somebody counted (#758, #899).
    let mut set_off = hi + 1;
    while set_off < lines.len() && lines[set_off].trim().is_empty() {
        set_off += 1;
    }
    // Adjacency is the same rule the inline branch above uses and for the same reason:
    // everything between the link and the block must be punctuation, and it must contain
    // the colon or dash that introduces it. A paragraph that says something in words before
    // its block is introducing an example, not quoting the lines it cited — RFC-0031 cites
    // `starts_a_block` and then shows the *input* that defeated it, which under a looser
    // rule would be read as a quotation of the function.
    let introduced = {
        let gap: Vec<&str> = std::iter::once(line.get(end_col..).unwrap_or(""))
            .chain(lines[line_idx + 1..set_off].iter().map(String::as_str))
            .collect();
        let gap = gap.join("\n");
        gap.chars().all(is_gap_char) && gap.contains([':', '—', '–'])
    };

    match lines.get(set_off) {
        // A fenced block: the tag is what separates a transcription from a rendering.
        Some(l) if fence_info(l).is_some() => {
            let names = fence_info(l).is_some_and(|info| fence_names(info, target));
            if introduced && names {
                if let Some(body) = fence_body(lines, set_off) {
                    if !body.trim().is_empty() {
                        out.push(body);
                    }
                }
            }
        }
        // A blockquote the citation introduces. The fenced form's twin, and the one the
        // house reaches for when the passage is prose rather than code.
        //
        // A blockquote carries no tag, so `fence_names` has no analogue and adjacency is
        // the whole of the rule. That is enough because it already draws the line the tag
        // draws: the house sets a *rendering* in a tagged fence and never in a blockquote,
        // and an aside follows a sentence that ended in a full stop — which is not a gap
        // character, by the same decision that keeps `"…". The next sentence ([cite])` from
        // being read as a quote.
        //
        // The link's own line being a blockquote is the attribution form handled at the top
        // of this function, and a second blockquote under an aside is two asides.
        Some(l) if is_blockquote(l) && !is_blockquote(line) && introduced => {
            let mut end = set_off;
            while end < lines.len() && is_blockquote(&lines[end]) {
                end += 1;
            }
            let q = lines[set_off..end]
                .iter()
                .map(|l| strip_blockquote(l))
                .collect::<Vec<_>>()
                .join(" ");
            if !q.trim().is_empty() {
                out.push(q);
            }
        }
        _ => {}
    }

    out
}

// ── Comparing it ─────────────────────────────────────────────────────────────

/// Lowercased words: every non-alphanumeric byte becomes a space, runs collapse.
fn words(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_gap = true;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            in_gap = false;
        } else if !in_gap {
            out.push(' ');
            in_gap = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Whether the quoted words appear in the cited lines — each elided piece in order, on
/// word boundaries.
fn quote_matches(quote: &str, range: &str) -> bool {
    quote_matches_words(quote, &words(range))
}

/// [`quote_matches`] against a haystack already reduced to words.
///
/// Split out for [`relocate`], which tests one quote against every window of a file and
/// would otherwise re-normalise the same lines a few thousand times.
fn quote_matches_words(quote: &str, hay_words: &str) -> bool {
    let hay = format!(" {hay_words} ");
    let mut pos = 0;
    for piece in quote.split("...").flat_map(|p| p.split('…')) {
        let p = words(piece);
        if p.len() < 3 {
            continue;
        }
        let needle = format!(" {p} ");
        match hay[pos..].find(&needle) {
            Some(i) => pos = pos + i + p.len() + 1,
            None => return false,
        }
    }
    true
}

// ── Where it went ────────────────────────────────────────────────────────────

/// The outcome of looking for a quoted passage in the file that was supposed to hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relocation {
    /// Exactly one window of the file holds the quote. This is the only outcome that
    /// names a line range, and the only one a person can act on without re-reading.
    Found(LineFragment),
    /// The quote is nowhere in the file. The passage was reworded or deleted, and no
    /// number is the answer.
    Absent,
    /// More than one window holds it. A suggestion here would be a guess dressed as a
    /// measurement.
    Ambiguous,
}

/// The widest a relocated passage may be, in lines.
///
/// The widest range holding a quote in this repository is 19 lines and the median is 2,
/// so the cap is about three times the measured maximum. It is what keeps the search
/// linear in the file rather than quadratic, and what stops a quote of common words from
/// matching a window the size of the file.
const RELOCATE_SPAN: usize = 60;

/// Where `quote` now lives in `target_text`, by the same word-matching that decided it
/// had moved.
///
/// Every window up to [`RELOCATE_SPAN`] lines is tried. For each start line only the
/// first end line that completes the quote is kept: adding lines to the front of a window
/// can never break a match, so that minimum end is non-decreasing as the start advances,
/// and distinct occurrences of the passage are exactly the distinct ends. The tightest
/// window for an occurrence is then the *last* start that reaches its end.
pub fn relocate(quote: &str, target_text: &str) -> Relocation {
    let per_line: Vec<String> = target_text.lines().map(words).collect();
    let n = per_line.len();
    // Keyed by end line; the value is the largest start that still completes the quote.
    let mut tightest: BTreeMap<usize, usize> = BTreeMap::new();
    for s in 0..n {
        let mut hay = String::new();
        for (e, line_words) in per_line.iter().enumerate().skip(s).take(RELOCATE_SPAN) {
            if !line_words.is_empty() {
                if !hay.is_empty() {
                    hay.push(' ');
                }
                hay.push_str(line_words);
            }
            if quote_matches_words(quote, &hay) {
                tightest.insert(e, s);
                break;
            }
        }
        // Two occurrences are enough to be ambiguous; a third changes no advice.
        if tightest.len() > 1 {
            return Relocation::Ambiguous;
        }
    }
    match tightest.iter().next() {
        Some((&e, &s)) => Relocation::Found(LineFragment {
            start: s + 1,
            end: e + 1,
        }),
        None => Relocation::Absent,
    }
}

// ── Writing the repair ───────────────────────────────────────────────────────

/// The range a fix mode may write over `fragment`, given where each anchor relocated to.
///
/// Stricter than `moved_to` in two ways, because a suggestion is read by a person and a
/// rewrite is not:
///
/// - **Every anchor agrees.** One anchor that is ambiguous, or two that are found in
///   different places, is a choice between candidates, and choosing would be the guess
///   [`relocate`] exists to withhold. An anchor that is absent says nothing either way.
/// - **The citation is exactly as wide as the window.** The window is where the quoted
///   words are and nothing wider, so for a citation that spanned more than it quoted, every
///   placement of its old width over the window is equally consistent with the file. Only
///   when the widths agree is the new range decided rather than bounded.
fn repair_of(fragment: LineFragment, relocations: &[Relocation]) -> Option<LineFragment> {
    let mut found: Option<LineFragment> = None;
    for r in relocations {
        match *r {
            Relocation::Ambiguous => return None,
            Relocation::Absent => {}
            Relocation::Found(f) => match found {
                Some(g) if g != f => return None,
                _ => found = Some(f),
            },
        }
    }
    let f = found?;
    let width = fragment.end.checked_sub(fragment.start)?;
    (fragment.start >= 1 && f.end - f.start == width).then_some(f)
}

/// `n` or `n-m`, a bare range as the continuation label `[`356`]` writes it.
fn bare_range(s: &str) -> Option<LineFragment> {
    let num = |t: &str| match !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit()) {
        true => t.parse().ok(),
        false => None,
    };
    let (a, b) = match s.split_once(['-', '\u{2013}']) {
        Some((a, b)) => (num(a)?, num(b)?),
        None => (num(s)?, num(s)?),
    };
    Some(LineFragment { start: a, end: b })
}

/// The byte range of the line numbers in `label`, when the label restates `fragment`.
///
/// Two forms restate it: the house form `file.rs:12-19`, read exactly as [`label_range`]
/// reads it, and the bare `356` a run of citations of one file writes. A label that names a
/// symbol, or a different range, is left as it is — the second is
/// [`citation_range_stated_twice`]'s finding, and a rewrite would hide it.
fn label_range_bytes(label: &str, fragment: LineFragment) -> Option<(usize, usize)> {
    let end = label.trim_end().trim_end_matches('`').trim_end().len();
    let head = &label[..end];
    let run: usize = head
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '\u{2013}')
        .map(char::len_utf8)
        .sum();
    let start = end - run;
    let before = &head[..start];
    let stated = match before.ends_with(':') {
        true => label_range(label)?,
        false if before.trim().trim_start_matches('`').is_empty() => bare_range(&head[start..])?,
        false => return None,
    };
    (stated == fragment).then_some((start, end))
}

/// `new` written the way `old` was: a range keeps its own separator.
fn render_label_range(old: &str, new: LineFragment) -> String {
    let sep = match old.contains('\u{2013}') {
        true => "\u{2013}",
        false => "-",
    };
    match new.start == new.end {
        true => new.start.to_string(),
        false => format!("{}{sep}{}", new.start, new.end),
    }
}

/// The edits one citation's repair makes to its own line, as `(start, end, replacement)`
/// byte ranges into it, or nothing when the line does not read back as the citation.
fn repair_edits(line: &str, c: &LineCitation, new: LineFragment) -> Vec<(usize, usize, String)> {
    let (s, e) = c.span;
    let Some(rest) = line.get(s..e).and_then(|w| w.strip_prefix('[')) else {
        return Vec::new();
    };
    let Some(close) = rest.rfind("](") else {
        return Vec::new();
    };
    let label_at = s + 1;
    let target_at = label_at + close + 2;
    let target = &line[target_at..e.saturating_sub(1).max(target_at)];
    let Some(hash) = target.rfind('#') else {
        return Vec::new();
    };
    let frag_at = hash + 1;
    let frag_len = target[frag_at..]
        .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
        .unwrap_or(target.len() - frag_at);
    if parse_fragment(&target[frag_at..frag_at + frag_len]) != Some(c.fragment) {
        return Vec::new();
    }
    let at = target_at + frag_at;
    let mut edits = vec![(at, at + frag_len, render_fragment(new))];
    let label = &line[label_at..label_at + close];
    if let Some((a, b)) = label_range_bytes(label, c.fragment) {
        let text = render_label_range(&label[a..b], new);
        edits.push((label_at + a, label_at + b, text));
    }
    edits
}

impl LineCitation {
    /// `text`, the citing file, with every citation among `citations` that carries a
    /// [`LineCitation::repair`] re-pointed at it.
    ///
    /// The fix mode behind `UPDATE_GOLDENS=1` in this repository's own gate (#1633). It
    /// changes digits and nothing else: the `#L` fragment, and the label's copy of the
    /// range when the label states the same one, since rewriting one copy alone would leave
    /// the other lying. A citation without a repair, or one whose line no longer reads back
    /// as the link `collect` found, is left byte for byte — the gate goes on naming it.
    ///
    /// Idempotent by construction: a repaired citation holds its passage, so a second
    /// `collect` finds nothing adrift and no repair to write. An associated function rather
    /// than a free one, so it reaches the gate through the `LineCitation` export.
    pub fn rewrite(text: &str, citations: &[Self]) -> String {
        let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
        let mut per_line: BTreeMap<usize, Vec<(usize, usize, String)>> = BTreeMap::new();
        for c in citations {
            let Some(new) = c.repair else {
                continue;
            };
            let Some(line) = c.line.checked_sub(1).and_then(|i| lines.get(i)) else {
                continue;
            };
            let edits = repair_edits(line, c, new);
            per_line.entry(c.line - 1).or_default().extend(edits);
        }
        for (i, mut edits) in per_line {
            // Right to left, so each edit's offsets are still the ones it was measured at.
            edits.sort_by(|a, b| b.0.cmp(&a.0));
            for (s, e, text) in edits {
                lines[i].replace_range(s..e, &text);
            }
        }
        lines.concat()
    }
}

// ── The range, stated twice ──────────────────────────────────────────────────

/// The line range a link's label states, when it states one.
///
/// The house style writes the range in the label as well as the fragment —
/// `` `astro.config.mjs:243-246` `` beside `#L243-L246` — and the label is the copy a
/// reader's eye lands on. Labels vary in what precedes the colon (a filename, an RFC
/// number, nothing at all), so only the trailing `:<n>` or `:<n>-<m>` is read.
pub fn label_range(label: &str) -> Option<LineFragment> {
    let s = label.trim().trim_end_matches('`').trim_end();
    let digits_from = |s: &str| s.len() - s.chars().rev().take_while(char::is_ascii_digit).count();
    let at = digits_from(s);
    if at == s.len() {
        return None;
    }
    let end: usize = s[at..].parse().ok()?;
    let head = &s[..at];
    let (head, start) = match head.chars().next_back() {
        Some('-' | '\u{2013}') => {
            let head = &head[..head.len() - head.chars().next_back()?.len_utf8()];
            let at = digits_from(head);
            if at == head.len() {
                return None;
            }
            (&head[..at], head[at..].parse().ok()?)
        }
        _ => (head, end),
    };
    match head.ends_with(':') {
        true => Some(LineFragment { start, end }),
        false => None,
    }
}

// ── The label, as an anchor ──────────────────────────────────────────────────

/// The symbols a label names, or nothing when it names none.
///
/// The label is the only thing most citations of code say about their target, and it says
/// it in one of two house forms. `[`checks.rs:1109`](…#L1109)` restates the coordinate,
/// which [`label_range`] already holds to the fragment and which anchors nothing: a line
/// number that agrees with itself is still a line number. `[`unknown-class`](…#L749)` names
/// the thing the line is supposed to declare, and that is a claim about the target's
/// *content* — the same kind of claim a quote makes, weaker, and present on citations no
/// quote will ever reach.
///
/// What is refused, and why each refusal is a measured false positive rather than caution:
///
/// - **A label that is not a code span.** `[the identity gate](…#L42)` is prose about the
///   argument, not a name from the file. The backticks are the house's own mark for "this
///   is written in the target's language".
/// - **A label [`label_range`] reads**, and a bare `[`356`]` — the continuation form when
///   three lines of one file are cited in a row. Both restate the coordinate.
/// - **A label that is a path suffix of the target.** `[`lint/mod.rs`]` names the file it
///   links to; requiring a file to name itself on the cited line would report every one.
/// - **Segments under three characters**, which `quote_matches` would ignore anyway and
///   which would otherwise let a one-letter generic vouch for a whole citation.
///
/// An argument list is dropped and `::` splits, so `[`report::YidamBlock::current()`]`
/// offers three chances to match a signature line that spells only the last of them. Any
/// one segment is enough: the alternative — every segment must appear — reports a citation
/// of `current()` for not repeating its module path, which is a fact about Rust and not
/// about the citation.
pub fn label_symbols(label: &str, target: &str) -> Vec<String> {
    if label_range(label).is_some() {
        return Vec::new();
    }
    let Some(inner) = label
        .trim()
        .strip_prefix('`')
        .and_then(|s| s.strip_suffix('`'))
        .map(str::trim)
    else {
        return Vec::new();
    };
    if inner.is_empty() {
        return Vec::new();
    }
    // A bare line number, or a bare range of them.
    if inner
        .chars()
        .all(|c| c.is_ascii_digit() || c == '-' || c == '\u{2013}')
    {
        return Vec::new();
    }
    // The file, named as the label of a link to it.
    fn seg(s: &str) -> Vec<&str> {
        s.split('/').filter(|p| !p.is_empty()).collect()
    }
    let (l, t) = (seg(inner), seg(target));
    if !l.is_empty() && l.len() <= t.len() && t[t.len() - l.len()..] == l[..] {
        return Vec::new();
    }
    let head = match inner.find('(') {
        Some(i) => &inner[..i],
        None => inner,
    };
    head.split("::")
        .map(words)
        .filter(|s| s.len() >= 3)
        .collect()
}

// ── The checks ───────────────────────────────────────────────────────────────

pub const DEAD_LINE_CITATION: CheckSpec = CheckSpec {
    id: "dead-line-citation",
    title: "A citation names lines that are not there",
    severity: Severity::Error,
    rationale: "A `#L` fragment names a line range in a file this repository owns, and unlike a \
         heading anchor it is decidable: the range either exists and holds text or it does \
         not. The founding instance cited a blank line — the passage had moved and the \
         number kept pointing at where it used to be. Error severity, under the baseline \
         ratchet like every other citation defect a person here can fix.",
};

pub fn dead_line_citation(citations: &[LineCitation]) -> Check {
    let violations = citations
        .iter()
        .filter_map(|c| {
            c.dead_reason().map(|why| {
                Violation::new(format!("{}:{}", c.file, c.line), why + &c.moved_clause())
                    .concerning(c.about())
                    .fixed_by(c.fix.clone())
            })
        })
        .collect();
    Check::new(&DEAD_LINE_CITATION, violations)
}

pub const SLID_LINE_CITATION: CheckSpec = CheckSpec {
    id: "slid-line-citation",
    title: "The quoted passage is not in the cited lines",
    severity: Severity::Error,
    rationale: "An edit above a cited range moves the range off its passage without breaking \
         anything a file-level check can see: the citation still resolves, the lines still \
         hold text, and the text is now something else. Twelve citations rotted that way \
         at once, silently, and two came to point at words written long after the \
         arguments that cite them. Where the document quotes the passage it cites — the \
         house style — the quote decides. That includes the two forms where the passage is \
         introduced and then *shown*: a fenced block whose tag names the cited file's \
         language, and a blockquote. The paragraph ends at the blank line before either, so \
         for as long as this read only inline quotes, the most explicit ways of writing a \
         quote down were the forms nothing checked — three citations rotted inside the \
         fence (#758) and two inside the blockquote, one of them by 255 lines (#899). A \
         `text` fence is a rendering rather than a transcription and is still not read — a \
         format string's `{}` has become a value, and holding the file to the words it \
         printed would report a drift no repair can clear. A blockquote has no tag to say \
         so, and needs none: the house sets a rendering in a fence, and an aside is \
         separated from the citation above it by a full stop rather than the introducing \
         colon this requires. Matched on words, in order, elisions honoured, \
         so wrapping, emphasis and comment markers cannot manufacture a drift. Where the \
         passage is still in the file and in exactly one place, the finding names the \
         range it moved to: the same matching that found the drift decides it, and \
         re-deriving that by hand was the whole recurring cost. That range is where the \
         quoted words are and nothing wider, so a citation that deliberately spanned more \
         than it quoted is widened back out by hand.",
};

pub fn slid_line_citation(citations: &[LineCitation]) -> Check {
    let violations = citations
        .iter()
        .filter(|c| {
            c.dead_reason().is_none()
                && !c.quotes.is_empty()
                && !c.quotes.iter().any(|q| quote_matches(q, &c.range))
        })
        .map(|c| {
            Violation::new(
                format!("{}:{}", c.file, c.line),
                format!(
                    "the quoted words beside `{}` do not appear in the cited lines{}",
                    c.anchor(),
                    c.moved_clause()
                ),
            )
            .concerning(c.about())
            .fixed_by(c.fix.clone())
        })
        .collect();
    Check::new(&SLID_LINE_CITATION, violations)
}

pub const CITATION_LABEL_NOT_CITED: CheckSpec = CheckSpec {
    id: "citation-label-not-cited",
    title: "A citation's label names something its lines do not say",
    severity: Severity::Error,
    rationale: "The strong anchor is a quote, and a citation need not carry one. \
         Each that does not was checked for existence and nothing else, which \
         leaves the whole of the interesting failure uncovered: a range that slides onto \
         lines that are neither blank nor quoted is invisible to `dead-line-citation` and \
         `slid-line-citation` at once. Seven citations had already rotted through that gap \
         when a person found them by hand while looking at something else (#627), and six \
         of the seven were labelled with the very check they cited. The label is the anchor \
         they were carrying all along: the house writes a citation of code with its symbol \
         in the label and its coordinate in the fragment, so the label is a claim about the \
         target's content that a check can decide. Read only where nothing quotes the \
         passage — a quote is better evidence and decides alone — and only where the label \
         names a symbol rather than restating the line number, which is the other house \
         form. Matched on words exactly as a quote is, so wrapping, \
         emphasis and an argument list cannot manufacture a drift, and any one `::` segment \
         is enough. Error, under the baseline ratchet like every other citation defect a \
         person here can fix: this is a latch on a population that is already correct, not \
         a backlog.",
};

pub fn citation_label_not_cited(citations: &[LineCitation]) -> Check {
    let violations = citations
        .iter()
        .filter(|c| {
            c.dead_reason().is_none()
                && c.quotes.is_empty()
                && !c.symbols.is_empty()
                && !c.symbols.iter().any(|s| quote_matches(s, &c.range))
        })
        .map(|c| {
            Violation::new(
                format!("{}:{}", c.file, c.line),
                format!(
                    "the label {} names something the lines `{}` cites do not say{}",
                    c.label,
                    c.anchor(),
                    c.moved_clause()
                ),
            )
            .concerning(format!("{} {}", c.label, c.anchor()))
            .fixed_by(c.fix.clone())
        })
        .collect();
    Check::new(&CITATION_LABEL_NOT_CITED, violations)
}

pub const UNVERIFIED_LINE_CITATION: CheckSpec = CheckSpec {
    id: "unverified-line-citation",
    title: "A line citation with nothing to hold it to",
    severity: Severity::Info,
    rationale:
        "A citation with neither anchor can only be checked for existence, and a range that \
         slid onto the wrong lines still exists. Info is not the whole answer to that and \
         was never meant to be — seven citations rotted through this exact gap and nothing \
         found them (#632). What closes the part of it that the document can close is \
         `citation-label-not-cited`, which reads the symbol a code citation labels as the \
         anchor a quote would have been. What is left here is the residue: a citation whose \
         label restates the line number and whose prose says nothing about the passage. \
         There, the document holds no claim about the target at all, and only a recorded \
         digest of the cited lines could tell a slide from an edit — an artifact with a \
         staleness question of its own, weighed against this and declined (#632). So the \
         severity stays Info, because the remedy — quote the passage, label the symbol, \
         widen to a stable range, or drop the fragment — is a judgement about the document \
         and not a defect in the corpus. Never gates, never baselined. The count is the \
         thing to watch: it is how much of the citation surface is taken on trust — and \
         this repository does watch it, holding the population to a committed list a person has to \
         edit down, because a population nobody counts is one that grows (#899).",
};

pub fn unverified_line_citation(citations: &[LineCitation]) -> Check {
    let violations = citations
        .iter()
        .filter(|c| c.is_unanchored())
        .map(|c| {
            Violation::new(
                format!("{}:{}", c.file, c.line),
                format!(
                    "`{}` names lines but nothing beside the link quotes them or names what \
                     they say, so only their existence was checked",
                    c.anchor()
                ),
            )
        })
        .collect();
    Check::new(&UNVERIFIED_LINE_CITATION, violations)
}

pub const CITATION_RANGE_STATED_TWICE: CheckSpec = CheckSpec {
    id: "citation-range-stated-twice",
    title: "A citation's label and its link name different lines",
    severity: Severity::Error,
    rationale:
        "The house style states the cited range twice — `[`file.rs:12-19`](../file.rs#L12-L19)` \
         — and a citation in that style writes both copies. Until \
         #622 nothing read the left-hand one, so the two could disagree indefinitely: the \
         scan sees the fragment, and the label is what a reader's eye lands on. The failure \
         this forecloses is half a repair. A citation that slid is fixed by editing a \
         number, and editing the one number that resolves leaves the other one lying. No \
         citation disagreed on the day this landed, which is the point — it is a latch on a \
         population that is already correct, not a backlog. A label that names no range is \
         the other house form and not a finding: most citations of code label a symbol.",
};

pub fn citation_range_stated_twice(citations: &[LineCitation]) -> Check {
    let violations = citations
        .iter()
        .filter_map(|c| {
            let stated = label_range(&c.label)?;
            if stated == c.fragment {
                return None;
            }
            Some(Violation::new(
                format!("{}:{}", c.file, c.line),
                format!(
                    "the label says `{}` and the link points at `{}`",
                    render_fragment(stated),
                    render_fragment(c.fragment)
                ),
            ))
        })
        .collect();
    Check::new(&CITATION_RANGE_STATED_TWICE, violations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    // ── Fixture plumbing: a citing document and a target in one tempdir ──────

    fn cite(target_text: &str, doc: &str) -> (tempfile::TempDir, Vec<LineCitation>) {
        cite_named("target.md", target_text, doc)
    }

    /// As [`cite`], with the target under a name of the caller's choosing — the citations
    /// of code this module exists for do not live in `.md` files.
    fn cite_named(
        name: &str,
        target_text: &str,
        doc: &str,
    ) -> (tempfile::TempDir, Vec<LineCitation>) {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("docs")).unwrap();
        std::fs::write(tmp.path().join(name), target_text).unwrap();
        std::fs::write(tmp.path().join("docs/doc.md"), doc).unwrap();
        let links = super::super::checks::prose_links("docs/doc.md", &tmp.path().join("docs"), doc);
        let read = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
        let cites = collect(tmp.path(), &links, &read);
        (tmp, cites)
    }

    const TARGET: &str = "\
one filler line
The graph does not merely contain knowledge — it holds the life of the knowing.
a trailing line
";

    #[test]
    fn a_quoted_citation_whose_line_says_it_is_clean() {
        let (_tmp, c) = cite(
            TARGET,
            "\"The graph does not merely contain knowledge\" ([`target.md:2`](../target.md#L2)).\n",
        );
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].quotes.len(), 1, "{:?}", c[0].quotes);
        assert!(dead_line_citation(&c).passed());
        assert!(slid_line_citation(&c).passed());
        assert!(unverified_line_citation(&c).passed());
    }

    /// #563's prescribed mutation: shift the target by inserting a line above the cited
    /// one, and the citation must go red — the range still exists, still holds text, and
    /// the text is now the wrong text.
    #[test]
    fn inserting_a_line_above_the_cited_passage_is_a_slide() {
        let shifted = format!("a new line, added later\n{TARGET}");
        let (_tmp, c) = cite(
            &shifted,
            "\"The graph does not merely contain knowledge\" ([`target.md:2`](../target.md#L2)).\n",
        );
        let check = slid_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(
            check.violations[0].detail.contains("target.md#L2"),
            "{}",
            check.violations[0].detail
        );
        // And it says where the passage went, which is the repair (#622).
        assert_eq!(c[0].moved_to, Some(LineFragment { start: 3, end: 3 }));
        assert!(
            check.violations[0]
                .detail
                .contains("the passage is now at L3"),
            "{}",
            check.violations[0].detail
        );
        // Still alive — the slide is exactly the case the dead check cannot see.
        assert!(dead_line_citation(&c).passed());
    }

    #[test]
    fn a_citation_past_the_end_of_the_file_is_dead() {
        let (_tmp, c) = cite(TARGET, "See [`target.md:9`](../target.md#L9).\n");
        let check = dead_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(check.violations[0].detail.contains("past the end"));
    }

    #[test]
    fn a_citation_of_a_blank_line_is_dead() {
        let (_tmp, c) = cite("text\n\nmore\n", "See [`target.md:2`](../target.md#L2).\n");
        let check = dead_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(
            check.violations[0].detail.contains("blank"),
            "{}",
            check.violations[0].detail
        );
    }

    #[test]
    fn a_backwards_range_is_dead() {
        let (_tmp, c) = cite(TARGET, "See [`target.md`](../target.md#L3-L2).\n");
        assert_eq!(dead_line_citation(&c).violations.len(), 1);
    }

    #[test]
    fn a_quoteless_citation_is_reported_unverified_not_passed() {
        let (_tmp, c) = cite(
            TARGET,
            "The rule is stated at [`target.md:2`](../target.md#L2).\n",
        );
        assert!(dead_line_citation(&c).passed());
        assert!(slid_line_citation(&c).passed());
        let check = unverified_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert_eq!(check.severity, Severity::Info);
    }

    /// The mispairing that shaped the design: two citations in one sentence, each with its
    /// own quote. Nearness would hand the second link the first link's quote.
    #[test]
    fn each_citation_pairs_with_its_own_quote() {
        let target = "renaming a node severs edges, so choose well\nrenaming severs edges here\n";
        let doc = "\"renaming a node severs edges, so choose well\" ([`t:1`](../target.md#L1)); \
                   \"renaming severs edges here\" ([`t:2`](../target.md#L2)).\n";
        let (_tmp, c) = cite(target, doc);
        assert_eq!(c.len(), 2);
        assert!(
            slid_line_citation(&c).passed(),
            "{:?}",
            slid_line_citation(&c).violations
        );
    }

    /// The house's other form: the quote follows the citation, introduced by a colon.
    #[test]
    fn a_quote_after_the_link_is_paired_when_introduced() {
        let (_tmp, c) = cite(
            TARGET,
            "[`target.md:2`](../target.md#L2): \"it holds the life of the knowing\".\n",
        );
        assert_eq!(c[0].quotes.len(), 1, "{:?}", c[0].quotes);
        assert!(slid_line_citation(&c).passed());
    }

    /// `([cite]). "Term" is…` opens a new sentence. Adopting it as the quote was a
    /// measured false positive.
    #[test]
    fn a_quoted_term_opening_the_next_sentence_is_not_the_quote() {
        let (_tmp, c) = cite(
            TARGET,
            "([`target.md:2`](../target.md#L2)). \"Some defined term of ours\" is discussed.\n",
        );
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
    }

    #[test]
    fn a_blockquote_with_an_attribution_line_is_a_quote() {
        let doc = "\
> The graph does not merely contain knowledge — it holds
> the life of the knowing.
> — [`target.md:2`](../target.md#L2), on holding
";
        let (_tmp, c) = cite(TARGET, doc);
        assert_eq!(c[0].quotes.len(), 1);
        assert!(
            slid_line_citation(&c).passed(),
            "{:?}",
            slid_line_citation(&c).violations
        );
    }

    /// An aside blockquote that happens to carry a citation mid-sentence is not quoting
    /// the lines it cites; holding its own prose against them was a measured false
    /// positive.
    #[test]
    fn an_aside_blockquote_is_not_an_attribution() {
        let doc = "\
> **Landed later**, and this aside explains where. The type is
> [`target.md:2`](../target.md#L2) and the rest moved on.
";
        let (_tmp, c) = cite(TARGET, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
    }

    // ── The fenced form (#758) ──────────────────────────────────────────────

    const GUARD: &str = "\
fn unlicensed_edge() {
    // a class with no `edges:` has named no relationships
    if class.edges.is_empty() || class.edge_policy == EdgePolicy::Characteristic {
        continue;
    }
}
";

    /// The house's other way of quoting a passage: introduce it with a colon and show it.
    /// `is_boundary` ends the paragraph at the fence, so this is the one candidate that has
    /// to be looked for past a boundary — and for as long as it was not, a document that had
    /// written its quote down in the most explicit form available was read as quoting
    /// nothing.
    #[test]
    fn a_fence_the_citation_introduces_is_a_quote() {
        let doc = "\
`unlicensed_edge` short-circuits on an empty edge list
([`t.rs:3-5`](../t.rs#L3-L5)):

```rust
if class.edges.is_empty() || class.edge_policy == EdgePolicy::Characteristic { continue; }
```
";
        let (_tmp, c) = cite_named("t.rs", GUARD, doc);
        assert_eq!(c[0].quotes.len(), 1, "{:?}", c[0].quotes);
        assert!(slid_line_citation(&c).passed());
        // And it is no longer in the group that is taken on trust.
        assert!(unverified_line_citation(&c).passed());
    }

    /// The failure this exists for: #723's two and #758's two all still resolved, still held
    /// text, and the text was something else. The fenced quote is what decides it, and the
    /// finding names the range to transcribe — the floor, as always, being where the words
    /// are: the guard's closing brace holds none, so the suggestion stops at `continue;` and
    /// widening it back out to the whole statement is the author's call.
    #[test]
    fn a_fenced_quote_that_slid_is_reported_with_its_new_range() {
        let doc = "\
`unlicensed_edge` short-circuits on an empty edge list
([`t.rs:1-2`](../t.rs#L1-L2)):

```rust
if class.edges.is_empty() || class.edge_policy == EdgePolicy::Characteristic { continue; }
```
";
        let (_tmp, c) = cite_named("t.rs", GUARD, doc);
        let check = slid_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(
            check.violations[0]
                .detail
                .contains("the passage is now at L3-L4"),
            "{}",
            check.violations[0].detail
        );
    }

    /// A rendering is not a transcription. RFC-0020 shows `3 question(s) opened by this
    /// update` against a source line reading `"{} question(s) opened by this update` — the
    /// words are legitimately not the file's words, so adopting a `text` fence as a quote
    /// would report a drift no repair could clear.
    #[test]
    fn a_fence_tagged_for_a_rendering_is_not_a_quote() {
        let target = "\
    let mut out = format!(
        \"{} question(s) opened by this update — nothing was changed\",
        movements.len()
    );
";
        let doc = "\
The renderer is explicit about the temptation it is refusing
([`t.rs:1-4`](../t.rs#L1-L4)):

```text
3 question(s) opened by this update — nothing was changed
```
";
        let (_tmp, c) = cite_named("t.rs", target, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
        assert!(slid_line_citation(&c).passed());
        assert_eq!(unverified_line_citation(&c).violations.len(), 1);
    }

    /// Adjacency, on the side the fence is on. RFC-0031 cites `starts_a_block` and then
    /// shows the *input* that defeated it; a paragraph that says something in words before
    /// its fence is introducing an example, not quoting the lines it cited.
    #[test]
    fn a_fence_introduced_in_words_is_not_adopted() {
        let doc = "\
[`t.rs:3-5`](../t.rs#L3-L5) read any line whose head is a bare token as a key,
and a wrapped prose line is often exactly that shape:

```rust
decades: there were still 22,498 acres of them in 1954.
```
";
        let (_tmp, c) = cite_named("t.rs", GUARD, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
    }

    /// The tag names a language, and the language has to be the cited file's. A Rust
    /// snippet beside a citation of a `.md` file is an illustration of something.
    #[test]
    fn a_fence_naming_another_language_is_not_a_quote() {
        let doc = "\
The rule reads as ([`target.md:2`](../target.md#L2)):

```rust
if class.edges.is_empty() { continue; }
```
";
        let (_tmp, c) = cite(TARGET, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
    }

    /// The body runs to the fence that closes it, past a shorter one it shows (#3085).
    #[test]
    fn a_longer_fence_is_read_to_its_own_end() {
        let lines: Vec<String> = ["````md", "a", "```", "b", "```", "````", "c"]
            .map(String::from)
            .into();
        assert_eq!(fence_info(&lines[0]), Some("md"));
        assert_eq!(fence_body(&lines, 0).as_deref(), Some("a\n```\nb\n```"));
    }

    /// An unterminated fence has no body to hold anything to, and guessing where it ends
    /// would be inventing the quote.
    #[test]
    fn an_unclosed_fence_yields_no_quote() {
        let doc = "\
`unlicensed_edge` short-circuits ([`t.rs:3-5`](../t.rs#L3-L5)):

```rust
if class.edges.is_empty() || class.edge_policy == EdgePolicy::Characteristic { continue; }
";
        let (_tmp, c) = cite_named("t.rs", GUARD, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
    }

    // ── The introduced blockquote (#899) ────────────────────────────────────

    /// The fenced form's twin, and what the house writes when the passage is prose. Held
    /// out of the checked set by the same boundary for the same reason, and found the same
    /// way — by counting the population rather than by reading the extractor.
    #[test]
    fn a_blockquote_the_citation_introduces_is_a_quote() {
        let doc = "\
The model says it once, about a search
([`target.md:2`](../target.md#L2)):

> The graph does not merely contain knowledge — it holds the life of the knowing.
";
        let (_tmp, c) = cite(TARGET, doc);
        assert_eq!(c[0].quotes.len(), 1, "{:?}", c[0].quotes);
        assert!(slid_line_citation(&c).passed());
        // And it is no longer in the group that is taken on trust.
        assert!(unverified_line_citation(&c).passed());
    }

    /// The failure this exists for. RFC-0018 cited `checks.rs:1739` and set the sentence it
    /// was arguing from underneath in a blockquote; the passage was at 1994 and the
    /// citation had landed inside an unrelated violation push, 255 lines away, with every
    /// gate green. The quote was on the page the whole time.
    #[test]
    fn a_blockquoted_passage_that_slid_is_reported_with_its_new_range() {
        let shifted = format!("a new line, added later\n{TARGET}");
        let doc = "\
The rationale states the gap in as many words
([`target.md:2`](../target.md#L2)):

> The graph does not merely contain knowledge — it holds the life of the knowing.
";
        let (_tmp, c) = cite(&shifted, doc);
        let check = slid_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(
            check.violations[0]
                .detail
                .contains("the passage is now at L3"),
            "{}",
            check.violations[0].detail
        );
    }

    /// A blockquote spanning several lines is one quote, and its markers are its own voice
    /// exactly as a fence's indentation is.
    #[test]
    fn a_wrapped_blockquote_is_read_as_one_passage() {
        let doc = "\
Stated in full ([`target.md:2`](../target.md#L2)):

> The graph does not merely contain knowledge
> — it holds the life of the knowing.
";
        let (_tmp, c) = cite(TARGET, doc);
        assert_eq!(c[0].quotes.len(), 1, "{:?}", c[0].quotes);
        assert!(slid_line_citation(&c).passed());
    }

    /// Adjacency, on the side the blockquote is on — and the measured case that made the
    /// rule worth stating. RFC-0030 cites a line, finishes its sentence, and only then sets
    /// off a passage; the words in the gap are what say the blockquote is the next thought
    /// rather than the cited one.
    #[test]
    fn a_blockquote_introduced_in_words_is_not_adopted() {
        let doc = "\
The constraint holds ([`target.md:2`](../target.md#L2)). That page is opened
over `file://` and settles it:

> Something else entirely, which this citation never claimed.
";
        let (_tmp, c) = cite(TARGET, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
    }

    /// An aside under a paragraph that happens to end in a citation is not a quotation of
    /// it. The full stop is what says so, by the same decision that keeps `([cite]). "Term"
    /// is…` out — see [`is_gap_char`].
    #[test]
    fn an_aside_under_a_citation_is_not_a_quote() {
        let doc = "\
The rule is stated in one line ([`target.md:2`](../target.md#L2)).

> **Landed later**, and this aside explains where it went afterwards.
";
        let (_tmp, c) = cite(TARGET, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
        assert_eq!(unverified_line_citation(&c).violations.len(), 1);
    }

    /// A citation inside an aside is the attribution form's business, and a second aside
    /// below is not the first one's evidence.
    #[test]
    fn a_blockquote_under_a_blockquote_is_two_asides() {
        let doc = "\
> **Landed later**, and this aside explains where. The type is
> [`target.md:2`](../target.md#L2) and the rest moved on:

> The graph does not merely contain knowledge — it holds the life of the knowing.
";
        let (_tmp, c) = cite(TARGET, doc);
        assert!(c[0].quotes.is_empty(), "{:?}", c[0].quotes);
    }

    /// Wrapping, emphasis, case and comment markers are a quotation's own voice; words
    /// are what must survive. The target here is a doc comment whose continuation
    /// markers interrupt every multi-line passage.
    #[test]
    fn markers_and_punctuation_do_not_manufacture_a_drift() {
        let target = "\
//! - **Path** — a sibling repository read where it sits. Not fetched, not hashed, not
//!   locked, because hashing a working tree that changes under you records nothing.
";
        let doc = "a path dependency is \"not fetched, not hashed, not locked, because hashing \
                   a working tree that changes under you records nothing\" \
                   ([`deps.rs:1-2`](../target.md#L1-L2)).\n";
        let (_tmp, c) = cite(target, doc);
        assert!(
            slid_line_citation(&c).passed(),
            "{:?}",
            slid_line_citation(&c).violations
        );
    }

    #[test]
    fn an_ellipsis_elides_and_order_still_binds() {
        let target = "Any elector may call one by naming the branch and then notifying the rest\n";
        let ok = cite(
            target,
            "\"call one by … notifying the rest\" ([`t:1`](../target.md#L1)).\n",
        )
        .1;
        assert!(
            slid_line_citation(&ok).passed(),
            "{:?}",
            slid_line_citation(&ok).violations
        );
        let out_of_order = cite(
            target,
            "\"notifying the rest … call one by\" ([`t:1`](../target.md#L1)).\n",
        )
        .1;
        assert_eq!(slid_line_citation(&out_of_order).violations.len(), 1);
    }

    /// Word boundaries: a quote must not match inside other words.
    #[test]
    fn a_quote_matches_whole_words_only() {
        let target = "the rationale is presented\n";
        let (_tmp, c) = cite(
            target,
            "\"ration ale is present\" ([`t:1`](../target.md#L1)).\n",
        );
        assert_eq!(slid_line_citation(&c).violations.len(), 1);
    }

    /// A heading anchor stays a heading anchor: no fragment, no citation, no finding.
    #[test]
    fn a_heading_anchor_is_not_a_line_citation() {
        let (_tmp, c) = cite(TARGET, "See [the section](../target.md#the-section).\n");
        assert!(c.is_empty());
    }

    /// The file not resolving is `broken-prose-link`'s finding; the fragment is not
    /// additionally blamed.
    #[test]
    fn a_missing_file_is_not_this_checks_finding() {
        let (_tmp, c) = cite(TARGET, "See [`gone`](../gone.md#L2).\n");
        assert!(c.is_empty());
    }

    #[test]
    fn no_citations_is_clean() {
        assert!(dead_line_citation(&[]).passed());
        assert!(slid_line_citation(&[]).passed());
        assert!(unverified_line_citation(&[]).passed());
        assert!(citation_range_stated_twice(&[]).passed());
    }

    // ── Where it went (#622) ────────────────────────────────────────────────

    fn moved(quote: &str, text: &str) -> Relocation {
        relocate(quote, text)
    }

    #[test]
    fn a_passage_that_moved_is_found_at_its_new_lines() {
        let text = "alpha\nbeta\nthe passage worth citing\ngamma\n";
        assert_eq!(
            moved("the passage worth citing", text),
            Relocation::Found(LineFragment { start: 3, end: 3 })
        );
    }

    /// The window is the passage, not everything above it. Every start line before the
    /// passage also completes the quote; the last one is the answer.
    #[test]
    fn the_tightest_window_is_the_one_reported() {
        let text = "filler\nfiller\nfiller\nthe passage worth citing\n";
        assert_eq!(
            moved("the passage worth citing", text),
            Relocation::Found(LineFragment { start: 4, end: 4 })
        );
    }

    #[test]
    fn a_passage_spanning_lines_relocates_as_a_range() {
        let text = "one\ntwo\nthe passage worth citing runs on\nacross a second line\nlast\n";
        assert_eq!(
            moved(
                "the passage worth citing runs on across a second line",
                text
            ),
            Relocation::Found(LineFragment { start: 3, end: 4 })
        );
    }

    /// Comment markers and wrapping are the quotation's own voice on this side too —
    /// relocation and drift-detection must agree about what a match is, or a citation
    /// could be called slid and then relocated onto the very lines it already cited.
    #[test]
    fn relocation_reads_words_the_way_the_drift_check_does() {
        let text = "//! - **Path** — a sibling repository read where it sits. Not fetched,\n                    //!   not hashed, not locked.\n";
        assert_eq!(
            moved("not fetched, not hashed, not locked", text),
            Relocation::Found(LineFragment { start: 1, end: 2 })
        );
    }

    /// Two copies of the passage, and no number is the answer. Guessing the first would
    /// be a measurement's shape on a coin flip.
    #[test]
    fn a_passage_appearing_twice_is_ambiguous_not_the_first_one() {
        let text = "the passage worth citing\nfiller\nthe passage worth citing\n";
        assert_eq!(
            moved("the passage worth citing", text),
            Relocation::Ambiguous
        );
    }

    #[test]
    fn a_passage_that_is_gone_is_absent() {
        let text = "alpha\nbeta\ngamma\n";
        assert_eq!(moved("the passage worth citing", text), Relocation::Absent);
    }

    /// Absent and Ambiguous both mean silence: a slid citation still goes red, and the
    /// message simply stops after saying so.
    #[test]
    fn an_unlocatable_passage_reports_the_slide_and_suggests_nothing() {
        let (_tmp, c) = cite(
            "the passage was rewritten entirely\n",
            "\"The graph does not merely contain knowledge\" ([`t:1`](../target.md#L1)).\n",
        );
        let check = slid_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert_eq!(c[0].moved_to, None);
        assert!(
            !check.violations[0].detail.contains("now at"),
            "{}",
            check.violations[0].detail
        );
    }

    /// A citation past the end of the file can still be relocated, and a reader fixing it
    /// wants the same sentence a slide gives them.
    #[test]
    fn a_dead_citation_names_the_repair_when_its_quote_still_locates_it() {
        let (_tmp, c) = cite(
            TARGET,
            "\"it holds the life of the knowing\" ([`t:9`](../target.md#L9)).\n",
        );
        let check = dead_line_citation(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(
            check.violations[0]
                .detail
                .contains("the passage is now at L2"),
            "{}",
            check.violations[0].detail
        );
    }

    /// A correct citation is never searched for: relocation is the expensive path and it
    /// must stay on the failing branch.
    #[test]
    fn a_citation_that_still_holds_its_passage_is_not_relocated() {
        let (_tmp, c) = cite(
            TARGET,
            "\"The graph does not merely contain knowledge\" ([`t:2`](../target.md#L2)).\n",
        );
        assert_eq!(c[0].moved_to, None);
    }

    // ── The range, stated twice (#622) ──────────────────────────────────────

    fn lr(s: &str) -> Option<(usize, usize)> {
        label_range(s).map(|f| (f.start, f.end))
    }

    #[test]
    fn the_label_forms_this_repository_writes_all_parse() {
        assert_eq!(lr("`astro.config.mjs:243-246`"), Some((243, 246)));
        assert_eq!(lr("`t:1`"), Some((1, 1)));
        assert_eq!(
            lr("`0002:139-142`"),
            Some((139, 142)),
            "an RFC number, not a file"
        );
        assert_eq!(lr("`:40-41`"), Some((40, 41)), "the file is understood");
        assert_eq!(lr("`checks.rs:12\u{2013}19`"), Some((12, 19)), "an en dash");
    }

    /// A label that names no range is the other house form and not a finding — most
    /// citations of code label the symbol, not the line.
    #[test]
    fn a_label_naming_no_range_yields_nothing_to_compare() {
        assert_eq!(lr("unknown-class"), None);
        assert_eq!(lr("RFC-0002"), None, "trailing digits, but no colon");
        assert_eq!(lr("the identity gate"), None);
        assert_eq!(lr("`Class::new`"), None);
        assert_eq!(lr(""), None);
    }

    #[test]
    fn a_label_agreeing_with_its_fragment_is_clean() {
        let (_tmp, c) = cite(
            TARGET,
            "See [`target.md:2`](../target.md#L2) for the rule.\n",
        );
        assert_eq!(c[0].label, "`target.md:2`");
        assert!(citation_range_stated_twice(&c).passed());
    }

    /// Half a repair: the fragment was re-pointed and the label was left behind. Nothing
    /// read the label until #622, so this shipped silently.
    #[test]
    fn a_label_disagreeing_with_its_fragment_is_a_finding() {
        let (_tmp, c) = cite(
            TARGET,
            "See [`target.md:2`](../target.md#L3) for the rule.\n",
        );
        let check = citation_range_stated_twice(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(
            check.violations[0].detail.contains("`L2`")
                && check.violations[0].detail.contains("`L3`"),
            "{}",
            check.violations[0].detail
        );
    }

    #[test]
    fn a_range_label_disagreeing_at_one_end_is_a_finding() {
        let (_tmp, c) = cite(TARGET, "See [`target.md:1-2`](../target.md#L1-L3).\n");
        assert_eq!(citation_range_stated_twice(&c).violations.len(), 1);
    }

    // ── The label, as an anchor (#632) ──────────────────────────────────────

    fn syms(label: &str, target: &str) -> Vec<String> {
        label_symbols(label, target)
    }

    #[test]
    fn a_backticked_label_that_is_not_a_coordinate_names_a_symbol() {
        assert_eq!(syms("`unknown-class`", "../checks.rs"), ["unknown class"]);
        assert_eq!(
            syms("`report::YidamBlock::current()`", "../report.rs"),
            ["report", "yidamblock", "current"]
        );
        assert_eq!(
            syms("`run_checks_with(&root, &opts, &overlay)`", "../mod.rs"),
            ["run checks with"],
            "the argument list is the call site's, not the file's"
        );
    }

    /// Four refusals, each a measured false positive rather than caution. A label that
    /// restates the coordinate, or names the file, says nothing about what the lines hold.
    #[test]
    fn a_label_that_states_no_symbol_anchors_nothing() {
        assert!(
            syms("`checks.rs:1109`", "../checks.rs").is_empty(),
            "a range"
        );
        assert!(
            syms("`356`", "../due.rs").is_empty(),
            "the continuation form, three lines of one file cited in a row"
        );
        assert!(
            syms("the identity gate", "../checks.rs").is_empty(),
            "prose about the argument, not a name from the file"
        );
        assert!(
            syms("`lint/mod.rs`", "../../yidam/cli/src/cmd/lint/mod.rs").is_empty(),
            "the label is the file it links to"
        );
        assert!(syms("``", "../checks.rs").is_empty());
    }

    #[test]
    fn a_symbol_label_the_cited_lines_do_not_say_is_a_finding() {
        let target = "fn unrelated() {}\npub fn unknown_class(nodes: &[Node]) -> Check {\n";
        let (_tmp, c) = cite_named(
            "checks.rs",
            target,
            "the class an instance belongs to ([`unknown-class`](../checks.rs#L1), Error).\n",
        );
        let check = citation_label_not_cited(&c);
        assert_eq!(check.violations.len(), 1);
        assert!(
            check.violations[0].detail.contains("`unknown-class`")
                && check.violations[0].detail.contains("checks.rs#L1"),
            "{}",
            check.violations[0].detail
        );
        // The slide the two enforcing halves cannot see: the line exists and holds text.
        assert!(dead_line_citation(&c).passed());
        assert!(slid_line_citation(&c).passed());
        // And it is no longer merely reported — the partition moved it.
        assert!(unverified_line_citation(&c).passed());
    }

    #[test]
    fn a_symbol_label_the_cited_lines_do_say_is_clean() {
        let target = "fn unrelated() {}\npub fn unknown_class(nodes: &[Node]) -> Check {\n";
        let (_tmp, c) = cite_named(
            "checks.rs",
            target,
            "the class an instance belongs to ([`unknown-class`](../checks.rs#L2), Error).\n",
        );
        assert!(
            citation_label_not_cited(&c).passed(),
            "{:?}",
            citation_label_not_cited(&c).violations
        );
        assert!(unverified_line_citation(&c).passed());
    }

    /// The quote is the better evidence and decides alone. A citation carrying both is
    /// judged exactly as it was before the label became readable — otherwise every
    /// symbol-labelled citation of a *passage* would be asked to repeat its own label.
    #[test]
    fn a_quote_beside_the_link_decides_and_the_label_is_not_consulted() {
        let target = "The graph does not merely contain knowledge.\n";
        let (_tmp, c) = cite_named(
            "checks.rs",
            target,
            "\"The graph does not merely contain knowledge\" ([`some_symbol_absent_here`](../checks.rs#L1)).\n",
        );
        assert!(!c[0].quotes.is_empty(), "{:?}", c[0].quotes);
        assert!(slid_line_citation(&c).passed());
        assert!(
            citation_label_not_cited(&c).passed(),
            "{:?}",
            citation_label_not_cited(&c).violations
        );
    }

    /// One partition, four checks: a dead range is dead, and is not additionally blamed
    /// for what its label says.
    #[test]
    fn a_dead_citation_is_not_also_a_label_finding() {
        let (_tmp, c) = cite_named(
            "checks.rs",
            "pub fn unknown_class() {}\n",
            "([`unknown-class`](../checks.rs#L9)).\n",
        );
        assert_eq!(dead_line_citation(&c).violations.len(), 1);
        assert!(citation_label_not_cited(&c).passed());
        assert!(unverified_line_citation(&c).passed());
    }

    /// Any one `::` segment is enough. The alternative reports a citation of `current()`
    /// for not repeating its module path, which is a fact about Rust and not about the
    /// citation.
    #[test]
    fn one_segment_of_a_qualified_label_is_enough() {
        let (_tmp, c) = cite_named(
            "report.rs",
            "impl YidamBlock {\n    pub fn current() -> Self {\n",
            "the fields [`report::YidamBlock::current()`](../report.rs#L2) already assembles\n",
        );
        assert!(
            citation_label_not_cited(&c).passed(),
            "{:?}",
            citation_label_not_cited(&c).violations
        );
    }

    // ── The seven (#627, reconstructed) ─────────────────────────────────────

    /// The six RFC-0018 citations #627 repointed by hand, as the diff's two sides write
    /// them: `(label, line before the repair, line after it)`.
    const REPOINTED: &[(&str, usize, usize)] = &[
        ("unknown-class", 472, 749),
        ("undeclared-property", 823, 988),
        ("missing-property", 881, 1138),
        ("property-type", 1032, 1383),
        ("unlicensed-edge", 1098, 1443),
        ("edge-target-class", 1164, 1508),
    ];

    /// `checks.rs` as it stood when the seven were repointed, at every line either side of
    /// the repair cites. Filler elsewhere — non-blank filler, because a citation of a blank
    /// line is the one case `dead-line-citation` already had.
    fn checks_rs_at_the_repair() -> String {
        // The real content at each cited line, read out of the tree at 5a0249e.
        let real: &[(usize, &str)] = &[
            (472, "/// shape `analytic_note` is exempted for, one field over. Deciding automatically which"),
            (749, "pub fn unknown_class(nodes: &[Node], defined: &HashSet<String>) -> Check {"),
            (823, "         it is not in the graph at all.\","),
            (988, "pub fn undeclared_property("),
            // 881 is the one the #600 gate did catch: the repair above it left it blank.
            (881, ""),
            (1138, "pub fn missing_property(nodes: &[Node], classes: &[Class]) -> Check {"),
            (1032, "/// the others reports a statement the ontology actually made being contradicted: a property"),
            (1383, "pub fn property_type("),
            (1098, "    for n in nodes {"),
            (1443, "pub fn unlicensed_edge(nodes: &[Node], classes: &[Class]) -> Check {"),
            (1164, "                    class.rel,"),
            (1508, "pub fn edge_target_class(nodes: &[Node], classes: &[Class]) -> Check {"),
            // RFC-0019's citation, the one carrying a quote.
            (1460, "            }"),
            (1461, "            let v = Violation::new("),
            (1462, "                &n.rel,"),
            (1495, "         its own never claimed to be complete. Only links landing on another instance are \\"),
            (1496, "         read: a link to the class file or into the catalog is a citation, not a \\"),
            (1497, "         relationship. A class that declares no `edges:` has said nothing and is not \\"),
        ];
        let mut lines = vec!["    // a line of some other check entirely".to_string(); 1600];
        for (n, text) in real {
            lines[n - 1] = (*text).to_string();
        }
        lines.join("\n") + "\n"
    }

    /// RFC-0018's sentence and RFC-0019's, with the line numbers each side of 5a0249e
    /// writes. `at` picks the tuple element that supplies the fragment.
    fn the_seven_doc(before: bool) -> String {
        let pick = |i: usize| match before {
            true => REPOINTED[i].1,
            false => REPOINTED[i].2,
        };
        let mut s = String::from(
            "`.ont.yml` now declares, and lint now enforces: the class an instance belongs to\n",
        );
        for (i, (label, _, _)) in REPOINTED.iter().enumerate() {
            let _ = writeln!(s, "([`{label}`](../checks.rs#L{}), Error), and", pick(i));
        }
        let (a, b) = match before {
            true => (1460, 1462),
            false => (1495, 1497),
        };
        let _ = write!(
            s,
            "\n`unlicensed-edge`'s own rationale draws this line already \
             ([`checks.rs:{a}-{b}`](../checks.rs#L{a}-L{b})): *a link to the class file or \
             into the catalog is a citation, not a relationship.*\n"
        );
        s
    }

    /// #632's proof obligation. Seven citations had already slid when a person found them
    /// by hand (#627); **five were invisible to every gate**, and those five are what this
    /// check exists for. The other two are the shapes the gate already had: one range went
    /// blank, and one carried a quote.
    #[test]
    fn the_seven_citations_627_repointed_by_hand_are_all_reported() {
        let (_tmp, c) = cite_named(
            "checks.rs",
            &checks_rs_at_the_repair(),
            &the_seven_doc(true),
        );
        assert_eq!(c.len(), 7, "the fixture must hold all seven");

        let label = citation_label_not_cited(&c);
        assert_eq!(
            label.violations.len(),
            5,
            "the five nothing could see:\n{:?}",
            label.violations
        );
        for (name, _, _) in REPOINTED.iter().filter(|(_, old, _)| *old != 881) {
            assert!(
                label
                    .violations
                    .iter()
                    .any(|v| v.detail.contains(&format!("`{name}`"))),
                "{name} is not among the findings: {:?}",
                label.violations
            );
        }
        assert_eq!(
            dead_line_citation(&c).violations.len(),
            1,
            "`missing-property` cited L881, which the repair above it had left blank"
        );
        assert_eq!(
            slid_line_citation(&c).violations.len(),
            1,
            "RFC-0019's citation quoted its passage, so the gate already had it"
        );
        // Seven citations, seven findings, no citation counted twice.
        assert!(unverified_line_citation(&c).passed());
    }

    /// The same seven, repointed as #627 repointed them, against the same file: silent for
    /// the right reason. Without this the test above passes on a check that reports
    /// everything.
    #[test]
    fn the_seven_go_quiet_once_repointed() {
        let (_tmp, c) = cite_named(
            "checks.rs",
            &checks_rs_at_the_repair(),
            &the_seven_doc(false),
        );
        assert_eq!(c.len(), 7);
        for check in [
            citation_label_not_cited(&c),
            dead_line_citation(&c),
            slid_line_citation(&c),
            citation_range_stated_twice(&c),
        ] {
            assert!(check.passed(), "{}: {:?}", check.id, check.violations);
        }
    }

    // ── The fix mode (#1633) ─────────────────────────────────────────────────

    /// `doc` citing `target`, rewritten, and the rewrite read back: the new text, and
    /// whether the four enforcing checks now pass on it.
    fn rewrite(name: &str, target: &str, doc: &str) -> (String, bool) {
        let (_tmp, c) = cite_named(name, target, doc);
        let out = LineCitation::rewrite(doc, &c);
        let (_tmp, again) = cite_named(name, target, &out);
        let clean = [
            dead_line_citation(&again),
            slid_line_citation(&again),
            citation_label_not_cited(&again),
            citation_range_stated_twice(&again),
        ]
        .iter()
        .all(Check::passed);
        (out, clean)
    }

    const QUOTED_AT_2: &str =
        "\"The graph does not merely contain knowledge\" ([`target.md:2`](../target.md#L2)).\n";

    #[test]
    fn a_single_line_citation_that_slid_is_rewritten_label_and_fragment() {
        let shifted = format!("a new line, added later\n{TARGET}");
        let (out, clean) = rewrite("target.md", &shifted, QUOTED_AT_2);
        assert_eq!(
            out,
            "\"The graph does not merely contain knowledge\" ([`target.md:3`](../target.md#L3)).\n"
        );
        assert!(clean, "the rewrite left a finding: {out}");
    }

    #[test]
    fn a_range_citation_that_slid_is_rewritten_as_a_range() {
        let target = "head\nthe first half of a passage\nand its second half here\ntail\n";
        let doc = "\"the first half of a passage and its second half\" \
                   ([`target.md:2-3`](../target.md#L2-L3)).\n";
        let (out, clean) = rewrite("target.md", &format!("x\ny\n{target}"), doc);
        assert_eq!(
            out,
            "\"the first half of a passage and its second half\" \
             ([`target.md:4-5`](../target.md#L4-L5)).\n"
        );
        assert!(clean, "{out}");
    }

    /// The en dash a label may write is kept, and the rest of the document is untouched
    /// byte for byte — including a CRLF line ending and the lines around the citation.
    #[test]
    fn only_the_digits_change() {
        let target = "head\nthe first half of a passage\nand its second half here\ntail\n";
        let doc = "intro line, L2 and #L2-L3 in prose\r\n\"the first half of a passage and its \
                   second half\" ([`target.md:2\u{2013}3`](../target.md#L2-L3)).\r\nend\n";
        let (out, clean) = rewrite("target.md", &format!("x\n{target}"), doc);
        assert_eq!(
            out,
            "intro line, L2 and #L2-L3 in prose\r\n\"the first half of a passage and its \
             second half\" ([`target.md:3\u{2013}4`](../target.md#L3-L4)).\r\nend\n"
        );
        assert!(clean, "{out}");
    }

    #[test]
    fn two_citations_on_one_line_are_each_rewritten() {
        let target = "head\nrenaming a node severs edges\nfiller\nchoose the name well\n";
        let doc = "\"renaming a node severs edges\" ([`target.md:2`](../target.md#L2)) and \
                   \"choose the name well\" ([`target.md:4`](../target.md#L4)).\n";
        let (out, clean) = rewrite("target.md", &format!("x\n{target}"), doc);
        assert_eq!(
            out,
            "\"renaming a node severs edges\" ([`target.md:3`](../target.md#L3)) and \
             \"choose the name well\" ([`target.md:5`](../target.md#L5)).\n"
        );
        assert!(clean, "{out}");
    }

    /// A symbol label anchors the citation and states no range, so only the fragment moves.
    #[test]
    fn a_symbol_labelled_citation_moves_its_fragment_only() {
        let target = "fn unrelated() {}\npub fn unknown_class(nodes: &[Node]) -> Check {\n";
        let doc = "the class ([`unknown-class`](../checks.rs#L1), Error).\n";
        let (out, clean) = rewrite("checks.rs", target, doc);
        assert_eq!(
            out,
            "the class ([`unknown-class`](../checks.rs#L2), Error).\n"
        );
        assert!(clean, "{out}");
    }

    #[test]
    fn an_ambiguous_passage_is_left_alone() {
        let target = format!("x\n{TARGET}The graph does not merely contain knowledge.\n");
        let (out, clean) = rewrite("target.md", &target, QUOTED_AT_2);
        assert_eq!(out, QUOTED_AT_2);
        assert!(!clean, "the slide must still be reported");
    }

    #[test]
    fn a_passage_that_is_gone_is_left_alone() {
        let (out, clean) = rewrite("target.md", "one\ntwo\nthree\n", QUOTED_AT_2);
        assert_eq!(out, QUOTED_AT_2);
        assert!(!clean, "the slide must still be reported");
    }

    /// A `::` label is one anchor per segment. Here `unique_fn` is found in one place and
    /// exactly as wide as the citation, but `shared_mod` is in two: one ambiguous anchor
    /// vetoes the repair even though the other alone would decide it. The suggestion, which
    /// takes the first anchor found, still names L2.
    #[test]
    fn one_ambiguous_anchor_vetoes_a_found_one() {
        let target = "fn unrelated() {}\npub fn unique_fn() {}\n\
                      // shared_mod is used here\n// and shared_mod here\n";
        let doc = "the function ([`shared_mod::unique_fn`](../checks.rs#L1)).\n";
        let (_tmp, c) = cite_named("checks.rs", target, doc);
        assert_eq!(c[0].moved_to, Some(LineFragment { start: 2, end: 2 }));
        assert_eq!(c[0].repair, None);
        assert_eq!(LineCitation::rewrite(doc, &c), doc);
    }

    /// Two anchors, each found once and each exactly as wide as the citation, in different
    /// places: the file does not say which one the citation meant, so nothing is written.
    #[test]
    fn two_anchors_found_apart_are_left_alone() {
        let target = "fn unrelated() {}\npub fn first_fn() {}\nfiller\npub fn second_fn() {}\n";
        let doc = "the pair ([`first_fn::second_fn`](../checks.rs#L1)).\n";
        let (_tmp, c) = cite_named("checks.rs", target, doc);
        assert_eq!(c[0].moved_to, Some(LineFragment { start: 2, end: 2 }));
        assert_eq!(c[0].repair, None);
        assert_eq!(LineCitation::rewrite(doc, &c), doc);
    }

    /// The suggestion is a floor: three cited lines, one quoted. Any of three placements is
    /// consistent with the file, so none is written.
    #[test]
    fn a_citation_wider_than_its_quote_is_left_alone() {
        let target = "head\nthe passage worth citing\nmore of the function\nits end\n";
        let doc = "\"the passage worth citing\" ([`target.md:2-4`](../target.md#L2-L4)).\n";
        let (_tmp, c) = cite_named("target.md", &format!("x\ny\nz\n{target}"), doc);
        assert_eq!(c[0].moved_to, Some(LineFragment { start: 5, end: 5 }));
        assert_eq!(c[0].repair, None);
        assert_eq!(LineCitation::rewrite(doc, &c), doc);
    }

    /// A label already disagreeing with its fragment is a half-finished repair, which
    /// `citation-range-stated-twice` names. The fragment is decided and moves; the label is
    /// not the rewrite's to settle, so it stays wrong and the finding stays standing.
    #[test]
    fn a_label_stating_another_range_is_not_rewritten() {
        let shifted = format!("x\n{TARGET}");
        let doc =
            "\"The graph does not merely contain knowledge\" ([`target.md:9`](../target.md#L2)).\n";
        let (out, clean) = rewrite("target.md", &shifted, doc);
        assert_eq!(
            out,
            "\"The graph does not merely contain knowledge\" ([`target.md:9`](../target.md#L3)).\n"
        );
        assert!(!clean, "the disagreeing label must still be reported");
    }

    #[test]
    fn a_second_rewrite_changes_nothing() {
        let shifted = format!("a new line, added later\n{TARGET}");
        let (once, _) = rewrite("target.md", &shifted, QUOTED_AT_2);
        let (twice, clean) = rewrite("target.md", &shifted, &once);
        assert_eq!(once, twice);
        assert!(clean);
    }

    #[test]
    fn the_bare_continuation_label_is_rewritten_with_its_fragment() {
        let shifted = format!("x\n{TARGET}");
        let doc = "\"The graph does not merely contain knowledge\" ([`2`](../target.md#L2)).\n";
        let (out, clean) = rewrite("target.md", &shifted, doc);
        assert_eq!(
            out,
            "\"The graph does not merely contain knowledge\" ([`3`](../target.md#L3)).\n"
        );
        assert!(clean, "{out}");
    }
}
