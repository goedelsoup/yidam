//! `yidam migrate promote` — each entry of a list property becomes a node (RFC-0093 §2).
//!
//! Three corpora outgrew a `parameters` list and rebuilt it as a class by hand: create the
//! class, write a node per entry, link each back to its owner, delete the list from every
//! owner and from the declaration. This is that sequence as one planned change.
//!
//! **The entries are carried as bytes.** An entry's lines are dedented and set under the new
//! node's `properties:`, so `-0.00920`, a comment and a block scalar arrive as they were
//! written. The parse decides what is there and the line scan where; where the two disagree
//! the plan is blocked, and every file is read back before it is planned.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use yidam_core::yaml::{Mapping, Value};

use super::migrate::lost;
use super::migrate::render_edits;
use super::migrate::{
    check_class, instances_of, ont_path, property_level, property_owners, prose_mentions, rel,
    requote, MigrateReport, Requote, Violation,
};
use super::migrate_blocks::{column, key_of, key_token};
use super::migrate_op::{Counted, Kind, Migration, Site};
use super::migrate_restructure::{block_end, cut, drop_if_empty, reads_as, token, FileChange};
use super::rename::{join_lines, split_lines, Edit, Spot};
use super::rename_filters::Change;
use crate::corpus::{Class, ClassProperty};
use crate::slug::{slug, Cap};

/// `migrate promote`'s operands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promote {
    pub class: String,
    pub property: String,
    pub to: String,
    /// Further classes declaring the same list.
    pub also: Vec<String>,
    /// The entry key each node's filename is made from.
    pub name_from: String,
    /// The relationship from a node to its owner. `<to>-of` when not given.
    pub link: Option<String>,
    /// `(entry key, property)` for keys the new class spells differently.
    pub map: Vec<(String, String)>,
    /// The entry key naming a catalog entry, which becomes a `cites` link.
    pub cites: Option<String>,
}

impl Promote {
    /// Every class whose list is promoted, each once, in the order given.
    pub(crate) fn sources(&self) -> Vec<&str> {
        let mut seen = BTreeSet::new();
        std::iter::once(&self.class)
            .chain(&self.also)
            .map(String::as_str)
            .filter(|c| seen.insert(*c))
            .collect()
    }

    fn relationship(&self) -> String {
        self.link
            .clone()
            .unwrap_or_else(|| format!("{}-of", self.to))
    }

    pub(crate) fn summary(&self) -> String {
        let lists: Vec<String> = self
            .sources()
            .iter()
            .map(|c| format!("`{c}.{}`", self.property))
            .collect();
        format!("{} → `{}` nodes", lists.join(" and "), self.to)
    }

    fn property_for<'a>(&'a self, key: &'a str) -> &'a str {
        self.map
            .iter()
            .find(|(from, _)| from == key)
            .map_or(key, |(_, to)| to)
    }

    fn maps(&self, key: &str) -> bool {
        self.map.iter().any(|(from, _)| from == key)
    }
}

type Lines = Vec<(String, &'static str)>;

/// One key of an entry: its lines, dedented to column 0, and what they parse to.
struct Field {
    key: String,
    lines: Vec<String>,
    value: Value,
}

/// One entry of the list, as text and as YAML.
struct Entry {
    /// 1-based line of its `- `.
    line: usize,
    fields: Vec<Field>,
    /// The text of an entry that is a scalar and not a mapping.
    scalar: Option<String>,
    /// The comments on such an entry. A mapping's sit on its fields.
    comments: Vec<String>,
}

/// A node to be written, before the target class has had its say about the values.
struct Node {
    file: String,
    /// `file:line` of the entry, for every message about it.
    at: String,
    owner: String,
    label: String,
    properties: Vec<Field>,
    /// Comments with no property left below them to sit on.
    comments: Vec<String>,
    nulls: Vec<String>,
    cites: Vec<String>,
}

/// Nodes written, which is what a promotion counts: the class it may draft is not one.
pub(super) fn promoted(report: &MigrateReport) -> usize {
    report
        .created
        .iter()
        .filter(|f| !f.ends_with(".ont.yml"))
        .count()
}

pub(super) fn plan(root: &Path, corpus: &Path, op: &Promote, report: &mut MigrateReport) {
    if !yidam_core::uri::is_slug(&op.to) {
        report.blocked.push(format!(
            "`{}` is not a class name — lowercase letters, digits and single hyphens",
            op.to
        ));
    }
    // Where the class exists, `hold_to_class` holds each name to one it already declares.
    if !ont_path(corpus, &op.to).is_file() {
        if yidam_core::uri::is_slug(&op.to) {
            super::migrate::check_new_name("class", &op.to, report);
            super::migrate::check_no_alias(corpus, &op.to, None, report);
        }
        for (_, property) in &op.map {
            super::migrate::check_new_name("property", property, report);
        }
    }
    if op.sources().contains(&op.to.as_str()) {
        report.blocked.push(format!(
            "`{}` holds the list, so its entries cannot become instances of it",
            op.to
        ));
    }
    let mut classes = vec![];
    for name in op.sources() {
        if !check_class(corpus, name, report) {
            continue;
        }
        if let Some(class) = source_class(corpus, name, &op.property, report) {
            classes.push((name.to_string(), class));
        }
    }
    if !report.blocked.is_empty() {
        return;
    }

    let mut nodes: Vec<Node> = vec![];
    for (name, _) in &classes {
        for path in instances_of(corpus, name) {
            take_list(root, corpus, op, &path, &mut nodes, report);
        }
    }
    check_names(root, &nodes, report);
    for (name, _) in &classes {
        remove_declaration(root, corpus, name, &op.property, report);
    }
    if !report.blocked.is_empty() {
        return;
    }
    if nodes.is_empty() {
        report.blocked.push(format!(
            "no instance holds an entry in `{}`, so there is nothing to promote",
            op.property
        ));
        return;
    }

    let target = ont_path(corpus, &op.to);
    if target.is_file() {
        hold_to_class(corpus, op, &classes, &mut nodes, report);
    } else {
        let text = draft_class(op, &classes, &nodes);
        create(root, &target, text, report);
    }
    for node in &nodes {
        write_node(op, node, report);
    }

    let mut seen = BTreeSet::new();
    let mut needles = vec![format!("`{}`", op.property)];
    needles.extend(classes.iter().map(|(c, _)| format!("{c}.{}", op.property)));
    for found in needles.iter().flat_map(|n| prose_mentions(root, n)) {
        if seen.insert((found.file.clone(), found.line)) {
            report.unhandled.push(found);
        }
    }
}

/// The class, where it declares the property and nothing else in it depends on the property.
pub(super) fn source_class(
    corpus: &Path,
    name: &str,
    property: &str,
    report: &mut MigrateReport,
) -> Option<Class> {
    let contract = super::migrate::read_declaration(corpus, name, report)?;
    if !contract.properties.iter().any(|p| p.name == property) {
        report
            .blocked
            .push(format!("`{name}` declares no property `{property}`"));
        return None;
    }
    for m in &contract.metrics {
        if m.over == property || m.by == property {
            report.blocked.push(format!(
                "metric `{name}.{}` reads `{property}` — remove or redefine the metric first",
                m.name
            ));
        }
    }
    let class = read_class(corpus, name);
    if let Some(Value::Sequence(aliases)) = &class.alias_properties {
        if aliases.contains(&Value::String(property.to_string())) {
            report.blocked.push(format!(
                "`{name}` names `{property}` in `alias_properties:` — take it out first"
            ));
        }
    }
    Some(class)
}

pub(super) fn read_class(corpus: &Path, name: &str) -> Class {
    let path = ont_path(corpus, name);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    Class::parse(path.to_string_lossy().into_owned(), text)
}

/// Plan one owner: read its entries into `nodes`, and take the property out of it.
fn take_list(
    root: &Path,
    corpus: &Path,
    op: &Promote,
    path: &Path,
    nodes: &mut Vec<Node>,
    report: &mut MigrateReport,
) {
    let file = rel(root, path);
    let Ok(text) = std::fs::read_to_string(path) else {
        report.blocked.push(format!("{file}: could not be read"));
        return;
    };
    let Ok(Value::Mapping(doc)) = yidam_core::yaml::from_str::<Value>(&text) else {
        report.blocked.push(format!(
            "{file}: does not parse — fix it first; `yidam lint` reports it as malformed-yaml"
        ));
        return;
    };
    let Some(Value::Mapping(properties)) = doc.get("properties") else {
        return;
    };
    let Some(value) = properties.get(op.property.as_str()) else {
        return;
    };
    let mut lines = split_lines(&text);
    let Some(at) = property_level(&text)
        .iter()
        .enumerate()
        .position(|(i, top)| *top && key_of(lines[i].0.trim_start()) == Some(&op.property))
    else {
        report.blocked.push(format!(
            "{file}: holds `{}`, written in a form this cannot edit — one key to a line, please",
            op.property
        ));
        return;
    };
    let indent = column(&lines[at].0);
    let end = block_end(&lines, at, indent);
    match value {
        Value::Null => {}
        Value::Sequence(items) if items.is_empty() => {}
        Value::Sequence(items) => match entries(&lines, at, end, items) {
            Ok(entries) => {
                for entry in entries {
                    if let Some(node) = node(root, corpus, op, path, &file, entry, report) {
                        nodes.push(node);
                    }
                }
            }
            Err((line, why)) => {
                report.blocked.push(format!("{file}:{line}: {why}"));
                return;
            }
        },
        _ => {
            report.blocked.push(format!(
                "{file}:{}: `{}` is not a list, so it has no entries to promote",
                at + 1,
                op.property
            ));
            return;
        }
    }
    let was = lines[at].0.trim().to_string();
    cut(&mut lines, at, end);
    drop_if_empty(&mut lines, "properties");
    let now = join_lines(&lines);
    let mut rest = properties.clone();
    rest.remove(op.property.as_str());
    let emptied = rest.is_empty();
    let want = without(&doc, Value::Mapping(rest), emptied);
    replace(file, at + 1, was, text, now, want, report);
}

/// What `doc` should read as once its `properties:` is `rest`: the block gone where nothing is
/// left in it, or null where a comment kept its header.
fn without(doc: &Mapping, rest: Value, emptied: bool) -> Vec<Value> {
    let with = |v: Option<Value>| {
        let mut doc = doc.clone();
        match v {
            Some(v) => doc.insert("properties".into(), v),
            None => doc.remove("properties"),
        };
        Value::Mapping(doc)
    };
    if emptied {
        vec![with(None), with(Some(Value::Null))]
    } else {
        vec![with(Some(rest))]
    }
}

/// Plan an edited file, once it reads as one of `want`.
fn replace(
    file: String,
    line: usize,
    from: String,
    was: String,
    now: String,
    want: Vec<Value>,
    report: &mut MigrateReport,
) {
    if !want.iter().any(|w| reads_as(&now, w)) {
        report.blocked.push(format!(
            "{file}:{line}: taking this out would change something else in the file, so it is \
             left alone — rewrite it in block style and try again"
        ));
        return;
    }
    report.edits.push(Edit {
        place: Spot::default(),
        file: file.clone(),
        line,
        from,
        to: String::new(),
    });
    report.changes.push(FileChange {
        file,
        was: Some(was),
        now: Some(now),
    });
}

fn create(root: &Path, path: &Path, text: String, report: &mut MigrateReport) {
    let file = rel(root, path);
    report.created.push(file.clone());
    report.changes.push(FileChange {
        file,
        was: None,
        now: Some(text),
    });
}

/// The entries `at..end` holds, each paired with the parsed item it is.
fn entries(
    lines: &Lines,
    at: usize,
    end: usize,
    items: &[Value],
) -> Result<Vec<Entry>, (usize, String)> {
    let inline = "is written inline — write it as a block, one entry to a `- `";
    let meaningful = |l: &str| !l.trim().is_empty() && !l.trim_start().starts_with('#');
    let Some(first) = (at + 1..end).find(|&i| meaningful(&lines[i].0)) else {
        return Err((at + 1, format!("the list {inline}")));
    };
    let dash = column(&lines[first].0);
    let opens: Vec<usize> = (first..end)
        .filter(|&i| {
            let body = lines[i].0.trim_start();
            column(&lines[i].0) == dash && (body == "-" || body.starts_with("- "))
        })
        .collect();
    if opens.first() != Some(&first) || opens.len() != items.len() {
        return Err((at + 1, format!("the list {inline}")));
    }
    let mut out = vec![];
    for (n, (&start, item)) in opens.iter().zip(items).enumerate() {
        // A comment in the dash's own column, above an entry, is about that entry.
        let lead = |i: usize| {
            let mut from = i;
            while from > at + 1
                && lines[from - 1].0.trim_start().starts_with('#')
                && column(&lines[from - 1].0) <= dash
            {
                from -= 1;
            }
            from
        };
        let stop = opens.get(n + 1).map_or(end, |&next| lead(next));
        let above: Vec<String> = lines[lead(start)..start]
            .iter()
            .map(|(l, _)| l.trim_start().to_string())
            .collect();
        let line = start + 1;
        let Value::Mapping(map) = item else {
            let (written, comment) = uncommented(lines[start].0.trim_start()[1..].trim(), item);
            let scalar = match item {
                Value::String(s) if !s.contains('\n') => Some(s.clone()),
                Value::Number(_) => Some(written.to_string()),
                _ => None,
            };
            let Some(scalar) = scalar else {
                return Err((
                    line,
                    "the entry is neither a mapping nor one line of text".into(),
                ));
            };
            out.push(Entry {
                line,
                fields: vec![],
                scalar: Some(scalar),
                comments: above.into_iter().chain(comment).collect(),
            });
            continue;
        };
        // The dash is the only thing on the line that is not the entry's.
        let mut body: Vec<String> = lines[start..stop].iter().map(|(l, _)| l.clone()).collect();
        body[0].replace_range(dash..=dash, " ");
        let Some(col) = body.iter().find(|l| meaningful(l)).map(|l| column(l)) else {
            return Err((line, format!("the entry {inline}")));
        };
        let body: Vec<String> = body
            .iter()
            .map(|l| l[column(l).min(col)..].trim_end_matches(' ').to_string())
            .skip_while(|l| l.is_empty())
            .collect();
        let fields = fields(above, &body, map).ok_or((line, format!("the entry {inline}")))?;
        out.push(Entry {
            line,
            fields,
            scalar: None,
            comments: vec![],
        });
    }
    Ok(out)
}

/// A scalar as written, and the comment after it. A `#` inside quotes is not one, so the split
/// is taken only where what precedes it still reads as `value`.
fn uncommented<'a>(text: &'a str, value: &Value) -> (&'a str, Option<String>) {
    text.match_indices(" #")
        .map(|(i, _)| (text[..i].trim_end(), text[i + 1..].to_string()))
        .find(|(before, _)| reads_as(before, value))
        .map_or((text, None), |(before, comment)| (before, Some(comment)))
}

/// The comments on a field that will not itself be written, because the node says it another
/// way. The remark is the author's and goes on to whatever is written next.
fn comments_on(f: &Field) -> Vec<String> {
    let listed = matches!(f.value, Value::Sequence(_));
    f.lines
        .iter()
        .filter_map(|l| {
            let body = l.trim_start();
            if l.starts_with('#') || (listed && body.starts_with('#')) {
                return Some(body.to_string());
            }
            let rest = l[key_token(l)?.len()..].trim_start().strip_prefix(':')?;
            uncommented(&format!(" {}", rest.trim_start()), &f.value).1
        })
        .collect()
}

/// An entry's dedented lines, cut at each key, or `None` where they are not `map`'s keys in
/// `map`'s order.
fn fields(above: Vec<String>, body: &[String], map: &Mapping) -> Option<Vec<Field>> {
    let mut out: Vec<Field> = vec![];
    let mut pending = above;
    let mut want = map.iter();
    for line in body {
        let own = column(line) == 0 && !line.is_empty();
        if own && line.starts_with('#') {
            pending.push(line.clone());
            continue;
        }
        if own && !line.starts_with("- ") && line != "-" {
            let (key, value) = want.next()?;
            let Value::String(key) = key else {
                return None;
            };
            if key_of(line) != Some(key) {
                return None;
            }
            let mut lines = std::mem::take(&mut pending);
            lines.push(line.clone());
            out.push(Field {
                key: key.clone(),
                lines,
                value: value.clone(),
            });
            continue;
        }
        let last = out.last_mut()?;
        last.lines.append(&mut pending);
        last.lines.push(line.clone());
    }
    let last = out.last_mut()?;
    last.lines.append(&mut pending);
    while last.lines.last().is_some_and(|l| l.is_empty()) {
        last.lines.pop();
    }
    want.next().is_none().then_some(out)
}

/// The text a value names a thing by: a string, or a number as it was written.
fn name_text(field: &Field) -> Option<String> {
    match &field.value {
        Value::String(s) if !s.trim().is_empty() => {
            Some(s.split_whitespace().collect::<Vec<_>>().join(" "))
        }
        Value::Number(_) => written(field).map(|(_, w)| w),
        _ => None,
    }
}

/// The one line a field's scalar is on, and the scalar as written.
fn written(field: &Field) -> Option<(usize, String)> {
    let at = field.lines.iter().position(|l| !l.starts_with('#'))?;
    let key = key_of(&field.lines[at])?;
    crate::yaml_text::raw_scalar_on(&field.lines[at], key).map(|(_, _, w)| (at, w))
}

fn node(
    root: &Path,
    corpus: &Path,
    op: &Promote,
    owner: &Path,
    file: &str,
    entry: Entry,
    report: &mut MigrateReport,
) -> Option<Node> {
    let at = format!("{file}:{}", entry.line);
    let field = |key: &str| entry.fields.iter().find(|f| f.key == key);
    let Some(name) = entry
        .scalar
        .clone()
        .or_else(|| field(&op.name_from).and_then(name_text))
    else {
        report.blocked.push(format!(
            "{at}: the entry has no `{}` to be named by — give it one, or name another key with \
             `--name-from`",
            op.name_from
        ));
        return None;
    };
    let stem = slug(&spelled_out(&name), Cap::None, "");
    if stem.is_empty() {
        report.blocked.push(format!(
            "{at}: `{name}` leaves nothing to make a filename from — name another key with \
             `--name-from`"
        ));
        return None;
    }
    let label_key = if field("name").and_then(name_text).is_some() {
        "name"
    } else {
        op.name_from.as_str()
    };
    let label = field(label_key).and_then(name_text).unwrap_or(name);

    let mut cites = vec![];
    if let Some(value) = op.cites.as_deref().and_then(field).map(|f| &f.value) {
        let named = match value {
            Value::Sequence(all) => all.iter().collect(),
            Value::Null => vec![],
            one => vec![one],
        };
        for v in named {
            let id = v.as_str().map(|s| s.trim_end_matches(".md"));
            match id {
                Some(id) if root.join(format!(".yidam/catalog/{id}.md")).is_file() => {
                    cites.push(id.to_string());
                }
                _ => report.blocked.push(format!(
                    "{at}: `{}` names no entry in .yidam/catalog/",
                    op.cites.as_deref().unwrap_or_default()
                )),
            }
        }
    }

    let mut properties: Vec<Field> = vec![];
    let mut nulls = vec![];
    let mut comments = entry.comments;
    for mut f in entry.fields {
        let becomes_label = f.key == label_key && !op.maps(&f.key);
        if becomes_label || op.cites.as_ref() == Some(&f.key) && f.value != Value::Null {
            comments.extend(comments_on(&f));
            continue;
        }
        let to = op.property_for(&f.key).to_string();
        if f.value == Value::Null {
            nulls.push(to);
            comments.extend(comments_on(&f));
            continue;
        }
        if properties.iter().any(|p| p.key == to) {
            report
                .blocked
                .push(format!("{at}: two of the entry's keys become `{to}`"));
            continue;
        }
        if to != f.key {
            if let Some(line) = f.lines.iter_mut().find(|l| !l.starts_with('#')) {
                if let Some(end) = key_token(line).map(str::len) {
                    line.replace_range(..end, &to);
                }
            }
            f.key = to;
        }
        f.lines.splice(..0, comments.drain(..));
        properties.push(f);
    }
    let owner_stem = owner.file_stem()?.to_string_lossy().into_owned();
    let path = corpus.join(&op.to).join(format!("{owner_stem}-{stem}.yml"));
    Some(Node {
        file: rel(root, &path),
        at,
        owner: crate::paths::slash(owner.strip_prefix(corpus).unwrap_or(owner)),
        label,
        properties,
        comments,
        nulls,
        cites,
    })
}

/// `name` with each Greek letter as its name. A parameter's symbol is often one, a filename
/// takes ASCII, and `θ_H,ref` would otherwise become `h-ref`.
fn spelled_out(name: &str) -> String {
    const LETTERS: &str = "αβγδεζηθικλμνξοπρστυφχψω";
    const NAMES: [&str; 24] = [
        "alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa",
        "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon", "phi",
        "chi", "psi", "omega",
    ];
    let mut out = String::new();
    for c in name.chars() {
        let lower = c.to_lowercase().next().unwrap_or(c);
        match LETTERS.chars().position(|l| l == lower) {
            Some(i) => out.push_str(NAMES[i]),
            None => out.push(c),
        }
    }
    out
}

/// No two entries make one file, and none makes a file that is already there.
fn check_names(root: &Path, nodes: &[Node], report: &mut MigrateReport) {
    let mut by_file: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for n in nodes {
        by_file.entry(&n.file).or_default().push(&n.at);
    }
    for (file, at) in by_file {
        if at.len() > 1 {
            report.blocked.push(format!(
                "{} would each become {file} — name another key with `--name-from`, or tell the \
                 entries apart first",
                at.join(" and ")
            ));
        } else if root.join(file).exists() {
            report
                .blocked
                .push(format!("{}: {file} already exists", at.join("")));
        }
    }
}

/// Take the property's item out of a class file's `properties:`.
fn remove_declaration(
    root: &Path,
    corpus: &Path,
    class: &str,
    property: &str,
    report: &mut MigrateReport,
) {
    let path = ont_path(corpus, class);
    let file = rel(root, &path);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines = split_lines(&text);
    let start = property_owners(&text)
        .iter()
        .position(|o| o.as_deref() == Some(property));
    let doc = match yidam_core::yaml::from_str::<Value>(&text) {
        Ok(Value::Mapping(doc)) => doc,
        _ => Mapping::new(),
    };
    let (Some(at), Some(Value::Sequence(declared))) = (start, doc.get("properties")) else {
        report.blocked.push(format!(
            "{file}: declares `{property}` in a form this cannot edit — write `properties:` as a \
             block list"
        ));
        return;
    };
    let rest: Vec<Value> = declared
        .iter()
        .filter(|p| p.get("name").and_then(Value::as_str) != Some(property))
        .cloned()
        .collect();
    let emptied = rest.is_empty();
    let want = without(&doc, Value::Sequence(rest), emptied);
    let end = block_end(&lines, at, column(&lines[at].0));
    let was = lines[at].0.trim().to_string();
    cut(&mut lines, at, end);
    drop_if_empty(&mut lines, "properties");
    let now = join_lines(&lines);
    replace(file, at + 1, was, text, now, want, report);
}

/// Hold every node to a class that already exists.
fn hold_to_class(
    corpus: &Path,
    op: &Promote,
    classes: &[(String, Class)],
    nodes: &mut [Node],
    report: &mut MigrateReport,
) {
    if super::migrate::read_declaration(corpus, &op.to, report).is_none() {
        return;
    }
    let class = read_class(corpus, &op.to);
    let relationship = op.relationship();
    for (source, declared) in classes {
        let forward = class
            .edges
            .iter()
            .any(|e| e.relationship == relationship && e.target == *source);
        // The same edge, declared from the end that does not author it.
        let mirrored = declared.edges.iter().any(|e| {
            e.relationship == relationship
                && e.target == op.to
                && e.direction.as_deref() == Some("in")
        });
        if !forward && !mirrored {
            report.blocked.push(format!(
                "`{}` declares no edge `{relationship}` to `{source}` — declare it, or name the \
                 one it has with `--link`",
                op.to
            ));
        }
    }
    let mut undeclared: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for node in nodes.iter_mut() {
        for f in &mut node.properties {
            match class.properties.iter().find(|p| p.name == f.key) {
                None => undeclared
                    .entry(f.key.clone())
                    .or_default()
                    .push(node.at.clone()),
                Some(p) => {
                    if let Err(why) = admit(p, f) {
                        report
                            .blocked
                            .push(format!("{}: `{}` {why}", node.at, f.key));
                    }
                }
            }
        }
        let missing: Vec<String> = class
            .properties
            .iter()
            .filter(|p| p.required() && !node.properties.iter().any(|f| f.key == p.name))
            .map(|p| format!("`{}`", p.name))
            .collect();
        if !missing.is_empty() {
            report.violations.push(Violation {
                node: node.file.clone(),
                detail: format!(
                    "carries no {}, which `{}` requires",
                    missing.join(", "),
                    op.to
                ),
            });
        }
    }
    for (key, at) in undeclared {
        report.blocked.push(format!(
            "`{}` declares no property `{key}`, which {} of the entries carry (first at {}) — \
             declare it, or say what it becomes with `--map {key}=<property>`",
            op.to,
            at.len(),
            at[0]
        ));
    }
}

/// Whether the property admits the value, rewriting its quoting where only that is wrong.
fn admit(p: &ClassProperty, f: &mut Field) -> Result<(), String> {
    let Some(why) = crate::corpus::value::declared_violation(p, &f.value) else {
        return Ok(());
    };
    let Some((at, bare)) = written(f) else {
        return Err(why);
    };
    match requote(&p.r#type, &f.value, &bare) {
        Requote::Write(to) => {
            let parsed = yidam_core::yaml::from_str::<Value>(&to).map_err(|_| why.clone())?;
            if let Some(still) = crate::corpus::value::declared_violation(p, &parsed) {
                return Err(still);
            }
            if let Some((s, e, _)) =
                key_of(&f.lines[at]).and_then(|k| crate::yaml_text::raw_scalar_on(&f.lines[at], k))
            {
                f.lines[at].replace_range(s..e, &to);
            }
            f.value = parsed;
            Ok(())
        }
        Requote::Refused(more) => Err(format!("{why}: {more}")),
        Requote::Nothing => Err(why),
    }
}

/// The class file for a target that does not exist yet.
///
/// A list that declared its `fields:` has already said what each key is, and that carries.
/// Otherwise the type is the narrowest every value satisfies, and the description says that
/// nobody has written one.
fn draft_class(op: &Promote, classes: &[(String, Class)], nodes: &[Node]) -> String {
    let mut keys: Vec<&str> = vec![];
    for n in nodes {
        // A null citation is a link nobody could write, and not a property of the node.
        let nulls = n.nulls.iter().filter(|k| op.cites.as_ref() != Some(*k));
        for key in n.properties.iter().map(|f| &f.key).chain(nulls) {
            if !keys.contains(&key.as_str()) {
                keys.push(key);
            }
        }
    }
    let mut label = op.to.replace('-', " ");
    if let Some(first) = label.get(..1).map(str::to_uppercase) {
        label.replace_range(..1, &first);
    }
    let mut out = format!(
        "class: {}\nlabel: {}\ndescription: |\n  Drafted by `yidam migrate promote` from the \
         `{}` list of {}.\n  Nobody has written yet what one is, or what is not one.\n",
        token(&op.to),
        token(&label),
        op.property,
        listed(classes.iter().map(|(c, _)| c.as_str())),
    );
    if !keys.is_empty() {
        out.push_str("properties:\n");
    }
    for key in keys {
        let field = classes.iter().find_map(|(_, c)| {
            c.properties
                .iter()
                .find(|p| p.name == op.property)?
                .fields
                .iter()
                .find(|f| op.property_for(&f.name) == key)
        });
        let values: Vec<&Value> = nodes
            .iter()
            .flat_map(|n| &n.properties)
            .filter(|f| f.key == key)
            .map(|f| &f.value)
            .collect();
        let kind = match field {
            Some(f) if !f.r#type.is_empty() => Some(f.r#type.as_str()),
            _ => narrowest(&values),
        };
        let _ = writeln!(out, "  - name: {}", token(key));
        if let Some(kind) = kind {
            let _ = writeln!(out, "    type: {}", token(kind));
        }
        if let Some(f) = field {
            if !f.unit.is_empty() {
                let _ = writeln!(out, "    unit: {}", token(&f.unit));
            }
            if !f.values.is_empty() {
                let set: Vec<String> = f.values.iter().map(|v| token(v)).collect();
                let _ = writeln!(out, "    values: [{}]", set.join(", "));
            }
        }
        // Said only of what the entries show: a key some of them lack is not one a node owes.
        let optional = (values.len() < nodes.len()).then_some(false);
        if let Some(required) = field.and_then(|f| f.declared_required).or(optional) {
            let _ = writeln!(out, "    required: {required}");
        }
        let written = field.map(|f| f.description.split_whitespace().collect::<Vec<_>>());
        let description = match written {
            Some(words) if !words.is_empty() => words.join(" "),
            _ => "Carried from the list. Nobody has written what it means.".to_string(),
        };
        let _ = writeln!(out, "    description: |\n      {description}");
    }
    out.push_str("edges:\n");
    for (source, _) in classes {
        let _ = writeln!(
            out,
            "  - relationship: {}\n    target: {}\n    direction: out\n    description: {}",
            token(&op.relationship()),
            token(source),
            // Whole, because the list's own name may be one that needs quoting.
            token(&format!(
                "The {source} whose `{}` list held it.",
                op.property
            )),
        );
    }
    out
}

fn listed<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names
        .map(|n| format!("`{n}`"))
        .collect::<Vec<_>>()
        .join(" and ")
}

/// The narrowest declared type every value satisfies, or `None` for no type at all, which a
/// class may leave unsaid.
fn narrowest(values: &[&Value]) -> Option<&'static str> {
    if values.is_empty() {
        return None;
    }
    if values
        .iter()
        .any(|v| v.as_str().is_some_and(|s| s.trim_end().contains('\n')))
    {
        return values
            .iter()
            .all(|v| v.as_str().is_some())
            .then_some("text");
    }
    ["claim", "date", "number", "string"].into_iter().find(|t| {
        values
            .iter()
            .all(|v| super::lint::checks::property_type_violation(t, v).is_none())
    })
}

/// Write one node, and read it back before planning it.
fn write_node(op: &Promote, node: &Node, report: &mut MigrateReport) {
    let relationship = op.relationship();
    let mut text = format!(
        "class: {}\nlabel: {}\ndescription: |\n  Promoted from the `{}` list of `{}`. [open] \
         Nobody has described it yet.\n",
        token(&op.to),
        token(&node.label),
        op.property,
        node.owner.trim_end_matches(".yml"),
    );
    for key in &node.nulls {
        let _ = writeln!(text, "  [open] `{key}` was null there.");
    }
    if !node.properties.is_empty() {
        text.push_str("properties:\n");
    }
    for line in node.properties.iter().flat_map(|f| &f.lines) {
        if line.is_empty() {
            text.push('\n');
        } else {
            let _ = writeln!(text, "  {line}");
        }
    }
    let indent = if node.properties.is_empty() { "" } else { "  " };
    for comment in &node.comments {
        let _ = writeln!(text, "{indent}{comment}");
    }
    text.push_str("links:\n");
    let mut link = |target: &str, relationship: &str| {
        let _ = writeln!(
            text,
            "  - target: {}\n    relationship: {}",
            token(target),
            token(relationship)
        );
    };
    link(&format!("../{}", node.owner), &relationship);
    for id in &node.cites {
        link(&format!("../../catalog/{id}.md"), "cites");
    }
    link(&format!("../{}.ont.yml", op.to), "instance-of");

    let read = yidam_core::yaml::from_str::<Value>(&text).ok();
    let carried: Mapping = node
        .properties
        .iter()
        .map(|f| (Value::String(f.key.clone()), f.value.clone()))
        .collect();
    let holds = read.is_some_and(|doc| {
        let properties = match doc.get("properties") {
            Some(Value::Mapping(m)) => m.clone(),
            _ => Mapping::new(),
        };
        properties == carried && doc.get("label").and_then(Value::as_str) == Some(&node.label)
    });
    if !holds {
        report.blocked.push(format!(
            "{}: the entry does not stand on its own as a node — an anchor or an alias in it, \
             perhaps — so it is left alone",
            node.at
        ));
        return;
    }
    report.created.push(node.file.clone());
    report.changes.push(FileChange {
        file: node.file.clone(),
        was: None,
        now: Some(text),
    });
}

impl<'a> Migration<'a> for &'a Promote {
    fn kind(&self) -> Kind {
        Kind::Promote
    }
    fn summary(&self) -> String {
        Promote::summary(self)
    }
    fn changes_a_class(&self) -> bool {
        true
    }
    fn lifts(&self) -> &'static [&'static super::migrate_lifts::Lift] {
        &[]
    }
    fn restructures(&self) -> bool {
        true
    }
    fn plan(&self, at: Site<'_>, report: &mut MigrateReport) {
        plan(at.root, at.corpus, self, report)
    }
    fn goal_changes(&self, _: Site<'_>, _: &MigrateReport) -> Vec<Change<'a>> {
        let op: &'a Promote = self;
        let what = format!("became `{}` nodes", op.to);
        op.sources()
            .into_iter()
            .map(|class| lost(class, &op.property, what.clone()))
            .collect()
    }
    fn renames_class(&self) -> Option<(&'a str, &'a str)> {
        None
    }
    fn counted(&self, report: &MigrateReport) -> Counted {
        // Its unit is a node written; the edits are the lists those came out of.
        Counted {
            count: promoted(report),
            unit: "node",
            files: report.changes.len(),
        }
    }
    fn apply(&self, at: Site<'_>, report: &mut MigrateReport) -> anyhow::Result<()> {
        super::migrate_restructure::apply(at.root, self.kind(), report)
    }
    fn render(report: &MigrateReport) -> String {
        render_edits(report, "queries")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` is a `list:` block at column 0; its entries, as the plan reads them.
    fn read(text: &str) -> Result<Vec<Entry>, (usize, String)> {
        let lines = split_lines(text);
        let doc: Value = yidam_core::yaml::from_str(text).unwrap();
        let Some(Value::Sequence(items)) = doc.get("list") else {
            panic!("not a list: {text}");
        };
        entries(&lines, 0, block_end(&lines, 0, 0), items)
    }

    #[test]
    fn an_entry_keeps_its_bytes_and_its_comments() {
        let found = read(
            "list:\n  # about a\n  - name: a\n    text: |\n      one\n\n        two\n    # about n\n    \
             n: 1.0\n  # about b\n  -\n    name: b\n",
        )
        .unwrap_or_else(|(line, why)| panic!("{line}: {why}"));
        assert_eq!(found.len(), 2);
        let lines: Vec<&str> = found[0]
            .fields
            .iter()
            .flat_map(|f| f.lines.iter().map(String::as_str))
            .collect();
        assert_eq!(
            lines,
            [
                "# about a",
                "name: a",
                "text: |",
                "  one",
                "",
                "    two",
                "# about n",
                "n: 1.0"
            ]
        );
        assert_eq!(found[1].fields[0].lines, ["# about b", "name: b"]);
        assert_eq!((found[0].line, found[1].line), (3, 11));
    }

    #[test]
    fn a_line_of_text_is_an_entry_and_a_nested_list_is_not() {
        let found = read("list:\n- plain text\n- 1.50\n").unwrap_or_default();
        let names: Vec<_> = found.iter().filter_map(|e| e.scalar.as_deref()).collect();
        assert_eq!(names, ["plain text", "1.50"]);
        assert!(read("list:\n  - [a, b]\n").is_err());
        assert!(read("list:\n  - {a: 1}\n").is_err());
        assert!(read("list: [a, b]\n").is_err());
    }

    #[test]
    fn a_comment_on_a_field_that_is_not_written_is_still_read() {
        let mut found = read(
            "list:\n  # why a\n  - name: a # the first\n    cites:\n      # and this\n      - x\n    \
             note: \"b # c\"\n",
        )
        .unwrap_or_default();
        let fields = found.remove(0).fields;
        assert_eq!(comments_on(&fields[0]), ["# why a", "# the first"]);
        assert_eq!(comments_on(&fields[1]), ["# and this"]);
        assert!(comments_on(&fields[2]).is_empty(), "a quoted # is text");

        let found = read("list:\n  # why\n  - 1.50 # metres\n").unwrap_or_default();
        assert_eq!(found[0].scalar.as_deref(), Some("1.50"));
        assert_eq!(found[0].comments, ["# why", "# metres"]);
    }

    #[test]
    fn a_drafted_type_is_the_narrowest_every_value_satisfies() {
        let of = |yaml: &str| {
            let Ok(Value::Sequence(v)) = yidam_core::yaml::from_str::<Value>(yaml) else {
                panic!("{yaml}");
            };
            narrowest(&v.iter().collect::<Vec<_>>())
        };
        assert_eq!(of("[verified, open]"), Some("claim"));
        assert_eq!(of("[1, 2.5]"), Some("number"));
        assert_eq!(of("[a, \"2\"]"), Some("string"));
        assert_eq!(of("[1, a]"), None);
        assert_eq!(of("[]"), None);
    }

    #[test]
    fn a_greek_symbol_is_spelled_out_in_a_filename() {
        assert_eq!(slug(&spelled_out("θ_H,ref"), Cap::None, ""), "theta-h-ref");
        assert_eq!(slug(&spelled_out("ΔPSI"), Cap::None, ""), "deltapsi");
    }
}
