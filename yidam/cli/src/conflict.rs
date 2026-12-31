//! Conflict hunks in a file git could not merge, and the files `regen --resolve` holds.
//!
//! Which hunks a generator answers for is [`crate::cmd::regen`]'s question, and what a lint
//! baseline's two sides come to is [`crate::cmd::lint`]'s. This says which paths are unmerged and
//! where the hunks are, and it keeps a generator from writing into one nobody has decided (#2538).

use std::cell::RefCell;
use std::marker::PhantomData;
use std::ops::Range;
use std::path::{Path, PathBuf};

use anyhow::Context as _;

/// One hunk between conflict markers: where it is, and what each side says.
///
/// The base a `diff3` conflict also shows is left out. It is neither side's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hunk {
    /// Byte range in the file, from the opening marker to the end of the closing one's line.
    pub at: Range<usize>,
    /// 1-based line of the opening marker.
    pub line: usize,
    pub ours: String,
    pub theirs: String,
}

/// The conflict markers in this text do not pair up, so no hunk in it can be trusted.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Unreadable;

/// How many `c` the line opens with, when it is a marker line: seven or more, then a space or
/// the end of the line. Seven is git's default and `conflict-marker-size` may raise it.
fn marker(line: &str, c: char) -> Option<usize> {
    let line = line.trim_end_matches(['\n', '\r']);
    let rest = line.trim_start_matches(c);
    let n = line.len() - rest.len();
    (n >= 7 && (rest.is_empty() || rest.starts_with(' '))).then_some(n)
}

/// Every conflict hunk in `text`, in order.
///
/// A hunk with two separators is [`Unreadable`]: `=======` is also how markdown underlines a
/// heading, and nothing in the file says which of the two lines git wrote.
pub(crate) fn hunks(text: &str) -> Result<Vec<Hunk>, Unreadable> {
    enum Part {
        Ours,
        Base,
        Theirs,
    }
    let mut found = Vec::new();
    let mut open: Option<(Hunk, usize, Part)> = None;
    let mut at = 0;
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let end = at + line.len();
        match &mut open {
            None => {
                if let Some(n) = marker(line, '<') {
                    let hunk = Hunk {
                        at: at..end,
                        line: i + 1,
                        ours: String::new(),
                        theirs: String::new(),
                    };
                    open = Some((hunk, n, Part::Ours));
                }
            }
            Some((hunk, n, part)) => {
                let is = |c| marker(line, c) == Some(*n);
                if is('<') {
                    return Err(Unreadable);
                } else if is('|') && matches!(part, Part::Ours) {
                    *part = Part::Base;
                } else if is('=') {
                    if matches!(part, Part::Theirs) {
                        return Err(Unreadable);
                    }
                    *part = Part::Theirs;
                } else if is('>') {
                    if !matches!(part, Part::Theirs) {
                        return Err(Unreadable);
                    }
                    hunk.at.end = end;
                    found.extend(open.take().map(|(hunk, _, _)| hunk));
                } else {
                    match part {
                        Part::Ours => hunk.ours.push_str(line),
                        Part::Base => {}
                        Part::Theirs => hunk.theirs.push_str(line),
                    }
                }
            }
        }
        at = end;
    }
    match open {
        Some(_) => Err(Unreadable),
        None => Ok(found),
    }
}

/// One unmerged path in the index.
pub(crate) struct Unmerged {
    /// From the directory it was listed in.
    pub rel: String,
    /// `(mode, blob, stage)`. Stage 1 is the common ancestor, 2 is ours and 3 is theirs.
    pub stages: Vec<(String, String, u8)>,
}

impl Unmerged {
    /// The blob one side has, or `None` where it has no such file.
    pub(crate) fn blob(&self, stage: u8) -> Option<&str> {
        let (_, blob, _) = self.stages.iter().find(|(_, _, s)| *s == stage)?;
        Some(blob)
    }
}

/// Every unmerged path at or below `root`.
pub(crate) fn unmerged(root: &Path) -> anyhow::Result<Vec<Unmerged>> {
    let listed = crate::git::Git::new(root)
        .args(["ls-files", "--unmerged", "-z"])
        .run()
        .context("listing the unmerged paths")?;
    // `<mode> <blob> <stage>\t<path>`, one per stage, a path's stages together.
    let mut paths: Vec<Unmerged> = Vec::new();
    for entry in listed.split('\0') {
        let Some((meta, rel)) = entry.split_once('\t') else {
            continue;
        };
        let mut fields = meta.split_whitespace().map(str::to_string);
        let (Some(mode), Some(blob), Some(stage)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let stage = (mode, blob, stage.parse().unwrap_or_default());
        match paths.last_mut() {
            Some(last) if last.rel == rel => last.stages.push(stage),
            _ => paths.push(Unmerged {
                rel: rel.to_string(),
                stages: vec![stage],
            }),
        }
    }
    Ok(paths)
}

/// `text` with every hunk replaced by what `with` gives for it, and where each replacement
/// landed.
pub(crate) fn replace(
    text: &str,
    hunks: &[Hunk],
    with: impl Fn(usize, &Hunk) -> String,
) -> (String, Vec<Range<usize>>) {
    let mut out = String::with_capacity(text.len());
    let mut landed = Vec::with_capacity(hunks.len());
    let mut cursor = 0;
    for (i, hunk) in hunks.iter().enumerate() {
        out.push_str(&text[cursor..hunk.at.start]);
        let start = out.len();
        out.push_str(&with(i, hunk));
        landed.push(start..out.len());
        cursor = hunk.at.end;
    }
    out.push_str(&text[cursor..]);
    (out, landed)
}

/// Apply `write` to `text` around its hunks, which come back byte for byte.
///
/// Each hunk is one opaque line while `write` runs, so a block that sits inside a hunk is not
/// a block it can see. A write that would drop a hunk, because the hunk lies in the block
/// being written, is not made.
fn around(text: &str, write: impl FnOnce(&str) -> String) -> String {
    let Ok(found) = hunks(text) else {
        return text.to_string();
    };
    let token = |i: usize| format!("\u{E001}{i}\u{E001}\n");
    let (masked, _) = replace(text, &found, |i, _| token(i));
    let mut written = write(&masked);
    for (i, hunk) in found.iter().enumerate() {
        if written.matches(&token(i)).count() != 1 {
            return text.to_string();
        }
        written = written.replacen(&token(i), &text[hunk.at.clone()], 1);
    }
    written
}

/// How much of a held file a generator may not write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// Its conflict hunks. A block outside them is refreshed as usual.
    Hunks,
    /// All of it.
    Whole,
}

thread_local! {
    /// The files held, by canonical path. Ambient and this thread's own, as `regen`'s check mode
    /// is: `update_file_regen` is the one write point, and it runs on the caller's thread.
    static HELD: RefCell<Vec<(PathBuf, Hold)>> = const { RefCell::new(Vec::new()) };
}

/// Hold `files` on this thread until the returned guard is dropped.
pub(crate) fn hold(files: Vec<(PathBuf, Hold)>) -> Held {
    HELD.set(
        files
            .into_iter()
            .map(|(path, hold)| (path.canonicalize().unwrap_or(path), hold))
            .collect(),
    );
    Held(PhantomData)
}

#[must_use = "the files are held until this is dropped"]
pub(crate) struct Held(PhantomData<*const ()>);

impl Drop for Held {
    fn drop(&mut self) {
        HELD.set(Vec::new());
    }
}

/// `write` applied to the text of `path`, leaving alone whatever is held there.
pub(crate) fn respecting(path: &Path, text: &str, write: impl FnOnce(&str) -> String) -> String {
    let hold = HELD.with_borrow(|held| {
        if held.is_empty() {
            None
        } else {
            let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
            held.iter().find(|(p, _)| *p == path).map(|(_, h)| *h)
        }
    });
    match hold {
        None => write(text),
        Some(Hold::Hunks) => around(text, write),
        Some(Hold::Whole) => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> b\nz\n";

    #[test]
    fn a_hunk_has_two_sides_and_a_line() {
        let found = hunks(ONE).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].line, 2);
        assert_eq!(found[0].ours, "ours\n");
        assert_eq!(found[0].theirs, "theirs\n");
        assert_eq!(&ONE[found[0].at.end..], "z\n");
    }

    #[test]
    fn a_diff3_base_is_neither_side() {
        let text = "<<<<<<< HEAD\nours\n||||||| 1234\nbase\n=======\ntheirs\n>>>>>>> b\n";
        let found = hunks(text).unwrap();
        assert_eq!(found[0].ours, "ours\n");
        assert_eq!(found[0].theirs, "theirs\n");
    }

    #[test]
    fn a_longer_marker_size_and_crlf_are_read() {
        let text = "<<<<<<<<<< HEAD\r\no\r\n=======\r\n==========\r\nt\r\n>>>>>>>>>> b\r\n";
        let found = hunks(text).unwrap();
        // Seven `=` inside a ten-wide conflict is a line of the file.
        assert_eq!(found[0].ours, "o\r\n=======\r\n");
        assert_eq!(found[0].theirs, "t\r\n");
    }

    #[test]
    fn markers_that_do_not_pair_are_unreadable() {
        for text in [
            "<<<<<<< HEAD\nours\n",
            "<<<<<<< HEAD\nTitle\n=======\nmore\n=======\ntheirs\n>>>>>>> b\n",
            "<<<<<<< HEAD\n<<<<<<< HEAD\n=======\n>>>>>>> b\n",
            "<<<<<<< HEAD\nours\n>>>>>>> b\n",
        ] {
            assert_eq!(hunks(text), Err(Unreadable), "{text}");
        }
        // Outside a hunk, a heading's underline is a heading's underline.
        assert_eq!(hunks("Title\n=======\n"), Ok(vec![]));
    }

    #[test]
    fn a_write_goes_around_a_hunk_and_never_through_it() {
        let outside = around(ONE, |t| t.replace("a\n", "A\n").replace("ours", "GONE"));
        assert_eq!(outside, ONE.replacen("a\n", "A\n", 1));
        assert_eq!(around(ONE, |_| "swallowed\n".to_string()), ONE);
        let broken = "a\n<<<<<<< HEAD\n";
        assert_eq!(around(broken, |_| String::new()), broken);
    }
}
