//! `file-not-read`: a file in the corpus or beside the decision records that no walk returns
//! (#3332).
//!
//! yidam reads a file there where its name and depth match one of three walks, and it said nothing
//! of the others. A node named `two.yaml` was in the repository and in no report, and `lint`
//! passed.
//!
//! **The walks decide, and not this module.** A tracked file is reported where no walk returned it
//! and it is none of the files that [`belong`](belongs) there. What the message says it missed is
//! asked of [`crate::walk::reads`], the rule the walks themselves apply. So a later walk that
//! takes another name takes it here too.
//!
//! Tracked, because that is what a clone has: a staged file counts. One that is on disk and was
//! never added is not reported, whether or not git ignores it. Nor is a file git tracks that is
//! not on disk, which a deletion not yet staged and a sparse checkout both leave.
//!
//! Git lists a repository inside this one, a submodule or any other, as one entry with no files.
//! What it holds is for its own `lint`.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use super::input::{Input, Tracked};
use super::model::{Check, CheckSpec, Severity, Violation};
use crate::newer::PinAt;
use crate::walk::{is_git_dir, reads};

pub const FILE_NOT_READ: CheckSpec = CheckSpec {
    id: "file-not-read",
    title: "File in the corpus or the decision records that yidam does not read",
    severity: Severity::Error,
    rationale: "yidam reads three kinds of file here, and knows each by its name and its place: a \
         node, `.yml` in the directory of its class; a class file, `.ont.yml` directly in \
         `.yidam/corpus/`; and a decision record, `.yml` directly in `.yidam/decisions/`. Any \
         other file is skipped. A node named `two.yaml` is then in the repository and not in the \
         corpus: no check looks at it, no query finds it, and every report passes. An error, \
         because what the author wrote is silently not there. The files that belong here and are \
         none of the three are allowed: `README.md`, `ACTIONS.md` in the directory of a class, \
         `universal.yml` and `corpus.toml` directly in `.yidam/corpus/`, and git's own \
         `.gitkeep`, `.gitignore` and `.gitattributes`. Nothing else is, an image beside a node \
         included: register a source in `.yidam/catalog/`, and keep other material outside \
         `.yidam/`. Only tracked files are read for this, so a draft is reported once it is \
         staged.",
};

const CORPUS: &str = ".yidam/corpus/";
const DECISIONS: &str = ".yidam/decisions/";

/// The entry for the roster.
pub(crate) fn file_not_read(i: &Input) -> Check {
    let nodes = i.nodes().iter().map(|n| n.rel.as_str());
    let classes = i.classes().iter().map(|c| c.rel.as_str());
    let records = i.decisions().iter().map(|d| d.rel.as_str());
    check(
        i.root(),
        i.tracked(),
        &nodes.chain(classes).chain(records).collect(),
    )
}

/// `read` is every path the three walks returned.
fn check(root: &Path, tracked: &Tracked, read: &HashSet<&str>) -> Check {
    if let Some(why) = &tracked.unread {
        // Every file may be one that is read, so this does not gate.
        let said = format!(
            "git could not be asked which files this repository tracks, so none was checked: {why}"
        );
        let at = CORPUS.trim_end_matches('/');
        return Check::new(
            &FILE_NOT_READ,
            vec![Violation::new(at, said).at(Severity::Warn)],
        );
    }
    // By node, since git lists a path in conflict once for each side, and a git directory is one
    // fault however many files are in it.
    let found: BTreeMap<&str, Missed> = tracked
        .files
        .iter()
        .map(String::as_str)
        .filter(|rel| rel.starts_with(CORPUS) || rel.starts_with(DECISIONS))
        .filter(|rel| !read.contains(rel) && !belongs(rel))
        .filter_map(|rel| missed(root, rel, read))
        .collect();
    let newer = match found.values().any(|m| matches!(m, Missed::Rule(_))) {
        true => crate::newer::release(&PinAt::Disk(root.to_path_buf())),
        false => None,
    };
    let violations = found
        .into_iter()
        .map(|(node, missed)| {
            let (said, newer) = match missed {
                Missed::Rule(said) => {
                    let said = format!("yidam does not read this file. {said}");
                    (said, newer.clone())
                }
                Missed::Disk(said) => (said, None),
            };
            Violation::new(node, crate::newer::explain_text(said, newer))
        })
        .collect();
    Check::new(&FILE_NOT_READ, violations)
}

/// Whether `rel` is a file that belongs in its directory and is no node, class or record.
///
/// - `README.md`, at any depth: bootstrap writes one for each class, and `decisions-log` and
///   `corpus-index` write their tables into it.
/// - `ACTIONS.md` in the directory of a class, which bootstrap writes beside it.
/// - `universal.yml` and a projection's `corpus.toml`, which yidam reads by path.
/// - What git reads for itself, in any directory. `.gitkeep` is the usual way to commit an empty
///   one, such as a class with no node yet.
fn belongs(rel: &str) -> bool {
    let (dir, name) = split(rel);
    match name {
        "README.md" | ".gitkeep" | ".gitignore" | ".gitattributes" => true,
        "ACTIONS.md" => is_class_dir(dir),
        _ => rel == crate::universal::REL || rel == crate::projection::CORPUS_TOML,
    }
}

/// The directory of `rel`, with the `/` after it, and its name.
fn split(rel: &str) -> (&str, &str) {
    rel.split_at(rel.rfind('/').map_or(0, |at| at + 1))
}

fn is_class_dir(dir: &str) -> bool {
    dir.strip_prefix(CORPUS)
        .is_some_and(|inner| inner.matches('/').count() == 1)
}

/// Why no walk returned a file.
enum Missed {
    /// Its name or its depth. A later yidam may read it there.
    Rule(String),
    /// What is on this disk.
    Disk(String),
}

/// Why no walk returned `rel`, and what to report it on: the file, or the git directory it is in.
/// `None` where there is no file here to read, or it was read under another spelling.
fn missed<'a>(root: &Path, rel: &'a str, read: &HashSet<&str>) -> Option<(&'a str, Missed)> {
    // A name that is not UTF-8 is spelled with this in its place, so the disk cannot be asked.
    if rel.contains(char::REPLACEMENT_CHARACTER) {
        return Some((rel, Missed::Rule(rule(rel))));
    }
    let at = root.join(rel);
    let held = at.symlink_metadata().ok()?;
    if held.is_dir() {
        return None;
    }
    // Past `.yidam` and the directory the walks start in.
    for (slash, _) in rel.match_indices('/').skip(2) {
        let dir = &rel[..slash];
        if is_git_dir(&root.join(dir)) {
            let said = "This is a git directory, and yidam reads nothing in one. Move it out of \
                        `.yidam/`";
            return Some((dir, Missed::Disk(said.to_string())));
        }
    }
    let link = || {
        let said = "yidam does not read this file. It is a symbolic link, and yidam follows none \
                    here. Put the file itself in its place";
        Some((rel, Missed::Disk(said.to_string())))
    };
    if held.is_symlink() {
        return link();
    }
    if reads(rel).is_none() {
        return Some((rel, Missed::Rule(rule(rel))));
    }
    // The name git has is one that is read, so the disk has another. macOS keeps an accent as it
    // was typed and git does not, and the file was read. A case that differs is another matter.
    let (real, root) = (at.canonicalize().ok()?, root.canonicalize().ok()?);
    let Ok(real) = real.strip_prefix(&root) else {
        return link();
    };
    let real = crate::paths::slash(real);
    (!read.contains(real.as_str())).then(|| {
        let said = format!(
            "yidam does not read this file here. Git has it as `{rel}`, and on this disk it is \
             `{real}`. Rename the file on disk to the name git has"
        );
        (rel, Missed::Disk(said))
    })
}

/// What the name and the place of `rel` miss, and what to do about it.
fn rule(rel: &str) -> String {
    const LINKS: &str = "and correct each link that names it";
    let (dir, name) = split(rel);
    let corpus = rel.starts_with(CORPUS);
    let lower = name.to_ascii_lowercase();
    if lower == "readme.md" {
        return format!("Only the spelling `README.md` is a readme here. Rename it, {LINKS}");
    }
    if corpus && lower == "actions.md" {
        return "`ACTIONS.md` is spelled so, and is in the directory of a class: \
                `.yidam/corpus/<class>/ACTIONS.md`"
            .to_string();
    }
    let yml = as_yml(name);
    for known in [crate::universal::REL, crate::projection::CORPUS_TOML] {
        let (at, known) = split(known);
        let same = known.eq_ignore_ascii_case(yml.as_deref().unwrap_or(name));
        if dir == at && same {
            return format!("It is read as `{known}` and under no other name. Rename it");
        }
    }
    match (corpus, yml) {
        (true, Some(new)) if new.ends_with(".ont.yml") => format!(
            "A class file is directly in `{CORPUS}`, and its name ends in `.ont.yml`. Make it \
             `{CORPUS}{new}`, {LINKS}"
        ),
        (true, Some(new)) if dir == CORPUS => format!(
            "A node is in the directory of its class. Move it to `{CORPUS}<class>/{new}`, {LINKS}. \
             A class file is here, and its name ends in `.ont.yml`"
        ),
        (true, Some(new)) => format!(
            "The name of a node ends in `.yml`, in lower case. Rename it to `{new}`, {LINKS}"
        ),
        (false, Some(new)) => format!(
            "A decision record is directly in `{DECISIONS}`, and its name ends in `.yml`. Make it \
             `{DECISIONS}{new}`, {LINKS}"
        ),
        (true, None) if lower.ends_with(".md") => format!(
            "A node is a YAML file, `{CORPUS}<class>/<name>.yml`, and is never Markdown. Write it \
             as one, {LINKS}. Keep prose that is not a node in `docs/`"
        ),
        (false, None) if lower.ends_with(".md") => format!(
            "A decision record is a YAML file, `{DECISIONS}<name>.yml`, and is never Markdown. \
             Write it as one, {LINKS}. Keep prose that is not a record in `docs/`"
        ),
        (true, None) => format!(
            "`{CORPUS}` holds nodes and class files, and this is neither. Register a \
             source in `.yidam/catalog/`, and keep other material outside `.yidam/`"
        ),
        (false, None) => format!(
            "`{DECISIONS}` holds decision records, and this is none. Keep it outside `.yidam/`"
        ),
    }
}

/// `name` with the ending a walk reads, where it is a YAML file's under any spelling:
/// `two.yml` for `two.YAML`, and `thing.ont.yml` for `thing.ONT.yaml`.
fn as_yml(name: &str) -> Option<String> {
    let stem = [".yml", ".yaml"].iter().find_map(|end| {
        let at = name.len().checked_sub(end.len())?;
        let (stem, last) = (name.get(..at)?, name.get(at..)?);
        (!stem.is_empty() && last.eq_ignore_ascii_case(end)).then_some(stem)
    })?;
    let class = stem.len().checked_sub(4).and_then(|at| {
        let (class, last) = (stem.get(..at)?, stem.get(at..)?);
        last.eq_ignore_ascii_case(".ont").then_some(class)
    });
    Some(match class {
        Some(class) => format!("{class}.ont.yml"),
        None => format!("{stem}.yml"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message that names a file to make has to name one a walk reads. So a walk that changes
    /// its rule fails here where the words do not change with it.
    #[test]
    fn what_a_message_says_to_write_is_what_a_walk_reads() {
        let mut named = 0;
        for rel in [
            "corpus/concept/a.yaml",
            "corpus/concept/a.YML",
            "corpus/concept/sub/a.Yaml",
            "corpus/a.yml",
            "corpus/a.yaml",
            "corpus/a.ont.yaml",
            "corpus/a.ONT.yml",
            "corpus/concept/a.ont.yml",
            "corpus/a.md",
            "corpus/concept/a.md",
            "decisions/a.yaml",
            "decisions/s/a.yml",
            "decisions/s/a.md",
        ] {
            let rel = format!(".yidam/{rel}");
            assert_eq!(reads(&rel), None, "{rel}");
            assert!(!belongs(&rel), "{rel}");
            let said = rule(&rel);
            let (dir, _) = split(&rel);
            let to = said.split('`').skip(1).step_by(2).find_map(|word| {
                let word = word.replace("<class>", "x").replace("<name>", "a");
                let whole = match word.contains('/') {
                    true => word,
                    false => format!("{dir}{word}"),
                };
                reads(&whole)
            });
            assert!(to.is_some(), "{rel}: {said}");
            named += 1;
        }
        assert_eq!(named, 13);
    }

    /// Nothing that belongs is a file a walk reads, so neither rule hides the other.
    #[test]
    fn a_file_that_belongs_is_none_a_walk_reads() {
        for name in ["README.md", ".gitkeep", ".gitignore", ".gitattributes"] {
            for dir in [CORPUS, DECISIONS, ".yidam/corpus/concept/sub/"] {
                let rel = format!("{dir}{name}");
                assert!(belongs(&rel) && reads(&rel).is_none(), "{rel}");
            }
        }
        for (rel, belongs_there) in [
            (".yidam/corpus/concept/ACTIONS.md", true),
            (".yidam/corpus/ACTIONS.md", false),
            (".yidam/corpus/concept/sub/ACTIONS.md", false),
            (".yidam/decisions/ACTIONS.md", false),
            (".yidam/corpus/universal.yml", true),
            (".yidam/corpus/corpus.toml", true),
            (".yidam/decisions/corpus.toml", false),
            (".yidam/corpus/concept/corpus.toml", false),
        ] {
            assert_eq!(belongs(rel), belongs_there, "{rel}");
            assert_eq!(reads(rel), None, "{rel}");
        }
    }

    #[test]
    fn an_ending_is_known_in_any_case() {
        for (name, want) in [
            ("two.yaml", Some("two.yml")),
            ("two.YML", Some("two.yml")),
            ("Two.Yaml", Some("Two.yml")),
            ("a.b.yaml", Some("a.b.yml")),
            ("thing.ONT.yaml", Some("thing.ont.yml")),
            ("é.yaml", Some("é.yml")),
            (".yml", None),
            (".yaml", None),
            ("yaml", None),
            ("two.yml.bak", None),
            ("é", None),
        ] {
            assert_eq!(as_yml(name).as_deref(), want, "{name}");
        }
    }
}
