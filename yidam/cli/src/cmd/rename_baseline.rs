//! The lint baseline's part of a rename. `.yidam/lint-baseline.yml` names a node by its path, so a
//! command that moves the node moves the entry with it (#3462).
//!
//! Without this, a violation the corpus had accepted came back as a new one, and `--bless` started
//! its `since:` again. `rename` and every `migrate` step that moves a node call [`follow`] with what
//! moves.
//!
//! # What follows
//!
//! An entry's `node:`, with its line where it has one. And a name in its `detail:`, where what the
//! finding says after the move is certain:
//!
//! - the path of a file that moves, as `.yidam/corpus/gage/low-flow.yml`;
//! - a reference the command respells in the file the entry is on, since a finding quotes it as it
//!   is written there;
//! - for a node that changes its class, the path of the class's file.
//!
//! A name is whole. A bare word, such as a class's name, can be something else, so it stays.
//! `lint` pairs an entry with a finding of its node whatever its words are, and the next blessing
//! writes them again.
//!
//! # Edited as text
//!
//! A person's argument, limit and notes are in the file, and an order that makes its diffs small. So
//! only those bytes change. The edited text is then read again, and has to say what it said with
//! those names changed. A `node:` that does not is a refusal. Words that do not are left.
//!
//! # A baseline that cannot be read
//!
//! It is left alone and named, as [`super::rename_questions`] does with a set. That is one in a later
//! format, with conflict markers in it, or that does not parse. One with a key this release does not
//! know is edited: nothing here writes the file again from what was read, so the key stays.

use std::collections::BTreeMap;
use std::path::Path;

use yidam_core::yaml::Value;

use super::lint::baseline;
use super::rename::{Edit, Left, Spot, Unhandled, What};
use super::rename_questions::{decoded, encoded, scalars, Outcome};
use super::rename_refs as refs;
use crate::yaml_text::{key_on, one_line};

pub(crate) use super::lint::baseline::RELATIVE as FILE;

/// What a command moves and respells.
pub(crate) struct Change<'a> {
    /// Each file that moves, repository-relative, and where it goes.
    pub files: &'a BTreeMap<String, String>,
    /// Every edit the command makes, under the name its file has before or after.
    pub edits: Vec<&'a Edit>,
    /// The line of a file, by the name it has now, that one of its lines becomes.
    pub line: &'a dyn Fn(&str, usize) -> usize,
}

/// The names one entry can hold, and what each becomes.
struct Names<'a> {
    change: &'a Change<'a>,
    /// What the command respells in the file the entry is on.
    written: BTreeMap<String, String>,
    /// The same that are a catalog entry's stem, which is a word.
    stems: BTreeMap<String, String>,
    /// The file of the class the node leaves, and of the one it goes to.
    class: Option<(String, String)>,
}

impl<'a> Names<'a> {
    fn of(change: &'a Change<'a>, check: &str, file: &str) -> Self {
        let now = change.files.get(file);
        let mut names = Self {
            change,
            written: BTreeMap::new(),
            stems: BTreeMap::new(),
            class: now.and_then(|now| Some((class_file(file)?, class_file(now)?))),
        };
        names.class = names.class.filter(|(was, now)| was != now);
        // An entry about a node of another corpus can hold the same id.
        if check.starts_with("external-") {
            return names;
        }
        let here = |e: &&&Edit| e.file == file || now == Some(&e.file);
        for e in change.edits.iter().filter(here) {
            if e.to.is_empty() {
                continue;
            }
            match e.place.what {
                What::Cite | What::Reference | What::Question | What::Goal => {
                    names.written.insert(e.from.clone(), e.to.clone());
                    names.written.insert(id_of(&e.from), id_of(&e.to));
                }
                _ if e.from.contains(['/', '.']) => {
                    names.written.insert(e.from.clone(), e.to.clone());
                }
                // A class's name too is a word, and it is not one of these.
                What::Edge if e.place.at.is_some() => {
                    names.stems.insert(e.from.clone(), e.to.clone());
                }
                _ => {}
            }
        }
        names
    }

    fn now(&self, name: &str) -> Option<&str> {
        let class = self.class.iter().find(|(was, _)| was == name);
        let held = self.written.get(name).or(self.change.files.get(name));
        held.or(class.map(|(_, now)| now)).map(String::as_str)
    }

    /// Each name in `words` that changes: its bytes, and what it becomes.
    fn found(&self, words: &str) -> Vec<(usize, usize, &str)> {
        let mut out = vec![];
        let mut at = 0;
        while at < words.len() {
            let rest = &words[at..];
            let skip = rest.find(refs::in_a_path).unwrap_or(rest.len());
            let (start, rest) = (at + skip, &rest[skip..]);
            let len = rest.find(|c| !refs::in_a_path(c)).unwrap_or(rest.len());
            let run = &rest[..len];
            at = start + len;
            // `name@rev` is what was there at that revision, and it still is.
            if run.contains('@') {
                continue;
            }
            let quoted = words[..start].ends_with('`') && words[at..].starts_with('`');
            let stem = self.stems.get(run).filter(|_| quoted);
            let whole = self.now(run).or(stem.map(String::as_str));
            // Less a fragment, a line, and the stop of the sentence.
            let name = run.split('#').next().unwrap_or(run);
            let name = without_line(name.trim_end_matches(['.', ':'])).0;
            if let Some(to) = whole {
                out.push((start, at, to));
            } else if let Some(to) = self.now(name) {
                out.push((start, start + name.len(), to));
            }
        }
        out
    }

    fn renamed(&self, words: &str) -> Option<String> {
        let found = self.found(words);
        let mut out = words.to_string();
        for (start, end, to) in found.iter().rev() {
            out.replace_range(*start..*end, to);
        }
        (out != words).then_some(out)
    }
}

/// An id as `lint` prints it for a reference written as `written`.
fn id_of(written: &str) -> String {
    let name = written.split('#').next().unwrap_or(written);
    let name = name.strip_prefix("node/").unwrap_or(name);
    crate::citation::local::key_of(name)
}

/// `.yidam/corpus/gage/low-flow.yml` → `.yidam/corpus/gage.ont.yml`.
fn class_file(node: &str) -> Option<String> {
    let below = node.strip_prefix(crate::corpus::id::CORPUS_DIR)?;
    let (class, _) = below.trim_start_matches('/').split_once('/')?;
    Some(format!("{}/{class}.ont.yml", crate::corpus::id::CORPUS_DIR))
}

/// `low-flow.yml:12` → `low-flow.yml` and 12.
fn without_line(name: &str) -> (&str, Option<usize>) {
    let split = name.rsplit_once(':');
    let line = split.and_then(|(file, line)| Some((file, line.parse().ok()?)));
    line.map_or((name, None), |(file, line)| (file, Some(line)))
}

/// One entry, as the file lists them, and what it is to say.
struct Entry {
    node: String,
    /// Its new name, where that changes.
    to: Option<String>,
    /// Its new words, where those do.
    detail: Option<String>,
    names: usize,
}

/// The baseline under `root` with every entry following what `change` moves.
pub(crate) fn follow(root: &Path, change: &Change) -> Outcome {
    let unreadable = |why: String| {
        Outcome::Unreadable(Unhandled {
            why: Left::Set,
            file: FILE.to_string(),
            line: 1,
            text: one_line(&why),
        })
    };
    let was = match std::fs::read_to_string(baseline::path(root)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Outcome::Untouched,
        Err(e) => return unreadable(e.to_string()),
    };
    if let Err(why) = baseline::Baseline::read(root, &was) {
        return unreadable(baseline::reason(&why));
    }
    let parsed = match yidam_core::yaml::from_str::<Value>(&was) {
        Ok(parsed) => parsed,
        Err(why) => return unreadable(why.to_string()),
    };

    let mut names: Vec<Names> = vec![];
    let mut by_file: BTreeMap<(bool, String), usize> = BTreeMap::new();
    let mut entries = vec![];
    for (check, entry) in listed(&parsed) {
        let text = |key: &str| entry.get(key).and_then(Value::as_str);
        let node = text("node").unwrap_or_default();
        let (file, line) = without_line(node);
        let own = by_file
            .entry((check.starts_with("external-"), file.to_string()))
            .or_insert_with(|| {
                names.push(Names::of(change, check, file));
                names.len() - 1
            });
        let detail = text("detail").and_then(|said| names[*own].renamed(said));
        let goes = change.files.get(file).map_or(file, String::as_str);
        let mut to = match line {
            Some(line) => format!("{goes}:{}", (change.line)(file, line)),
            None => goes.to_string(),
        };
        if check == CYCLE {
            let said = detail.as_deref().or(text("detail")).unwrap_or_default();
            to = first_of_cycle(said).unwrap_or(to);
        }
        entries.push(Entry {
            to: (to != node).then_some(to),
            node: node.to_string(),
            detail,
            names: *own,
        });
    }
    if entries.iter().all(|e| e.to.is_none() && e.detail.is_none()) {
        return Outcome::Untouched;
    }

    let (nodes, mut words) = edits(&was, &entries, &names);
    let made = |words: &[(usize, Edit)]| {
        let all: Vec<&Edit> = nodes.iter().chain(words.iter().map(|(_, e)| e)).collect();
        refs::put(&was, &all).0
    };
    // Words that would not read as they were to are left, each entry's alone.
    let mut now = made(&words);
    let mut wrong = mismatched(&parsed, &now, &entries);
    if wrong.as_ref().is_none_or(|w| !w.is_empty()) {
        match &wrong {
            Some(at) => words.retain(|(i, _)| !at.contains(i)),
            None => words.clear(),
        }
        for (i, entry) in entries.iter_mut().enumerate() {
            if !words.iter().any(|(at, _)| *at == i) {
                entry.detail = None;
            }
        }
        now = made(&words);
        wrong = mismatched(&parsed, &now, &entries);
    }
    if wrong.as_ref().is_none_or(|w| !w.is_empty()) {
        return Outcome::Refused(unplaced(&was, &entries, wrong.unwrap_or_default()));
    }
    let mut edits: Vec<Edit> = nodes;
    edits.extend(words.into_iter().map(|(_, e)| e));
    edits.sort_by_key(|e| (e.line, e.place.at));
    match edits.is_empty() {
        true => Outcome::Untouched,
        false => Outcome::Edited { edits, was, now },
    }
}

/// The check that reports a loop once, at the first of its nodes by path.
const CYCLE: &str = "edge-cycle";

/// The node `lint` reports a loop at, from the finding's words: they list each node in it.
fn first_of_cycle(said: &str) -> Option<String> {
    let node = |name: &&str| class_file(name).is_some() && name.ends_with(".yml");
    let named = said.split('`').skip(1).step_by(2).filter(node);
    named.min().map(str::to_string)
}

/// Every entry of a parsed baseline, in the order of the file, with its check.
fn listed(parsed: &Value) -> Vec<(&str, &Value)> {
    let checks = parsed.get("violations").and_then(Value::as_mapping);
    let checks = checks.into_iter().flat_map(|m| m.iter());
    checks
        .filter_map(|(id, held)| Some((id.as_str()?, held.as_sequence()?)))
        .flat_map(|(id, held)| held.iter().map(move |e| (id, e)))
        .collect()
}

/// The entries of `now` that do not say what `entries` has them say. `None` where anything else in
/// it is not as `was` has it.
fn mismatched(was: &Value, now: &str, entries: &[Entry]) -> Option<Vec<usize>> {
    let now = yidam_core::yaml::from_str::<Value>(now).ok()?;
    let (before, after) = (listed(was), listed(&now));
    if before.len() != after.len() {
        return None;
    }
    let mut out = vec![];
    let each = before.iter().zip(&after).zip(entries).enumerate();
    for (i, (((_, before), (_, after)), entry)) in each {
        let mut want = (*before).clone();
        for (key, to) in [("node", &entry.to), ("detail", &entry.detail)] {
            if let (Some(held), Some(to)) = (want.get_mut(key), to) {
                *held = Value::String(to.clone());
            }
        }
        if want != **after {
            out.push(i);
        }
    }
    let outside = |v: &Value| {
        let mut v = v.clone();
        let checks = v.get_mut("violations").and_then(Value::as_mapping_mut);
        for held in checks.into_iter().flat_map(|m| m.values_mut()) {
            if let Some(held) = held.as_sequence_mut() {
                held.clear();
            }
        }
        v
    };
    (outside(was) == outside(&now)).then_some(out)
}

/// The edits to each entry's `node:`, and to each one's words by the place of the entry.
fn edits(text: &str, entries: &[Entry], names: &[Names]) -> (Vec<Edit>, Vec<(usize, Edit)>) {
    let lines: Vec<&str> = text.lines().collect();
    let edit = |line: usize, at: (usize, usize), to: String| Edit {
        file: FILE.to_string(),
        line: line + 1,
        from: lines[line][at.0..at.1].to_string(),
        to,
        place: Spot {
            at: Some(at),
            what: What::Baseline,
        },
    };
    let quote = |line: &str, start: usize| {
        let before = start.checked_sub(1).and_then(|at| line.get(at..start));
        before
            .filter(|q| matches!(*q, "\"" | "'"))
            .unwrap_or("")
            .to_string()
    };
    let (mut nodes, mut words) = (vec![], vec![]);
    let mut written = scalars(text, &["node"]).into_iter();
    for (i, entry) in entries.iter().enumerate() {
        // A `node:` in the words of a note is passed over, since it is not this entry's.
        let found = written.find_map(|c| {
            let quote = quote(lines[c.line - 1], c.start);
            (decoded(&quote, &c.id).as_deref() == Some(&entry.node)).then_some((c, quote))
        });
        let Some((c, quote)) = found else {
            break;
        };
        let line = c.line - 1;
        if let Some(to) = entry.to.as_deref().and_then(|to| encoded(&quote, to)) {
            nodes.push(edit(line, (c.start, c.end), to));
        }
        if entry.detail.is_some() {
            for (n, from) in detail_lines(&lines, line) {
                let found = names[entry.names].found(&lines[n][from..]);
                words.extend(found.into_iter().map(|(start, end, to)| {
                    (i, edit(n, (from + start, from + end), to.to_string()))
                }));
            }
        }
    }
    (nodes, words)
}

/// The lines that hold the `detail:` of the entry whose `node:` is on line `at`, and the byte each
/// one's text starts at. None where the entry is not in block style.
fn detail_lines(lines: &[&str], at: usize) -> Vec<(usize, usize)> {
    let column = |line: &str| line.len() - line.trim_start().len();
    let key = |n: usize, key: &str| key_on(lines[n], key);
    let Some((start, _, _)) = key(at, "node") else {
        return vec![];
    };
    // The quote of a quoted key is before it.
    let own = start - usize::from(lines[at][..start].ends_with(['"', '\'']));
    let opens = |n: usize| {
        let dash = lines[n].trim_start().starts_with("- ");
        dash && column(lines[n]) < own
    };
    let Some(first) = (0..=at).rev().find(|n| opens(*n)) else {
        return vec![];
    };
    let inside = |n: &usize| lines[*n].trim().is_empty() || column(lines[*n]) >= own;
    let last = (first + 1..lines.len()).take_while(inside).last();
    let last = last.unwrap_or(first).max(at);
    let found = (first..=last).find_map(|n| {
        let (start, _, after) = key(n, "detail")?;
        (start - own <= 1).then_some((n, after))
    });
    let Some((n, after)) = found else {
        return vec![];
    };
    let rest =
        (n + 1..=last).take_while(|n| column(lines[*n]) > own || lines[*n].trim().is_empty());
    std::iter::once((n, after))
        .chain(rest.map(|n| (n, 0)))
        .collect()
}

/// Why a baseline was not edited: each entry that could not be, by its line where that is known.
fn unplaced(text: &str, entries: &[Entry], at: Vec<usize>) -> Vec<String> {
    let why =
        "names a node that is moving, in a form this cannot rewrite — write its `node:` whole \
               on one line, and run this again";
    if at.is_empty() {
        return vec![format!("{FILE}: an entry {why}")];
    }
    let line = |node: &str| {
        let named = |l: &&str| l.contains(node);
        let n = text.lines().position(|l| named(&l));
        n.map_or_else(|| FILE.to_string(), |n| format!("{FILE}:{}", n + 1))
    };
    at.into_iter()
        .map(|i| {
            format!(
                "{}: the entry for `{}` {why}",
                line(&entries[i].node),
                entries[i].node
            )
        })
        .collect()
}

/// Where a line of `was` is in `now`, for a file whose lines an operation adds to or takes from.
///
/// By the nearest line at or above it that is in both as often, since the line itself can hold a
/// name that changes.
pub(crate) fn line_in(was: &str, now: &str, line: usize) -> usize {
    let (was, now): (Vec<&str>, Vec<&str>) = (was.lines().collect(), now.lines().collect());
    let count = |of: &[&str], l: &str| of.iter().filter(|x| **x == l).count();
    let Some(at) = line.checked_sub(1).filter(|at| *at < was.len()) else {
        return line;
    };
    for i in (0..=at).rev() {
        let held = was[i];
        if held.trim().is_empty() || count(&was, held) != count(&now, held) {
            continue;
        }
        let nth = count(&was[..i], held);
        let there = now.iter().enumerate().filter(|(_, l)| **l == held).nth(nth);
        if let Some((there, _)) = there {
            return there + (at - i) + 1;
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: &str = ".yidam/corpus/gage/low.yml";

    fn edit(from: &str, to: &str, what: What) -> Edit {
        Edit {
            file: LOW.into(),
            line: 1,
            from: from.into(),
            to: to.into(),
            place: Spot {
                at: Some((0, 0)),
                what,
            },
        }
    }

    /// What `words` become, in an entry of `check` on `file`, as `gage/low` goes to `reach/high`.
    fn said(check: &str, file: &str, words: &str) -> String {
        let to = ".yidam/corpus/reach/high.yml".to_string();
        let files = BTreeMap::from([(LOW.to_string(), to)]);
        let made = [
            edit("./up.yml", "../gage/up.yml", What::Edge),
            edit("gage/low", "reach/high", What::Cite),
            edit("gage", "reach", What::Class),
            edit("usgs", "nwis", What::Edge),
        ];
        let change = Change {
            files: &files,
            edits: made.iter().collect(),
            line: &|_, line| line,
        };
        let names = Names::of(&change, check, file);
        names.renamed(words).unwrap_or_else(|| words.to_string())
    }

    #[test]
    fn a_name_in_the_words_follows_where_it_is_whole() {
        for (was, now) in [
            (
                "at .yidam/corpus/gage/low.yml:12.",
                "at .yidam/corpus/reach/high.yml:12.",
            ),
            ("`./up.yml` is outside", "`../gage/up.yml` is outside"),
            ("`./up.yml#L3`, twice", "`../gage/up.yml#L3`, twice"),
            ("cites gage/low: no", "cites reach/high: no"),
            (
                "of .yidam/corpus/gage.ont.yml",
                "of .yidam/corpus/reach.ont.yml",
            ),
            ("no source `usgs`", "no source `nwis`"),
        ] {
            assert_eq!(said("c", LOW, was), now);
        }
        for stays in [
            "`gage` does not declare it",
            "gage/low-flow and x/gage/low",
            "gage/low@abc1234",
            "usgs data",
            "gage/low.yml.bak",
            "",
        ] {
            assert_eq!(said("c", LOW, stays), stays);
        }
    }

    /// The command respells it in one file, and a path that means the same only from there.
    #[test]
    fn a_reference_follows_only_in_the_file_that_holds_it() {
        let other = ".yidam/corpus/gage/other.yml";
        assert_eq!(said("c", other, "`./up.yml`"), "`./up.yml`");
        assert_eq!(said("c", other, "gage/low"), "gage/low");
        let full = format!("`{LOW}`");
        assert_eq!(said("c", other, &full), "`.yidam/corpus/reach/high.yml`");
        // Another corpus can have the same id.
        assert_eq!(said("external-gone", LOW, "gage/low"), "gage/low");
    }

    /// Every way YAML can write the words, each edited where it stands.
    #[test]
    fn the_words_are_edited_in_each_style() {
        let files = BTreeMap::from([(LOW.to_string(), ".yidam/corpus/gage/high.yml".to_string())]);
        let change = Change {
            files: &files,
            edits: vec![],
            line: &|_, line| line,
        };
        for detail in [
            format!("detail: of {LOW}"),
            format!("detail: \"of `{LOW}`\""),
            format!("detail: 'it''s {LOW}'"),
            format!("detail: |\n      of\n      {LOW}"),
            format!("detail: of\n      {LOW} there"),
        ] {
            let text = format!(
                "# {LOW}\nviolations:\n  c:\n  - node: {LOW}\n    {detail}\n    \
                 note: in {LOW}\n  - {detail}\n    \"node\": '{LOW}:3'\n    more: 1\n"
            );
            let tmp = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
            std::fs::write(tmp.path().join(FILE), &text).unwrap();
            let Outcome::Edited { edits, now, .. } = follow(tmp.path(), &change) else {
                panic!("{text}");
            };
            let want = text.replace("gage/low", "gage/high");
            let want = want.replace("# .yidam/corpus/gage/high", "# .yidam/corpus/gage/low");
            let want = want.replace(
                "note: in .yidam/corpus/gage/high",
                "note: in .yidam/corpus/gage/low",
            );
            assert_eq!(now, want);
            assert_eq!(edits.len(), 4, "{edits:#?}");
        }
    }

    #[test]
    fn a_line_is_found_again_past_what_was_added_and_taken() {
        let was = "class: a\naliases: [b]\nx: 1\nx: 1\nend: a\n";
        let now = "class: b\nx: 1\nnew: 2\nx: 1\nend: b\n";
        let at = |line| line_in(was, now, line);
        assert_eq!([at(3), at(4), at(5)], [2, 4, 5]);
        assert_eq!([at(1), at(9), at(0)], [1, 9, 0]);
    }
}
