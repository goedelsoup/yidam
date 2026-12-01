//! Every link into this repository's `main` branch names a path that exists (#1858).
//!
//! A link written as `blob/main/<path>` or `tree/main/<path>` on this repository's GitHub
//! host points at whatever the path is on `main` *now*, so it goes stale the day the file
//! moves, and nothing reads it: it is not a relative link, so the line-citation and
//! installed-layout gates skip it, and no gate, script or workflow in this repository
//! checks an absolute link. #1488 moved `git_hygiene.rs` under `tests/suite/` and left one
//! such link in a module doc naming the old place, where no file is; nothing failed until
//! #1858 read it.
//!
//! What is checked is the path, against this tree: it must be a tracked file, or a directory
//! that holds one. No network is reached, so a path that exists here but is not yet on `main`
//! passes, which is right for a change that adds both.
//!
//! **Held:** the path exists. **Not held:** that the page behind it says what the sentence
//! around it claims, links pinned to a commit, `raw.githubusercontent.com` links, and
//! relative links. A `blob` link to a directory and a `tree` link to a file both pass,
//! because GitHub redirects each to the right page.
//!
//! The test strings below are built from [`HOST`] so that this file does not contain a
//! literal link, and so neither fails its own scan nor pads the count.

use std::collections::BTreeSet;

use crate::common::{repo_root, tracked_under};

/// The repository's address on its host, which every link here starts with.
const HOST: &str = "github.com/goedelsoup/yidam";

/// What a link's path may be made of. It is the class the issue scanned with, and it is what
/// ends the path at a `#` fragment, a `?` query, a `)`, a quote or a space.
fn is_path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '@' | '+' | '-')
}

/// The repository paths a line links on `main`, in order.
///
/// A trailing `.` is dropped, because a URL at the end of a sentence is followed by one. So
/// is a trailing `/`, which names the same directory. A link with no path after `main/` is
/// the repository root and names nothing to check.
fn main_link_paths(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find(HOST) {
        rest = &rest[at + HOST.len()..];
        let Some(after) = rest
            .strip_prefix("/blob/main/")
            .or_else(|| rest.strip_prefix("/tree/main/"))
        else {
            continue;
        };
        let end = after.find(|c| !is_path_char(c)).unwrap_or(after.len());
        let path = after[..end].trim_end_matches(['.', '/']);
        if !path.is_empty() {
            out.push(path.to_string());
        }
        rest = &after[end..];
    }
    out
}

/// Every tracked file and every directory that holds one.
fn existing_paths(files: &[String]) -> BTreeSet<&str> {
    let mut set = BTreeSet::new();
    for f in files {
        set.insert(f.as_str());
        for (i, _) in f.match_indices('/') {
            set.insert(&f[..i]);
        }
    }
    set
}

/// `(file, line, path)` for each such link in the tracked text files, and the number of
/// tracked files that were not read as text.
fn scan(files: &[String]) -> (Vec<(String, usize, String)>, usize) {
    let root = repo_root();
    let mut links = Vec::new();
    let mut skipped = 0;
    for file in files {
        let Some(text) = std::fs::read(root.join(file))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
        else {
            skipped += 1;
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            for path in main_link_paths(line) {
                links.push((file.clone(), n + 1, path));
            }
        }
    }
    (links, skipped)
}

/// A scan that finds no link passes the test below for nothing. The count is not pinned,
/// because every new link would fail it.
#[test]
fn the_scan_sees_links() {
    let (links, skipped) = scan(&tracked_under(&repo_root(), "."));
    eprintln!("main links: {} read, {skipped} files not text", links.len());
    assert!(
        !links.is_empty(),
        "no link to this repository's main branch was found; the scan is reading nothing"
    );
}

#[test]
fn every_main_link_names_a_path_that_exists() {
    let files = tracked_under(&repo_root(), ".");
    let exists = existing_paths(&files);
    let (links, _) = scan(&files);
    let dead: Vec<String> = links
        .iter()
        .filter(|(_, _, path)| !exists.contains(path.as_str()))
        .map(|(file, n, path)| format!("{file}:{n}: {path}"))
        .collect();
    assert!(
        dead.is_empty(),
        "these links name a path that is not in the tree, so the page is a 404 on main:\n{}",
        dead.join("\n")
    );
}

#[test]
fn a_path_ends_where_the_url_does() {
    let at = |tail: &str| main_link_paths(&format!("see https://{HOST}/{tail}"));
    assert_eq!(at("blob/main/a/b.rs"), ["a/b.rs"]);
    assert_eq!(at("tree/main/a/b"), ["a/b"]);
    assert_eq!(at("blob/main/a/b.rs#L12-L14"), ["a/b.rs"]);
    assert_eq!(at("blob/main/a/b.rs?plain=1"), ["a/b.rs"]);
    assert_eq!(at("blob/main/a/b.md."), ["a/b.md"]);
    assert_eq!(at("tree/main/a/b/"), ["a/b"]);
    assert_eq!(at("blob/main/a/b.rs, and more"), ["a/b.rs"]);
    assert_eq!(at("blob/main/"), Vec::<String>::new());
    assert_eq!(at("tree/main"), Vec::<String>::new());
}

#[test]
fn a_markdown_link_loses_its_closing_paren() {
    let line = format!("[a](https://{HOST}/blob/main/a/b.rs) and [c](https://{HOST}/tree/main/c)");
    assert_eq!(main_link_paths(&line), ["a/b.rs", "c"]);
    let reference = format!("[x]: https://{HOST}/blob/main/x.md");
    assert_eq!(main_link_paths(&reference), ["x.md"]);
    let quoted = format!("\"homepage\": \"https://{HOST}/tree/main/e\",");
    assert_eq!(main_link_paths(&quoted), ["e"]);
}

#[test]
fn only_main_links_into_this_repository_are_read() {
    let own = |tail: &str| main_link_paths(&format!("https://{HOST}/{tail}"));
    assert!(own("blob/0123abc/a/b.rs").is_empty());
    assert!(own("blob/mainline/a.rs").is_empty());
    assert!(own("issues/1858").is_empty());
    assert!(main_link_paths(&format!("https://raw.{HOST}/main/a.rs")).is_empty());
}

#[test]
fn a_directory_exists_when_it_holds_a_tracked_file() {
    let files = vec!["a/b/c.rs".to_string(), "d.md".to_string()];
    let set = existing_paths(&files);
    for yes in ["a", "a/b", "a/b/c.rs", "d.md"] {
        assert!(set.contains(yes), "{yes}");
    }
    for no in ["a/b/c", "a/c.rs", "d"] {
        assert!(!set.contains(no), "{no}");
    }
}

#[test]
fn this_file_holds_no_link_of_its_own() {
    let me = include_str!("main_links.rs");
    assert!(me.lines().all(|l| main_link_paths(l).is_empty()));
}
