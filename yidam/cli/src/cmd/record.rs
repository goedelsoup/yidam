//! `yidam record` — the reader for what `serve --mcp` was asked (#1019).
//!
//! #719 built the record and nothing read it. The four questions it answers — which queries came
//! back empty, whether the degraded keyword path served real traffic, whether anything acted on a
//! clock, how much of the read surface is used — took `jq` over a gitignored file whose schema
//! lived in `configuration.md` and nowhere the CLI could reach. That is #194's shape one layer up:
//! a mechanism with no path to a user.
//!
//! # A command, and not a lint check
//!
//! *Every retrieve was served degraded* is a claim about corpus health, which is what `lint` is
//! for. But `lint` reads the corpus, and this reads a gitignored file that a fresh clone, a CI
//! runner and every corpus that never declared `[serve] record` do not have. A check that passes
//! when its input is absent is worse than no check, and one that fails on it would redden every
//! build that never served anything. So this reports and never gates: it exits 0 whatever the
//! record says, as `cohort` and `check-diff` do.
//!
//! # The file, and the fold
//!
//! The file is gitignored, so on its own it says nothing a clone can read. `yidam record --fold`
//! (#1018, `record/fold.rs`) counts its lines into a tracked tally and commits it. This reads
//! both: the committed tally, then whatever the file holds past the point the fold reached. The
//! two go through one type (`record/tally.rs`) whose every field merges exactly, so a fold
//! changes where a call is counted and never what the report says.
//!
//! # Absent is not empty
//!
//! A corpus with no record file was not recorded. A corpus with an empty one was recorded and
//! asked nothing. The two are different findings — the first says nothing about readers, the
//! second says there were none — and the report keeps them apart with two fields, `declared` and
//! `present`, rather than letting both render as a table of zeros. It is the distinction the
//! writer's every-key-on-every-line rule exists to preserve, applied to the file as a whole.
//!
//! # A line from an older writer
//!
//! Every key is optional here, though the writer puts every key on every line. A line that
//! lacks one reads as not reporting it, never as a crash, because the file outlives the binary
//! that wrote it. A line that is not a JSON object naming a `tool` is counted as unreadable and
//! reported as a number: a torn last line from a killed server is the likeliest one, and a
//! reader that dropped it silently would report N−1 calls as N.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;
use serde::Serialize;

use crate::cmd::serve::record::PATH;
use crate::report::Format;

pub(crate) mod by_node;
pub(crate) mod fold;
pub(crate) mod key;
pub(crate) mod tally;

use tally::{Retrieved, Tally};

/// The report, under one key.
///
/// One key because the envelope flattens every report into one namespace, and `calls`,
/// `tools` and `record` are all names another report could want. `consumption` is what this
/// is a record of.
#[derive(Debug, Serialize)]
pub struct Report {
    pub consumption: Consumption,
}

/// What the record says, and whether there was a record to say it.
#[derive(Debug, Default, Serialize)]
pub struct Consumption {
    /// Repo-relative, always [`PATH`]. Stated so a reader who wants the lines knows where.
    pub path: &'static str,
    /// Whether `.yidam/config.toml` declares `[serve] record = true` today.
    pub declared: bool,
    /// Whether the file exists. `false` means nothing was recorded, which is not a claim that
    /// nothing was asked.
    pub present: bool,
    /// Calls counted, from the history and the file together. See [`Self::folded`].
    pub calls: usize,
    /// How many of [`Self::calls`] were read from the committed fold (#1018), rather than
    /// from the file. Zero in a corpus that has never folded.
    pub folded: usize,
    /// Lines that were not a JSON object naming a `tool`, and are in no other count.
    pub unreadable: usize,
    /// Distinct corpus commits the calls answered from.
    pub commits: usize,
    /// The earliest and latest `at`, in seconds since the epoch. Null with no timestamped line.
    pub first_at: Option<u64>,
    pub last_at: Option<u64>,
    /// Calls that answered, with a row count of zero, and were not rejected.
    pub empty: usize,
    /// Distinct questions among [`Self::empty`], by digest: how many *questions* came back empty,
    /// where `empty` counts how many times.
    pub empty_questions: usize,
    /// Calls whose outcome was `error`.
    pub errors: usize,
    /// One row per tool the record names, busiest first.
    pub tools: Vec<ToolRow>,
    /// Tools the MCP contract carries that no line names, in the contract's order.
    pub never_called: Vec<String>,
    /// Which of this corpus's nodes `retrieve` has returned, from the lines that say (#1020).
    /// Null when no `retrieve` line carries `node_ids`, which is every line an older writer
    /// wrote: the complement is not computable from a row count, and a list of every node
    /// here would read as a corpus nobody reached.
    pub reach: Option<Reach>,
}

/// The consumption side of `lint`'s uncited check: nodes nothing retrieved.
#[derive(Debug, Default, Serialize)]
pub struct Reach {
    /// This corpus's own nodes now, at the working tree. Not a dependency's.
    pub nodes: usize,
    /// How many of [`Self::nodes`] some recorded `retrieve` returned.
    pub returned: usize,
    /// [`Self::nodes`] minus the returned ones, sorted by id.
    pub unreached: Vec<String>,
    /// Answered `retrieve` calls whose line names the nodes it returned.
    pub calls: usize,
    /// Answered `retrieve` calls whose line does not — an older writer's. They are in no count
    /// above, so a nonzero value means `unreached` may list a node one of them returned.
    pub unrecorded: usize,
}

/// One tool's share of the record.
#[derive(Debug, Serialize)]
pub struct ToolRow {
    pub tool: String,
    /// The contract's tier for this tool; null for a name the contract does not carry, which
    /// is what a caller's mistyped tool name records as.
    pub tier: Option<String>,
    pub calls: usize,
    pub errors: usize,
    pub empty: usize,
    /// Calls served degraded. **Null, not zero, for a tool that never reported the key** — a
    /// tool with no degraded path and a tool that never degraded are different facts.
    pub degraded: Option<usize>,
    /// Calls that reported `degraded` at all, true or false. `degraded == reported_degraded`
    /// is *every call was degraded*.
    pub reported_degraded: usize,
    /// The median latency, lower middle on an even count. Null with no line carrying `ms`.
    pub p50_ms: Option<u64>,
}

/// The report over a record's text. `None` text is an absent file.
///
/// `contract` is every tool the MCP contract carries with its tier, taken as an argument so a
/// test can hold the roster still while the contract grows. `nodes` is this corpus's node ids,
/// for the same reason.
#[cfg(test)]
pub(crate) fn read(
    text: Option<&str>,
    declared: bool,
    contract: &[(String, String)],
    nodes: &[String],
) -> Consumption {
    read_folded(None, text, None, declared, contract, nodes)
}

/// The report over what has been folded into the history and what the file holds past it.
///
/// `folded` is the committed tally, when there is one; only the part of `text` it has not
/// already counted is read, so a fold changes where a call is counted and never how often.
pub(crate) fn read_folded(
    folded: Option<&fold::Folded>,
    text: Option<&str>,
    key: Option<&key::Key>,
    declared: bool,
    contract: &[(String, String)],
    nodes: &[String],
) -> Consumption {
    let tally = fold::total(folded, text.unwrap_or_default(), key);
    // With no record at all, no tool was *never called* — none was recorded either way.
    let contract = match (folded, text) {
        (None, None) => &[],
        _ => contract,
    };
    let mut c = report(&tally, contract, nodes);
    c.declared = declared;
    c.present = text.is_some();
    c.folded = folded.map_or(0, |f| f.tally.calls);
    c
}

/// A tally as the report: every count, the tools by row, and the corpus's complement.
fn report(t: &Tally, contract: &[(String, String)], nodes: &[String]) -> Consumption {
    let tier_of = |name: &str| {
        contract
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, t)| t.clone())
    };
    let mut tools: Vec<ToolRow> = t
        .tools
        .iter()
        .map(|(tool, row)| ToolRow {
            tool: tool.clone(),
            tier: tier_of(tool),
            calls: row.calls,
            errors: row.errors,
            empty: row.empty,
            degraded: (row.reported_degraded > 0).then_some(row.degraded),
            reported_degraded: row.reported_degraded,
            p50_ms: row.p50(),
        })
        .collect();
    // Busiest first; the map already ordered ties by name, and the sort is stable.
    tools.sort_by(|a, b| b.calls.cmp(&a.calls));
    Consumption {
        path: PATH,
        calls: t.calls,
        unreadable: t.unreadable,
        commits: t.commits.len(),
        first_at: t.first_at,
        last_at: t.last_at,
        empty: t.empty,
        empty_questions: t.empty_questions.len(),
        errors: t.errors,
        tools,
        never_called: contract
            .iter()
            .filter(|(name, _)| !t.tools.contains_key(name))
            .map(|(name, _)| name.clone())
            .collect(),
        reach: reach(&t.retrieved, nodes),
        ..Consumption::default()
    }
}

/// Which nodes some recorded `retrieve` returned, or `None` where no line says.
fn reach(r: &Retrieved, nodes: &[String]) -> Option<Reach> {
    if r.named == 0 {
        return None;
    }
    let mut unreached: Vec<String> = nodes
        .iter()
        .filter(|id| !r.nodes.contains_key(*id))
        .cloned()
        .collect();
    unreached.sort();
    unreached.dedup();
    Some(Reach {
        nodes: nodes.len(),
        returned: nodes.len() - unreached.len(),
        unreached,
        calls: r.named,
        unrecorded: r.unnamed,
    })
}

/// `YYYY-MM-DD`, UTC, for a timestamp the writer took from the system clock.
pub(crate) fn day(unix_seconds: u64) -> String {
    let (y, m, d) = crate::dates::civil_from_days((unix_seconds / 86_400) as i64);
    format!("{y:04}-{m:02}-{d:02}")
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The prose: a sentence on what exists, then the table, then the findings.
///
/// The findings are the point. A table is a report; *every retrieve was served degraded* is a
/// statement about the corpus that nobody could make before the record existed.
pub(crate) fn render(c: &Consumption) -> String {
    let mut out = String::new();
    let config = ".yidam/config.toml";

    if !c.present && c.folded == 0 {
        if c.declared {
            let _ = write!(
                out,
                "Nothing recorded yet: `[serve] record` is declared in {config}, and no server \
                 has opened {} since.\n  This is not a corpus nobody asked — no server was \
                 running here to be asked.\n",
                c.path
            );
        } else {
            let _ = write!(
                out,
                "Nothing recorded: this corpus does not declare `[serve] record`, and {} does \
                 not exist.\n  That says nothing about whether it was read — no server here was \
                 keeping a record.\n  To keep one, add `[serve]` with `record = true` to \
                 {config} and gitignore `.yidam/record/`.\n",
                c.path
            );
        }
        return out;
    }

    if !c.present {
        let _ = write!(
            out,
            "{} is not here; this is what was folded into {} before it went.\n\n",
            c.path,
            fold::COMMITTED
        );
    }

    if !c.declared {
        let _ = write!(
            out,
            "`[serve] record` is not declared in {config} now; this is what was recorded while \
             it was.\n\n"
        );
    }

    if c.calls == 0 {
        let _ = writeln!(
            out,
            "0 calls recorded. A server kept {} and was asked nothing.",
            c.path
        );
        if c.unreadable > 0 {
            let _ = writeln!(
                out,
                "{} could not be read and {} not counted.",
                plural(c.unreadable, "line", "lines"),
                if c.unreadable == 1 { "is" } else { "are" }
            );
        }
        return out;
    }

    let span = match (c.first_at, c.last_at) {
        (Some(a), Some(b)) if day(a) == day(b) => format!(", {}", day(a)),
        (Some(a), Some(b)) => format!(", {} → {}", day(a), day(b)),
        _ => String::new(),
    };
    let split = match (c.folded, c.calls - c.folded) {
        (0, _) => String::new(),
        (_, 0) => format!(" — all folded into {}", fold::COMMITTED),
        (folded, rest) => format!(
            " — {folded} folded into {}, {rest} in {} since",
            fold::COMMITTED,
            c.path
        ),
    };
    let _ = write!(
        out,
        "{} over {}{span}{split}\n\n",
        plural(c.calls, "call", "calls"),
        plural(c.commits, "commit", "commits"),
    );

    let width = c
        .tools
        .iter()
        .map(|t| t.tool.len())
        .max()
        .unwrap_or(0)
        .max("tool".len());
    let _ = writeln!(
        out,
        "{:<width$}  {:>6}  {:>6}  {:>6}  {:>8}  {:>7}",
        "tool", "calls", "errors", "empty", "degraded", "p50"
    );
    for t in &c.tools {
        let degraded = t.degraded.map_or("—".to_string(), |d| d.to_string());
        let p50 = t.p50_ms.map_or("—".to_string(), |ms| format!("{ms}ms"));
        let _ = writeln!(
            out,
            "{:<width$}  {:>6}  {:>6}  {:>6}  {:>8}  {:>7}",
            t.tool, t.calls, t.errors, t.empty, degraded, p50
        );
    }
    out.push('\n');

    for line in findings(c) {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// The sentences below the table, one per question the record answers.
fn findings(c: &Consumption) -> Vec<String> {
    let mut out = Vec::new();

    if c.empty == 0 {
        out.push("No call that answered came back empty.".to_string());
    } else {
        out.push(format!(
            "{} returned nothing, across {}.",
            plural(c.empty, "call", "calls"),
            plural(c.empty_questions, "distinct question", "distinct questions")
        ));
    }

    for t in &c.tools {
        let Some(degraded) = t.degraded else { continue };
        if degraded == 0 {
            continue;
        }
        if degraded == t.reported_degraded {
            out.push(format!(
                "Every {} was served degraded — this corpus has never answered it from semantic \
                 search.",
                t.tool
            ));
        } else {
            out.push(format!(
                "{degraded} of {} {} calls were served degraded.",
                t.reported_degraded, t.tool
            ));
        }
    }

    let acted: Vec<String> = c
        .tools
        .iter()
        .filter(|t| t.tier.as_deref() == Some("act"))
        .map(|t| format!("{} {}", t.tool, plural(t.calls, "time", "times")))
        .collect();
    if acted.is_empty() {
        out.push("Nothing acted on a clock: no `act`-tier tool was called.".to_string());
    } else {
        out.push(format!("Acted through this surface: {}.", acted.join(", ")));
    }

    if !c.never_called.is_empty() {
        out.push(format!(
            "{} of the contract's {} never called: {}.",
            c.never_called.len(),
            plural(
                c.never_called.len() + c.tools.iter().filter(|t| t.tier.is_some()).count(),
                "tool was",
                "tools were"
            ),
            c.never_called.join(", ")
        ));
    }

    if let Some(r) = &c.reach {
        out.push(reach_sentence(r));
    } else if c
        .tools
        .iter()
        .any(|t| t.tool == "retrieve" && t.calls > t.errors)
    {
        out.push(
            "No retrieve line names the nodes it returned — the record predates `node_ids`, so \
             which nodes were never returned cannot be said."
                .to_string(),
        );
    }

    if c.errors > 0 {
        out.push(format!(
            "{} refused.",
            plural(c.errors, "call was", "calls were")
        ));
    }
    if c.unreadable > 0 {
        out.push(format!(
            "{} could not be read and {} in no count above.",
            plural(c.unreadable, "line", "lines"),
            if c.unreadable == 1 { "is" } else { "are" }
        ));
    }
    out
}

/// How many ids the prose names before it says how many more. The JSON carries all of them.
const NAMED: usize = 10;

fn reach_sentence(r: &Reach) -> String {
    let mut s = if r.nodes == 0 {
        "This corpus has no nodes for retrieve to have returned.".to_string()
    } else if r.unreached.is_empty() && r.nodes == 1 {
        "This corpus's one node has been returned by retrieve.".to_string()
    } else if r.unreached.is_empty() {
        format!(
            "Every one of this corpus's {} has been returned by retrieve at least once.",
            plural(r.nodes, "node", "nodes")
        )
    } else {
        let mut named = r.unreached[..r.unreached.len().min(NAMED)].join(", ");
        if r.unreached.len() > NAMED {
            let _ = write!(named, ", and {} more", r.unreached.len() - NAMED);
        }
        format!(
            "{} of this corpus's {} {} never returned by retrieve: {named}.",
            r.unreached.len(),
            plural(r.nodes, "node", "nodes"),
            if r.unreached.len() == 1 {
                "was"
            } else {
                "were"
            },
        )
    };
    if r.unrecorded > 0 {
        let _ = write!(
            s,
            " Counted over {}; {} `node_ids` and {} in no count here.",
            plural(r.calls, "retrieve call", "retrieve calls"),
            plural(r.unrecorded, "earlier one predates", "earlier ones predate"),
            if r.unrecorded == 1 { "is" } else { "are" }
        );
    }
    s
}

/// This corpus's own node ids, spelled as `serve` spells them in `retrieve`'s `id`.
///
/// Through the loader `serve` uses, so an id here and an id in a record line are the same
/// string for the same node — a second spelling would put every node in `unreached`.
fn corpus_ids(root: &Path) -> Result<Vec<String>> {
    let model = crate::model::load_domain_model(root)?;
    Ok(crate::model::corpus_nodes(&model)
        .into_iter()
        .map(|n| n.id)
        .collect())
}

/// The record file's text, or `None` where there is no file.
pub(crate) fn text(root: &Path) -> Result<Option<String>> {
    let path = root.join(PATH);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => anyhow::bail!("reading {} ({e})", path.display()),
    }
}

/// `yidam record`: read the consumption record and say what it holds. Never gates.
pub fn record(root: Option<&Path>, format: Format) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    let declared = crate::config::Config::at(&root).strict()?.serve.record;
    let text = text(&root)?;
    let contract = crate::cmd::serve::tools::contract_tools();
    // Only over a record there is: an absent one reports nothing about nodes, and loading
    // the corpus to say so would be the slowest way to print two sentences.
    let folded = fold::load(&root)?;
    let nodes = match (&text, &folded) {
        (None, None) => Vec::new(),
        _ => corpus_ids(&root)?,
    };
    let report = Report {
        consumption: read_folded(
            folded.as_ref(),
            text.as_deref(),
            key::Key::load(&root)?.as_ref(),
            declared,
            &contract,
            &nodes,
        ),
    };
    crate::report::finish(&root, format, report, |r| {
        print!("{}", render(&r.consumption))
    })
}

/// `yidam record`'s arguments (#1629).
///
/// Whether the invocation folds or only reports was an `if` in the binary. It is
/// [`RecordArgs::act`] now, so a unit test can hold it.
#[derive(clap::Args, Debug)]
pub struct RecordArgs {
    /// Commit the file's new lines into `.yidam/consumption.json` as a `refresh:` commit
    #[arg(long)]
    fold: bool,
    /// List the recorded calls that returned this node or asked for it, and count the ones that
    /// cannot be told
    #[arg(long, value_name = "ID", conflicts_with = "fold")]
    node: Option<String>,
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

/// What `yidam record`'s flags ask for, decided before anything is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Act {
    /// Read the record and report on it. Writes nothing.
    Report,
    /// `--fold`: commit the record's new lines, then report on both ([`fold::fold`]).
    Fold,
    /// `--node`: search the file for one node ([`by_node::node`]). Writes nothing.
    Node(String),
}

impl RecordArgs {
    /// The act these flags select. Reads nothing.
    pub(crate) fn act(&self) -> Act {
        match &self.node {
            Some(id) => Act::Node(id.clone()),
            None if self.fold => Act::Fold,
            None => Act::Report,
        }
    }

    /// Run `yidam record` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.act() {
            Act::Fold => fold::fold(self.root.as_deref(), self.format.value),
            Act::Node(id) => by_node::node(self.root.as_deref(), &id, self.format.value),
            Act::Report => record(self.root.as_deref(), self.format.value),
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::{Act, RecordArgs};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: RecordArgs,
    }

    fn parse(argv: &[&str]) -> RecordArgs {
        Harness::try_parse_from(std::iter::once("record").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn no_flag_only_reports() {
        assert_eq!(parse(&[]).act(), Act::Report);
    }

    #[test]
    fn fold_folds() {
        assert_eq!(parse(&["--fold"]).act(), Act::Fold);
    }

    #[test]
    fn node_searches_and_does_not_fold() {
        assert_eq!(
            parse(&["--node", "concept/a"]).act(),
            Act::Node("concept/a".to_string())
        );
        let both = ["record", "--node", "concept/a", "--fold"];
        assert!(Harness::try_parse_from(both).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract() -> Vec<(String, String)> {
        [
            ("retrieve", "core"),
            ("get_node", "core"),
            ("neighbors", "graph"),
            ("cycle", "act"),
        ]
        .into_iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect()
    }

    fn line(tool: &str) -> String {
        format!(
            r#"{{"at":1758758400,"commit":"abc1234","tool":"{tool}","args_digest":"sha256:{tool}","outcome":"ok","results":1,"degraded":null,"rejected":null,"ms":5}}"#
        )
    }

    /// Absent and empty are different findings, and neither is a table of zeros.
    #[test]
    fn an_absent_file_is_not_an_empty_one() {
        let absent = read(None, false, &contract(), &[]);
        assert!(!absent.present);
        let text = render(&absent);
        assert!(text.starts_with("Nothing recorded:"), "{text}");
        assert!(!text.contains("0 calls"), "{text}");
        assert!(
            !text.contains("degraded"),
            "no table over a file that does not exist: {text}"
        );

        let declared = render(&read(None, true, &contract(), &[]));
        assert!(declared.starts_with("Nothing recorded yet:"), "{declared}");

        let empty = read(Some(""), true, &contract(), &[]);
        assert!(empty.present);
        let text = render(&empty);
        assert!(text.starts_with("0 calls recorded."), "{text}");
    }

    /// N recorded calls are reported as N.
    #[test]
    fn every_line_is_counted_once() {
        let text = [line("retrieve"), line("retrieve"), line("get_node")].join("\n");
        let c = read(Some(&text), true, &contract(), &[]);
        assert_eq!(c.calls, 3);
        assert_eq!(c.unreadable, 0);
        assert_eq!(c.tools.iter().map(|t| t.calls).sum::<usize>(), 3);
        assert_eq!(c.tools[0].tool, "retrieve", "busiest first");
        assert_eq!(c.never_called, ["neighbors", "cycle"]);
        assert!(render(&c).starts_with("3 calls over 1 commit, 2025-09-25\n"));
    }

    /// A line from a writer with fewer keys is read as far as it goes, and a torn one is
    /// counted rather than dropped.
    #[test]
    fn an_older_or_torn_line_does_not_crash_the_reader() {
        let text = [
            r#"{"tool":"retrieve","outcome":"ok","results":0}"#.to_string(),
            line("get_node"),
            r#"{"at":1758758400,"tool":"retr"#.to_string(),
            r#"["not","an","object"]"#.to_string(),
        ]
        .join("\n");
        let c = read(Some(&text), true, &contract(), &[]);
        assert_eq!(c.calls, 2);
        assert_eq!(c.unreadable, 2);
        // No `rejected` key: an answer with no rows, from a writer too old to say more.
        assert_eq!(c.empty, 1);
        // No digest: counted as an empty call, and as no question anyone could name.
        assert_eq!(c.empty_questions, 0);
        let retrieve = c.tools.iter().find(|t| t.tool == "retrieve").unwrap();
        assert_eq!(retrieve.p50_ms, None);
        assert_eq!(retrieve.degraded, None);
        assert!(render(&c).contains("2 lines could not be read"));
    }

    /// A rejection is not an absence, and a refusal is not an answer.
    #[test]
    fn empty_counts_only_answers_with_no_rows() {
        let text = [
            line("retrieve").replace(r#""results":1"#, r#""results":0"#),
            line("retrieve")
                .replace(r#""results":1"#, r#""results":0"#)
                .replace(r#""rejected":null"#, r#""rejected":true"#),
            line("retrieve")
                .replace(r#""outcome":"ok""#, r#""outcome":"error""#)
                .replace(r#""results":1"#, r#""results":null"#),
        ]
        .join("\n");
        let c = read(Some(&text), true, &contract(), &[]);
        assert_eq!(c.empty, 1);
        assert_eq!(c.errors, 1);
        assert_eq!(c.empty_questions, 1);
    }

    /// Every call degraded is a sentence; some is a fraction; a tool with no degraded path is
    /// neither.
    #[test]
    fn degraded_is_null_where_never_reported() {
        let all = [
            line("retrieve").replace(r#""degraded":null"#, r#""degraded":true"#),
            line("retrieve").replace(r#""degraded":null"#, r#""degraded":true"#),
            line("get_node"),
        ]
        .join("\n");
        let c = read(Some(&all), true, &contract(), &[]);
        let retrieve = c.tools.iter().find(|t| t.tool == "retrieve").unwrap();
        assert_eq!(retrieve.degraded, Some(2));
        assert_eq!(retrieve.reported_degraded, 2);
        let get_node = c.tools.iter().find(|t| t.tool == "get_node").unwrap();
        assert_eq!(get_node.degraded, None);
        assert!(render(&c).contains("Every retrieve was served degraded"));

        let some = all.replacen(r#""degraded":true"#, r#""degraded":false"#, 1);
        let text = render(&read(Some(&some), true, &contract(), &[]));
        assert!(
            text.contains("1 of 2 retrieve calls were served degraded."),
            "{text}"
        );
        assert!(!text.contains("Every retrieve"), "{text}");
    }

    /// The `act` tier is read from the contract, not from a list of names here.
    #[test]
    fn a_clock_is_acted_on_only_through_the_act_tier() {
        let none = render(&read(Some(&line("retrieve")), true, &contract(), &[]));
        assert!(none.contains("Nothing acted on a clock"), "{none}");
        let acted = render(&read(Some(&line("cycle")), true, &contract(), &[]));
        assert!(
            acted.contains("Acted through this surface: cycle 1 time."),
            "{acted}"
        );
    }

    #[test]
    fn a_median_takes_the_lower_middle() {
        let text = [3, 1, 4, 2]
            .iter()
            .map(|ms| line("get_node").replace(r#""ms":5"#, &format!(r#""ms":{ms}"#)))
            .collect::<Vec<_>>()
            .join("\n");
        let c = read(Some(&text), true, &contract(), &[]);
        assert_eq!(c.tools[0].p50_ms, Some(2));
    }

    fn ids(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn retrieved(ids: &str) -> String {
        line("retrieve").replace(r#""ms":5"#, &format!(r#""ms":5,"node_ids":{ids}"#))
    }

    /// The complement #719 led with: corpus nodes no recorded call returned (#1020).
    #[test]
    fn a_node_no_retrieve_returned_is_unreached() {
        let text = [
            retrieved(r#"["concept/a","concept/b"]"#),
            retrieved(r#"["concept/b","dep::concept/z"]"#),
            line("get_node"),
        ]
        .join("\n");
        let corpus = ids(&["concept/a", "concept/b", "concept/c", "concept/d"]);
        let c = read(Some(&text), true, &contract(), &corpus);
        let r = c.reach.as_ref().expect("two lines name their nodes");
        assert_eq!(r.nodes, 4);
        assert_eq!(r.returned, 2, "a dependency's node is not this corpus's");
        assert_eq!(r.unreached, ["concept/c", "concept/d"]);
        assert_eq!((r.calls, r.unrecorded), (2, 0));
        let text = render(&c);
        assert!(
            text.contains(
                "2 of this corpus's 4 nodes were never returned by retrieve: concept/c, concept/d."
            ),
            "{text}"
        );
    }

    /// An older writer's line has no ids, and a record of only those cannot say what was
    /// never returned — which is not the same as saying everything was.
    #[test]
    fn a_record_without_ids_cannot_name_the_unreached() {
        let corpus = ids(&["concept/a"]);
        let c = read(Some(&line("retrieve")), true, &contract(), &corpus);
        assert!(c.reach.is_none());
        let text = render(&c);
        assert!(text.contains("the record predates `node_ids`"), "{text}");
        assert!(!text.contains("never returned by retrieve:"), "{text}");

        // A mixed record counts what it can and says what it could not.
        let mixed = [line("retrieve"), retrieved(r#"["concept/a"]"#)].join("\n");
        let c = read(Some(&mixed), true, &contract(), &corpus);
        let r = c.reach.as_ref().unwrap();
        assert_eq!((r.calls, r.unrecorded), (1, 1));
        let text = render(&c);
        assert!(
            text.contains("Counted over 1 retrieve call; 1 earlier one predates"),
            "{text}"
        );
    }

    /// The prose names ten and counts the rest; the report carries every one.
    #[test]
    fn a_long_unreached_list_is_cut_in_prose_only() {
        let corpus: Vec<String> = (0..13).map(|i| format!("concept/n{i:02}")).collect();
        let c = read(Some(&retrieved("[]")), true, &contract(), &corpus);
        assert_eq!(c.reach.as_ref().unwrap().unreached.len(), 13);
        assert!(render(&c).contains("concept/n09, and 3 more."));
    }

    /// A record that outlived its declaration is still read, and says so.
    #[test]
    fn an_undeclared_record_is_read_and_flagged() {
        let text = render(&read(Some(&line("retrieve")), false, &contract(), &[]));
        assert!(
            text.starts_with("`[serve] record` is not declared"),
            "{text}"
        );
        assert!(text.contains("1 call over 1 commit"), "{text}");
    }

    /// A fold over the first two lines, as `--fold` would have committed it.
    fn folded_over(text: &str, upto: usize) -> fold::Folded {
        let mut f = fold::Folded::default();
        let to = fold::Counted::Now(fold::Upto { bytes: upto as u64 });
        f.sources.insert(fold::source_of(text).unwrap(), to);
        f.tally = Tally::of_text(&text[..upto]);
        f
    }

    /// The report before a fold and after it is the same report, but for the split it states.
    #[test]
    fn a_fold_moves_calls_and_does_not_change_them() {
        let text = [line("retrieve"), line("retrieve"), line("get_node")].join("\n") + "\n";
        let before = read(Some(&text), true, &contract(), &[]);
        let upto = 2 * (line("retrieve").len() + 1);
        let after = read_folded(
            Some(&folded_over(&text, upto)),
            Some(&text),
            None,
            true,
            &contract(),
            &[],
        );
        assert_eq!((after.calls, after.folded), (3, 2));
        assert_eq!(
            serde_json::to_value(Consumption { folded: 0, ..after }).unwrap(),
            serde_json::to_value(before).unwrap()
        );
    }

    /// The prose states the split, and a file gone after a fold reads from the history.
    #[test]
    fn a_folded_record_says_where_its_calls_are() {
        let text = [line("retrieve"), line("retrieve"), line("get_node")].join("\n") + "\n";
        let upto = 2 * (line("retrieve").len() + 1);
        let f = folded_over(&text, upto);
        let both = render(&read_folded(
            Some(&f),
            Some(&text),
            None,
            true,
            &contract(),
            &[],
        ));
        assert!(
            both.contains(
                "3 calls over 1 commit, 2025-09-25 — 2 folded into .yidam/consumption.json, 1 in"
            ),
            "{both}"
        );

        let gone = render(&read_folded(Some(&f), None, None, true, &contract(), &[]));
        assert!(
            gone.starts_with(".yidam/record/calls.jsonl is not here"),
            "{gone}"
        );
        assert!(gone.contains("2 calls over 1 commit"), "{gone}");
        assert!(gone.contains("all folded into"), "{gone}");
    }

    /// #1637: the ids `record` holds a consumption record against are the ids every reader
    /// has, so a call naming `c/b/x` is a call about a node there is, and not about `b/x`.
    #[test]
    fn the_corpus_ids_name_a_nested_node_by_its_whole_path() {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::model::nested_fixture::stage(tmp.path());
        assert_eq!(
            corpus_ids(tmp.path()).unwrap(),
            crate::model::nested_fixture::IDS
        );
    }
}
