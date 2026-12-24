//! The question set's half of a rename: `.yidam/bench/questions.yml` cites nodes by id, so a
//! command that changes an id changes it there too (#2670).
//!
//! Without this, every question citing a renamed node became false, and `yidam lint` reported
//! each as `question-cite-unresolved` for the author to correct by hand. `rename` and every
//! `migrate` step that moves a node call [`respell`] with the ids that changed.
//!
//! # Edited as text
//!
//! The set is written by hand and most of its lines are comments, so it is never re-emitted.
//! [`citations`] finds where each id is written under `cites:` and `also:`, and only those
//! bytes change. As in [`super::rename::respell`], the scan is held to the parse: the edited
//! text has to read as the set with exactly those ids changed. One that does not is refused
//! before anything is written, because the alternative is a citation left behind.
//!
//! # A set that cannot be read
//!
//! It is left alone, and named. It was already an error `lint` reports, nothing can be said
//! about what its text cites, and it is no reason to stop the author renaming a node.

use std::path::Path;

use yidam_core::yaml::Value;

use super::bench::questions::{question_line, read_questions};
use super::migrate_blocks::key_token;
use super::rename::{ends_plain_key, flow_scalar, join_lines, split_lines, Edit, Unhandled};

/// The set, repository-relative.
pub(crate) const FILE: &str = ".yidam/bench/questions.yml";

/// One id written under `cites:` or `also:`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Citation {
    /// 1-based.
    pub line: usize,
    /// The id's byte range on that line, inside any quotes.
    pub start: usize,
    pub end: usize,
    pub id: String,
}

/// What a change of ids does to the set.
#[derive(Debug)]
pub(crate) enum Outcome {
    /// There is no set, or it cites nothing that moved.
    Untouched,
    /// It cannot be read, so it stays as it is and the caller says so.
    Unreadable(Unhandled),
    /// The edits, and the file before and after them.
    Edited {
        edits: Vec<Edit>,
        was: String,
        now: String,
    },
    /// It reads, and an id in it cannot be changed. Nothing may be written.
    Refused(Vec<String>),
}

/// The set under `root` with each id `rule` answers for changed to its answer.
pub(crate) fn respell(root: &Path, rule: impl Fn(&str) -> Option<String>) -> Outcome {
    let path = root.join(FILE);
    let unreadable = |line: Option<usize>, why: &str| {
        Outcome::Unreadable(Unhandled {
            file: FILE.to_string(),
            line: line.unwrap_or(1),
            text: why.to_string(),
        })
    };
    let was = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::Untouched,
        Err(_) => return unreadable(None, "cannot be read as UTF-8 text"),
    };
    let set = match read_questions(&was) {
        Ok(set) => set,
        Err(why) => return unreadable(why.line, &why.reason),
    };
    if !set
        .questions
        .iter()
        .flat_map(|q| q.citation_sets().flatten())
        .any(|id| rule(id).is_some())
    {
        return Outcome::Untouched;
    }

    let edits: Vec<Edit> = citations(&was)
        .into_iter()
        .filter_map(|c| {
            Some(Edit {
                file: FILE.to_string(),
                line: c.line,
                to: rule(&c.id)?,
                from: c.id,
            })
        })
        .collect();
    let (now, _) = apply(&was, &edits.iter().collect::<Vec<_>>());
    let refused = left_behind(&was, &now, &rule);
    if !refused.is_empty() {
        return Outcome::Refused(refused);
    }
    // An id the set already cited, for a node that did not exist until now: `lint` was
    // reporting it, and the two are now one citation written twice.
    if let Err(why) = read_questions(&now) {
        let at = why
            .line
            .map_or_else(|| FILE.to_string(), |n| format!("{FILE}:{n}"));
        return Outcome::Refused(vec![format!(
            "{at}: with the new id, {} — correct the question first",
            why.reason
        )]);
    }
    Outcome::Edited { edits, was, now }
}

/// `edits` made to the set's `text`, and the edits that could not be placed.
///
/// Each takes a citation of its own on its line, found again in this text and not from a
/// recorded span, as [`super::rename::apply_edits`] does for a node.
pub(crate) fn apply<'a>(text: &str, edits: &[&'a Edit]) -> (String, Vec<&'a Edit>) {
    let mut free = citations(text);
    let mut placed = vec![];
    let mut skipped = vec![];
    for &e in edits {
        match free.iter().position(|c| c.line == e.line && c.id == e.from) {
            Some(i) => placed.push((free.remove(i), e)),
            None => skipped.push(e),
        }
    }
    // From the end of each line back, so that no edit moves the span of another.
    placed.sort_by_key(|(c, _)| std::cmp::Reverse((c.line, c.start)));
    let mut lines = split_lines(text);
    for (c, e) in placed {
        lines[c.line - 1].0.replace_range(c.start..c.end, &e.to);
    }
    (join_lines(&lines), skipped)
}

/// Where the scan is between two lines.
#[derive(Default)]
struct Scan {
    /// The column of the block `cites:` or `also:` whose value this is, while it lasts.
    under: Option<usize>,
    /// The column of a key whose value is a block scalar. What is indented past it is prose.
    prose: Option<usize>,
    /// One entry per open flow collection: whether it is a mapping, and whether a scalar in it
    /// now would be a citation.
    flow: Vec<(bool, bool)>,
    found: Vec<Citation>,
}

/// Every id written under a `cites:` or an `also:`, in block style, in flow style, or in a
/// flow collection that runs over several lines.
///
/// An id is reported as written, so one with an escape in it does not read as its value, and
/// one reached by an alias is reported where it is written. [`respell`] compares against the
/// parse and refuses what this got wrong.
pub(crate) fn citations(text: &str) -> Vec<Citation> {
    let mut scan = Scan::default();
    for (i, line) in text.lines().enumerate() {
        scan.line(i + 1, line);
    }
    scan.found
}

impl Scan {
    fn line(&mut self, n: usize, line: &str) {
        if !self.flow.is_empty() {
            self.flow(n, line, 0);
            return;
        }
        let body = line.trim_start();
        let column = line.len() - body.len();
        if body.is_empty() || self.prose.is_some_and(|key| column > key) {
            return;
        }
        self.prose = None;
        if body.starts_with('#') {
            return;
        }
        // Past each list dash: `- id: a`, and `- - class/name` under an `also:`.
        let mut entry = body;
        while let Some(rest) = entry.strip_prefix("- ") {
            entry = rest.trim_start();
        }
        let at = line.len() - entry.len();
        if let Some(key) = self.under {
            // A list may sit in its key's own column.
            if column > key || (column == key && body.starts_with('-')) {
                self.value(n, line, at, true);
                return;
            }
            self.under = None;
        }
        if entry.starts_with(['{', '[']) {
            self.value(n, line, at, false);
            return;
        }
        let Some(key) = key_token(entry) else {
            return;
        };
        let after = entry[key.len()..].trim_start();
        let value = after.strip_prefix(':').unwrap_or(after).trim_start();
        let cites = is_citing(key);
        if value.is_empty() || value.starts_with('#') {
            self.under = cites.then_some(at);
        } else if value.starts_with(['|', '>']) {
            self.prose = Some(at);
        } else if cites || value.starts_with(['{', '[']) {
            self.value(n, line, line.len() - value.len(), cites);
        }
    }

    /// The value that starts at `at`: a flow collection, or one scalar.
    fn value(&mut self, n: usize, line: &str, at: usize, cites: bool) {
        if line[at..].starts_with(['{', '[']) {
            self.flow.clear();
            self.open(line, at, cites);
            self.flow(n, line, at + 1);
        } else if cites {
            if let Some((start, end, _)) = flow_scalar(line, at) {
                self.found(n, line, start, end);
            }
        }
    }

    fn open(&mut self, line: &str, at: usize, cites: bool) {
        let mapping = line[at..].starts_with('{');
        self.flow.push((mapping, cites && !mapping));
    }

    fn found(&mut self, n: usize, line: &str, start: usize, end: usize) {
        self.found.push(Citation {
            line: n,
            start,
            end,
            id: line[start..end].to_string(),
        });
    }

    /// The rest of this line, from `at`, inside the open flow collections.
    fn flow(&mut self, n: usize, line: &str, mut at: usize) {
        while let Some(&(mapping, cites)) = self.flow.last() {
            at = line.len() - line[at..].trim_start().len();
            match line[at..].chars().next() {
                None => return,
                Some('{' | '[') => {
                    self.open(line, at, cites);
                    at += 1;
                }
                Some('}' | ']') => {
                    self.flow.pop();
                    at += 1;
                }
                Some(',') => {
                    if let Some(top) = self.flow.last_mut().filter(|_| mapping) {
                        top.1 = false;
                    }
                    at += 1;
                }
                Some(_) => {
                    let Some((start, end, next)) = flow_scalar(line, at) else {
                        return;
                    };
                    let rest = line[next..].trim_start();
                    let key = rest
                        .strip_prefix(':')
                        .filter(|v| mapping && (start > at || ends_plain_key(v)));
                    if let Some(value) = key {
                        if let Some(top) = self.flow.last_mut() {
                            top.1 = is_citing(&line[start..end]);
                        }
                        at = line.len() - value.len();
                    } else {
                        if cites {
                            self.found(n, line, start, end);
                        }
                        at = next;
                    }
                }
            }
        }
    }
}

fn is_citing(key: &str) -> bool {
    matches!(key.trim_matches(['"', '\'']), "cites" | "also")
}

/// A refusal for each question whose citations in `now` are not the ones `rule` asked for, or
/// one for the file where something else in it changed.
fn left_behind(was: &str, now: &str, rule: &impl Fn(&str) -> Option<String>) -> Vec<String> {
    let read = |text: &str| yidam_core::yaml::from_str::<Value>(text).ok();
    let (Some(mut want), Some(got)) = (read(was), read(now)) else {
        return vec![unplaced(FILE)];
    };
    let mut refused = vec![];
    let got_questions = got.get("questions").and_then(Value::as_sequence);
    if let Some(questions) = want.get_mut("questions").and_then(Value::as_sequence_mut) {
        for (i, q) in questions.iter_mut().enumerate() {
            for key in ["cites", "also"] {
                if let Some(value) = q.get_mut(key) {
                    rewrite(value, rule);
                }
            }
            if got_questions.and_then(|g| g.get(i)) != Some(&*q) {
                let id = q.get("id").and_then(Value::as_str).unwrap_or_default();
                let at = question_line(was, id)
                    .map_or_else(|| FILE.to_string(), |n| format!("{FILE}:{n}"));
                refused.push(unplaced(&at));
            }
        }
    }
    if refused.is_empty() && want != got {
        refused.push(unplaced(FILE));
    }
    refused
}

fn rewrite(value: &mut Value, rule: &impl Fn(&str) -> Option<String>) {
    match value {
        Value::String(id) => {
            if let Some(to) = rule(id) {
                *id = to;
            }
        }
        Value::Sequence(items) => items.iter_mut().for_each(|v| rewrite(v, rule)),
        _ => {}
    }
}

fn unplaced(at: &str) -> String {
    format!(
        "{at}: this question cites a node that is moving, in a form this cannot rewrite — write \
         each id under `cites:` and `also:` whole and unescaped on one line, and run this again"
    )
}

/// `unhandled` as the two lists a report prints: the question set's own line, which is named
/// apart because it is not prose, and everything else.
pub(crate) fn apart(unhandled: &[Unhandled]) -> (Option<&Unhandled>, Vec<&Unhandled>) {
    let (set, prose): (Vec<_>, Vec<_>) = unhandled.iter().partition(|u| u.file == FILE);
    (set.first().copied(), prose)
}

/// What a report prints for a set that was left alone, or nothing.
pub(crate) fn render_unread(set: Option<&Unhandled>) -> String {
    set.map_or_else(String::new, |u| {
        format!(
            "\nThe question set cannot be read, so its ids were NOT rewritten — repair it and \
             check them by hand:\n  {}:{}  {}\n",
            u.file, u.line, u.text
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(text: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        tmp
    }

    /// `old/x` becomes `new/x`, whatever `x` is.
    fn moved(id: &str) -> Option<String> {
        id.strip_prefix("old/").map(|n| format!("new/{n}"))
    }

    fn edited(text: &str) -> (Vec<Edit>, String) {
        match respell(repo(text).path(), moved) {
            Outcome::Edited { edits, was, now } => {
                assert_eq!(was, text);
                (edits, now)
            }
            other => panic!("{other:?}\n{text}"),
        }
    }

    /// Every way the format allows a citation, and every other place the same characters can
    /// be: a comment, a question, a `why` in block and in flow, an id that only starts alike.
    const EVERY_FORM: &str = "\
# old/a is the first node.
version: 1
corpus: x

questions:
  - id: block   # cites old/a
    question: Is old/a settled?
    kind: multi-hop
    cites:
      # old/a before the other
      - old/a   # old/a again
      - \"old/b\"
    also:
      - - old/a
        - 'old/c'
      - [old/b, old/c]
    why: >
      It rests on this:
      cites: [old/a]
      - old/a

  - {id: flow, question: 'What of old/a, then?', kind: lookup, cites: [old/a], also: [[old/b], [old/c]], why: old/a}
  - {id: wrapped, question: q, kind: multi-hop,
     cites: [old/a, # old/a
             older/a],
     also: [[old/a, old/c]], why: old/b}
  - id: own-column
    question: q
    kind: lookup
    cites:
    - old/a
    why: old/a
  - id: flow-below
    question: q
    kind: lookup
    cites:
      [old/a]
  - id: none
    question: Where is old/a?
    kind: unanswerable
";

    #[test]
    fn every_citation_changes_and_no_other_byte_does() {
        let (edits, now) = edited(EVERY_FORM);
        let want = EVERY_FORM
            .replace("- old/a   #", "- new/a   #")
            .replace("- \"old/b\"", "- \"new/b\"")
            .replace("- - old/a", "- - new/a")
            .replace("- 'old/c'", "- 'new/c'")
            .replace("- [old/b, old/c]", "- [new/b, new/c]")
            .replace(
                "cites: [old/a], also: [[old/b], [old/c]]",
                "cites: [new/a], also: [[new/b], [new/c]]",
            )
            .replace("cites: [old/a, #", "cites: [new/a, #")
            .replace("also: [[old/a, old/c]]", "also: [[new/a, new/c]]")
            .replace("    cites:\n    - old/a", "    cites:\n    - new/a")
            .replace("      [old/a]\n", "      [new/a]\n");
        assert_eq!(now, want);
        assert_eq!(edits.len(), 14);
        let (again, missed) = apply(EVERY_FORM, &edits.iter().collect::<Vec<_>>());
        assert_eq!((again, missed.len()), (want, 0));
    }

    #[test]
    fn line_endings_and_a_missing_last_one_are_kept() {
        let text = "version: 1\r\nquestions:\r\n  - id: a\r\n    question: q\r\n    \
                    kind: lookup\r\n    cites:\r\n      - old/a";
        let (_, now) = edited(text);
        assert_eq!(now, text.replace("old/a", "new/a"));
    }

    /// Two edits on one line for one id take one citation each, and one whose text is gone is
    /// handed back.
    #[test]
    fn an_edit_is_placed_once_or_handed_back() {
        let line = "questions: [{id: a, cites: [old/a, old/b], also: [[old/a, old/c]]}]\n";
        let edit = |from: &str, to: &str| Edit {
            file: FILE.into(),
            line: 1,
            from: from.into(),
            to: to.into(),
        };
        let (x, y, z) = (
            edit("old/a", "n/1"),
            edit("old/a", "n/22"),
            edit("old/a", "n/3"),
        );
        let (now, missed) = apply(line, &[&x, &y, &z]);
        assert_eq!(
            now,
            "questions: [{id: a, cites: [n/1, old/b], also: [[n/22, old/c]]}]\n"
        );
        assert_eq!(missed.len(), 1);
        assert_eq!(missed[0].to, "n/3");
    }

    fn one(row: &str) -> String {
        format!("version: 1\nquestions:\n  - {{id: a, question: q, kind: lookup, {row}}}\n")
    }

    #[test]
    fn no_set_and_no_citation_of_it_is_nothing_to_do() {
        let none = tempfile::tempdir().unwrap();
        assert!(matches!(respell(none.path(), moved), Outcome::Untouched));
        let other = repo(&one("cites: [other/a], why: old/a"));
        assert!(matches!(respell(other.path(), moved), Outcome::Untouched));
    }

    #[test]
    fn a_set_that_does_not_read_is_left_and_named() {
        for (text, line, says) in [
            (
                one("cites: [old/a"),
                None,
                "does not read as a question set",
            ),
            (
                one("cites: [old/a], value: ['3']"),
                Some(3),
                "has a `value`",
            ),
            ("version: 2\nquestions: []\n".into(), Some(1), "version 2"),
        ] {
            let tmp = repo(&text);
            let Outcome::Unreadable(u) = respell(tmp.path(), moved) else {
                panic!("{text}");
            };
            assert_eq!(u.file, FILE);
            assert!(line.is_none_or(|n| n == u.line), "{u:?}");
            assert!(u.text.contains(says), "{u:?}");
        }
        let tmp = repo("");
        std::fs::write(tmp.path().join(FILE), [0xff, 0xfe]).unwrap();
        assert!(matches!(respell(tmp.path(), moved), Outcome::Unreadable(_)));
    }

    /// Each of these reads as a citation of `old/a` and is not written as one.
    #[test]
    fn a_citation_the_scan_cannot_place_is_refused_by_line() {
        for row in [r#"cites: ["old\/a"]"#, "\"\\x63ites\": [old/a]"] {
            let Outcome::Refused(why) = respell(repo(&one(row)).path(), moved) else {
                panic!("{row}");
            };
            assert_eq!(why.len(), 1, "{why:?}");
            assert!(why[0].starts_with(&format!("{FILE}:3: ")), "{why:?}");
        }
    }

    #[test]
    fn a_new_id_the_question_already_cites_is_refused() {
        let Outcome::Refused(why) = respell(repo(&one("cites: [old/a, new/a]")).path(), moved)
        else {
            panic!("the set would cite one node twice");
        };
        assert!(why[0].contains("cites `new/a` twice"), "{why:?}");
    }
}
