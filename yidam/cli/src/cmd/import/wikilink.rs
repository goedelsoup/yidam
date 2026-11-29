//! A note's text, read for `[[wikilinks]]` and written back as plain prose.
//!
//! Four forms are read. `[[T]]`, `[[T|alias]]` and `[[T#heading]]` each name the note `T`,
//! and the text left in the body is the alias when there is one and otherwise what was
//! between the brackets. `![[T]]` is an embed: it includes another file's content, which a
//! node's prose cannot do, so it is reported rather than rewritten and the caller refuses
//! the note. A link with no target, such as `[[#heading]]`, names no note and gives no edge.
//!
//! Nothing inside a fenced code block or an inline code span is read, because a note that
//! writes `` `[[x]]` `` is showing the syntax, not linking.

/// One wikilink, where it was and what it named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Link {
    /// The note's line, counting from one.
    pub line: usize,
    /// The target as written, before `#heading` and `|alias`. Empty for `[[#heading]]`.
    pub target: String,
    /// The text between the brackets, as written.
    pub written: String,
    pub embed: bool,
}

/// A note's body with each wikilink replaced by its text, and the links it held.
#[derive(Debug, Default)]
pub(crate) struct Read {
    pub text: String,
    pub links: Vec<Link>,
    /// The lines outside a fenced code block, by number: what a tag scan should read.
    pub prose_lines: Vec<(usize, String)>,
}

/// Read `body`, whose first line is line `first` of the note.
pub(crate) fn read(body: &str, first: usize) -> Read {
    let mut out = Read::default();
    let mut fence: Option<String> = None;
    for (n, line) in body.split('\n').enumerate() {
        let at = first + n;
        if n > 0 {
            out.text.push('\n');
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let marker = fence_marker(trimmed).filter(|_| indent <= 3);
        if let Some(open) = &fence {
            out.text.push_str(line);
            if marker
                .as_deref()
                .is_some_and(|m| m.starts_with(open.as_str()))
            {
                fence = None;
            }
            continue;
        }
        if let Some(m) = marker {
            fence = Some(m);
            out.text.push_str(line);
            continue;
        }
        out.prose_lines.push((at, line.to_string()));
        rewrite_line(line, at, &mut out);
    }
    out
}

/// The run of backticks or tildes a fence line opens with, when it is three or more.
fn fence_marker(trimmed: &str) -> Option<String> {
    let c = trimmed.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let run: String = trimmed.chars().take_while(|x| *x == c).collect();
    (run.len() >= 3).then_some(run)
}

fn rewrite_line(line: &str, at: usize, out: &mut Read) {
    let mut rest = line;
    while !rest.is_empty() {
        let next_code = rest.find('`');
        let next_link = rest.find("[[");
        match (next_code, next_link) {
            (Some(c), l) if l.is_none_or(|l| c < l) => {
                // An inline code span runs to the next run of as many backticks. A run with
                // no closing run is literal text, so the rest of the line is still read.
                let ticks = rest[c..].chars().take_while(|x| *x == '`').count();
                let after = &rest[c + ticks..];
                let close = after.find(&"`".repeat(ticks));
                let end = close.map_or(c + ticks, |e| c + ticks + e + ticks);
                out.text.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            (_, Some(l)) => {
                let embed = l > 0 && rest.as_bytes()[l - 1] == b'!';
                let Some(close) = rest[l + 2..].find("]]") else {
                    out.text.push_str(rest);
                    return;
                };
                let inner = &rest[l + 2..l + 2 + close];
                let (target, alias) = split(inner);
                let before = if embed { &rest[..l - 1] } else { &rest[..l] };
                out.text.push_str(before);
                if embed {
                    // Kept verbatim: the caller refuses the note, so this text is not written.
                    out.text.push_str(&rest[l - 1..l + 4 + close]);
                } else {
                    out.text.push_str(alias.unwrap_or(inner));
                }
                out.links.push(Link {
                    line: at,
                    target: target.to_string(),
                    written: inner.to_string(),
                    embed,
                });
                rest = &rest[l + 4 + close..];
            }
            _ => {
                out.text.push_str(rest);
                return;
            }
        }
    }
}

/// `T#heading|alias` into `T` and the alias. `\|` is how a table cell writes the bar.
fn split(inner: &str) -> (&str, Option<&str>) {
    let (path, alias) = match inner.find('|') {
        Some(b) => (&inner[..b], Some(&inner[b + 1..])),
        None => (inner, None),
    };
    let path = path.strip_suffix('\\').unwrap_or(path);
    let target = path.find('#').map_or(path, |h| &path[..h]);
    (target.trim(), alias)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(r: &Read) -> Vec<(&str, usize, bool)> {
        r.links
            .iter()
            .map(|l| (l.target.as_str(), l.line, l.embed))
            .collect()
    }

    #[test]
    fn each_form_leaves_its_text_and_names_its_target() {
        let r = read("See [[A]], [[B|the b]] and [[C#Part two]].\n[[#Here]]", 4);
        assert_eq!(r.text, "See A, the b and C#Part two.\n#Here");
        assert_eq!(
            targets(&r),
            vec![
                ("A", 4, false),
                ("B", 4, false),
                ("C", 4, false),
                ("", 5, false)
            ]
        );
    }

    #[test]
    fn an_embed_is_reported_as_one() {
        let r = read("before ![[plot.png]] after", 1);
        assert_eq!(targets(&r), vec![("plot.png", 1, true)]);
    }

    #[test]
    fn code_is_not_read() {
        let body = "`[[inline]]` and [[real]]\n```\n[[fenced]]\n```\n~~~~\n[[tilde]]\n~~~~";
        let r = read(body, 1);
        assert_eq!(targets(&r), vec![("real", 1, false)]);
        assert_eq!(r.text, body.replace("[[real]]", "real"));
        assert_eq!(r.prose_lines.len(), 1);
    }

    #[test]
    fn a_lone_backtick_is_text_and_the_link_after_it_is_read() {
        let r = read("a stray ` tick, then [[Mixing zone]]", 1);
        assert_eq!(targets(&r), vec![("Mixing zone", 1, false)]);
        assert_eq!(r.text, "a stray ` tick, then Mixing zone");
        // A closed span is still code, even after a lone run of another width.
        let r = read("`` lone, then `[[in code]]` and [[out]]", 1);
        assert_eq!(targets(&r), vec![("out", 1, false)]);
        assert_eq!(r.text, "`` lone, then `[[in code]]` and out");
    }

    #[test]
    fn an_unclosed_link_is_text() {
        let r = read("a [[b and nothing", 1);
        assert!(r.links.is_empty());
        assert_eq!(r.text, "a [[b and nothing");
    }

    #[test]
    fn a_table_bar_is_the_alias_separator() {
        let r = read(r"| [[T\|alias]] |", 1);
        assert_eq!(r.text, "| alias |");
        assert_eq!(targets(&r), vec![("T", 1, false)]);
    }
}
