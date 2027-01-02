//! Editing a file's top-level blocks, `properties:`, `links:`, `edges:` and `aliases:`, as lines.
//!
//! A restructuring that moves or removes something takes an item out of a block here and may
//! put it into one there, sometimes several times in one file. [`Doc`] holds the file's lines
//! and, beside them, what the file should parse to once they are written. Every step changes
//! both, and [`Docs::finish`] plans the file only where the two agree. The lines carry the
//! comments and the spelling; the parse carries the meaning; neither is trusted alone.

use std::collections::BTreeMap;
use std::path::Path;

use yidam_core::yaml::{Mapping, Value};

use super::migrate::{file_eol, opens_block, rel, settle_ends, MigrateReport};
use super::migrate_restructure::{block_end, cut, drop_if_empty, FileChange};
use super::rename::{join_lines, split_lines, Edit, Spot};
use crate::yaml_text::unquoted;

/// The blocks a restructuring edits. Absent, null and empty mean the same thing for each.
const BLOCKS: [&str; 4] = ["properties", "links", "edges", "aliases"];

/// One item taken out of a block: its lines at column 0, comments above it included, and what
/// it parses to.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Taken {
    pub lines: Vec<String>,
    pub value: Value,
}

/// One file being rewritten.
pub(super) struct Doc {
    /// Repository-relative.
    pub file: String,
    /// The text read, or `None` for a copy, which is a file that does not exist yet.
    was: Option<String>,
    lines: Vec<(String, &'static str)>,
    /// What the file should parse to.
    want: Mapping,
    edits: Vec<Edit>,
    /// Where the file goes, when it moves.
    to: Option<String>,
    /// The `moved-from:` it gains, which the report lists apart from the edits.
    moved_from: Option<Edit>,
}

pub(super) fn column(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The key a line at its own column opens, inside its quotes where it has them.
pub(super) fn key_of(line: &str) -> Option<&str> {
    let raw = key_token(line)?;
    Some(unquoted(raw).unwrap_or(raw))
}

/// That key as written.
pub(super) fn key_token(line: &str) -> Option<&str> {
    let end = match line.chars().next()? {
        q @ ('"' | '\'') => line[1..].find(q)? + 2,
        _ => line
            .match_indices(':')
            .map(|(i, _)| i)
            .find(|i| line[i + 1..].is_empty() || line[i + 1..].starts_with([' ', '\t']))?,
    };
    line[end..]
        .trim_start()
        .starts_with(':')
        .then(|| &line[..end])
}

fn is_comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

impl Doc {
    fn read(root: &Path, path: &Path) -> Result<Self, String> {
        let file = rel(root, path);
        let was =
            std::fs::read_to_string(path).map_err(|_| format!("{file}: could not be read"))?;
        Self::of(file, was)
    }

    fn of(file: String, was: String) -> Result<Self, String> {
        let Ok(Value::Mapping(want)) = yidam_core::yaml::from_str::<Value>(&was) else {
            return Err(format!(
                "{file}: does not parse — fix it first; `yidam lint` reports it as malformed-yaml"
            ));
        };
        Ok(Self {
            file,
            lines: split_lines(&was),
            was: Some(was),
            want,
            edits: vec![],
            to: None,
            moved_from: None,
        })
    }

    /// The file's text as it stands now, or a refusal where it no longer reads as what was meant.
    fn written(&self) -> Result<String, String> {
        let now = join_lines(&self.lines);
        let same = match yidam_core::yaml::from_str::<Value>(&now) {
            Ok(Value::Mapping(got)) => settled(got) == settled(self.want.clone()),
            _ => false,
        };
        if !same {
            return Err(format!(
                "{}: this edit would change something else in the file, so it is left alone — \
                 rewrite the blocks it touches in block style and try again",
                self.file
            ));
        }
        Ok(now)
    }

    /// The items of a list block, as they stand now.
    pub fn items(&self, block: &str) -> &[Value] {
        self.want
            .get(block)
            .and_then(Value::as_sequence)
            .map_or(&[], |s| s.as_slice())
    }

    /// An instance's `properties:`.
    pub fn properties(&self) -> Option<&Mapping> {
        self.want.get("properties")?.as_mapping()
    }

    /// One entry of `properties:` on an instance.
    pub fn property(&self, key: &str) -> Option<&Value> {
        self.properties()?.get(key)
    }

    fn header(&self, block: &str) -> Option<usize> {
        self.lines
            .iter()
            .position(|(l, _)| column(l) == 0 && key_of(l) == Some(block))
    }

    /// Where each item of a block starts, in order. An error where the scan and the parse
    /// count differently, which is a block written in a form this cannot edit.
    fn starts(&self, block: &str) -> Result<Vec<usize>, String> {
        let unplaced = || {
            format!(
                "{}: `{block}:` is written in a form this cannot edit — write it in block style, \
                 one entry to a line",
                self.file
            )
        };
        let expected = match self.want.get(block) {
            None | Some(Value::Null) => 0,
            Some(Value::Sequence(s)) => s.len(),
            Some(Value::Mapping(m)) => m.len(),
            Some(_) => return Err(unplaced()),
        };
        let mut found = vec![];
        if let Some(at) = self.header(block) {
            let mut col = None;
            for i in at + 1..block_end(&self.lines, at, 0) {
                let line = &self.lines[i].0;
                if line.trim().is_empty() || is_comment(line) {
                    continue;
                }
                if column(line) == *col.get_or_insert(column(line)) {
                    found.push(i);
                }
            }
        }
        if found.len() == expected {
            Ok(found)
        } else {
            Err(unplaced())
        }
    }

    /// The lines of the item starting at `at`, with the comment lines directly above it.
    fn span(&self, at: usize) -> (usize, usize) {
        let col = column(&self.lines[at].0);
        let mut from = at;
        while from > 0
            && is_comment(&self.lines[from - 1].0)
            && column(&self.lines[from - 1].0) == col
        {
            from -= 1;
        }
        (from, block_end(&self.lines, at, col))
    }

    fn dedented(&self, at: usize, from: usize, end: usize) -> Vec<String> {
        let col = column(&self.lines[at].0);
        self.lines[from..end]
            .iter()
            .map(|(l, _)| l[col.min(column(l))..].to_string())
            .collect()
    }

    /// Take the item starting at line `at` out of the file. `value` is what it parses to,
    /// already out of `want`.
    fn lift(&mut self, block: &str, at: usize, value: Value) -> Taken {
        let (from, end) = self.span(at);
        let lines = self.dedented(at, from, end);
        self.edits.push(Edit {
            place: Spot::default(),
            file: self.file.clone(),
            line: at + 1,
            from: self.lines[at].0.trim().to_string(),
            to: String::new(),
        });
        cut(&mut self.lines, from, end);
        drop_if_empty(&mut self.lines, block);
        Taken { lines, value }
    }

    /// The `i`th item of a list block, which stays where it is.
    pub fn copy_item(&self, block: &str, i: usize) -> Result<Taken, String> {
        let at = self.starts(block)?[i];
        let (from, end) = self.span(at);
        Ok(Taken {
            lines: self.dedented(at, from, end),
            value: self.items(block).get(i).cloned().unwrap_or_default(),
        })
    }

    /// Take the `i`th item out of a list block.
    ///
    /// Taking several, take the last first: each edit is reported at the line it had.
    pub fn take_item(&mut self, block: &str, i: usize) -> Result<Taken, String> {
        let at = self.starts(block)?[i];
        let value = match self.want.get_mut(block).and_then(Value::as_sequence_mut) {
            Some(items) => items.remove(i),
            None => Value::Null,
        };
        Ok(self.lift(block, at, value))
    }

    /// Take the `i`th item out of a list written on its key's own line, `aliases: [a, b]`, and
    /// give it as written. The last one takes the key's line with it. `None` where the list is
    /// not written that way.
    fn take_flow_item(&mut self, block: &str, i: usize) -> Option<String> {
        let at = self.header(block)?;
        let line = &self.lines[at].0;
        let (start, _, list) = crate::yaml_text::raw_scalar_on(line, block)?;
        let spans = super::migrate::flow_items(&list);
        let items = self.want.get_mut(block)?.as_sequence_mut()?;
        if spans.len() != items.len() {
            return None;
        }
        let &(from, till) = spans.get(i)?;
        items.remove(i);
        let written = list[from..till].to_string();
        self.edits.push(Edit {
            place: Spot::default(),
            file: self.file.clone(),
            line: at + 1,
            from: written.clone(),
            to: String::new(),
        });
        // The comma goes with it: the one after, or the one before where it is the last.
        let (from, till) = match (spans.get(i + 1), i.checked_sub(1)) {
            (Some(next), _) => (from, next.0),
            (None, Some(before)) => (spans[before].1, till),
            (None, None) => {
                cut(&mut self.lines, at, at + 1);
                return Some(written);
            }
        };
        self.lines[at]
            .0
            .replace_range(start + from..start + till, "");
        Some(written)
    }

    /// Take out the entries of `aliases:` at the positions `gone`, given in order, and give each
    /// as the file had it. A list left empty goes with its key.
    pub fn take_aliases(&mut self, gone: &[usize]) -> Result<Vec<String>, String> {
        let mut removed = vec![];
        // The last first, so that each position and each line is still the one it was.
        for &i in gone.iter().rev() {
            removed.push(match self.take_flow_item("aliases", i) {
                Some(item) => item,
                None => self.take_item("aliases", i)?.text(),
            });
        }
        removed.reverse();
        Ok(removed)
    }

    /// Take a top-level key out whole, in whatever form its value is written, with the comment
    /// lines directly above it. Gives the value it had, or `None` where the file has no such key.
    ///
    /// For a copy, which reports no edits, so none is kept of this.
    pub fn drop_key(&mut self, key: &str) -> Option<Value> {
        let value = self.want.shift_remove(key)?;
        // A key the scan does not find is left in the lines, and `written` then refuses the file.
        let at = self.header(key)?;
        let mut end = block_end(&self.lines, at, 0);
        // A list in brackets may close them at the margin.
        if matches!(self.lines.get(end), Some((l, _)) if l.starts_with([']', '}'])) {
            end += 1;
        }
        let mut from = at;
        while from > 0 && self.lines[from - 1].0.starts_with('#') {
            from -= 1;
        }
        // Comments that open the file are about the file.
        if from == 0 {
            from = at;
        }
        cut(&mut self.lines, from, end);
        while from == self.lines.len() && self.lines.pop_if(|(l, _)| l.trim().is_empty()).is_some()
        {
            from -= 1;
        }
        Some(value)
    }

    /// Take a key out of an instance's `properties:`. `None` where it holds none.
    pub fn take_property(&mut self, key: &str) -> Result<Option<Taken>, String> {
        if self.property(key).is_none() {
            return Ok(None);
        }
        let at = self
            .starts("properties")?
            .into_iter()
            .find(|i| key_of(self.lines[*i].0.trim_start()) == Some(key))
            .ok_or_else(|| {
                format!(
                    "{}: holds `{key}`, written in a form this cannot edit — one key to a line, \
                     please",
                    self.file
                )
            })?;
        let value = self
            .want
            .get_mut("properties")
            .and_then(Value::as_mapping_mut)
            .and_then(|m| m.shift_remove(key))
            .unwrap_or(Value::Null);
        Ok(Some(self.lift("properties", at, value)))
    }

    /// Add an item to the end of a list block, or a key to the end of a mapping block when
    /// `key` is given. The block is written where the file has none.
    pub fn insert(&mut self, block: &str, key: Option<&str>, item: &Taken) -> Result<(), String> {
        let starts = self.starts(block)?;
        let eol = file_eol(&self.lines);
        let trailing = self.lines.last().is_none_or(|(_, e)| !e.is_empty());
        let (at, col, apart) = match (starts.last(), self.header(block)) {
            (Some(&last), _) => {
                let col = column(&self.lines[last].0);
                // A block that spaces its items out keeps doing so.
                let apart = starts.len() > 1 && self.blank_above(last);
                (block_end(&self.lines, last, col), col, apart)
            }
            (None, Some(header)) => {
                self.open(header, block)?;
                (block_end(&self.lines, header, 0), 2, false)
            }
            (None, None) => (self.write_header(block, eol), 2, false),
        };
        let pad = " ".repeat(col);
        let mut added: Vec<(String, &'static str)> = vec![];
        if apart {
            added.push((String::new(), eol));
        }
        added.extend(item.lines.iter().map(|l| match l.is_empty() {
            true => (String::new(), eol),
            false => (format!("{pad}{l}"), eol),
        }));
        let own = item.lines.iter().position(|l| !is_comment(l)).unwrap_or(0);
        self.edits.push(Edit {
            place: Spot::default(),
            file: self.file.clone(),
            line: at + usize::from(apart) + own + 1,
            from: String::new(),
            to: item.lines.get(own).cloned().unwrap_or_default(),
        });
        self.lines.splice(at..at, added);
        settle_ends(&mut self.lines, eol, trailing);

        let empty = |v: Option<&Value>| match v {
            Some(Value::Sequence(s)) => s.is_empty(),
            Some(Value::Mapping(m)) => m.is_empty(),
            _ => true,
        };
        if empty(self.want.get(block)) {
            let fresh = match key {
                Some(_) => Value::Mapping(Mapping::new()),
                None => Value::Sequence(vec![]),
            };
            self.want.insert(block.into(), fresh);
        }
        match (key, self.want.get_mut(block)) {
            (Some(key), Some(Value::Mapping(m))) => {
                m.insert(key.into(), item.value.clone());
            }
            (None, Some(Value::Sequence(s))) => s.push(item.value.clone()),
            _ => {}
        }
        Ok(())
    }

    /// Whether a blank line stands above the item at `at` and its comments.
    fn blank_above(&self, at: usize) -> bool {
        self.lines[..at]
            .iter()
            .rev()
            .find(|(l, _)| !is_comment(l))
            .is_some_and(|(l, _)| l.trim().is_empty())
    }

    /// Make an empty block's header open one: `links: []` becomes `links:`.
    fn open(&mut self, header: usize, block: &str) -> Result<(), String> {
        let line = &self.lines[header].0;
        if opens_block(line, block) {
            return Ok(());
        }
        let Some((key, rest)) = line.split_once(':') else {
            return Err(format!("{}: `{block}:` could not be read", self.file));
        };
        let rest = rest.trim();
        let after = ["[]", "{}", "null", "~"]
            .iter()
            .find_map(|e| rest.strip_prefix(e))
            .ok_or_else(|| {
                format!(
                    "{}: `{block}:` is written in a form this cannot edit — write it in block style",
                    self.file
                )
            })?;
        self.lines[header].0 = format!("{key}:{after}");
        Ok(())
    }

    /// Write `block:` where the file has none, and give the line its first item goes on.
    ///
    /// `properties:` goes above `links:` or `edges:`, which is where every scaffold has it; the
    /// other two go last.
    fn write_header(&mut self, block: &str, eol: &'static str) -> usize {
        let spaced = self
            .lines
            .windows(2)
            .any(|w| w[0].0.trim().is_empty() && column(&w[1].0) == 0 && key_of(&w[1].0).is_some());
        let mut at = self.lines.len();
        while at > 0 && self.lines[at - 1].0.trim().is_empty() {
            at -= 1;
        }
        if block == "properties" {
            if let Some(next) = self.header("links").or_else(|| self.header("edges")) {
                at = next;
                while at > 0 && is_comment(&self.lines[at - 1].0) {
                    at -= 1;
                }
                if spaced {
                    self.lines.insert(at, (String::new(), eol));
                }
                self.lines.insert(at, (format!("{block}:"), eol));
                return at + 1;
            }
        }
        // The line above may be the file's last, with no ending of its own.
        if let Some((_, e)) = at.checked_sub(1).and_then(|i| self.lines.get_mut(i)) {
            if e.is_empty() {
                *e = eol;
            }
        }
        if spaced {
            self.lines.insert(at, (String::new(), eol));
            at += 1;
        }
        self.lines.insert(at, (format!("{block}:"), eol));
        at + 1
    }

    /// Give one field of the `i`th item of a list block another value, in place.
    pub fn set(&mut self, block: &str, i: usize, field: &str, to: &str) -> Result<(), String> {
        let start = self.starts(block)?[i];
        let end = block_end(&self.lines, start, column(&self.lines[start].0));
        let found = (start..end).find_map(|n| {
            let (from, till, value) = field_on(&self.lines[n].0, field, n == start)?;
            Some((n, from, till, value))
        });
        let Some((n, from, till, value)) = found else {
            return Err(format!(
                "{}:{}: `{field}` is written in a form this cannot edit",
                self.file,
                start + 1
            ));
        };
        self.lines[n].0.replace_range(from..till, to);
        self.edits.push(Edit {
            place: Spot::default(),
            file: self.file.clone(),
            line: n + 1,
            from: value,
            to: to.to_string(),
        });
        if let Some(item) = self
            .want
            .get_mut(block)
            .and_then(Value::as_sequence_mut)
            .and_then(|s| s.get_mut(i))
            .and_then(Value::as_mapping_mut)
        {
            item.insert(field.into(), to.into());
        }
        Ok(())
    }

    /// Give a top-level key another value, or write the key at the end where the file has none.
    fn set_key(&mut self, key: &str, to: &str) -> Result<Edit, String> {
        let (n, from) = match self.header(key) {
            Some(n) => {
                let line = &self.lines[n].0;
                // A key with nothing after it but a comment has no value to replace (#3094):
                // the new one goes after the colon, and the comment stays.
                let (from, till, value) = match crate::yaml_text::scalar_on(line, key) {
                    Some(found) => found,
                    None => match crate::yaml_text::key_on(line, key) {
                        Some((_, _, colon)) if super::migrate::opens_block(line, key) => {
                            self.lines[n].0.insert(colon, ' ');
                            (colon + 1, colon + 1, String::new())
                        }
                        _ => {
                            return Err(format!(
                                "{}:{}: `{key}` is written in a form this cannot edit",
                                self.file,
                                n + 1
                            ));
                        }
                    },
                };
                self.lines[n].0.replace_range(from..till, to);
                (n, value)
            }
            None => {
                let eol = file_eol(&self.lines);
                let trailing = self.lines.last().is_none_or(|(_, e)| !e.is_empty());
                self.lines.push((format!("{key}: {to}"), eol));
                settle_ends(&mut self.lines, eol, trailing);
                (self.lines.len() - 1, String::new())
            }
        };
        self.want.insert(key.into(), to.into());
        Ok(Edit {
            place: Spot::default(),
            file: self.file.clone(),
            line: n + 1,
            from,
            to: to.to_string(),
        })
    }

    /// Make the file `class`'s.
    pub fn set_class(&mut self, class: &str) -> Result<(), String> {
        let edit = self.set_key("class", class)?;
        self.edits.push(edit);
        Ok(())
    }

    /// Move the file to `path`, repository-relative, and say in it where it came from.
    pub fn move_to(&mut self, path: String, moved_from: &str) -> Result<(), String> {
        let edit = self.set_key("moved-from", moved_from)?;
        self.moved_from = Some(Edit {
            file: path.clone(),
            ..edit
        });
        self.to = Some(path);
        Ok(())
    }
}

/// `field:` on a line of a list item, as [`crate::yaml_text::scalar_on`] reads it.
fn field_on(line: &str, field: &str, first: bool) -> Option<(usize, usize, String)> {
    let body = line.trim_start();
    let key = match first {
        true => body.strip_prefix('-')?.trim_start(),
        false => body,
    };
    if key_of(key) != Some(field) {
        return None;
    }
    crate::yaml_text::scalar_on(line, field)
}

impl Taken {
    /// The item as its file had it, for a record of what was deleted.
    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    /// Give a link another `target:`, in its lines and in its value.
    pub fn retarget(&mut self, to: &str) -> bool {
        let start = self.lines.iter().position(|l| !is_comment(l)).unwrap_or(0);
        for (n, line) in self.lines.iter_mut().enumerate().skip(start) {
            if let Some((from, till, _)) = field_on(line, "target", n == start) {
                line.replace_range(from..till, to);
                if let Some(m) = self.value.as_mapping_mut() {
                    m.insert("target".into(), to.into());
                }
                return true;
            }
        }
        false
    }
}

/// A class file with some of its `aliases:` taken out.
pub(super) struct Unaliased {
    pub text: String,
    pub edits: Vec<Edit>,
    /// What was taken out, as the file had it.
    pub removed: Vec<String>,
}

/// `text`, which is `file`, without the entries of its `aliases:` at the positions `gone`, given
/// in order. A list left empty goes with its key.
pub(super) fn without_aliases(file: &str, text: &str, gone: &[usize]) -> Result<Unaliased, String> {
    let mut doc = Doc::of(file.to_string(), text.to_string())?;
    let removed = doc.take_aliases(gone)?;
    let text = doc.written()?;
    doc.edits.reverse();
    Ok(Unaliased {
        text,
        edits: doc.edits,
        removed,
    })
}

/// Every file a restructuring reads, by path, and what it does to each.
#[derive(Default)]
pub(super) struct Docs(BTreeMap<String, Doc>);

impl Docs {
    /// Read a file, or block the plan. Returns the key it is held under.
    pub fn read(&mut self, root: &Path, path: &Path, report: &mut MigrateReport) -> Option<String> {
        let file = rel(root, path);
        if !self.0.contains_key(&file) {
            match Doc::read(root, path) {
                Ok(doc) => {
                    self.0.insert(file.clone(), doc);
                }
                Err(why) => {
                    report.blocked.push(why);
                    return None;
                }
            }
        }
        Some(file)
    }

    pub fn get(&self, file: &str) -> Option<&Doc> {
        self.0.get(file)
    }

    /// Run one step against a held file. A step that cannot be made blocks the plan.
    pub fn edit<T>(
        &mut self,
        file: &str,
        report: &mut MigrateReport,
        step: impl FnOnce(&mut Doc) -> Result<T, String>,
    ) -> Option<T> {
        match step(self.0.get_mut(file)?) {
            Ok(done) => Some(done),
            Err(why) => {
                if !report.blocked.contains(&why) {
                    report.blocked.push(why);
                }
                None
            }
        }
    }

    /// Start `new`, repository-relative, as a copy of a held file.
    pub fn copy(&mut self, file: &str, new: &str) {
        if let Some(doc) = self.0.get(file) {
            let copy = Doc {
                file: new.to_string(),
                was: None,
                lines: doc.lines.clone(),
                want: doc.want.clone(),
                edits: vec![],
                to: None,
                moved_from: None,
            };
            self.0.insert(new.to_string(), copy);
        }
    }

    /// Delete a held file, and record its source text as removed.
    pub fn delete(&mut self, file: &str, report: &mut MigrateReport) {
        if let Some(doc) = self.0.remove(file) {
            let held = report.removed.entry(doc.file.clone()).or_default();
            held.extend(doc.was.clone());
            report.changes.push(FileChange {
                file: doc.file,
                was: doc.was,
                now: None,
            });
        }
    }

    /// Plan every file that changed, once its new text reads as what was meant.
    pub fn finish(self, report: &mut MigrateReport) {
        for doc in self.0.into_values() {
            if doc.edits.is_empty() && doc.to.is_none() {
                continue;
            }
            let now = match doc.written() {
                Ok(now) => now,
                Err(why) => {
                    report.blocked.push(why);
                    continue;
                }
            };
            // A copy is reported as the file it creates, not by where it differs from another.
            if doc.was.is_some() {
                report.edits.extend(doc.edits);
            }
            report.moved_from.extend(doc.moved_from);
            let (file, was) = match doc.to {
                Some(to) => {
                    report.moves.push(Edit {
                        place: Spot::default(),
                        file: doc.file.clone(),
                        line: 0,
                        from: doc.file.clone(),
                        to: to.clone(),
                    });
                    report.changes.push(FileChange {
                        file: doc.file,
                        was: doc.was,
                        now: None,
                    });
                    (to, None)
                }
                None => (doc.file, doc.was),
            };
            report.changes.push(FileChange {
                file,
                was,
                now: Some(now),
            });
        }
    }
}

/// A document without its empty blocks: `links: []`, `links:` and no `links:` are one thing.
fn settled(mut doc: Mapping) -> Mapping {
    for block in BLOCKS {
        let empty = match doc.get(block) {
            Some(Value::Null) => true,
            Some(Value::Sequence(s)) => s.is_empty(),
            Some(Value::Mapping(m)) => m.is_empty(),
            _ => false,
        };
        if empty {
            doc.shift_remove(block);
        }
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key goes whole, in every form its value has, with the comments that are its own.
    #[test]
    fn a_key_is_dropped_however_its_value_is_written() {
        for (text, left) in [
            (
                "class: a\naliases: [b, c] # d\nlabel: A\n",
                "class: a\nlabel: A\n",
            ),
            (
                "class: a\naliases: [b,\n  c]\nlabel: A\n",
                "class: a\nlabel: A\n",
            ),
            (
                "class: a\naliases: [\n  b,\n] # d\nlabel: A\n",
                "class: a\nlabel: A\n",
            ),
            (
                "class: a\naliases:\n- b\n# of it\n- name: c\n\nlabel: A\n",
                "class: a\n\nlabel: A\n",
            ),
            (
                "class: a\n\n# before 1990\naliases:\n  - b\n\nlabel: A\n",
                "class: a\n\nlabel: A\n",
            ),
            ("# a\naliases: [b]\nclass: a\n", "# a\nclass: a\n"),
            (
                "class: a\r\naliases:\r\n  - b\r\nlabel: A\r\n",
                "class: a\r\nlabel: A\r\n",
            ),
            ("class: a\n\naliases: [b]\n", "class: a\n"),
            ("class: a\naliases: 7", "class: a\n"),
            ("class: a\n\"aliases\": ~\n", "class: a\n"),
            ("class: a\nlabel: A\n", "class: a\nlabel: A\n"),
        ] {
            let mut doc = Doc::of("f.yml".into(), text.into()).unwrap();
            assert_eq!(doc.drop_key("aliases").is_some(), text != left, "{text}");
            assert_eq!(doc.written().as_deref(), Ok(left), "{text}");
        }
        // Another key reads what this one holds, so the file is refused and not broken.
        let text = "class: a\naliases: &x [b]\nedges: *x\n";
        let mut doc = Doc::of("f.yml".into(), text.into()).unwrap();
        doc.drop_key("aliases");
        assert!(doc.written().is_err());
    }

    /// An alias comes out of the list in each way one is written, and the rest of the file stays
    /// as it was. A list left empty goes with its key (#3166).
    #[test]
    fn an_alias_comes_out_of_the_list_however_it_is_written() {
        let head = "class: gage\n";
        for (list, gone, left, removed) in [
            ("aliases: [a, b] # c\n", &[0][..], "aliases: [b] # c\n", "a"),
            ("aliases: [a, b]\n", &[1], "aliases: [a]\n", "b"),
            ("aliases: [a, b, c]\n", &[1], "aliases: [a, c]\n", "b"),
            ("aliases: [a, b, c]\n", &[0, 2], "aliases: [b]\n", "a|c"),
            ("aliases: [a, b, ]\n", &[1], "aliases: [a, ]\n", "b"),
            (
                "aliases: [\"a, x\", b]\n",
                &[0],
                "aliases: [b]\n",
                "\"a, x\"",
            ),
            (
                "aliases: [the director's post, b]\n",
                &[1],
                "aliases: [the director's post]\n",
                "b",
            ),
            (
                "aliases: [{name: a, kind: former}, b]\n",
                &[0],
                "aliases: [b]\n",
                "{name: a, kind: former}",
            ),
            ("aliases: [a]\nlabel: G\n", &[0], "label: G\n", "a"),
            (
                "aliases:\n  - a\n  - b # c\n",
                &[0],
                "aliases:\n  - b # c\n",
                "- a",
            ),
            ("aliases:\n- a\n- b\n", &[1], "aliases:\n- a\n", "- b"),
            (
                "aliases:\n  - name: a\n    kind: former\n  - b\n",
                &[0],
                "aliases:\n  - b\n",
                "- name: a\n  kind: former",
            ),
            ("aliases:\n  - a\nlabel: G\n", &[0], "label: G\n", "- a"),
            (
                "aliases:\r\n  - a\r\n  - b\r\n",
                &[0],
                "aliases:\r\n  - b\r\n",
                "- a",
            ),
        ] {
            let text = format!("{head}{list}");
            let out = without_aliases("f.yml", &text, gone).unwrap_or_else(|e| panic!("{list}{e}"));
            assert_eq!(out.text, format!("{head}{left}"), "{list}");
            assert_eq!(out.removed.join("|"), removed, "{list}");
            assert_eq!(out.edits.len(), gone.len(), "{list}");
            assert!(out.edits.iter().all(|e| e.to.is_empty()), "{list}");
        }
        // A list over several lines in brackets is no form this can edit, and is refused.
        for list in [
            "aliases: [a,\n  b]\n",
            "aliases:\n  [a,\n   b]\n",
            "aliases: &x [a, b]\n",
        ] {
            let refused = without_aliases("f.yml", &format!("{head}{list}"), &[0]).err();
            assert!(refused.is_some_and(|w| w.contains("block style")), "{list}");
        }
    }

    fn doc(text: &str) -> Doc {
        let Ok(Value::Mapping(want)) = yidam_core::yaml::from_str::<Value>(text) else {
            panic!("the fixture does not parse");
        };
        Doc {
            file: "f.yml".into(),
            was: Some(text.into()),
            lines: split_lines(text),
            want,
            edits: vec![],
            to: None,
            moved_from: None,
        }
    }

    fn text(d: &Doc) -> String {
        let now = join_lines(&d.lines);
        let Ok(Value::Mapping(got)) = yidam_core::yaml::from_str::<Value>(&now) else {
            panic!("does not parse:\n{now}");
        };
        assert_eq!(settled(got), settled(d.want.clone()), "{now}");
        now
    }

    #[test]
    fn an_item_moves_with_its_comments_and_takes_the_other_blocks_column() {
        let mut a = doc("links:\n    # why\n    - target: x\n      note: |\n        two\n\n        lines\n    - target: y\n");
        let taken = a.take_item("links", 0).unwrap();
        assert_eq!(text(&a), "links:\n    - target: y\n");
        for (into, want) in [
            (
                "class: c\nlinks:\n- target: z\n",
                "class: c\nlinks:\n- target: z\n# why\n- target: x\n  note: |\n    two\n\n    lines\n",
            ),
            (
                "class: c\nlinks: [] # none\n",
                "class: c\nlinks: # none\n  # why\n  - target: x\n    note: |\n      two\n\n      lines\n",
            ),
            (
                "class: c",
                "class: c\nlinks:\n  # why\n  - target: x\n    note: |\n      two\n\n      lines",
            ),
            (
                "class: c\r\n\r\nlabel: d\r\n",
                "class: c\r\n\r\nlabel: d\r\n\r\nlinks:\r\n  # why\r\n  - target: x\r\n    note: |\r\n      two\r\n\r\n      lines\r\n",
            ),
        ] {
            let mut b = doc(into);
            b.insert("links", None, &taken).unwrap();
            assert_eq!(text(&b), want);
        }
    }

    #[test]
    fn a_property_goes_above_the_links_where_there_is_no_block_for_it() {
        let mut a = doc("properties:\n  k: 1.50 # dimensionless\nlinks:\n  - target: x\n");
        let taken = a.take_property("k").unwrap().unwrap();
        assert_eq!(text(&a), "links:\n  - target: x\n");
        assert_eq!(a.take_property("k"), Ok(None));
        a.insert("properties", Some("k"), &taken).unwrap();
        assert_eq!(
            text(&a),
            "properties:\n  k: 1.50 # dimensionless\nlinks:\n  - target: x\n"
        );
    }

    #[test]
    fn a_block_in_flow_style_is_refused_and_not_guessed_at() {
        let mut a = doc("links: [{target: x}]\nproperties: {k: 1}\n");
        assert!(a.take_item("links", 0).is_err());
        assert!(a.take_property("k").is_err());
        let one = Taken {
            lines: vec!["- target: y".into()],
            value: yidam_core::yaml::from_str("target: y").unwrap(),
        };
        assert!(a.insert("links", None, &one).is_err());
    }

    #[test]
    fn a_target_is_respelled_wherever_the_item_writes_it() {
        let mut a = doc("links:\n  - relationship: r\n    target: '../a/x.yml' # here\n");
        let mut taken = a.take_item("links", 0).unwrap();
        assert!(taken.retarget("x.yml"));
        assert_eq!(
            taken.value.get("target").and_then(Value::as_str),
            Some("x.yml")
        );
        let mut b = doc("class: c\nlinks:\n");
        b.insert("links", None, &taken).unwrap();
        text(&b);
        b.set("links", 0, "target", "y.yml").unwrap();
        assert!(text(&b).contains("y.yml"));
    }

    #[test]
    fn a_top_level_key_is_replaced_in_place_or_written_last() {
        let mut a = doc("class: 'a' # kind\nlabel: |\n  moved-from: no\n");
        a.set_class("b").unwrap();
        assert_eq!(text(&a), "class: 'b' # kind\nlabel: |\n  moved-from: no\n");
        a.move_to("b/x.yml".into(), "../a/x.yml").unwrap();
        assert!(text(&a).ends_with("  moved-from: no\nmoved-from: ../a/x.yml\n"));
        assert_eq!(a.moved_from.as_ref().map(|e| e.line), Some(4));

        let mut b = doc("class: a\r\nmoved-from: ../z/x.yml\r\nlabel: c");
        b.move_to("b/x.yml".into(), "../a/x.yml").unwrap();
        assert_eq!(text(&b), "class: a\r\nmoved-from: ../a/x.yml\r\nlabel: c");
        let mut c = doc("class: a\nlabel: c");
        c.move_to("b/x.yml".into(), "../a/x.yml").unwrap();
        assert_eq!(text(&c), "class: a\nlabel: c\nmoved-from: ../a/x.yml");
        // #3094: a quoted value is replaced whole, and a comment where a value would be is kept.
        let mut d = doc("class: a\nmoved-from: \"../z/x #2.yml\" # twice\n");
        d.move_to("b/x.yml".into(), "../a/x.yml").unwrap();
        assert_eq!(text(&d), "class: a\nmoved-from: \"../a/x.yml\" # twice\n");
        let mut e = doc("class: a\nmoved-from: # never\nlabel:\n");
        e.move_to("b/x.yml".into(), "../a/x.yml").unwrap();
        assert_eq!(
            text(&e),
            "class: a\nmoved-from: ../a/x.yml # never\nlabel:\n"
        );
    }
}
