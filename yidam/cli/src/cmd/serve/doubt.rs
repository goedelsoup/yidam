//! `doubt` over MCP — a reader's question, recorded against the node it is about (RFC-0088).
//!
//! A reading agent that finds a node wrong had no channel back: `propose` takes `dry_run` and
//! drafts only what a lint finding licenses (#2304). This is the channel. It writes **one
//! `open:` commit** to a `propose/doubt/<head>` branch, and the commit adds one finding record
//! under the node's `yidam:` key — the shape `propose`'s own `open` act writes (RFC-0031) —
//! holding the reader's words as they were given.
//!
//! # What the tool may assert
//!
//! Only that *a reader said these words about this node at this commit*. The words are carried
//! verbatim and nothing is composed around them in the record. The record's check name is
//! [`READER_DOUBT`], which is what says whose words they are. It adds no node, no edge and no
//! claim, and re-tags nothing.
//!
//! That last sentence is enforced and not promised. The gate's whole-text scanners skip the
//! `yidam:` block (#2360), and that is the first guard: a tag, a link or a URL in a doubt is
//! not read as the node's. [`record`] is the second. It measures the node as a scanner that
//! did not skip the block would, before and after, and refuses words that move any count, so
//! the promise does not rest on every scanner going on skipping it.
//!
//! # Why this does not go through `propose::write::write`
//!
//! That writer is create-only: a second run at one HEAD is refused, because its commits are a
//! function of the corpus and a second run would write the same ones. A doubt is a function of
//! what a reader said, and two readers at one HEAD say two things. So the branch is appended
//! to, one commit per doubt, each landed by compare-and-swap against the tip it was built on —
//! `gather`'s shape, from the same plumbing.

use std::path::Path;

use anyhow::{bail, Result};
use serde_json::Value;

use super::refusal::{Code, Refusal};
use super::ServerState;
use crate::cmd::propose::{draft, write};
use crate::findings::{self, Finding, READER_DOUBT};

/// Who authors a doubt's commit. The committer is whoever runs the server, as it is for every
/// other tool-authored commit here.
fn who() -> crate::git::Author {
    crate::git::author("doubt")
}

/// The longest a doubt may be, in characters.
///
/// A question about a node, not a document: the record sits in the node's own file and is
/// served to every later reader of it.
const MAX_CHARS: usize = 500;

/// The branch doubts raised at this HEAD are appended to.
///
/// Under `propose/` because it is a proposal — held to `[cluster] max_open_proposals` with the
/// rest — and one level down so it can never be the `propose/<head>` branch `propose` writes.
fn branch_for(short_head: &str) -> String {
    format!("propose/doubt/{short_head}")
}

/// What a call answered.
#[derive(Debug, serde::Serialize)]
pub(crate) struct Report {
    pub branch: String,
    pub head: String,
    /// The node's path in the repository.
    pub node: String,
    /// The commit's subject, after `open: `.
    pub subject: String,
    pub finding: Finding,
    /// Whether these words were already recorded against this node, on the baseline or on the
    /// branch. Nothing is written when they were.
    pub already: bool,
    /// Absent on a dry run, and where `already` is true.
    pub written: Option<write::Written>,
}

/// The reader's words, or why they cannot be carried.
///
/// One line of printable text. A record's `detail` is a single YAML scalar that a person reads
/// in a diff and a later agent reads through `get_node`, so anything that hides or reorders
/// what is shown is refused here and not escaped: an escaped word is no longer the reader's.
fn words(raw: Option<&str>) -> Result<String, String> {
    let Some(raw) = raw else {
        return Err("`detail` is required: the words to record against the node.".into());
    };
    let words = raw.trim();
    if words.is_empty() {
        return Err("`detail` is empty, and a doubt with no words records nothing.".into());
    }
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
    };
    if words.chars().any(hidden) {
        return Err(
            "`detail` must be one line of plain text: it holds a line break, a control \
             character or a direction override. Say it in one line."
                .into(),
        );
    }
    let n = words.chars().count();
    if n > MAX_CHARS {
        return Err(format!(
            "`detail` is {n} characters and a doubt holds at most {MAX_CHARS}. Say which \
             statement does not hold, and why, in one or two sentences."
        ));
    }
    Ok(words.to_string())
}

/// The tool. Every refusal begins `doubt-refused`.
pub(super) fn doubt(
    state: &ServerState,
    args: &Value,
) -> Result<(Value, Option<ServerState>), Refusal> {
    let refused = |why: String| Code::DoubtRefused.refuse(why);
    let Some(id) = args["id"].as_str().filter(|id| !id.trim().is_empty()) else {
        return Err(refused(
            "`id` is required: the node the doubt is about, as `get_node` takes it.".into(),
        ));
    };
    let Some(node) = super::resolve::find_node(state, id) else {
        return Err(refused(format!(
            "`{id}` is not a node of this corpus. A doubt is recorded against one of this \
             corpus's own nodes, by the id `get_node` takes; a catalog entry or a dependency's \
             node cannot take one here."
        )));
    };
    let words = words(args["detail"].as_str()).map_err(refused)?;
    let path = format!(".yidam/corpus/{}.yml", node.id);
    let fields = state.claim_fields.for_class(&node.class).to_vec();
    let served = node.content.clone();
    let dry_run = args["dry_run"].as_bool().unwrap_or(false);

    let report = record(&state.root, &path, &served, &fields, &words, dry_run)
        .map_err(|e| refused(format!("{e:#}")))?;
    let wrote = report.written.is_some();
    let value = serde_json::to_value(&report).map_err(super::tools::internal)?;

    // The contract's rule for every write in this tier (0.22.0), and as much a no-op here as
    // it is for `propose`: the branch is built in a scratch index and the checkout is untouched.
    let reloaded = match wrote {
        true => Some(
            state
                .reloaded()
                .map_err(|e| Code::DoubtWroteButReloadFailed.refuse(format!("{e:#}")))?,
        ),
        false => None,
    };
    Ok((value, reloaded))
}

/// The node's text at `rev`, byte for byte, or `None` where `rev` holds no such file.
///
/// `path` is named from the corpus root, and git reads it from the top of the repository.
fn blob(root: &Path, rev: &str, path: &str) -> Result<Option<String>> {
    let out = crate::git::Git::new(root)
        .args(["show"])
        .rev(format!("{rev}:{}{path}", crate::git::prefix(root)))
        .output()?;
    if !out.status.success() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned()))
}

/// What a whole-text scanner that read the `yidam:` block would count: claims, links, URLs.
///
/// None of the gate's does since #2360. This measures with the `_reading_records` forms, so
/// the refusal holds if one starts to: a record that moves a count would be read as the node's.
#[derive(Debug, PartialEq, Eq)]
struct Reading {
    claims: crate::claims::ClaimCounts,
    links: usize,
    urls: usize,
}

fn reading(text: &str, fields: &[String]) -> Reading {
    let lines = crate::prose_link::prose_lines_reading_records(text);
    Reading {
        claims: crate::claims::count_in_node_reading_records(text, fields),
        links: lines
            .iter()
            .map(|(_, l)| crate::prose_link::line_links(l).len())
            .sum(),
        urls: lines
            .iter()
            .map(|(_, l)| crate::cmd::lint::uncited::urls_in(l).len())
            .sum(),
    }
}

/// The record these words already made in `text`, if they did.
fn standing(text: &str, id: &str) -> Option<Finding> {
    findings::parse(text).into_iter().find(|f| f.id == id)
}

/// Draft the doubt against `node` and, unless `dry_run`, append its commit to the branch.
///
/// `served` is the node's text as this server read it, which is what the reader was shown.
fn record(
    root: &Path,
    node: &str,
    served: &str,
    fields: &[String],
    words: &str,
    dry_run: bool,
) -> Result<Report> {
    crate::projection::refuse_if_projection(root, "serve --mcp")?;
    crate::paths::require_yidam_repo(root)?;
    write::require_committed_corpus(root)?;
    let (full, short) = write::head(root)?;
    let branch = branch_for(&short);

    let Some(at_head) = blob(root, "HEAD", node)? else {
        bail!(
            "`{node}` is not in the commit at HEAD ({short}), so there is no committed node to \
             record a doubt against."
        );
    };
    // The record says a reader asked this *of this node at this commit*. A node that changed
    // under the server is one the reader did not read.
    if at_head != served {
        bail!(
            "`{node}` at HEAD ({short}) is not the text this server read at startup, so the \
             words would be recorded against a node the reader was not shown. Restart the \
             server, read the node again, and raise the doubt if it still stands."
        );
    }

    let f = Finding::open(READER_DOUBT, words, &short);
    let report = |finding: Finding, already: bool, written: Option<write::Written>| Report {
        branch: branch.clone(),
        head: short.clone(),
        node: node.to_string(),
        subject: draft::doubt_subject(node, words),
        finding,
        already,
        written,
    };
    // Merged already: the baseline holds it, and the branch has nothing to add.
    if let Some(found) = standing(&at_head, &f.id) {
        return Ok(report(found, true, None));
    }

    let tip = write::branch_tip(root, &branch);
    let base = tip.clone().unwrap_or_else(|| full.clone());
    let text = match &tip {
        Some(sha) => blob(root, sha, node)?.unwrap_or_else(|| at_head.clone()),
        None => at_head,
    };
    if let Some(found) = standing(&text, &f.id) {
        return Ok(report(found, true, None));
    }

    let Some(p) = draft::doubt_proposal(&short, node, words, &text) else {
        bail!("`{node}` has no YAML mapping a record can be added to. Nothing was written.");
    };
    let content = match p.changes.as_slice() {
        [draft::Change::Write { content, .. }] => content.as_str(),
        _ => bail!("a doubt changes exactly one file, and this draft does not."),
    };

    let (before, after) = (reading(&text, fields), reading(content, fields));
    if before.claims != after.claims {
        bail!(
            "the words carry an evidence tag, and recorded in the node it would be read as \
             one of the node's own claims. A doubt asserts nothing. Say it without the tag."
        );
    }
    if before.links != after.links {
        bail!(
            "the words hold a markdown link, and recorded in the node it would be read as one \
             of the node's own citations. Name the target in a code span (backticks) and it is \
             carried as text."
        );
    }
    if before.urls != after.urls {
        bail!(
            "the words hold a URL, and recorded in the node it would be read as one of the \
             node's own sources. Write it in a code span (backticks) and it is carried as text."
        );
    }
    let (kept, malformed) = findings::parse_reporting(content);
    if malformed.is_some() || !kept.iter().any(|k| k.id == f.id && k.detail == f.detail) {
        bail!(
            "the words do not survive being written to the node and read back, so they would \
             not be recorded as they were given. Nothing was written."
        );
    }
    if !p.carries() {
        bail!("the commit would not carry the words as they were given. Nothing was written.");
    }
    if dry_run {
        return Ok(report(f, false, None));
    }

    write::require_room(root, &branch)?;
    match land(root, &branch, tip.as_deref(), &base, &p, content, &short)? {
        Some(written) => Ok(report(f, false, Some(written))),
        None => Ok(report(f, true, None)),
    }
}

/// Commit `content` at the proposal's node on top of `base`, and move `branch` there only if
/// it still stands at `tip`.
///
/// `None` is the benign lost race: another caller landed these same words on this same base
/// while this one was building, so the branch already holds what this call would have written.
fn land(
    root: &Path,
    branch: &str,
    tip: Option<&str>,
    base: &str,
    p: &draft::Proposal,
    content: &str,
    short: &str,
) -> Result<Option<write::Written>> {
    // Held for the whole function: dropping it deletes the index the commit is built from.
    let scratch = write::TempIndex::new(root, "doubt")?;
    let index = scratch.path().to_path_buf();
    write::git(root, Some(&index), &["read-tree", base], None)?;
    let object = write::git(
        root,
        Some(&index),
        &["hash-object", "-w", "--stdin"],
        Some(content),
    )?;
    // `--cacheinfo` names a path from the top of the repository, as `blob` does.
    let at = format!("{}{}", crate::git::prefix(root), p.node);
    write::git(
        root,
        Some(&index),
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{object},{at}"),
        ],
        None,
    )?;
    let tree = write::git(root, Some(&index), &["write-tree"], None)?;
    let sha = write::commit_tree(root, &tree, base, &p.message(short), who().pair())?;

    match write::swap_branch(root, branch, &sha, tip)? {
        write::Swap::Moved => {}
        write::Swap::Lost { now } => {
            if write::holds_tree(root, now.as_deref(), &tree) {
                return Ok(None);
            }
            bail!(
                "{branch} moved while this doubt was being written, so nothing was written. \
                 Call again with the same words."
            );
        }
    }
    if tip.is_none() {
        write::settle_room(root, branch, &sha)?;
    }
    Ok(Some(write::Written {
        branch: branch.to_string(),
        commits: vec![write::short_of(root, &sha)],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{self, git_out};

    const PATH: &str = ".yidam/corpus/concept/low-flow.yml";
    const NODE: &str = "class: concept\nlabel: Low flow\ndescription: |\n  \
                        A statistic of the low end of the record. [verified]\nproperties:\n  \
                        claim_tag: verified\nlinks:\n  - target: ../concept.ont.yml\n    \
                        relationship: instance-of\n";

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fixture::init(root);
        fixture::write(root, PATH, NODE);
        fixture::write(
            root,
            ".yidam/corpus/concept.ont.yml",
            "class: concept\nlabel: Concept\ndescription: |\n  A notion.\n",
        );
        fixture::commit(root, "genesis: seed");
        dir
    }

    fn fields() -> Vec<String> {
        vec!["claim_tag".to_string()]
    }

    fn ask(root: &Path, words: &str) -> Result<Report> {
        record(root, PATH, NODE, &fields(), words, false)
    }

    fn subjects(root: &Path, branch: &str) -> Vec<String> {
        git_out(
            root,
            &[
                "log",
                "--reverse",
                "--format=%s",
                &format!("main..{branch}"),
            ],
        )
        .lines()
        .map(str::to_string)
        .collect()
    }

    /// The first doubt creates the branch with one `open:` commit by the tool, and neither
    /// HEAD nor the checkout moves.
    #[test]
    fn a_doubt_is_one_open_commit_on_its_own_branch() {
        let dir = repo();
        let root = dir.path();
        let head = git_out(root, &["rev-parse", "HEAD"]);
        let words = "The record is thirty years, but the statistic needs fifty.";

        let r = ask(root, words).unwrap();
        assert!(!r.already);
        assert_eq!(r.finding.check, READER_DOUBT);
        assert_eq!(r.finding.detail, words);
        let written = r.written.expect("a doubt writes");
        assert!(
            written.branch.starts_with("propose/doubt/"),
            "{}",
            written.branch
        );
        assert_eq!(written.commits.len(), 1);

        let log = subjects(root, &written.branch);
        assert_eq!(log, vec![format!("open: {}", r.subject)]);
        assert_eq!(
            git_out(
                root,
                &["log", "-1", "--format=%an <%ae>|%cn", &written.branch]
            ),
            format!("yidam doubt <doubt@yidam>|{}", fixture::FIXTURE_AUTHOR)
        );
        assert_eq!(
            git_out(root, &["diff", "--name-only", "main", &written.branch]),
            PATH
        );
        let body = git_out(root, &["log", "-1", "--format=%b", &written.branch]);
        let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(flat.contains(words), "{body}");
        assert!(
            body.contains(&format!("Finding: reader-doubt {PATH}")),
            "{body}"
        );

        assert_eq!(git_out(root, &["rev-parse", "HEAD"]), head);
        assert_eq!(git_out(root, &["status", "--porcelain"]), "");
        assert_eq!(std::fs::read_to_string(root.join(PATH)).unwrap(), NODE);
    }

    /// Two readers at one HEAD say two things, and the branch holds both.
    #[test]
    fn a_second_doubt_appends_and_the_same_words_answer_already() {
        let dir = repo();
        let root = dir.path();
        let first = ask(root, "Which record is this computed from?").unwrap();
        let branch = first.written.unwrap().branch;

        let again = ask(root, "  Which record is this computed from?  ").unwrap();
        assert!(again.already);
        assert!(again.written.is_none());
        assert_eq!(again.finding.id, first.finding.id);
        assert_eq!(subjects(root, &branch).len(), 1);

        let second = ask(root, "Is a low flow a statistic or an event?").unwrap();
        assert!(!second.already);
        assert_eq!(second.written.unwrap().branch, branch);
        assert_eq!(subjects(root, &branch).len(), 2);

        let text = git_out(root, &["show", &format!("{branch}:{PATH}")]);
        let kept = findings::parse(&text);
        assert_eq!(kept.len(), 2, "{text}");
        assert!(kept
            .iter()
            .all(|f| f.check == READER_DOUBT && f.standing == "open"));
    }

    /// Once the branch is merged the record is on the baseline, and the same words find it there.
    #[test]
    fn words_already_on_the_baseline_write_nothing() {
        let dir = repo();
        let root = dir.path();
        let words = "Which record is this computed from?";
        let branch = ask(root, words).unwrap().written.unwrap().branch;
        fixture::git(root, &["merge", "-q", "--ff-only", &branch]);
        fixture::git(root, &["branch", "-q", "-D", &branch]);
        let merged = std::fs::read_to_string(root.join(PATH)).unwrap();

        let r = record(root, PATH, &merged, &fields(), words, false).unwrap();
        assert!(r.already);
        assert!(r.written.is_none());
        assert_eq!(git_out(root, &["branch", "--list", "propose/*"]), "");
    }

    /// A dry run drafts the whole answer and writes no branch.
    #[test]
    fn a_dry_run_writes_no_branch() {
        let dir = repo();
        let root = dir.path();
        let r = record(root, PATH, NODE, &fields(), "Does this hold?", true).unwrap();
        assert!(!r.already);
        assert!(r.written.is_none());
        assert_eq!(r.finding.standing, "open");
        assert_eq!(git_out(root, &["branch", "--list", "propose/*"]), "");
    }

    /// What the tool may not assert: a claim, a citation, a source. Each is measured as the
    /// gate's scanner counts it, and each refusal says how to carry the same thing as text.
    #[test]
    fn words_the_gate_would_read_as_the_nodes_own_are_refused() {
        let dir = repo();
        let root = dir.path();
        for (words, names) in [
            (
                "This is wrong, the gage reads higher. [verified]",
                "evidence tag",
            ),
            (
                "See [the record](../gage/01.yml) for the value.",
                "markdown link",
            ),
            ("The value is at https://example.org/record instead.", "URL"),
        ] {
            let e = ask(root, words).unwrap_err().to_string();
            assert!(e.contains(names), "{words}: {e}");
        }
        assert_eq!(git_out(root, &["branch", "--list", "propose/*"]), "");

        // The same URL in a code span is text, to the scanner and so to this tool.
        let r = ask(
            root,
            "The value is at `https://example.org/record` instead.",
        )
        .unwrap();
        assert!(r.written.is_some());
    }

    /// The two lines of defence, each seen on its own (#2360). The gate's scanners skip the
    /// block, so the words would move nothing the node asserts; the measurement reads the
    /// block anyway, so the refusal above holds without leaning on that.
    #[test]
    fn the_scanners_skip_the_words_and_the_measurement_does_not() {
        let carried = crate::findings::fixture::carrying(NODE, crate::findings::fixture::LOADED);
        assert_eq!(
            crate::claims::count_in_node(&carried, &fields()),
            crate::claims::count_in_node(NODE, &fields())
        );
        assert_eq!(
            crate::prose_link::prose_links(PATH, Path::new("/repo"), &carried).len(),
            crate::prose_link::prose_links(PATH, Path::new("/repo"), NODE).len()
        );
        let (before, after) = (reading(NODE, &fields()), reading(&carried, &fields()));
        assert_ne!(before.claims, after.claims);
        assert!(after.links > before.links);
        assert!(after.urls > before.urls);
    }

    #[test]
    fn words_are_one_bounded_line() {
        assert!(words(None).is_err());
        assert!(words(Some("   ")).is_err());
        assert!(words(Some("one\ntwo")).is_err());
        assert!(words(Some("tab\there")).is_err());
        assert!(words(Some("over\u{202E}ride")).is_err());
        assert!(words(Some(&"x".repeat(MAX_CHARS + 1))).is_err());
        assert_eq!(
            words(Some(&"x".repeat(MAX_CHARS))).unwrap().len(),
            MAX_CHARS
        );
        assert_eq!(
            words(Some("  it's 3 < 5: so?  ")).unwrap(),
            "it's 3 < 5: so?"
        );
    }

    /// Words YAML would read as something else are still the reader's words when read back.
    #[test]
    fn words_yaml_would_reshape_are_carried_as_given() {
        let dir = repo();
        let root = dir.path();
        let words = "- it's \"low\": is 7Q10 # a flow, or {a: statistic}?";
        let r = ask(root, words).unwrap();
        let branch = r.written.unwrap().branch;
        let text = git_out(root, &["show", &format!("{branch}:{PATH}")]);
        assert_eq!(findings::parse(&text)[0].detail, words);
    }

    /// A node that changed since the server read it is a node the reader was not shown.
    #[test]
    fn a_node_that_moved_under_the_server_is_refused() {
        let dir = repo();
        let root = dir.path();
        fixture::write(root, PATH, &NODE.replace("Low flow", "Low flows"));
        fixture::commit(root, "revise: the label");
        let e = ask(root, "Does this hold?").unwrap_err().to_string();
        assert!(e.contains("Restart the server"), "{e}");
    }

    /// The race: two callers read the branch as absent and build on HEAD. The one that lands
    /// second has lost; holding the same words it is unchanged, and holding others it is told
    /// to call again and has written nothing.
    #[test]
    fn a_lost_swap_holding_the_same_words_is_unchanged() {
        let dir = repo();
        let root = dir.path();
        let (full, short) = write::head(root).unwrap();
        let branch = branch_for(&short);
        let draft = |words: &str| {
            let p = draft::doubt_proposal(&short, PATH, words, NODE).unwrap();
            let content = match &p.changes[0] {
                draft::Change::Write { content, .. } => content.clone(),
                draft::Change::Remove { .. } => unreachable!(),
            };
            (p, content)
        };
        let (p, content) = draft("Does this hold?");

        let won = land(root, &branch, None, &full, &p, &content, &short).unwrap();
        assert!(won.is_some());
        let tip = write::branch_tip(root, &branch);

        // The same read of the branch — absent — replayed after the other caller landed.
        let lost = land(root, &branch, None, &full, &p, &content, &short).unwrap();
        assert!(
            lost.is_none(),
            "the same words on the same base are unchanged"
        );

        let (q, other) = draft("Is it a statistic?");
        let e = land(root, &branch, None, &full, &q, &other, &short).unwrap_err();
        assert!(e.to_string().contains("Call again"), "{e}");
        assert_eq!(
            write::branch_tip(root, &branch),
            tip,
            "a lost write moved the branch"
        );
    }

    /// The node is read, and the words are written, where the corpus is. The repository holds
    /// another corpus at its top, with a node of the same name (#2915).
    #[test]
    fn a_corpus_below_the_top_takes_the_doubt_on_its_own_node() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        fixture::init(top);
        fixture::write(top, PATH, "class: concept\nlabel: Above\n");
        fixture::write(top, &format!("sub/{PATH}"), NODE);
        fixture::commit(top, "genesis: two corpora");

        let words = "Which record is this computed from?";
        let r = ask(&top.join("sub"), words).unwrap();
        let branch = r.written.unwrap().branch;
        let at = format!("sub/{PATH}");
        assert_eq!(git_out(top, &["diff", "--name-only", "main", &branch]), at);
        let text = git_out(top, &["show", &format!("{branch}:{at}")]);
        assert_eq!(findings::parse(&text)[0].detail, words);
        assert!(ask(&top.join("sub"), words).unwrap().already);
    }
}
