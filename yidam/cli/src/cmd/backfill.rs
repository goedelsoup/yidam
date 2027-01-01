use anyhow::{Context, Result};
use serde::Serialize;
use std::path::Path;

use yidam_core::git::{classify_commit, is_recognized_verb, CommitKind, OPERATIONAL_VERBS};

use crate::git::subjects::{is_merge, split_scope};

/// A decision record extracted from an epistemic commit, serialized to
/// `.yidam/decisions/<shorthash>-<slug>.yml`. Matches the decision record
/// schema in docs/information-architecture.md; `id` and `summary` are the
/// fields the rest of the tooling (`yidam decisions-log`) reads.
#[derive(Serialize)]
struct BackfilledDecision {
    id: String,
    summary: String,
    verb: String,
    author: String,
    date: String,
    commit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    context: Option<String>,
}

/// How much of a commit's hash a record's `id:` and file name begin with.
const SHORT: usize = 8;

fn short(hash: &str) -> &str {
    &hash[..hash.len().min(SHORT)]
}

/// The fields of [`BackfilledDecision`] that every record has and no other writer of a decision
/// record uses together.
const FROM_THE_COMMIT: [&str; 4] = ["verb", "author", "date", "commit"];

/// The keys a record can have that nobody has added to. `yidam:` is where `propose` writes, which
/// is this tool again and not a person.
const WRITTEN: [&str; 4] = ["id", "summary", "context", crate::findings::CONTAINER];

/// Whether `record` is as [`backfill_history`] wrote it, which is what `decision-uncited` counts
/// in one line and not by name (#3114).
///
/// Two things are asked. This command wrote it: it has the four fields read off a commit, and its
/// `id:` begins with that commit's short hash. And no person has added to it: it has no key this
/// command does not write. A record somebody gave a `rationale:` is theirs, and is named.
///
/// **An edit inside a field cannot be seen here.** A `summary:` in better words still reads as the
/// commit's. Telling the two apart takes the commit, and this runs on every `lint`.
///
/// The `id:` is looked at first. It settles nearly every record, and the rest is a second parse.
pub(crate) fn is_untouched(record: &crate::corpus::DecisionRecord) -> bool {
    let hashed = |id: &str| {
        id.split_once('-').is_some_and(|(head, _)| {
            head.len() == SHORT && head.bytes().all(|b| b.is_ascii_hexdigit())
        })
    };
    let Some(id) = record.decision.id.as_deref().filter(|id| hashed(id)) else {
        return false;
    };
    let Ok(keys) = yidam_core::yaml::from_str::<yidam_core::yaml::Mapping>(&record.text) else {
        return false;
    };
    let text = |key: &str| keys.get(key).and_then(yidam_core::yaml::Value::as_str);
    FROM_THE_COMMIT.iter().all(|key| text(key).is_some())
        && text("commit")
            .and_then(|hash| hash.get(..SHORT))
            .is_some_and(|head| id.starts_with(head))
        && keys.iter().all(|(key, _)| {
            key.as_str()
                .is_some_and(|k| FROM_THE_COMMIT.contains(&k) || WRITTEN.contains(&k))
        })
}

/// Why a commit gets no record.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Skip {
    /// The verb is operational, with or without a scope.
    Operational,
    /// Git wrote the subject, so it names no verb anybody chose.
    Merge,
    /// A bot wrote it under a verb outside the vocabulary.
    Bot,
    /// The `genesis:` or `overlay:` commit, whose records bootstrap writes itself.
    Beginning,
}

impl Skip {
    /// The tag printed for the commit, padded to the width of `[Operational]`.
    fn tag(self) -> &'static str {
        match self {
            Self::Operational => "[Operational]",
            Self::Merge => "[Merge]      ",
            Self::Bot => "[Bot]        ",
            Self::Beginning => "[Beginning]  ",
        }
    }
}

/// Whether `c` is left out, and why (#3113).
///
/// `classify_commit` is total and reads the verb as written, so on a history that never used
/// the vocabulary it calls nearly every commit epistemic. That is the right answer to *what
/// kind of commit is this*, and the wrong one to *is this a decision worth a record*. Four
/// kinds are not:
///
/// - **A merge git named.** [`is_merge`] is the test `lint --commits` and `practice` use. A
///   merge somebody gave a subject is still read.
/// - **The corpus's own beginning.** Bootstrap writes `ontology.yml` and its siblings for that
///   commit, and a record of the commit beside them says nothing they do not.
/// - **An operational verb wearing a scope.** `fix(cli):` did what `fix:` did. The scope is
///   dropped here to ask what the commit did, as `practice` drops it to count a `regen(x):`.
///   It is not dropped to recognise a verb: `lint --commits` still reports the spelling.
/// - **A bot's commit under a verb outside the vocabulary**, which is a dependency bump or a
///   release chore. A bot that writes `establish:` is an agent doing the corpus's work, and
///   is recorded like anyone else.
fn skip(c: &CommitRecord) -> Option<Skip> {
    if is_merge(&c.subject, c.parents) {
        return Some(Skip::Merge);
    }
    let verb = crate::git::subjects::verb_of(&c.subject);
    let base = split_scope(&verb).map_or(verb.as_str(), |(base, _)| base);
    if matches!(base, "genesis" | "overlay") {
        Some(Skip::Beginning)
    } else if OPERATIONAL_VERBS.contains(&base) {
        Some(Skip::Operational)
    } else if c.author.ends_with("[bot]") && !is_recognized_verb(base) {
        Some(Skip::Bot)
    } else {
        None
    }
}

/// Scan the git history of `target` and write a decision record into
/// `.yidam/decisions/` for every epistemic commit [`skip`] does not leave out.
///
/// `since_ref` bounds the walk: when present, only commits reachable from HEAD
/// but not from `since_ref` are visited (i.e. `<since_ref>..HEAD`). When
/// absent the full history is scanned.
///
/// Re-running is idempotent: records are named by commit hash and existing
/// files are never overwritten. Corpus node extraction is not implemented —
/// a knowledge node needs a class schema and a curated concept, which cannot
/// be derived from commit metadata; that curation is left to agent workflows
/// over the backfilled decisions.
pub fn backfill_history(target: &Path, since_ref: Option<&str>) -> Result<()> {
    let range = match since_ref {
        Some(r) => format!("{r}..HEAD"),
        None => "HEAD".to_string(),
    };

    // `since_ref` is a command-line argument interpolated into the leading token, so the
    // range goes behind `--end-of-options`.
    let log = crate::git::Git::new(target)
        .args([
            "log",
            "--reverse",
            "--format=%H\x1f%s\x1f%b\x1f%an\x1f%aI\x1f%P\x1e",
        ])
        .rev(&range)
        .run()?;

    let commits: Vec<CommitRecord> = log
        .split('\x1e')
        .filter(|s| !s.trim().is_empty())
        .filter_map(|block| CommitRecord::parse(block.trim()))
        .collect();

    if commits.is_empty() {
        println!("Backfill: no commits in range ({range}) — nothing to scan");
        return Ok(());
    }

    println!("Backfill: scanning {} commit(s) ({range})", commits.len());

    let decisions_dir = target.join(".yidam").join("decisions");
    std::fs::create_dir_all(&decisions_dir)
        .with_context(|| format!("creating {}", decisions_dir.display()))?;

    let mut written = 0usize;
    let mut existing = 0usize;
    let mut skipped = [0usize; 4];

    for c in &commits {
        let event = classify_commit(&c.hash, &c.subject);
        let short = short(&c.hash);
        // `classify_commit` still has the first word on an unscoped operational verb, so the
        // two cannot disagree about one.
        let left_out = match event.kind {
            CommitKind::Operational => Some(Skip::Operational),
            CommitKind::Epistemic => skip(c),
        };

        match left_out {
            Some(why) => {
                skipped[why as usize] += 1;
                println!("  {short} {} {} — skipped", why.tag(), c.subject);
            }
            None => {
                let filename = format!("{short}-{}.yml", slugify(&c.subject));
                let path = decisions_dir.join(&filename);
                if path.exists() {
                    existing += 1;
                    println!("  {short} [Epistemic]   {} — exists", c.subject);
                    continue;
                }

                let record = BackfilledDecision {
                    id: format!("{short}-{}", slugify(&c.subject)),
                    summary: c.subject.clone(),
                    verb: event.verb,
                    author: c.author.clone(),
                    date: c.date.clone(),
                    commit: c.hash.clone(),
                    context: if c.body.is_empty() {
                        None
                    } else {
                        Some(c.body.clone())
                    },
                };
                std::fs::write(&path, yidam_core::yaml::to_string(&record)?)
                    .with_context(|| format!("writing {}", path.display()))?;
                written += 1;
                println!("  {short} [Epistemic]   {} — written", c.subject);
            }
        }
    }

    println!();
    println!(
        "Backfill complete: {written} decision record(s) written to {}, \
         {existing} already present, {} operational commit(s) skipped.",
        decisions_dir.display(),
        skipped[Skip::Operational as usize],
    );
    let also = [
        (Skip::Merge, "merge(s) git named"),
        (Skip::Bot, "bot commit(s) outside the vocabulary"),
        (Skip::Beginning, "commit(s) that began the corpus"),
    ]
    .iter()
    .filter(|(why, _)| skipped[*why as usize] > 0)
    .map(|(why, what)| format!("{} {what}", skipped[*why as usize]))
    .collect::<Vec<_>>();
    if !also.is_empty() {
        println!("Also skipped: {}.", also.join(", "));
    }
    println!(
        "Corpus node extraction is not derived from commit metadata — curate the \
         backfilled decisions into corpus nodes via agent workflows."
    );
    Ok(())
}

/// Standalone `yidam backfill` — runs against the current repository.
///
/// Requires the repo to be bootstrapped (`.yidam/` present); for a repo that
/// has not adopted yidam yet, `yidam overlay --backfill` is the entry point.
pub fn backfill(since_ref: Option<&str>) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    // The refusal below names the directory. The note adds the corpus a reader is standing in.
    crate::paths::corpus_is_optional();
    crate::projection::refuse_if_projection(&root, "backfill")?;
    if !root.join(".yidam").exists() {
        anyhow::bail!(
            "no .yidam/ directory at {} — this repo is not bootstrapped.\n       \
             For a new repo, use `yidam overlay <target> --backfill` instead.",
            root.display()
        );
    }
    backfill_history(&root, since_ref)
}

/// A commit subject as a record's file name: forty characters at most, and `untitled` for a
/// subject with no letter or digit in it.
fn slugify(subject: &str) -> String {
    crate::slug::slug(subject, crate::slug::Cap::Hard(40), "untitled")
}

#[derive(Debug)]
struct CommitRecord {
    hash: String,
    subject: String,
    body: String,
    author: String,
    date: String,
    /// How many parents the commit has, which [`is_merge`] needs.
    parents: usize,
}

impl CommitRecord {
    fn parse(block: &str) -> Option<Self> {
        // git log --format uses \x1f as field separator
        let mut fields = block.splitn(6, '\x1f');
        Some(Self {
            hash: fields.next()?.trim().to_string(),
            subject: fields.next()?.trim().to_string(),
            body: fields.next()?.trim().to_string(),
            author: fields.next()?.trim().to_string(),
            date: fields.next()?.trim().to_string(),
            parents: fields.next()?.split_whitespace().count(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    use crate::git::fixture::git;

    fn commit(dir: &Path, file: &str, message: &str) {
        crate::git::fixture::write(dir, file, message);
        crate::git::fixture::commit(dir, message);
    }

    fn init_repo() -> (TempDir, PathBuf) {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().to_path_buf();
        crate::git::fixture::init(&root);
        (tmp, root)
    }

    fn decision_files(root: &Path) -> Vec<String> {
        let dir = root.join(".yidam").join("decisions");
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn backfill_writes_epistemic_and_skips_operational() {
        let (_tmp, root) = init_repo();
        commit(&root, "a.txt", "establish: confounding as a corpus concept");
        commit(&root, "b.txt", "regen: corpus index");

        backfill_history(&root, None).unwrap();

        let files = decision_files(&root);
        assert_eq!(
            files.len(),
            1,
            "only the epistemic commit is recorded: {files:?}"
        );
        assert!(files[0].contains("-establish-confounding-as-a-corpus"));
        assert!(files[0].ends_with(".yml"));

        let text =
            std::fs::read_to_string(root.join(".yidam").join("decisions").join(&files[0])).unwrap();
        let d: crate::parse::Decision = yidam_core::yaml::from_str(&text).unwrap();
        assert_eq!(
            d.summary.as_deref(),
            Some("establish: confounding as a corpus concept")
        );
        assert!(d.id.is_some());
    }

    /// The subjects of the records backfill wrote, oldest commit first.
    fn recorded(root: &Path) -> Vec<String> {
        let dir = root.join(".yidam").join("decisions");
        let mut out: Vec<(String, String)> = decision_files(root)
            .iter()
            .map(|f| {
                let text = std::fs::read_to_string(dir.join(f)).unwrap();
                let d: crate::parse::Decision = yidam_core::yaml::from_str(&text).unwrap();
                let date = text
                    .lines()
                    .find(|l| l.starts_with("date:"))
                    .unwrap()
                    .to_string();
                (date, d.summary.unwrap())
            })
            .collect();
        out.sort();
        out.into_iter().map(|(_, s)| s).collect()
    }

    fn commit_as(dir: &Path, author: &str, message: &str) {
        let name = format!("user.name={author}");
        git(
            dir,
            &[
                "-c",
                &name,
                "commit",
                "-q",
                "--allow-empty",
                "--no-gpg-sign",
                "-m",
                message,
            ],
        );
    }

    /// The records this command writes are the records [`is_untouched`] knows, with a commit body
    /// and without one. A key added to [`BackfilledDecision`] and not to that function fails here.
    #[test]
    fn a_record_is_known_until_a_person_adds_to_it() {
        let (_tmp, root) = init_repo();
        commit(&root, "a.txt", "establish: a claim");
        commit(
            &root,
            "b.txt",
            "revise: a claim\n\nIt was wrong: see the gauge.",
        );
        backfill_history(&root, None).unwrap();

        let dir = root.join(".yidam").join("decisions");
        let records = crate::corpus::load_decisions(&root, &dir);
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(is_untouched));
        assert!(records.iter().any(|r| r.text.contains("context:")));

        let with = |text: String| {
            let r = &records[0];
            is_untouched(&crate::corpus::DecisionRecord::parse(
                r.path.clone(),
                r.rel.clone(),
                &text,
            ))
        };
        let text = &records[0].text;
        let id = records[0].id();
        // A question `propose` wrote is not a person's work on the record.
        assert!(with(format!("{text}yidam:\n  findings: []\n")));
        assert!(with(
            text.replace("establish: a claim", "establish: a better claim")
        ));
        assert!(!with(format!("{text}rationale: The gauge moved.\n")));
        assert!(!with(text.replace("author: ", "by: ")));
        assert!(!with(text.replace(&id, "a-claim")));
        // Somebody else's record of the same shape: the `id:` is not the commit's.
        assert!(!with(text.replace(&id, "0123abcd-a-claim")));
    }

    /// A scope does not change what a commit did (#3113).
    ///
    /// `fix: x` was skipped and `fix(cli): x` recorded, because the verb was compared as
    /// written. A scoped verb that is not operational is still recorded.
    #[test]
    fn a_scoped_operational_verb_is_skipped_like_the_bare_one() {
        let (_tmp, root) = init_repo();
        commit(&root, "a.txt", "fix: a typo");
        commit(&root, "b.txt", "fix(cli): another typo");
        commit(&root, "c.txt", "regen(blocks): the index");
        commit(&root, "d.txt", "feat(cli): a new command");

        backfill_history(&root, None).unwrap();

        assert_eq!(recorded(&root), ["feat(cli): a new command"]);
    }

    /// A merge git named is left out, and one a person named is read (#3113).
    #[test]
    fn a_merge_git_named_is_skipped_and_an_authored_one_is_not() {
        let (_tmp, root) = init_repo();
        commit(&root, "a.txt", "establish: the trunk");
        for (branch, message) in [("one", None), ("two", Some("synthesize: two threads join"))] {
            git(&root, &["switch", "-q", "-c", branch]);
            commit(
                &root,
                &format!("{branch}.txt"),
                &format!("fix: on {branch}"),
            );
            git(&root, &["switch", "-q", "main"]);
            let mut args = vec!["merge", "-q", "--no-ff", "--no-gpg-sign"];
            match message {
                Some(m) => args.extend(["-m", m]),
                None => args.push("--no-edit"),
            }
            args.push(branch);
            git(&root, &args);
        }

        backfill_history(&root, None).unwrap();

        let mut got = recorded(&root);
        got.sort();
        assert_eq!(
            got,
            ["establish: the trunk", "synthesize: two threads join"]
        );
    }

    /// A bot's dependency bump is left out, and a bot doing the corpus's work is not (#3113).
    #[test]
    fn a_bot_is_skipped_only_outside_the_vocabulary() {
        let (_tmp, root) = init_repo();
        commit(&root, "a.txt", "feat: by a person, before the vocabulary");
        commit_as(
            &root,
            "dependabot[bot]",
            "chore(deps-dev): bump a from 1 to 2",
        );
        commit_as(&root, "dependabot[bot]", "Bump b from 1 to 2");
        commit_as(&root, "scribe[bot]", "establish: a claim an agent settled");

        backfill_history(&root, None).unwrap();

        let mut got = recorded(&root);
        got.sort();
        assert_eq!(
            got,
            [
                "establish: a claim an agent settled",
                "feat: by a person, before the vocabulary",
            ]
        );
    }

    /// The commit that began the corpus gets no record of itself (#3113).
    ///
    /// A standalone run after an overlay wrote one, beside the records bootstrap had already
    /// written for the same commit.
    #[test]
    fn the_overlay_and_genesis_commits_are_skipped() {
        for beginning in [
            "overlay: a site — yidam applied to 2-commit repository",
            "genesis: a home lab",
        ] {
            let (_tmp, root) = init_repo();
            commit(&root, "a.txt", "Initial commit");
            commit(&root, "b.txt", beginning);

            backfill_history(&root, None).unwrap();

            assert_eq!(recorded(&root), ["Initial commit"], "{beginning}");
        }
    }

    #[test]
    fn backfill_is_idempotent() {
        let (_tmp, root) = init_repo();
        commit(&root, "a.txt", "establish: first concept");

        backfill_history(&root, None).unwrap();
        let first = decision_files(&root);
        backfill_history(&root, None).unwrap();
        let second = decision_files(&root);

        assert_eq!(first, second);
    }

    #[test]
    fn backfill_respects_since_ref() {
        let (_tmp, root) = init_repo();
        commit(&root, "a.txt", "establish: old concept");
        git(&root, &["tag", "v1"]);
        commit(&root, "b.txt", "establish: new concept");

        backfill_history(&root, Some("v1")).unwrap();

        let files = decision_files(&root);
        assert_eq!(
            files.len(),
            1,
            "only commits after v1 are scanned: {files:?}"
        );
        assert!(files[0].contains("establish-new-concept"));
    }

    #[test]
    fn slugify_truncates_and_sanitizes() {
        assert_eq!(slugify("establish: A/B testing!"), "establish-a-b-testing");
        assert_eq!(slugify("???"), "untitled");
        assert!(slugify(&"x".repeat(100)).len() <= 40);
    }

    /// This repository names nodes in two places — here, and by hand — and `name-not-a-slug`
    /// now gates the second. A producer that can emit a name its own gate rejects would put a
    /// red finding in a corpus for a file the tool wrote, so the two are held together rather
    /// than left to agree by coincidence.
    ///
    /// The cases are the ones that could break the agreement: a leading separator, a run of
    /// them, a trailing one, a truncation that lands on one, and input with no alphanumerics
    /// at all.
    #[test]
    fn every_name_slugify_can_produce_passes_the_gate() {
        for subject in [
            "establish: A/B testing!",
            "???",
            "  leading space",
            "trailing punctuation!!!",
            "many---separators___here",
            "Ünïcödé and émojis 🎉",
            &"word ".repeat(30),
            &format!("{}!", "x".repeat(39)),
            "",
            "9",
        ] {
            let slug = slugify(subject);
            assert!(
                crate::cmd::lint::checks::is_slug(&slug),
                "slugify({subject:?}) produced {slug:?}, which name-not-a-slug rejects"
            );
        }
    }
}

/// `yidam backfill`'s arguments (#1629). No `--root`: a backfill authors decision records into
/// the repository the shell is standing in.
#[derive(clap::Args, Debug)]
pub struct BackfillArgs {
    /// Only scan history reachable from HEAD but not from this ref (e.g. v1.0.0, main~100)
    #[arg(long, value_name = "REF")]
    since: Option<String>,
}

impl BackfillArgs {
    /// Run `yidam backfill` as these arguments ask.
    pub fn run(self) -> Result<()> {
        backfill(self.since.as_deref())
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;

    use super::BackfillArgs;

    #[derive(Parser)]
    struct BackfillArgsHarness {
        #[command(flatten)]
        args: BackfillArgs,
    }

    fn backfill_args(argv: &[&str]) -> Result<BackfillArgs, clap::Error> {
        BackfillArgsHarness::try_parse_from(std::iter::once("backfill").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn backfill_declares_since_alone() {
        assert_eq!(
            crate::cmd::args::declared::<BackfillArgsHarness>(),
            ["--since <REF> — Only scan history reachable from HEAD but not from this ref (e.g. \
              v1.0.0, main~100)"]
        );
    }

    #[test]
    fn backfill_bare_scans_the_whole_history() {
        assert!(backfill_args(&[]).unwrap().since.is_none());
    }

    #[test]
    fn backfill_since_lands_in_its_field() {
        let a = backfill_args(&["--since", "main~100"]).unwrap();
        assert_eq!(a.since.as_deref(), Some("main~100"));
    }

    #[test]
    fn backfill_takes_no_root_and_no_positional() {
        let e = backfill_args(&["--root", "there"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
        let e = backfill_args(&["main"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
