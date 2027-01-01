//! Reading commit subjects out of `git log`, and the parse every surface that counts a
//! commit shares.
//!
//! `lint --commits` judges these against the closed vocabulary, and `yidam vocabulary`,
//! `practice`, `score`, `cohort` and [`crate::kuten::measure`] count them. The check is the
//! command's; what a commit *is* — its verb, its parents, its paths, whether git wrote its
//! subject — is a question asked of history, so it lives here beside the other questions
//! asked of git rather than inside one command that the rest reach into (#1635).

use std::collections::BTreeMap;
use std::path::Path;

/// One commit's subject, reduced to what the vocabulary cares about.
pub struct Subject {
    pub hash: String,
    pub verb: String,
    pub text: String,
    /// How many parents the commit has. Two or more means git may have written the
    /// subject, which is what [`is_merge`] turns on.
    pub parents: usize,
    /// The paths the commit touched under the root, named from there, as `--name-only
    /// --relative` reports them.
    ///
    /// **Empty is a real state and not a parse failure.** `git log --name-only` prints no
    /// names for a merge commit, so every merge arrives here with nothing — which
    /// [`Touch::None`](crate::kuten::Touch::None) handles by keeping the commit under the
    /// corpus register. So does a commit that touched only what lies outside a root below the
    /// top of its repository.
    pub paths: Vec<String>,
    /// The message after the subject line, as git's `%b` gives it — empty when there is none.
    ///
    /// Articles III and IV bind the *message* of a resolution commit, not its subject: which
    /// `ma/*` tips were read, and what was resolved, changed and left open. A reader holding
    /// only the subject could check neither (#952).
    pub body: String,
}

impl Subject {
    /// The body's `## ` sections, heading text to section text, both trimmed.
    ///
    /// Text before the first heading belongs to no section and is dropped. A heading that
    /// repeats keeps its first section, so a later quotation of a heading cannot replace
    /// the section it quotes. Lines inside a code fence are never headings.
    // Nothing outside the tests calls this until the check lands. `expect`, not `allow`: once
    // it does, the marker is an error and must go — and `body`, read only here, needs none.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "called by the Article IV check, #253")
    )]
    pub fn sections(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut current: Option<(String, Vec<&str>)> = None;
        let mut fences = crate::markdown::Fences::default();
        let mut close = |current: Option<(String, Vec<&str>)>| {
            if let Some((heading, lines)) = current {
                out.entry(heading)
                    .or_insert_with(|| lines.join("\n").trim().to_string());
            }
        };
        for line in self.body.lines() {
            let shown = fences.shows(line);
            match line.strip_prefix("## ") {
                Some(heading) if !shown => {
                    close(current.take());
                    current = Some((heading.trim().to_string(), vec![]));
                }
                _ => {
                    if let Some((_, lines)) = current.as_mut() {
                        lines.push(line);
                    }
                }
            }
        }
        close(current);
        out
    }
}

/// Read commit subjects, newest first, or say why git could not (#3175).
///
/// `revs` is any git revisions or ranges, and the ancestry of all of them is read. None reads all
/// of history — which for a corpus is usually what you want, since the log *is* the record and
/// its legibility is not a property of the last twenty commits.
///
/// There is no form that answers a failure with no commits. [`super::asked::asked`] is what
/// tells one from a repository that has none yet.
///
/// # Why NULs
///
/// A body spans lines and a commit touches any number of files, so nothing line-shaped says
/// where a body stops, where the paths start or where a commit ends. A NUL can be in none of
/// them. A record is `\0hash\0parents\0subject\0body\0`, then each path with a NUL after it, and
/// [`named_changes`](crate::git::named_changes) reads it. `%b` rather than `%B`, because `%B`
/// repeats the subject.
pub fn read_subjects(root: &Path, revs: &[&str]) -> anyhow::Result<Vec<Subject>> {
    subjects_of(root, revs).map_err(|why| super::said("log", &why))
}

/// What git says of a `range` that names nothing here, or `None` where it names something or
/// git could not look (#3138).
///
/// Asked before the range is read, because a name that is wrong is the caller's to correct and
/// git failing is not. `--` keeps a file's name from being read as one.
pub(crate) fn unknown_range(root: &Path, range: &str) -> Option<String> {
    let out = crate::git::Git::new(root)
        .args(["log", "--max-count=0", "--format=", range, "--"])
        .output()
        .ok()
        .filter(|out| !out.status.success())?;
    let heard = String::from_utf8_lossy(&out.stderr);
    let words = heard.lines().find_map(|l| l.strip_prefix("fatal: "))?;
    [
        "bad revision",
        "bad object",
        "Invalid revision range",
        "unrecognized argument",
    ]
    .iter()
    .any(|w| words.starts_with(w))
    .then(|| words.trim().to_string())
}

/// Refuse a `--range` that names nothing here, which used to read as a range of no commits.
pub(crate) fn refuse_unknown_range(root: &Path, range: Option<&str>) -> anyhow::Result<()> {
    let Some((range, words)) = range.and_then(|r| Some((r, unknown_range(root, r)?))) else {
        return Ok(());
    };
    let hint = match crate::git::is_shallow(root) {
        true => ". This is a shallow clone; fetch the full history to read it",
        false => "",
    };
    anyhow::bail!("`--range {range}` names no commits in this repository: git says {words}{hint}")
}

fn subjects_of(root: &Path, revs: &[&str]) -> anyhow::Result<Vec<Subject>> {
    let mut args = vec![
        "log".to_string(),
        "--format=%x00%H%x00%P%x00%s%x00%b".to_string(),
        "--name-only".to_string(),
        // Rename detection is on by default and `--name-only` prints only a rename's
        // destination, so a commit moving a node *out* of the corpus register reads as
        // touching object paths alone — `Touch::ObjectOnly`, declined without a word. Git
        // has the pre-image; this reader wants the paths a commit touched, and a rename is
        // a presentation of a diff rather than a fact about them (#697).
        "--no-renames".to_string(),
        // Git names a path from the top of the repository, and the register globs are written
        // from the corpus root, which may be below it (#2826).
        "--relative".to_string(),
    ];
    args.extend(revs.iter().map(|r| r.to_string()));
    // The range, when there is one, is already the last element of `args` — a `.rev()` here
    // would need the caller to hand the two apart, and every caller's range comes from
    // `lint`'s own `--since`, not from a revision a person typed at this command.
    crate::git::Git::new(root)
        .args(&args)
        .nul_fields()
        .map(parse_records)
}

/// Read one [`Subject`] from each record of `git log`'s output.
pub(crate) fn parse_records(fields: Vec<String>) -> Vec<Subject> {
    crate::git::named_changes(fields)
        .into_iter()
        .map(|([hash, parents, subject, body], paths)| Subject {
            hash,
            verb: verb_of(&subject),
            text: subject,
            parents: parents.split_whitespace().count(),
            body: body.trim_end().to_string(),
            paths,
        })
        .collect()
}

/// The leading verb of a subject line, or empty if it has no `verb: ` prefix.
///
/// Matches the parse in `classify_commit` so the two cannot disagree about where the verb
/// ends.
pub(crate) fn verb_of(subject: &str) -> String {
    match subject.find(": ") {
        Some(pos) => subject[..pos].trim().to_string(),
        None => String::new(),
    }
}

/// `vendor(yidam)` → `("vendor", "yidam")`. None when there is no parenthesised suffix.
///
/// Beside [`verb_of`] because it reads the same parse from the other end: `verb_of` says
/// where the verb ends, and this says what the author meant by the part of it GRAPH.md
/// forbids. Two callers need that answer for two unrelated reasons — `yidam vocabulary`, to
/// name the cost in its finding, and [`crate::kuten::settles_a_phase`], to answer a question
/// about practice rather than about spelling — and a second copy could disagree with the
/// finding about what a scope even is.
///
/// **This is not a step in recognising a verb, and nothing here may make it one.**
/// `is_recognized_verb` never sees this function, `classify_commit` never sees it, and
/// `lint --commits` still reports `phase(x):` as outside the vocabulary. Stripping the suffix
/// before matching is the rule GRAPH.md's commit-vocabulary section forbids, and it is what
/// A0's extraction script did by accident — reading exactly zero off-vocabulary commits out
/// of a population that held four (#644).
pub(crate) fn split_scope(verb: &str) -> Option<(&str, &str)> {
    let open = verb.find('(')?;
    if !verb.ends_with(')') || open == 0 {
        return None;
    }
    Some((&verb[..open], &verb[open + 1..verb.len() - 1]))
}

/// Whether this commit's subject is one git generated rather than one somebody chose.
///
/// Exemption turns on **parent count plus a subject git actually writes**, not on the
/// subject alone. Parent count alone would over-match: a merge is a synthesis event and
/// `git merge -m` takes a real subject, so exempting every merge would stop checking the
/// verb on the commits most worth checking it on, since a merge is where two inquiry
/// threads join.
///
/// # Why the prefixes are enumerated rather than `starts_with("Merge ")`
///
/// The loose test read `Merge ` and nothing else, so **capitalisation decided the
/// question** (#671). The same act — taking a settled `rigpa/*` baseline in — was exempt
/// written `Merge rigpa/x` and a finding written `merge rigpa/x — the settled baseline`.
/// One derived repository carried 92 of its 134 `unrecognized-verb` findings on lowercase
/// merges, against 10 capitalised ones that were the same act and cost nothing: the
/// cheapest way to clear the check was to capitalise a letter, or to write a *worse*
/// message, and a check a coin-flip of typography satisfies is not measuring what it names.
///
/// The loose test was defended by the claim that `git merge rigpa/electoral-purpose`
/// produces a bare `Merge <ref>` subject. **It does not.** Probed against git 2.50.1, every
/// generated form carries a qualifier and quotes the ref:
///
/// | invocation | subject |
/// |---|---|
/// | `git merge <branch>` | `Merge branch '<branch>'` |
/// | `git merge refs/heads/<b>` | `Merge branch 'refs/heads/<b>'` |
/// | `git merge <tag>` | `Merge tag '<tag>'` |
/// | `git merge <sha>` | `Merge commit '<sha>'` |
/// | `git merge <remote>/<b>` | `Merge remote-tracking branch '<remote>/<b>'` |
/// | GitHub's merge button | `Merge pull request #<n> from <owner>/<branch>` |
///
/// So a bare `Merge rigpa/electoral-purpose` is *authored*, and those ten were exempted on
/// a premise that was never true. Enumerating what git writes makes the two hand-written
/// forms agree — both are checked — and leaves git's own untouched.
pub(crate) fn is_merge(subject: &str, parents: usize) -> bool {
    // Every generated form quotes the ref, and the opening quote is carried in each prefix
    // deliberately: without it `Merge tag` also matches the authored `Merge tagging notes`,
    // which is the same class of over-match this function was just narrowed to stop.
    // `Merge branches '` is the octopus form, verified at three parents.
    const GENERATED: [&str; 6] = [
        "Merge branch '",
        "Merge branches '",
        "Merge remote-tracking branch '",
        "Merge tag '",
        "Merge commit '",
        "Merge pull request #",
    ];
    parents >= 2 && GENERATED.iter().any(|p| subject.starts_with(p))
}

/// The subject inside the `Revert "…"` or `Reapply "…"` git wrote around it, if any (#1518).
///
/// `git revert <c>` writes `Revert "<subject of c>"`, and reverting that revert writes
/// `Reapply "<subject of c>"` on git ≥ 2.43. The wrapper names no verb and is not the author's
/// to choose. The subject inside it is not exempt, though: a prefix match alone would let any
/// author pass the vocabulary by typing `Revert "wip"`, and the reverted commit may predate
/// the vocabulary. So the wrapper is peeled and the inside is checked, here and in
/// `vocabulary --check` alike. One layer per call; [`reverted_subject`] peels them all.
///
/// The opening quote is carried in each prefix so an authored `Revert the cache change` is
/// read as written. The closing quote is dropped when present, since git always writes one.
pub(crate) fn unwrap_revert(subject: &str) -> Option<&str> {
    ["Revert \"", "Reapply \""].into_iter().find_map(|p| {
        subject
            .strip_prefix(p)
            .map(|rest| rest.strip_suffix('"').unwrap_or(rest))
    })
}

/// `subject` with every revert wrapper peeled, and whether there was one (#1518).
///
/// `Revert "Revert "establish: x""` is a revert of a revert on git before 2.43, so the
/// peeling repeats until the authored subject is reached.
pub(crate) fn reverted_subject(subject: &str) -> (&str, bool) {
    let mut inner = subject;
    while let Some(next) = unwrap_revert(inner) {
        inner = next;
    }
    (inner, inner.len() != subject.len())
}

/// Whether a commit under `subject` says somebody read the nodes it changed (#3269).
///
/// An operational verb says the files were worked on and their claims were not, so it is no
/// reading. `extract` is the exception: it takes a claim out of a source, which cannot be done
/// without reading the source. Any other verb counts, and so does none, because a history that
/// never used the vocabulary still holds readings.
///
/// A scope is dropped, as `backfill` drops one: `fix(corpus):` did what `fix:` did. A subject git
/// wrapped is read by what it wraps, as `lint --commits` and `vocabulary --check` read it, so
/// reverting a sweep is a sweep.
pub(crate) fn is_reading(subject: &str) -> bool {
    let mut inner = subject;
    loop {
        inner = match autosquash_prefix(inner) {
            Some(marker) => &inner[marker.len()..],
            None => match unwrap_revert(inner) {
                Some(reverted) => reverted,
                None => break,
            },
        };
    }
    let verb = verb_of(inner);
    let base = split_scope(&verb).map_or(verb.as_str(), |(base, _)| base);
    base == "extract" || !yidam_core::git::OPERATIONAL_VERBS.contains(&base)
}

/// The autosquash marker `subject` opens with, if any (#1518).
///
/// `git commit --fixup`, `--squash` and `--fixup=amend:` write `fixup! `, `squash! ` and
/// `amend! ` before the target's subject. These are *meant* to be folded away by
/// `git rebase --autosquash` before they land, so `vocabulary --check`, which runs before the
/// commit exists, does not refuse the marker: refusing it would refuse the workflow that
/// removes it. It checks what the squash will leave instead — the target's subject after the
/// marker, or an `amend!`'s replacement subject. History is the other side of that bargain: a
/// marker that reached the log landed unsquashed, so
/// [`crate::cmd::lint::commits::unrecognized_verb`] still reports it, with a detail saying so.
pub(crate) fn autosquash_prefix(subject: &str) -> Option<&'static str> {
    ["fixup! ", "squash! ", "amend! "]
        .into_iter()
        .find(|p| subject.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An ordinary single-parent commit with no body.
    fn subj(hash: &str, text: &str) -> Subject {
        Subject {
            paths: vec![".yidam/corpus/node.md".to_string()],
            hash: hash.to_string(),
            verb: verb_of(text),
            text: text.to_string(),
            parents: 1,
            body: String::new(),
        }
    }

    #[test]
    fn verb_is_the_text_before_the_first_colon_space() {
        assert_eq!(verb_of("establish: a thing"), "establish");
        assert_eq!(verb_of("no verb here"), "");
        // A scope in parentheses is part of the verb token, and is not in the vocabulary.
        assert_eq!(verb_of("fix(cli): a thing"), "fix(cli)");
    }

    #[test]
    fn a_verb_that_opens_with_a_parenthesis_has_no_scope_to_split() {
        // Without the `open == 0` guard this is `Some(("", "cli"))`: an empty base.
        assert_eq!(split_scope("(cli)"), None);
        // The neighbouring cases, which no test read directly.
        assert_eq!(split_scope("fix(cli)"), Some(("fix", "cli")));
        assert_eq!(split_scope("fix"), None);
        assert_eq!(split_scope("fix(cli"), None);
    }

    #[test]
    fn reverted_subject_peels_every_wrapper() {
        assert_eq!(reverted_subject("establish: x"), ("establish: x", false));
        assert_eq!(
            reverted_subject("Revert \"establish: x\""),
            ("establish: x", true)
        );
        assert_eq!(
            reverted_subject("Reapply \"Revert \"establish: x\"\""),
            ("establish: x", true)
        );
        assert_eq!(
            reverted_subject("Revert the cache"),
            ("Revert the cache", false)
        );
    }

    #[test]
    fn a_reading_is_any_verb_but_an_operational_one_and_extract() {
        for subject in [
            "revise: x",
            "extract: x",
            "extract(feed): x",
            "reread: x",
            "feat(corpus): x",
            "no verb at all",
            "",
            "Revert \"revise: x\"",
            "fixup! revise: x",
            "Revert the fix: x",
        ] {
            assert!(is_reading(subject), "{subject:?}");
        }
        for subject in [
            "fix: x",
            "fix(corpus): x",
            "migrate: a → b (2 inbound link(s) rewritten)",
            "Revert \"fix: x\"",
            "Reapply \"Revert \"regen: x\"\"",
            "fixup! fix: x",
            "fixup! Revert \"fix(corpus): x\"",
            "Revert \"squash! fix: x\"",
        ] {
            assert!(!is_reading(subject), "{subject:?}");
        }
        let counted = |v: &&&str| is_reading(&format!("{v}: x"));
        let operational = yidam_core::git::OPERATIONAL_VERBS.iter();
        assert_eq!(
            operational.filter(counted).collect::<Vec<_>>(),
            [&"extract"]
        );
    }

    // -- the parse ------------------------------------------------------------------
    //
    // `--name-only` gives one commit an unknown number of fields, so the record separator is
    // what puts it back together. These pin the shape git actually emits.

    /// The fields of what git printed, as `Git::nul_fields` splits them.
    fn printed(out: &str) -> Vec<String> {
        out.split_terminator('\0').map(str::to_string).collect()
    }

    #[test]
    fn a_record_carries_its_paths() {
        let out = "\0aaaaaaaa\0bbbbbbbb\0extract: a thing\0\0\n\
                   .yidam/corpus/a.md\0web/index.html\0";
        let s = parse_records(printed(out));
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].verb, "extract");
        assert_eq!(s[0].paths, vec![".yidam/corpus/a.md", "web/index.html"]);
    }

    #[test]
    fn a_merge_record_carries_no_paths() {
        // git prints no names for a merge commit without `-m`, which is where
        // `Touch::None` comes from in the field rather than in a fixture.
        let out = "\0aaaaaaaa\0bbbbbbbb cccccccc\0Merge branch 'x'\0\0";
        let s = parse_records(printed(out));
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].parents, 2);
        assert!(s[0].paths.is_empty());
    }

    #[test]
    fn records_do_not_bleed_into_each_other() {
        // A path ends in the NUL a header field ends in; this asserts the boundary is the
        // empty field and not the NUL alone.
        let out = "\0aaaaaaaa\0p\0extract: one\0\0\nweb/index.html\0\
                   \0bbbbbbbb\0p\0open: two\0\0\n.yidam/corpus/b.md\0";
        let s = parse_records(printed(out));
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].paths, vec!["web/index.html"]);
        assert_eq!(s[1].paths, vec![".yidam/corpus/b.md"]);
    }

    /// A body spans lines, so a line-shaped parse would read every body line as a path. The NUL
    /// after `%b` is the boundary between them.
    #[test]
    fn a_body_line_is_not_read_as_a_path() {
        let out = "\0aaaaaaaa\0p\0resolve: which permit fields\0\
                   ## What changed\n\nweb/index.html is named here, not touched.\n\0\n\
                   .yidam/corpus/a.md\0";
        let s = parse_records(printed(out));
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].paths, vec![".yidam/corpus/a.md"]);
        assert_eq!(
            s[0].body,
            "## What changed\n\nweb/index.html is named here, not touched."
        );
    }

    // -- the body ---------------------------------------------------------------------
    //
    // Articles III and IV are about the message, not the subject (#952).

    fn with_body(body: &str) -> Subject {
        Subject {
            body: body.to_string(),
            ..subj("aaaaaaaa", "resolve: which permit fields")
        }
    }

    #[test]
    fn text_before_the_first_heading_is_no_section() {
        let s = with_body("Read ma/auditor at abc123.\n\n## What remains open\n\nNothing.");
        let sections = s.sections();
        assert_eq!(sections.len(), 1);
        assert_eq!(sections["What remains open"], "Nothing.");
    }

    #[test]
    fn a_repeated_heading_keeps_its_first_section() {
        let s = with_body("## What changed\n\nfirst\n\n## What changed\n\nsecond");
        assert_eq!(s.sections()["What changed"], "first");
    }

    #[test]
    fn a_heading_inside_a_fence_is_section_text() {
        let s = with_body("## What changed\n\nThe template:\n\n```\n## What remains open\n```\n");
        let sections = s.sections();
        assert_eq!(sections.len(), 1);
        assert!(sections["What changed"].contains("## What remains open"));

        let s = with_body("## What changed\n\n````\n```\n```\n## What remains open\n````\n");
        assert_eq!(s.sections().len(), 1, "a longer fence shows a shorter one");
    }

    #[test]
    fn deeper_headings_stay_inside_their_section() {
        let s = with_body("## What changed\n\n### Detail\n\nmore");
        assert_eq!(s.sections()["What changed"], "### Detail\n\nmore");
    }

    /// The shape git actually emits, from a real repository: the fixtures above are
    /// hand-written, and a hand-written record can agree with a wrong parse.
    #[test]
    fn a_real_commit_reads_back_with_its_body_and_paths() {
        use crate::git::fixture::{git, repo, write};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        write(root, "a.txt", "a");
        repo(root, "establish: genesis");
        write(root, ".yidam/corpus/p.md", "p");
        git(root, &["add", "."]);
        git(
            root,
            &[
                "commit",
                "-q",
                "-m",
                "resolve: which permit fields",
                "-m",
                "## What changed\n\nweb/index.html is named, not touched.",
            ],
        );
        let s = read_subjects(root, &[]).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].text, "resolve: which permit fields");
        assert_eq!(s[0].paths, vec![".yidam/corpus/p.md"]);
        assert_eq!(
            s[0].sections()["What changed"],
            "web/index.html is named, not touched."
        );
        assert_eq!(s[1].body, "");
        assert_eq!(s[1].paths, vec!["a.txt"]);
    }

    /// The register globs are matched against these, so a quoted name matches none (#2827).
    #[cfg(unix)]
    #[test]
    fn a_name_git_quotes_is_read_as_it_is() {
        use crate::git::fixture::{commit, init, write, ODD};
        let tmp = tempfile::TempDir::new().unwrap();
        init(tmp.path());
        for name in ODD {
            write(tmp.path(), &format!("web/{name}"), "x");
        }
        commit(tmp.path(), "extract: the pages");
        let mut paths = ODD.map(|name| format!("web/{name}"));
        paths.sort();
        assert_eq!(read_subjects(tmp.path(), &[]).unwrap()[0].paths, paths);
    }
}
