//! The hooks around one tool call: `vendor-guard`, `commit-subject` and `lint-edit` (#2555).
//!
//! Each is optional, and `yidam migrate scaffold --entry …` writes the file that runs it.
//!
//! # These answer, where the session's hooks stay silent
//!
//! A guard that cannot run must not look like one that found nothing. So a guard with input it
//! cannot read says it did not check, through the harness, and lets the call through. A missing
//! or older binary is the shell line's to report, in the same words. None of them fails closed:
//! a clone with no `yidam` yet must still be editable.
//!
//! # What the vendor guard sees
//!
//! The file tools: Claude Code's `file_path` and `notebook_path`, the headers of a Codex
//! `apply_patch`, and Antigravity's `Path`. A shell command can write anywhere, and is not read.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use serde_json::{json, Value};

use super::{corpus_holding, shell, Harness};

/// The most findings [`lint_edit`] names before counting the rest.
const LINT_LINES: usize = 10;

impl Harness {
    /// Stop the call, telling the agent why.
    fn deny(self, reason: &str) -> String {
        match self {
            Self::ClaudeCode => json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }}),
            Self::Antigravity => json!({"decision": "deny", "reason": reason}),
        }
        .to_string()
    }

    /// Let the call through, and say something about it.
    pub(crate) fn allow_noting(self, note: &str) -> String {
        match self {
            // No decision: the harness's own permission check still applies.
            Self::ClaudeCode => json!({"systemMessage": note}),
            Self::Antigravity => json!({"decision": "allow", "reason": note}),
        }
        .to_string()
    }

    /// Tell the agent something after its call. Antigravity takes only a new result, so there
    /// `text` follows the one it had.
    fn after_call(self, input: &Value, text: &str) -> String {
        match self {
            Self::ClaudeCode => json!({"hookSpecificOutput": {
                "hookEventName": "PostToolUse",
                "additionalContext": text,
            }}),
            Self::Antigravity => {
                let result = input.get("result").and_then(Value::as_str).unwrap_or("");
                json!({"overwriteResult": format!("{result}\n\n{text}")})
            }
        }
        .to_string()
    }

    /// The call's arguments.
    fn arguments(self, input: &Value) -> Option<&Value> {
        match self {
            Self::ClaudeCode => input.get("tool_input"),
            Self::Antigravity => input.pointer("/toolCall/args"),
        }
    }

    /// The directories a relative path in the call may start from.
    fn bases(self, input: &Value) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self
            .places(input, &crate::env::Env::process())
            .into_iter()
            .flatten()
            .collect();
        // Claude Code and Codex say where the call runs, and it is that alone.
        if let (Self::ClaudeCode, Some(cwd)) = (self, input.get("cwd").and_then(Value::as_str)) {
            out = vec![PathBuf::from(cwd)];
        }
        if out.is_empty() {
            out.extend(std::env::current_dir());
        }
        out
    }

    /// The shell line the call runs, if it runs one.
    fn command_line(self, input: &Value) -> Option<&str> {
        let key = match self {
            Self::ClaudeCode => "command",
            Self::Antigravity => "CommandLine",
        };
        self.arguments(input)?.get(key)?.as_str()
    }

    /// The paths the call writes, as it names them. `None` where it names none this can read.
    fn written(self, input: &Value) -> Option<Vec<&str>> {
        let args = self.arguments(input)?;
        let keys: &[&str] = match self {
            Self::ClaudeCode => &["file_path", "notebook_path"],
            Self::Antigravity => &["Path"],
        };
        let mut paths: Vec<&str> = keys
            .iter()
            .filter_map(|k| args.get(k)?.as_str())
            .filter(|p| !p.is_empty())
            .collect();
        if input.get("tool_name").and_then(Value::as_str) == Some("apply_patch") {
            paths.extend(patched(self.command_line(input)?));
        }
        (!paths.is_empty()).then_some(paths)
    }
}

/// The files a Codex patch names. An added line starts with `+`, so a header cannot be content.
fn patched(patch: &str) -> impl Iterator<Item = &str> {
    const HEADERS: [&str; 4] = [
        "*** Add File:",
        "*** Update File:",
        "*** Delete File:",
        "*** Move to:",
    ];
    patch.lines().filter_map(|line| {
        let line = line.trim();
        HEADERS
            .iter()
            .find_map(|h| line.strip_prefix(h))
            .map(str::trim)
    })
}

/// `path` with every symlink in it followed, in the order the system would, whether or not its
/// last parts exist. `..` leaves the directory a link led to, not the one the link is in.
fn physical(path: &Path) -> PathBuf {
    /// The links followed before giving up, as Linux counts them.
    const HOPS: usize = 40;
    let own = |c: Component| c.as_os_str().to_os_string();
    let mut rest: VecDeque<OsString> = path.components().map(own).collect();
    let mut out = PathBuf::new();
    let mut hops = 0;
    while let Some(part) = rest.pop_front() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                out.pop();
            }
            Some(Component::CurDir) | None => {}
            // A root or a drive replaces what came before it, as `push` does.
            _ => {
                let to = out.join(&part);
                match std::fs::read_link(&to) {
                    Ok(target) if hops < HOPS => {
                        hops += 1;
                        for c in target.components().rev() {
                            rest.push_front(own(c));
                        }
                    }
                    _ => out = to,
                }
            }
        }
    }
    out
}

/// Whether two paths are one directory, however each is spelled.
fn same_dir(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let id = |p: &Path| std::fs::metadata(p).map(|m| (m.dev(), m.ino())).ok();
        id(a).is_some_and(|a| id(b) == Some(a))
    }
    #[cfg(not(unix))]
    {
        a.canonicalize()
            .is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
    }
}

/// Whether `path` spells `.yidam/.vendor`, in any case: a file system may ignore case, and no
/// other directory has a reason to be called this.
fn spells_vendor(path: &Path) -> bool {
    let parts: Vec<_> = path.components().map(Component::as_os_str).collect();
    parts
        .windows(2)
        .any(|w| w[0].eq_ignore_ascii_case(".yidam") && w[1].eq_ignore_ascii_case(".vendor"))
}

/// Whether writing `path`, from `base`, lands in a corpus's `.yidam/.vendor/`.
///
/// Asked of the path as written with `..` taken out, which is how an editor may resolve it, and
/// of the one the system would reach. Then by identity, so a vendor directory that is itself a
/// link, or is reached by a spelling only the file system knows, is still the same directory.
fn in_vendor(base: &Path, path: &str) -> bool {
    let whole = std::path::absolute(base.join(path)).unwrap_or_else(|_| base.join(path));
    let forms = [crate::corpus::normalize(&whole), physical(&whole)];
    if forms.iter().any(|f| spells_vendor(f)) {
        return true;
    }
    let vendors: Vec<PathBuf> = forms
        .iter()
        .map(PathBuf::as_path)
        .chain([base])
        .flat_map(Path::ancestors)
        .map(|d| d.join(".yidam/.vendor"))
        .filter(|v| v.is_dir())
        .collect();
    forms
        .iter()
        .flat_map(|f| f.ancestors())
        .any(|a| vendors.iter().any(|v| same_dir(a, v)))
}

/// Before a file is written: refuse one under `.yidam/.vendor/`.
pub(super) fn vendor_guard(harness: Harness, input: &Value) -> Option<String> {
    let Some(paths) = harness.written(input) else {
        return Some(harness.allow_noting(
            "yidam: the vendor guard found no file path in this call, so it was not checked \
             against `.yidam/.vendor/`.",
        ));
    };
    let bases = harness.bases(input);
    let hit = paths
        .into_iter()
        .find(|p| bases.iter().any(|b| in_vendor(b, p)))?;
    Some(harness.deny(&format!(
        "yidam: `{hit}` is in `.yidam/.vendor/`, which is read-only. The next `mise run \
         yidam-vendor-update` discards an edit there. If the vendored text is wrong, say so to \
         the person: `.yidam/.vendor/prelude/guidelines/upstream.md` gives how to report it."
    )))
}

/// Before a shell command runs: refuse a `git commit` whose subject the vocabulary does not hold.
///
/// Judged as `yidam vocabulary --check` judges it, in the corpus the commit lands in. A message
/// the command line does not hold is left to `yidam lint --commits`.
pub(super) fn commit_subject(harness: Harness, input: &Value) -> Option<String> {
    let Some(line) = harness.command_line(input) else {
        return Some(harness.allow_noting(
            "yidam: the commit check found no command in this call, so no subject was checked.",
        ));
    };
    let base = harness.bases(input).into_iter().next()?;
    for commit in shell::commits(line, &base) {
        let (Some(dir), Some(message)) = (&commit.dir, &commit.message) else {
            continue;
        };
        let Some(root) = corpus_holding(dir) else {
            continue;
        };
        // What is staged when the commit is made decides this exemption, and it is not yet.
        if commit.stages && crate::kuten::Registers::of_repo(&root).declares_object() {
            continue;
        }
        let checked = crate::cmd::vocabulary::check_subject_at(&root, message);
        if checked.violations.is_empty() {
            continue;
        }
        let why: Vec<&str> = checked
            .violations
            .iter()
            .map(|v| v.message.as_str())
            .collect();
        return Some(harness.deny(&format!(
            "yidam: this commit's subject is outside the commit vocabulary, so it was not made.\n\
             subject: {}\n{}\n`yidam vocabulary` lists the verbs, and `yidam vocabulary --check \
             \"<subject>\"` tests one.",
            message.lines().next().unwrap_or_default(),
            why.join("\n")
        )));
    }
    None
}

/// After a file is edited: the lint errors and warnings about it that the baseline does not hold.
pub(super) fn lint_edit(harness: Harness, input: &Value) -> Option<String> {
    let bases = harness.bases(input);
    let mut lines = vec![];
    for path in harness.written(input)? {
        let Some(file) = bases
            .iter()
            .map(|b| physical(&b.join(path)))
            .find(|p| p.is_file())
        else {
            continue;
        };
        let Some(root) = file.parent().and_then(corpus_holding) else {
            continue;
        };
        let Ok(rel) = file.strip_prefix(&root).map(crate::paths::slash) else {
            continue;
        };
        if !rel.starts_with(".yidam/") || rel.starts_with(".yidam/.vendor/") {
            continue;
        }
        match crate::cmd::lint::findings_about(&root, &rel) {
            Ok(found) => lines.extend(found),
            Err(e) => lines.push(format!("{rel}: lint could not run: {e:#}")),
        }
    }
    if lines.is_empty() {
        return None;
    }
    let more = lines.len().saturating_sub(LINT_LINES);
    lines.truncate(LINT_LINES);
    if more > 0 {
        lines.push(format!("…and {more} more"));
    }
    Some(harness.after_call(
        input,
        &format!(
            "yidam lint, about the file just edited:\n  {}\n`yidam lint --explain` says why each \
             check exists.",
            lines.join("\n  ")
        ),
    ))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn corpus() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("repo/.yidam/.vendor/prelude")).unwrap();
        std::fs::create_dir_all(root.join("repo/.yidam/corpus")).unwrap();
        std::fs::create_dir_all(root.join("elsewhere/deep")).unwrap();
        std::fs::write(root.join("repo/.yidam/.vendor/prelude/GRAPH.md"), "g").unwrap();
        dir
    }

    /// Every spelling of a path into the vendored tree, and the near misses beside it.
    #[test]
    fn no_spelling_of_a_vendored_path_gets_past() {
        let tmp = corpus();
        let repo = tmp.path().join("repo");
        let away = tmp.path().join("elsewhere");
        symlink(repo.join(".yidam/.vendor"), repo.join("dir-link")).unwrap();
        symlink("dir-link", repo.join("chain")).unwrap();
        symlink(".yidam/.vendor/prelude/GRAPH.md", repo.join("file-link.md")).unwrap();
        symlink(".yidam/.vendor/new.md", repo.join("dangling.md")).unwrap();
        // `..` after this leaves `elsewhere/deep`, not `repo`.
        symlink(away.join("deep"), repo.join("out")).unwrap();
        symlink(&repo, away.join("home")).unwrap();
        let absolute = repo.join(".yidam/.vendor/x").display().to_string();
        for path in [
            ".yidam/.vendor/prelude/GRAPH.md",
            ".yidam/.vendor/not/yet/there.md",
            ".yidam/.vendor",
            "./.yidam//.vendor/x",
            ".yidam/corpus/../.vendor/x",
            "no-such-dir/../.yidam/.vendor/x",
            "../repo/.yidam/.vendor/x",
            &absolute,
            "dir-link/x",
            "chain/prelude/x",
            "file-link.md",
            "dangling.md",
            "out/../home/.yidam/.vendor/x",
            "out/../home/dir-link/x",
            ".yidam/.VENDOR/x",
        ] {
            assert!(in_vendor(&repo, path), "{path} got past");
        }
        for path in [
            ".yidam/corpus/a.yml",
            ".yidam/.vendored/x",
            ".yidam/.vendor-notes.md",
            "docs/.vendor/x",
            ".yidam/.vendor/../corpus/a.yml",
            "out/x",
        ] {
            assert!(!in_vendor(&repo, path), "{path} was refused");
        }
        // From somewhere else, relative to there.
        assert!(in_vendor(&away, "home/.yidam/.vendor/x"));
        assert!(in_vendor(&away, "../repo/dir-link/x"));
        assert!(!in_vendor(&away, "x"));
    }

    /// A vendor directory that is a link is guarded where it really is.
    #[test]
    fn a_linked_vendor_directory_is_guarded_at_both_ends() {
        let tmp = corpus();
        let repo = tmp.path().join("other");
        std::fs::create_dir_all(repo.join(".yidam")).unwrap();
        let shared = tmp.path().join("elsewhere");
        symlink(&shared, repo.join(".yidam/.vendor")).unwrap();
        assert!(in_vendor(&repo, "../elsewhere/deep/x"));
        assert!(in_vendor(&repo, ".yidam/.vendor/x"));
        assert!(!in_vendor(&repo, "../repo/x"));
    }

    /// A clone that has not vendored yet has no directory to compare with, only the name.
    #[test]
    fn a_vendor_directory_that_is_not_there_yet_is_guarded_too() {
        let tmp = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(".yidam", tmp.path().join("y")).unwrap();
        assert!(in_vendor(tmp.path(), ".yidam/.vendor/x"));
        assert!(in_vendor(tmp.path(), "y/.vendor/x"));
    }

    #[test]
    fn a_link_that_goes_round_ends() {
        let tmp = tempfile::tempdir().unwrap();
        symlink("b", tmp.path().join("a")).unwrap();
        symlink("a", tmp.path().join("b")).unwrap();
        assert!(!in_vendor(tmp.path(), "a/x"));
    }

    #[test]
    fn a_patch_names_every_file_it_touches() {
        let patch = "*** Begin Patch\n*** Add File: a\n+*** Add File: no\n*** Update File: b\n\
                     *** Move to: c\n@@\n-x\n+y\n*** Delete File: d\n*** End Patch";
        assert_eq!(patched(patch).collect::<Vec<_>>(), ["a", "b", "c", "d"]);
    }
}

/// The guard without a link, on every system. The tests above need symlinks, so without this
/// one nothing asks [`in_vendor`] a question on Windows (#1673).
#[cfg(test)]
mod spelling_tests {
    use super::*;

    #[test]
    fn a_vendored_path_is_refused_in_each_systems_spelling() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join(".yidam/.vendor/prelude")).unwrap();
        std::fs::create_dir_all(repo.join(".yidam/corpus")).unwrap();
        let absolute = repo.join(".yidam").join(".vendor").join("x");
        let absolute = absolute.to_str().unwrap();
        let mut inside = vec![
            ".yidam/.vendor/x".to_string(),
            ".yidam/corpus/../.vendor/not/yet.md".to_string(),
            ".yidam/.VENDOR/x".to_string(),
            absolute.to_string(),
        ];
        let mut outside = vec![
            ".yidam/corpus/a.yml".to_string(),
            ".yidam/.vendored/x".to_string(),
            ".yidam/.vendor/../corpus/a.yml".to_string(),
        ];
        if cfg!(windows) {
            inside.extend([
                r".yidam\.vendor\x".to_string(),
                r".yidam\corpus\..\.vendor\x".to_string(),
                r".YIDAM\.Vendor\x".to_string(),
                crate::paths::slash_str(absolute),
                absolute.to_ascii_lowercase(),
                format!(r"\\?\{absolute}"),
            ]);
            outside.extend([
                r".yidam\corpus\a.yml".to_string(),
                r".yidam\.vendor\..\corpus\a.yml".to_string(),
            ]);
        }
        for path in inside {
            assert!(in_vendor(&repo, &path), "{path} got past");
        }
        for path in outside {
            assert!(!in_vendor(&repo, &path), "{path} was refused");
        }
    }
}
