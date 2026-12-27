//! The query language: text to a path, per RFC-0018.
//!
//! # Lexing is one rule, and it is the reason the grammar works
//!
//! > **Split on whitespace that is not inside `"…"` or `[…]`. Classify each token by its own
//! > shape. Never re-lex a token.**
//!
//! Relationship names contain hyphens — four of `examples/streamflow`'s six do, and 173 of
//! the 275 relationships authored across this repository's example and test corpora — and so
//! do the hop arrows. A character-level grammar in which `-` is both an ident continuation
//! and an arrow affix has *no* parse of `reach -measured-by-> gage`, and two parses of
//! `assumption <-supports- study-design` (`supports`/`study-design`, and
//! `supports-study`/`design`), both halves of which are real names in the test corpora.
//!
//! So a hop is one whitespace-delimited token, the relationship is whatever sits inside its
//! fixed affixes, taken verbatim, and whitespace around a hop is **required**. That is the
//! only syntactic obligation this surface imposes, and it buys an unambiguous grammar with
//! no backtracking and no lookahead.
//!
//! The alternative — lexing against the corpus's declared names, so the longest known
//! relationship wins — was rejected in the RFC: it makes the same string parse differently
//! in two repositories.

use std::fmt;

/// A predicate's comparison.
///
/// `Contains` is **contiguous, case-insensitive substring containment over the value's
/// serialized text**. Deliberately *not* `keyword_retrieve`'s rule, which splits on
/// whitespace, matches any term at any distance, scores the result, and searches three
/// concatenated fields. Only the single-word case coincides, and a surface that borrowed the
/// name without the semantics would be the worse kind of consistency.
///
/// The four ordering operators are **`date` and `number` only**, the two declared types with
/// an order. RFC-0018 deferred them because there was no numeric type, and an ordering that
/// fell back to lexical comparison would be right on `date` and a trap on the other four;
/// RFC-0040 added `number` rather than the fallback. [`super::check`] rejects them elsewhere
/// rather than answering lexically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Eq,
    Ne,
    Contains,
    Lt,
    Le,
    Gt,
    Ge,
    /// `prop?` — the property is absent. Takes no operand.
    ///
    /// Distinct from every other operator in that it reads the *shape* of a node rather than
    /// a value, so it is legal on any declared type. `question[closed?]` is a question nobody
    /// has closed.
    Absent,
}

impl Op {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Eq => "=",
            Self::Ne => "!=",
            Self::Contains => "~",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Absent => "?",
        }
    }

    /// Whether this is one of the four `date`-only comparisons.
    pub fn is_ordering(&self) -> bool {
        matches!(self, Self::Lt | Self::Le | Self::Gt | Self::Ge)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pred {
    pub prop: String,
    pub op: Op,
    pub value: String,
    /// `?` between the operator and the operand: **an absent property satisfies this too**.
    ///
    /// One rule with no exceptions rather than a special case on the ordering operators. The
    /// default — an absent property never matches, for any operator including `!=` — is the
    /// rule RFC-0018 argued for and it stays; `?` is how a caller opts out of it in the one
    /// place they mean to, at the predicate, visibly.
    ///
    /// It exists because the canonical interval question needs it and the filter language is
    /// a conjunction: *"tenures open in 1893"* is `began<=1893, ended>?1893`, and the second
    /// half is a disjunction — after 1893, **or** never ended — that no conjunction of the
    /// operators above can express. Eleven classes across six measured corpora are shaped
    /// that way (#725).
    pub or_absent: bool,
    /// `#rel` or `#^rel`: **the predicate counts links, and `prop` is the relationship** (#2298).
    ///
    /// The count is the number of distinct nodes at the other end of `prop` from this node —
    /// links it authors for [`Dir::Out`], links that land on it for [`Dir::In`] — and the
    /// operand is a non-negative integer. Two links to one node count once, which is
    /// RFC-0072's rule for an edge's cardinality, so a step's degree and the bound a class
    /// declares are one number. RFC-0084 records why this is not the aggregation RFC-0018
    /// declined: the report carries per-step totals, and no per-node count was in it.
    pub degree: Option<Dir>,
}

impl Pred {
    /// The predicate as it would be written, for a report or a diagnosis.
    ///
    /// Shared by the report's step view and by the absence diagnosis, which formatted it
    /// themselves and would otherwise be two spellings of one predicate — and the second copy
    /// is the one that stops matching the first.
    pub fn spelled(&self) -> String {
        format!(
            "{}{}{}{}{}",
            match self.degree {
                None => "",
                Some(Dir::Out) => "#",
                Some(Dir::In) => "#^",
            },
            self.prop,
            self.op.as_str(),
            match self.or_absent {
                true => "?",
                false => "",
            },
            self.value
        )
    }
}

/// One step: a class pattern, optionally entered by similarity, optionally filtered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// A declared class name, or `*`.
    pub class: String,
    /// The anchor text of a similarity entry, if this step is one.
    ///
    /// The class is **required** even here. A bare `~"…"` cannot be typechecked before it
    /// runs: the first hop's verdict depends on the source class's `edge_policy`, and the
    /// source class would be whatever retrieval happened to return.
    pub anchor: Option<String>,
    pub filter: Vec<Pred>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dir {
    /// `-rel->` — follow the edge in its authoring direction.
    Out,
    /// `<-rel-` — follow it backwards.
    In,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    pub relationship: String,
    pub direction: Dir,
    /// Predicates on the link's own qualifiers (RFC-0097), all of which one link must satisfy.
    /// Only `=`, `!=` and `?`, and never a degree: [`parse_hop`] refuses the rest.
    pub filter: Vec<Pred>,
}

impl Hop {
    /// The hop as it would be written.
    pub fn spelled(&self) -> String {
        let filter = match self.filter.is_empty() {
            true => String::new(),
            false => format!("[{}]", self.spelled_filter()),
        };
        match self.direction {
            Dir::Out => format!("-{}{filter}->", self.relationship),
            Dir::In => format!("<-{}{filter}-", self.relationship),
        }
    }

    /// The predicates alone, comma-separated, as they sit between the brackets.
    pub fn spelled_filter(&self) -> String {
        let preds: Vec<String> = self.filter.iter().map(Pred::spelled).collect();
        preds.join(",")
    }
}

/// A path: `steps.len() == hops.len() + 1`, always.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Query {
    pub steps: Vec<Step>,
    pub hops: Vec<Hop>,
}

impl Query {
    /// The step a hop leaves from, and the one it lands on.
    pub fn ends(&self, hop: usize) -> (&Step, &Step) {
        (&self.steps[hop], &self.steps[hop + 1])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    /// Token index, where the failure is attributable to one.
    pub token: Option<usize>,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

fn err(message: impl Into<String>, token: Option<usize>) -> ParseError {
    ParseError {
        message: message.into(),
        token,
    }
}

// ── lexing ────────────────────────────────────────────────────────────────────

/// Split on whitespace that is not inside `"…"` or `[…]`.
///
/// A backslash escapes the next character inside a quoted span, so `\"` does not close it.
pub fn tokens(query: &str) -> Vec<String> {
    let text = |span: std::ops::Range<usize>| query[span].to_string();
    token_spans(query).into_iter().map(text).collect()
}

/// Where each of [`tokens`] is in `query`.
fn token_spans(query: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    // Where the token being read starts, while one is.
    let mut from = None;
    let mut quoted = false;
    let mut depth = 0usize;
    let mut escaped = false;
    for (at, ch) in query.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if quoted => {
                escaped = true;
                continue;
            }
            '"' => quoted = !quoted,
            '[' if !quoted => depth += 1,
            ']' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }
        if ch.is_whitespace() && !quoted && depth == 0 {
            out.extend(from.take().map(|start| start..at));
        } else if from.is_none() {
            from = Some(at);
        }
    }
    out.extend(from.map(|start| start..query.len()));
    out
}

/// `query` with each step at the class `old` moved to `new`, or none where no step is at it.
/// Nothing else changes: not an anchor's words, a filter, a relationship or the spacing.
pub(crate) fn rename_class(query: &str, old: &str, new: &str) -> Option<String> {
    let mut out = query.to_string();
    // From the end back, so that no change moves the span of another.
    for span in token_spans(query).into_iter().rev() {
        let token = &query[span.clone()];
        let class = token.split(['[', '~']).next().unwrap_or_default();
        if matches!(shape(token), Shape::Step(_)) && class == old {
            out.replace_range(span.start..span.start + old.len(), new);
        }
    }
    (out != query).then_some(out)
}

/// `query` with the name and the operand of each step's predicate changed to what `to` answers
/// for it. Nothing else changes, spacing and quotes included.
///
/// None where the result would not read as that: a name no query can write, for example. `to` is
/// not asked about a count of links, or about a filter on a hop, neither of which is a property.
pub(crate) fn rewrite_filters(
    query: &str,
    to: impl Fn(&Step, &Pred) -> Option<Pred>,
) -> Option<String> {
    let was = parse(query).ok()?;
    let mut want = was.clone();
    let mut changes = vec![];
    // A path alternates, so every second token is a step.
    let steps = token_spans(query).into_iter().step_by(2);
    for (i, (span, step)) in steps.zip(&was.steps).enumerate() {
        let Some(open) = query[span.clone()].find('[') else {
            continue;
        };
        let body = span.start + open + 1..span.end - 1;
        for (j, part) in filter_spans(&query[body.clone()]).into_iter().enumerate() {
            let pred = &step.filter[j];
            let Some(new) = to(step, pred).filter(|_| pred.degree.is_none()) else {
                continue;
            };
            let end = body.start + part.end;
            let text = query[body.start + part.start..end].trim_start();
            let start = end - text.len();
            if new.value != pred.value {
                let (_, _, rest) = split_op(text, i).ok()?;
                let raw = rest.strip_prefix('?').unwrap_or(rest).trim_start();
                let at = end - raw.len();
                let value = operand(&new.value, raw.starts_with('"'));
                changes.push((at..at + raw.trim_end().len(), value));
            }
            if new.prop != pred.prop {
                changes.push((start..start + pred.prop.len(), new.prop.clone()));
            }
            want.steps[i].filter[j] = new;
        }
    }
    let mut out = query.to_string();
    // From the end back, so that no change moves the span of another.
    changes.sort_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (span, text) in changes {
        out.replace_range(span, &text);
    }
    (parse(&out).ok()? == want).then_some(out)
}

/// `value` as a predicate's operand: bare where every character of it may be, unless the one it
/// replaces was quoted.
fn operand(value: &str, quoted: bool) -> String {
    let bare = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/');
    match !quoted && !value.is_empty() && value.chars().all(bare) {
        true => value.to_string(),
        false => format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"")),
    }
}

/// What a token is, by its own shape and nothing else.
enum Shape<'a> {
    Forward(&'a str),
    Backward(&'a str),
    Step(&'a str),
}

fn shape(token: &str) -> Shape<'_> {
    // Length guards keep `->` and `<--` out: an arrow with no relationship inside it names
    // no relationship, and is a step token that will fail to be a class.
    if let Some(rest) = token.strip_prefix("<-").and_then(|r| r.strip_suffix('-')) {
        if !rest.is_empty() {
            return Shape::Backward(rest);
        }
    }
    if let Some(rest) = token.strip_prefix('-').and_then(|r| r.strip_suffix("->")) {
        if !rest.is_empty() {
            return Shape::Forward(rest);
        }
    }
    Shape::Step(token)
}

// ── parsing ───────────────────────────────────────────────────────────────────

/// [`ident_ok`] as a JSON Schema pattern, for a declaration that names what a query will write.
pub(crate) const IDENT_PATTERN: &str = "^[A-Za-z_][A-Za-z0-9_-]*$";

/// Whether a query can write this as a property's name, or a link qualifier's.
pub(crate) fn ident_ok(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A relationship name this surface cannot express.
///
/// Reported by name rather than mis-lexed. The affix rule means a name that begins or ends
/// with `-` would make `<-rel-` ambiguous again, and one containing `>` or whitespace could
/// not survive tokenizing.
fn relationship_ok(name: &str) -> bool {
    !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains(['>', '<', '[', ']', '"', '~'])
        && !name.chars().any(char::is_whitespace)
}

/// Unescape a quoted span's body: `\"` and `\\` only.
fn unquote(raw: &str, token: usize) -> Result<String, ParseError> {
    let body = raw
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .ok_or_else(|| err(format!("unterminated quoted value in `{raw}`"), Some(token)))?;
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some(next @ ('"' | '\\')) => out.push(next),
            Some(other) => {
                return Err(err(
                    format!("`\\{other}` is not an escape — only `\\\"` and `\\\\` are"),
                    Some(token),
                ))
            }
            None => return Err(err("a value ends in a lone backslash", Some(token))),
        }
    }
    Ok(out)
}

fn parse_value(raw: &str, token: usize) -> Result<String, ParseError> {
    match raw.starts_with('"') {
        true => unquote(raw, token),
        false => match raw.is_empty() {
            true => Err(err("a predicate has no value", Some(token))),
            false => Ok(raw.to_string()),
        },
    }
}

/// Parse the text a `[...]` filter holds, as a filter on its own (#1029).
///
/// `retrieve --where` takes exactly the grammar a step's brackets take, with the brackets
/// off: `began<=1893,ended>?1893`. One parser rather than a second grammar, because a
/// predicate that parses in a `query` and not in a `--where`, or the reverse, is the surface
/// disagreeing with itself about what a predicate is. Errors name no token — there is no
/// query around them to point into — and the message is the one `parse` would give.
pub fn parse_where(raw: &str) -> Result<Vec<Pred>, ParseError> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(err("an empty `where` — write at least one predicate", None));
    }
    // A caller that wrote the brackets meant the same thing; take them off rather than
    // reject `[` as an operator-less predicate.
    let raw = raw
        .strip_prefix('[')
        .and_then(|r| r.strip_suffix(']'))
        .unwrap_or(raw);
    let preds = parse_filter(raw, 0).map_err(|e| ParseError { token: None, ..e })?;
    // A `where` filters rows that arrive without their links, so a count of links has nothing
    // to read. Refused by name rather than answered as zero (#2298).
    if let Some(p) = preds.iter().find(|p| p.degree.is_some()) {
        return Err(err(
            format!(
                "`{}` counts links, and a `where` filters nodes without their links — \
                 write it in a `query` step instead",
                p.spelled()
            ),
            None,
        ));
    }
    Ok(preds)
}

/// Where each predicate of a filter's body is: split on commas outside quotes, since a value may
/// legitimately contain one.
fn filter_spans(raw: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let (mut from, mut quoted, mut escaped) = (0, false, false);
    for (at, ch) in raw.char_indices() {
        match ch {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                out.push(from..at);
                from = at + 1;
            }
            _ => {}
        }
    }
    out.push(from..raw.len());
    out
}

fn parse_filter(raw: &str, token: usize) -> Result<Vec<Pred>, ParseError> {
    let mut out = Vec::new();
    for span in filter_spans(raw) {
        let part = &raw[span];
        let part = part.trim();
        if part.is_empty() {
            return Err(err("an empty predicate between commas", Some(token)));
        }
        if let Some(counted) = part.strip_prefix('#') {
            out.push(parse_degree(part, counted, token)?);
            continue;
        }
        let (prop, op, rest) = split_op(part, token)?;
        let prop = prop.trim();
        if !ident_ok(prop) {
            return Err(err(format!("`{prop}` is not a property name"), Some(token)));
        }
        if op == Op::Absent {
            if !rest.trim().is_empty() {
                return Err(err(
                    format!(
                        "`{prop}?` tests whether the property is absent and takes no value — \
                         for a comparison that an absent property also satisfies, write the \
                         `?` after the operator, as `{prop}>?{}`",
                        rest.trim()
                    ),
                    Some(token),
                ));
            }
            // `or_absent` stays false: it is the affix, and `Op::Absent` *is* the test. Both
            // true would spell the predicate `closed??`.
            out.push(Pred {
                prop: prop.to_string(),
                op,
                value: String::new(),
                or_absent: false,
                degree: None,
            });
            continue;
        }
        let (or_absent, value) = match rest.strip_prefix('?') {
            Some(value) => (true, value),
            None => (false, rest),
        };
        out.push(Pred {
            prop: prop.to_string(),
            op,
            value: parse_value(value.trim(), token)?,
            or_absent,
            degree: None,
        });
    }
    Ok(out)
}

/// Split a predicate at its operator: what precedes it, the operator, and what follows.
fn split_op(part: &str, token: usize) -> Result<(&str, Op, &str), ParseError> {
    // First operator character wins, so a value may contain `=` and `~`.
    //
    // Widening this set is safe for the same reason the original three were: `ident_ok`
    // admits none of these characters, so the first one in a predicate is always the
    // operator and never a byte of the property name. A value may still hold any of them,
    // because a value is whatever follows the operator.
    let at = part.find(['=', '!', '~', '<', '>', '?']).ok_or_else(|| {
        err(
            format!("`{part}` is not a predicate — it has no operator"),
            Some(token),
        )
    })?;
    let (prop, rest) = part.split_at(at);
    let (op, rest) = match rest.as_bytes() {
        [b'!', b'=', ..] => (Op::Ne, &rest[2..]),
        [b'!', ..] => {
            return Err(err(
                format!("`!` is not an operator — write `!=` (in `{part}`)"),
                Some(token),
            ))
        }
        [b'<', b'=', ..] => (Op::Le, &rest[2..]),
        [b'<', ..] => (Op::Lt, &rest[1..]),
        [b'>', b'=', ..] => (Op::Ge, &rest[2..]),
        [b'>', ..] => (Op::Gt, &rest[1..]),
        // `?` in operator position is the absence test, and it takes no operand. A `?`
        // *after* an operator is the or-absent affix below, which is a different thing
        // and is why this arm has to say which one the caller wrote.
        [b'?', ..] => (Op::Absent, &rest[1..]),
        [b'=', ..] => (Op::Eq, &rest[1..]),
        _ => (Op::Contains, &rest[1..]),
    };
    Ok((prop, op, rest))
}

/// A degree predicate: `#rel=1`, `#^rel>=2` (#2298, RFC-0084).
///
/// `part` is the whole predicate, for messages; `counted` is it with the `#` taken off. The
/// relationship has to be an identifier, which is narrower than a hop allows: a hop is its
/// own token and its affixes delimit the name, but here the name is ended by the first
/// operator character, so a relationship holding `=` or `!` would split in the wrong place.
fn parse_degree(part: &str, counted: &str, token: usize) -> Result<Pred, ParseError> {
    let (direction, counted) = match counted.strip_prefix('^') {
        Some(rest) => (Dir::In, rest),
        None => (Dir::Out, counted),
    };
    let (relationship, op, rest) = split_op(counted, token)?;
    let relationship = relationship.trim();
    if !ident_ok(relationship) {
        return Err(err(
            format!(
                "`{relationship}` is not a relationship a count can name — `#` takes a \
                 relationship written as an identifier (in `{part}`)"
            ),
            Some(token),
        ));
    }
    if matches!(op, Op::Contains | Op::Absent) || rest.starts_with('?') {
        return Err(err(
            format!(
                "`{part}` counts links, and a count takes `=`, `!=`, `<`, `<=`, `>` or `>=` \
                 — never `~`, `?`, or an or-absent `?`: every node has a count"
            ),
            Some(token),
        ));
    }
    let value = rest.trim();
    if value.parse::<u64>().is_err() {
        return Err(err(
            format!("`{value}` is not a count — `{part}` needs a whole number, such as `1`"),
            Some(token),
        ));
    }
    Ok(Pred {
        prop: relationship.to_string(),
        op,
        value: value.to_string(),
        or_absent: false,
        degree: Some(direction),
    })
}

fn parse_step(raw: &str, token: usize) -> Result<Step, ParseError> {
    // `[` before `~` would put the filter inside the anchor text, which the tokenizer's
    // bracket depth already forbids; splitting on the first of either is enough.
    let (head, filter) = match raw.split_once('[') {
        Some((head, rest)) => {
            let body = rest
                .strip_suffix(']')
                .ok_or_else(|| err(format!("unclosed `[` in `{raw}`"), Some(token)))?;
            (head, parse_filter(body, token)?)
        }
        None => (raw, Vec::new()),
    };
    let (class, anchor) = match head.split_once('~') {
        Some((class, text)) => (class, Some(parse_value(text, token)?)),
        None => (head, None),
    };
    if class == "*" {
        return Ok(Step {
            class: class.to_string(),
            anchor,
            filter,
        });
    }
    if !ident_ok(class) {
        return Err(err(
            match class.is_empty() {
                true => "a step names no class — an anchor must say which class it enters \
                         (`concept~\"…\"`), because a hop out of an unknown class cannot be \
                         checked before it runs"
                    .to_string(),
                false => format!("`{class}` is not a class name"),
            },
            Some(token),
        ));
    }
    Ok(Step {
        class: class.to_string(),
        anchor,
        filter,
    })
}

/// A hop's inside: the relationship, then a filter on the link's qualifiers if it has one.
///
/// The arrows are already off, so the first `[` can only open the filter: no relationship this
/// surface writes holds one, and [`relationship_ok`] keeps it so.
fn parse_hop(raw: &str, direction: Dir, token: usize) -> Result<Hop, ParseError> {
    let (relationship, filter) = match raw.split_once('[') {
        Some((relationship, rest)) => {
            let body = rest.strip_suffix(']').ok_or_else(|| {
                err(
                    format!(
                        "a hop's filter goes between its relationship and its arrow, as \
                         `-rel[name=value]->` or `<-rel[name=value]-` (in `{raw}`)"
                    ),
                    Some(token),
                )
            })?;
            (relationship, parse_filter(body, token)?)
        }
        None => (raw, Vec::new()),
    };
    if relationship.is_empty() || !relationship_ok(relationship) {
        return Err(err(
            format!(
                "`{relationship}` cannot be written as a hop: a relationship name may not \
                 begin or end with `-`, or contain whitespace, `<`, `>`, `[`, `]`, `\"` or `~`"
            ),
            Some(token),
        ));
    }
    if let Some(p) = filter
        .iter()
        .find(|p| p.degree.is_some() || !matches!(p.op, Op::Eq | Op::Ne | Op::Absent))
    {
        return Err(err(
            format!(
                "`{}` is not a filter a hop takes: a link qualifier holds one of a closed set \
                 of values, so it takes `=`, `!=` or `?`",
                p.spelled()
            ),
            Some(token),
        ));
    }
    Ok(Hop {
        relationship: relationship.to_string(),
        direction,
        filter,
    })
}

pub fn parse(query: &str) -> Result<Query, ParseError> {
    let tokens = tokens(query);
    if tokens.is_empty() {
        return Err(err("empty query", None));
    }
    let mut steps = Vec::new();
    let mut hops = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        match shape(token) {
            // The invariant, stated once: a step is expected exactly when the counts are
            // equal, and a hop exactly when there is one more step than hop. Anything else
            // is a shape error, and saying which one is most of the diagnosis.
            Shape::Step(raw) => {
                if steps.len() != hops.len() {
                    return Err(err(
                        format!("two steps in a row — `{token}` needs a hop before it"),
                        Some(index),
                    ));
                }
                steps.push(parse_step(raw, index)?);
            }
            Shape::Forward(rel) | Shape::Backward(rel) => {
                if steps.len() != hops.len() + 1 {
                    return Err(err(
                        format!("`{token}` has no step to leave from"),
                        Some(index),
                    ));
                }
                let direction = match shape(token) {
                    Shape::Backward(_) => Dir::In,
                    _ => Dir::Out,
                };
                hops.push(parse_hop(rel, direction, index)?);
            }
        }
    }
    if steps.len() != hops.len() + 1 {
        return Err(err(
            "the query ends on a hop — every hop has to land on a class",
            None,
        ));
    }
    Ok(Query { steps, hops })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(class: &str) -> Step {
        Step {
            class: class.to_string(),
            anchor: None,
            filter: Vec::new(),
        }
    }

    #[test]
    fn a_bare_class_is_a_one_step_path() {
        let q = parse("reach").unwrap();
        assert_eq!(q.steps, vec![step("reach")]);
        assert!(q.hops.is_empty());
    }

    /// The case a character-level grammar cannot parse: `-` is the arrow's tail and a legal
    /// character inside the relationship it wraps.
    #[test]
    fn a_hyphenated_relationship_lexes_because_the_hop_is_one_token() {
        let q = parse("reach -measured-by-> gage").unwrap();
        assert_eq!(q.steps, vec![step("reach"), step("gage")]);
        assert_eq!(
            q.hops,
            vec![Hop {
                relationship: "measured-by".to_string(),
                direction: Dir::Out,
                filter: Vec::new(),
            }]
        );
    }

    /// The two-parse case, from the causal-inference test corpus: `supports` on
    /// `study-design`, against `supports-study` on `design`. Only one of those is a token.
    #[test]
    fn a_backward_hop_takes_its_relationship_verbatim() {
        let q = parse("assumption <-supports- study-design").unwrap();
        assert_eq!(q.steps[1].class, "study-design");
        assert_eq!(q.hops[0].relationship, "supports");
        assert_eq!(q.hops[0].direction, Dir::In);

        let q = parse("intervention <-contrasts-with- intervention").unwrap();
        assert_eq!(q.hops[0].relationship, "contrasts-with");
    }

    #[test]
    fn a_path_alternates_steps_and_hops() {
        let q = parse("reach -measured-by-> gage -sources-from-> concept").unwrap();
        assert_eq!(q.steps.len(), 3);
        assert_eq!(q.hops.len(), 2);
        let (from, to) = q.ends(1);
        assert_eq!(from.class, "gage");
        assert_eq!(to.class, "concept");
    }

    #[test]
    fn a_query_that_ends_on_a_hop_is_refused() {
        let e = parse("reach -measured-by->").unwrap_err();
        assert!(e.message.contains("ends on a hop"), "{e}");
    }

    #[test]
    fn two_steps_in_a_row_are_refused() {
        let e = parse("reach gage").unwrap_err();
        assert!(e.message.contains("two steps in a row"), "{e}");
    }

    #[test]
    fn a_hop_with_no_step_to_leave_from_is_refused() {
        let e = parse("-measured-by-> gage").unwrap_err();
        assert!(e.message.contains("no step to leave from"), "{e}");
    }

    /// Whitespace around a hop is the one syntactic obligation, so its absence has to be a
    /// diagnosis rather than a surprise: the whole string is then one step token.
    #[test]
    fn a_hop_without_whitespace_is_not_a_hop() {
        let e = parse("reach-measured-by->gage").unwrap_err();
        assert!(e.message.contains("is not a class name"), "{e}");
    }

    // ── predicates ────────────────────────────────────────────────────────────

    #[test]
    fn a_filter_parses_its_operators() {
        let q = parse("reach[regulated~yes,length_km=24,claim_tag!=open]").unwrap();
        assert_eq!(
            q.steps[0].filter,
            vec![
                Pred {
                    prop: "regulated".into(),
                    op: Op::Contains,
                    value: "yes".into(),
                    or_absent: false,
                    degree: None,
                },
                Pred {
                    prop: "length_km".into(),
                    op: Op::Eq,
                    value: "24".into(),
                    or_absent: false,
                    degree: None,
                },
                Pred {
                    prop: "claim_tag".into(),
                    op: Op::Ne,
                    value: "open".into(),
                    or_absent: false,
                    degree: None,
                },
            ]
        );
    }

    /// The value `examples/streamflow` actually holds. It has spaces, a comma-free em dash,
    /// and would end the token without quoting.
    #[test]
    fn a_quoted_value_survives_spaces_and_non_ascii() {
        let q = parse(r#"reach[regulated="yes — inherited from upstream"]"#).unwrap();
        assert_eq!(q.steps[0].filter[0].value, "yes — inherited from upstream");
    }

    #[test]
    fn a_quoted_value_escapes_only_quote_and_backslash() {
        let q = parse(r#"reach[label="a \"quoted\" thing"]"#).unwrap();
        assert_eq!(q.steps[0].filter[0].value, "a \"quoted\" thing");
        let e = parse(r#"reach[label="a \n thing"]"#).unwrap_err();
        assert!(e.message.contains("is not an escape"), "{e}");
    }

    /// A bare value may begin with a digit, which an ident may not — `observed_on=2026-08`
    /// is the case that proves `bare` is a wider class than `ident`.
    #[test]
    fn a_bare_value_may_begin_with_a_digit() {
        let q = parse("gage[parameter=00060,observed_on=2026-08]").unwrap();
        assert_eq!(q.steps[0].filter[0].value, "00060");
        assert_eq!(q.steps[0].filter[1].value, "2026-08");
    }

    /// First operator character wins, so a value containing `=` needs no escape.
    #[test]
    fn the_first_operator_character_wins() {
        let q = parse("gage[units=cfs=1]").unwrap();
        assert_eq!(q.steps[0].filter[0].op, Op::Eq);
        assert_eq!(q.steps[0].filter[0].value, "cfs=1");
    }

    #[test]
    fn a_lone_bang_is_diagnosed_rather_than_read_as_contains() {
        let e = parse("reach[claim_tag!open]").unwrap_err();
        assert!(e.message.contains("write `!=`"), "{e}");
    }

    // ── ordering and absence (#725) ───────────────────────────────────────────

    #[test]
    fn the_four_ordering_operators_parse_with_their_two_character_forms() {
        let q = parse("tenure[began<1893,ended<=1893,opened>1893,closed>=1893]").unwrap();
        let ops: Vec<Op> = q.steps[0].filter.iter().map(|p| p.op).collect();
        assert_eq!(ops, vec![Op::Lt, Op::Le, Op::Gt, Op::Ge]);
        // The operand is what follows the whole operator, not what follows its first byte.
        assert!(q.steps[0].filter.iter().all(|p| p.value == "1893"));
    }

    /// The predicate this whole feature exists for: the filter language is a conjunction, and
    /// *ended after 1893 or never ended* is a disjunction. `?` is where it goes.
    #[test]
    fn the_or_absent_affix_sits_between_the_operator_and_the_operand() {
        let q = parse("tenure[began<=1893,ended>?1893]").unwrap();
        assert_eq!(q.steps[0].filter[0].op, Op::Le);
        assert!(!q.steps[0].filter[0].or_absent);
        assert_eq!(q.steps[0].filter[1].op, Op::Gt);
        assert!(q.steps[0].filter[1].or_absent);
        assert_eq!(q.steps[0].filter[1].value, "1893");
    }

    /// One rule and no exceptions: `?` is the affix on every operator, not a special case on
    /// the ordering ones.
    #[test]
    fn the_or_absent_affix_applies_to_every_operator() {
        let q = parse(r#"reach[claim_tag=?open,claim_tag!=?open,label~?flow]"#).unwrap();
        assert!(q.steps[0].filter.iter().all(|p| p.or_absent));
        let ops: Vec<Op> = q.steps[0].filter.iter().map(|p| p.op).collect();
        assert_eq!(ops, vec![Op::Eq, Op::Ne, Op::Contains]);
    }

    #[test]
    fn a_bare_question_mark_is_the_absence_test_and_takes_no_operand() {
        let q = parse("question[closed?]").unwrap();
        assert_eq!(q.steps[0].filter[0].op, Op::Absent);
        assert_eq!(q.steps[0].filter[0].value, "");
        // Not both: `or_absent` is the affix, and spelling it here would render `closed??`.
        assert!(!q.steps[0].filter[0].or_absent);
        assert_eq!(q.steps[0].filter[0].spelled(), "closed?");
    }

    /// The two spellings of `?` are one character apart and mean different things, so the one
    /// that is almost certainly a mistake names the other.
    #[test]
    fn an_absence_test_carrying_a_value_names_the_affix_it_probably_meant() {
        let e = parse("tenure[ended?1893]").unwrap_err();
        assert!(e.message.contains("takes no value"), "{e}");
        assert!(e.message.contains("ended>?1893"), "{e}");
    }

    /// The widened operator set may not change how an existing predicate lexes. `ident_ok`
    /// admits none of the operator characters, so the first one is always the operator — and
    /// a value is free to contain any of them.
    #[test]
    fn a_value_may_still_contain_an_operator_character() {
        let q = parse("gage[url=https://x/y?a=1,note~>=]").unwrap();
        assert_eq!(q.steps[0].filter[0].op, Op::Eq);
        assert_eq!(q.steps[0].filter[0].value, "https://x/y?a=1");
        assert!(!q.steps[0].filter[0].or_absent);
        assert_eq!(q.steps[0].filter[1].op, Op::Contains);
        assert_eq!(q.steps[0].filter[1].value, ">=");
    }

    /// A predicate is echoed into the report and into the absence diagnosis, and both read
    /// this. Every operator has to survive the round trip or one of them prints wrong.
    #[test]
    fn every_operator_spells_back_to_what_was_parsed() {
        for written in [
            "a=1", "a!=1", "a~1", "a<1", "a<=1", "a>1", "a>=1", "a?", "a=?1", "a<=?1", "a>?1",
        ] {
            let q = parse(&format!("reach[{written}]")).unwrap();
            assert_eq!(q.steps[0].filter[0].spelled(), written);
        }
    }

    // ── link qualifiers (RFC-0097) ────────────────────────────────────────────

    fn hop(query: &str) -> Hop {
        let mut q = parse(query).unwrap_or_else(|e| panic!("{query}: {e}"));
        assert_eq!((q.steps.len(), q.hops.len()), (2, 1), "{query}");
        q.hops.remove(0)
    }

    /// Both directions, a hyphenated relationship, and values holding what the lexer splits on.
    #[test]
    fn a_hop_filters_on_its_link_and_the_arrow_still_delimits_the_name() {
        for (query, direction, relationship, value) in [
            (
                "a -permits[status=pending]-> b",
                Dir::Out,
                "permits",
                "pending",
            ),
            (
                "a <-permits[status=pending]- b",
                Dir::In,
                "permits",
                "pending",
            ),
            (
                "a -is-held-by[s=on-hold]-> b-c",
                Dir::Out,
                "is-held-by",
                "on-hold",
            ),
            (
                "a <-is-held-by[s=on-hold]- b-c",
                Dir::In,
                "is-held-by",
                "on-hold",
            ),
            (
                "a -permits[ s = pending ]-> b",
                Dir::Out,
                "permits",
                "pending",
            ),
            (
                r#"a -r[s="under review"]-> b"#,
                Dir::Out,
                "r",
                "under review",
            ),
            (r#"a <-r[s="x]- y -> [z"]- b"#, Dir::In, "r", "x]- y -> [z"),
            (r#"a -r[s="x,y"]-> b"#, Dir::Out, "r", "x,y"),
        ] {
            let h = hop(query);
            assert_eq!(h.direction, direction, "{query}");
            assert_eq!(h.relationship, relationship, "{query}");
            assert_eq!(h.filter.len(), 1, "{query}: {:?}", h.filter);
            assert_eq!(h.filter[0].value, value, "{query}");
        }
    }

    #[test]
    fn a_hop_filter_takes_equality_inequality_and_absence() {
        let h = hop("a -r[s=x, t!=y, u?, v!=?z]-> b");
        let ops: Vec<(Op, bool)> = h.filter.iter().map(|p| (p.op, p.or_absent)).collect();
        assert_eq!(
            ops,
            [
                (Op::Eq, false),
                (Op::Ne, false),
                (Op::Absent, false),
                (Op::Ne, true)
            ]
        );
        assert_eq!(h.spelled(), "-r[s=x,t!=y,u?,v!=?z]->");
        for written in ["-r[s=x]->", "<-r-in[s?]-", "-r->", "<-r-"] {
            assert_eq!(hop(&format!("a {written} b")).spelled(), written);
        }
        for refused in ["s~x", "s<x", "s>=x", "#r=1"] {
            let e = parse(&format!("a -r[{refused}]-> b")).unwrap_err();
            assert!(e.message.contains("not a filter a hop takes"), "{e}");
            assert_eq!(e.token, Some(1));
        }
    }

    #[test]
    fn a_malformed_hop_filter_is_a_parse_error() {
        for (query, says) in [
            ("a -r[]-> b", "empty predicate"),
            ("a -r[s]-> b", "no operator"),
            ("a -[s=x]-> b", "cannot be written as a hop"),
            ("a -r[s=x]y-> b", "between its relationship and its arrow"),
            ("a -r-[s=x]-> b", "cannot be written as a hop"),
        ] {
            let e = parse(query).unwrap_err();
            assert!(e.message.contains(says), "{query}: {e}");
        }
    }

    // ── degree ────────────────────────────────────────────────────────────────

    /// The journalism walkthrough's question (#2298): a finding with one source.
    #[test]
    fn a_degree_predicate_names_its_relationship_and_its_direction() {
        let q = parse("finding[#supported-by=1] -about-> entity").unwrap();
        assert_eq!(
            q.steps[0].filter,
            vec![Pred {
                prop: "supported-by".into(),
                op: Op::Eq,
                value: "1".into(),
                or_absent: false,
                degree: Some(Dir::Out),
            }]
        );
        let q = parse("document[#^supported-by>=2, title~memo]").unwrap();
        assert_eq!(q.steps[0].filter[0].degree, Some(Dir::In));
        assert_eq!(q.steps[0].filter[0].op, Op::Ge);
        assert_eq!(q.steps[0].filter[1].degree, None);
    }

    #[test]
    fn every_degree_operator_spells_back_to_what_was_parsed() {
        for written in [
            "#rel=1", "#rel!=0", "#rel<2", "#rel<=2", "#rel>0", "#rel>=2", "#^rel=0", "#^rel>=3",
        ] {
            let q = parse(&format!("finding[{written}]")).unwrap();
            assert_eq!(q.steps[0].filter[0].spelled(), written);
        }
    }

    /// Every node has a count, so absence has nothing to test, and a count is a whole number.
    #[test]
    fn a_degree_refuses_what_a_count_cannot_mean() {
        for (written, says) in [
            ("#rel~1", "counts links"),
            ("#rel?", "counts links"),
            ("#rel>=?1", "counts links"),
            ("#rel=one", "is not a count"),
            ("#rel=-1", "is not a count"),
            ("#rel=1.5", "is not a count"),
            ("#=1", "is not a relationship"),
            ("#^=1", "is not a relationship"),
        ] {
            let e = parse(&format!("finding[{written}]")).unwrap_err();
            assert!(e.message.contains(says), "{written}: {e}");
        }
    }

    /// A `where` reads rows without their links: a count there would always be zero.
    #[test]
    fn a_where_refuses_a_degree() {
        let e = parse_where("#supported-by=1").unwrap_err();
        assert!(e.message.contains("counts links"), "{e}");
        assert!(parse_where("title~memo").is_ok());
    }

    // ── anchors ───────────────────────────────────────────────────────────────

    #[test]
    fn an_anchor_carries_its_class() {
        let q = parse(r#"concept~"splitting a hydrograph" -refines-> concept"#).unwrap();
        assert_eq!(q.steps[0].class, "concept");
        assert_eq!(q.steps[0].anchor.as_deref(), Some("splitting a hydrograph"));
    }

    /// A classless anchor cannot be typechecked before it runs, so it is a parse error
    /// rather than a silently deferred check.
    #[test]
    fn a_classless_anchor_is_refused_with_the_reason() {
        let e = parse(r#"~"splitting a hydrograph""#).unwrap_err();
        assert!(e.message.contains("names no class"), "{e}");
        assert!(
            e.message.contains("cannot be checked before it runs"),
            "{e}"
        );
    }

    #[test]
    fn an_anchor_may_carry_a_filter() {
        let q = parse(r#"*~"low flow"[claim_tag=open]"#).unwrap();
        assert_eq!(q.steps[0].class, "*");
        assert_eq!(q.steps[0].anchor.as_deref(), Some("low flow"));
        assert_eq!(q.steps[0].filter.len(), 1);
    }

    // ── tokenizing ────────────────────────────────────────────────────────────

    #[test]
    fn whitespace_inside_quotes_and_brackets_does_not_split() {
        assert_eq!(
            tokens(r#"reach[a = 1, b = 2] -x-> concept~"two words""#),
            vec!["reach[a = 1, b = 2]", "-x->", r#"concept~"two words""#]
        );
    }

    #[test]
    fn a_relationship_this_surface_cannot_write_is_named_rather_than_mis_lexed() {
        let e = parse("reach -a>b-> gage").unwrap_err();
        assert!(e.message.contains("cannot be written as a hop"), "{e}");
    }
}
