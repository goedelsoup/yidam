//! `--format github` and `--format sarif`: a gate's findings where a forge renders them (#2540).
//!
//! `lint` and `graph-check` each reduce their report to a [`Run`], and the two renderers here
//! read nothing else. A forge that reads another file gets another renderer over the same
//! [`Run`].
//!
//! **Neither format is the report contract.** [`crate::report::FORMAT_VERSION`] covers
//! `--format json` alone. SARIF is versioned by its own standard, and a workflow command by the
//! GitHub runner that parses it. A consumer that wants a verdict reads the JSON.
//!
//! **Corpus text is hostile here and nowhere else.** The runner reads a step's output line by
//! line and executes what looks like a command, so a node that quotes `::error::` on a line of
//! its own would issue one. The runner takes two spellings. `::name …::` counts only at the
//! start of a line, leading whitespace aside, and `##[name]` counts anywhere in one. So corpus
//! text is escaped inside a command ([`escape_data`], [`escape_property`]) and defused in the
//! lines beside them ([`log_text`]).

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use crate::report::{CouldNotRun, GateFailed};

/// Output format for a gate whose findings a forge can render.
///
/// The first two are [`crate::report::Format`]'s. The others are on the two gates alone, so
/// the forty commands that have no findings do not offer them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum GateFormat {
    /// Human-readable prose
    #[default]
    Text,
    /// The machine-readable report contract (RFC-0016)
    Json,
    /// One line per finding for the job log, then a GitHub Actions annotation for each
    Github,
    /// SARIF 2.1.0, for a code-scanning upload
    Sarif,
}

impl GateFormat {
    pub fn is_json(self) -> bool {
        matches!(self, Self::Json)
    }

    /// Whether this module renders it.
    pub fn is_annotated(self) -> bool {
        matches!(self, Self::Github | Self::Sarif)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Json => "json",
            Self::Github => "github",
            Self::Sarif => "sarif",
        }
    }
}

/// How loudly a forge shows a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    Error,
    Warning,
    Notice,
}

impl Level {
    /// From the wire severity a report carries.
    pub(crate) fn of_severity(severity: &str) -> Self {
        match severity {
            "error" => Self::Error,
            "warn" => Self::Warning,
            _ => Self::Notice,
        }
    }

    /// The workflow command's name, and the word the job log opens a finding with.
    fn github(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Notice => "notice",
        }
    }

    fn sarif(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Notice => "note",
        }
    }
}

/// A check, as a forge lists it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rule {
    pub id: &'static str,
    pub title: &'static str,
    pub rationale: &'static str,
    pub level: Level,
}

/// One finding, placed.
#[derive(Debug, Clone)]
pub(crate) struct Finding {
    /// A [`Rule::id`] in the same [`Run`].
    pub rule: &'static str,
    pub level: Level,
    /// The committed baseline already records it, and it has not expired. Never
    /// [`Level::Error`]: a reviewer must not read inherited debt as this change's.
    pub baselined: bool,
    /// What the finding is about, as the report names it: a path, a commit or a branch.
    pub node: String,
    /// The file to put it on, relative to the top of the git work tree. `None` where the
    /// finding is not about a file that is here.
    pub path: Option<String>,
    pub line: Option<usize>,
    pub detail: String,
}

/// One gate's answer, ready to render.
#[derive(Debug)]
pub(crate) struct Run {
    /// The subcommand.
    pub gate: &'static str,
    pub rules: Vec<Rule>,
    pub findings: Vec<Finding>,
    /// Lines for the job log that are about no one finding.
    pub notes: Vec<String>,
    /// The last line, and the error's text where the gate failed.
    pub verdict: String,
    pub passed: bool,
}

/// Places a report's nodes in the git work tree its corpus is in.
pub(crate) struct Placer<'a> {
    root: &'a Path,
    prefix: String,
}

impl<'a> Placer<'a> {
    pub(crate) fn new(root: &'a Path) -> Self {
        // A corpus may sit below the top of its repository, and a forge reads a path from the
        // top. Outside git there is no top, and the corpus root is the best answer.
        let prefix = crate::git::Git::new(root)
            .args(["rev-parse", "--show-prefix"])
            .try_run()
            .unwrap_or_default();
        Self { root, prefix }
    }

    /// The file `file` names, or `None` where it names a commit, a branch, a directory or
    /// something deleted.
    pub(crate) fn place(&self, file: &str) -> Option<String> {
        self.root
            .join(file)
            .is_file()
            .then(|| format!("{}{file}", self.prefix))
    }
}

/// Render what `run` found and answer with the gate's verdict, or report why there is none.
///
/// The exit code is the text route's: 1 for a failed gate, 2 for a gate that could not run.
pub(crate) fn finish(format: GateFormat, run: impl FnOnce() -> Result<Run>) -> Result<()> {
    reported(format, || {
        let run = run()?;
        match format {
            GateFormat::Sarif => println!("{}", serde_json::to_string_pretty(&sarif(&run))?),
            _ => print!("{}", github(&run)),
        }
        match (run.passed, format) {
            (true, _) => Ok(()),
            // Stdout is the SARIF file, so the verdict goes where the JSON route's does.
            (false, GateFormat::Sarif) => Err(GateFailed::saying(run.verdict).into()),
            (false, _) => crate::report::verdict(false),
        }
    })
}

/// Under `github`, turn an error into an annotation. A gate that could not run fails the step
/// too, and its message can quote the file that would not load.
pub(crate) fn reported(format: GateFormat, run: impl FnOnce() -> Result<()>) -> Result<()> {
    match run() {
        Err(e) if format == GateFormat::Github && !crate::report::already_reported(&e) => {
            println!(
                "{}",
                command(Level::Error, None, None, "yidam", &format!("{e:?}"))
            );
            match crate::report::exit_code(&e) {
                1 => crate::report::verdict(false),
                _ => Err(CouldNotRun.into()),
            }
        }
        other => other,
    }
}

// ── GitHub Actions ───────────────────────────────────────────────────────────

/// How many annotations of one level GitHub keeps from one step. The rest reach the log only.
///
/// GitHub documents ten errors and ten warnings (<https://docs.github.com/en/rest/checks/runs>).
/// The runner applies the same ten to notices (`_maxCountPerIssueType` in its
/// `ExecutionContext.cs`), which the documentation does not say.
const SHOWN_PER_LEVEL: usize = 10;

/// The job log's lines, then one workflow command per finding in a folded group.
///
/// The runner prints a command's message without its file, so the commands alone are not a
/// readable log.
fn github(run: &Run) -> String {
    let mut out = String::new();
    for note in &run.notes {
        let _ = writeln!(out, "{}", log_text(note));
    }
    // GitHub keeps the first ten, so what this change did comes before what it inherited.
    let mut findings: Vec<&Finding> = run.findings.iter().collect();
    findings.sort_by_key(|f| (f.level, f.baselined));
    for f in &findings {
        let standing = match f.baselined {
            true => "baselined",
            false => f.level.github(),
        };
        let at = match (&f.path, f.line) {
            (Some(p), Some(l)) => format!("{p}:{l}"),
            (Some(p), None) => p.clone(),
            (None, _) => f.node.clone(),
        };
        let line = log_text(&format!("{at}: {}", f.detail));
        let _ = writeln!(out, "{standing} [{}] {line}", f.rule);
    }

    let over = over_the_limit(&findings);
    if let Some(said) = &over {
        let _ = writeln!(out, "{}: {said}", run.gate);
    }
    if !findings.is_empty() {
        let _ = writeln!(
            out,
            "::group::yidam {}: {} annotation(s), each with its check's rationale",
            run.gate,
            findings.len()
        );
        // Before every finding, so the limit cannot drop the line that reports it.
        if let Some(said) = &over {
            let title = format!("yidam {}: not every finding is shown", run.gate);
            let _ = writeln!(out, "{}", command(Level::Notice, None, None, &title, said));
        }
        for f in &findings {
            let _ = writeln!(out, "{}", annotation(run, f));
        }
        let _ = writeln!(out, "::endgroup::");
    }
    let _ = writeln!(out, "{}", log_text(&run.verdict));
    out
}

/// What to say where a level holds more findings than GitHub keeps, or `None`.
fn over_the_limit(findings: &[&Finding]) -> Option<String> {
    let count = |level| findings.iter().filter(|f| f.level == level).count();
    let (errors, warnings, notices) = (
        count(Level::Error),
        count(Level::Warning),
        count(Level::Notice),
    );
    if errors.max(warnings).max(notices) <= SHOWN_PER_LEVEL {
        return None;
    }
    // This line is a notice itself, so it takes one of theirs.
    let shown = |n: usize, room: usize| format!("{} of {n}", n.min(room));
    Some(format!(
        "GitHub keeps at most {SHOWN_PER_LEVEL} annotations of each level from one step. \
         Annotated here: {} error(s), {} warning(s), {} notice(s). Every finding is in this \
         step's log.",
        shown(errors, SHOWN_PER_LEVEL),
        shown(warnings, SHOWN_PER_LEVEL),
        shown(notices, SHOWN_PER_LEVEL - 1),
    ))
}

fn annotation(run: &Run, f: &Finding) -> String {
    let rule = run.rules.iter().find(|r| r.id == f.rule);
    let mut title = f.rule.to_string();
    if f.baselined {
        title.push_str(" (already in the baseline)");
    }
    let mut message = subject(f);
    if let Some(rule) = rule {
        let _ = write!(title, ": {}", rule.title);
        let _ = write!(message, "\n\n{}", rule.rationale);
    }
    command(f.level, f.path.as_deref(), f.line, &title, &message)
}

/// A finding's text where the forge shows no file beside it: what it is about comes first.
fn subject(f: &Finding) -> String {
    match f.path {
        Some(_) => f.detail.clone(),
        None => format!("{}: {}", f.node, f.detail),
    }
}

fn command(
    level: Level,
    path: Option<&str>,
    line: Option<usize>,
    title: &str,
    message: &str,
) -> String {
    let mut out = format!("::{} ", level.github());
    if let Some(p) = path {
        let _ = write!(out, "file={},", escape_property(p));
        if let Some(l) = line {
            let _ = write!(out, "line={l},");
        }
    }
    let _ = write!(
        out,
        "title={}::{}",
        escape_property(title),
        escape_data(message)
    );
    out
}

/// A command's message, escaped as `@actions/core` does it. GitHub's documentation names the
/// toolkit and does not spell the rules out. The percent sign goes first, or it would escape
/// the escapes.
fn escape_data(s: &str) -> String {
    s.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// A command's property value: [`escape_data`]'s rules, and the two characters that end one.
fn escape_property(s: &str) -> String {
    escape_data(s).replace(':', "%3A").replace(',', "%2C")
}

/// Corpus text for a line of the job log, which the runner must read as text.
///
/// One line in, one line out: a control character is written as its escape. `##[` gets a space,
/// looking back past anything that is not ASCII, because the runner's own search may ignore a
/// zero-width character between the three. The caller opens the line with a word of its own, so
/// `::` never starts one.
fn log_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last = [' '; 2];
    for c in s.chars() {
        if c.is_control() {
            let _ = write!(out, "{}", c.escape_default());
            last = [' '; 2];
            continue;
        }
        if c == '[' && last == ['#', '#'] {
            out.push(' ');
        }
        out.push(c);
        if c.is_ascii() {
            last = [last[1], c];
        }
    }
    out
}

// ── SARIF ────────────────────────────────────────────────────────────────────

/// The run as a SARIF 2.1.0 log.
///
/// A finding on no file is a tool notification and not a result. GitHub's code scanning needs
/// a location on every result, and a commit subject has none to give.
fn sarif(run: &Run) -> Value {
    let rules: Vec<Value> = run
        .rules
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "shortDescription": { "text": r.title },
                "fullDescription": { "text": r.rationale },
                "help": { "text": r.rationale },
                "defaultConfiguration": { "level": r.level.sarif() },
            })
        })
        .collect();
    let index = |f: &Finding| run.rules.iter().position(|r| r.id == f.rule);
    let (placed, unplaced): (Vec<&Finding>, Vec<&Finding>) =
        run.findings.iter().partition(|f| f.path.is_some());

    let results: Vec<Value> = placed
        .iter()
        .map(|f| {
            let uri = uri_path(f.path.as_deref().unwrap_or_default());
            let mut physical = json!({ "artifactLocation": { "uri": uri } });
            if let Some(line) = f.line {
                physical["region"] = json!({ "startLine": line });
            }
            // Every result says whether it is suppressed: a consumer may read silence on one
            // beside an answer on another as unknown.
            let suppressions = match f.baselined {
                true => json!([{
                    "kind": "external",
                    "justification": "Recorded in .yidam/lint-baseline.yml",
                }]),
                false => json!([]),
            };
            let mut result = json!({
                "ruleId": f.rule,
                "level": f.level.sarif(),
                "message": { "text": sarif_text(&f.detail) },
                "locations": [{ "physicalLocation": physical }],
                "suppressions": suppressions,
            });
            if let Some(i) = index(f) {
                result["ruleIndex"] = json!(i);
            }
            result
        })
        .collect();
    let notifications: Vec<Value> = unplaced
        .iter()
        .map(|f| {
            let mut rule = json!({ "id": f.rule });
            if let Some(i) = index(f) {
                rule["index"] = json!(i);
            }
            // A notification has no `suppressions`, so the text says it.
            let standing = match f.baselined {
                true => " (already in the baseline)",
                false => "",
            };
            json!({
                "associatedRule": rule,
                "level": f.level.sarif(),
                "message": { "text": format!("{}{standing}", sarif_text(&subject(f))) },
            })
        })
        .collect();

    json!({
        "$schema": "https://docs.oasis-open.org/sarif/sarif/v2.1.0/errata01/os/schemas/sarif-schema-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": { "driver": {
                "name": "yidam",
                "semanticVersion": env!("CARGO_PKG_VERSION"),
                "informationUri": "https://github.com/goedelsoup/yidam",
                "rules": rules,
            }},
            // Two gates of one tool. GitHub replaces a tool's last upload with its next one
            // unless the category, which is this, differs.
            "automationDetails": { "id": format!("yidam-{}/", run.gate) },
            "invocations": [{
                "executionSuccessful": true,
                "toolExecutionNotifications": notifications,
            }],
            "results": results,
        }],
    })
}

/// Plain message text. SARIF reads `[text](target)` as a link, so the bracket that would close
/// one is escaped as the standard says: corpus text is quoted and never linked.
fn sarif_text(s: &str) -> String {
    s.replace("](", "\\](")
}

/// A slash-separated path as a relative URI reference.
fn uri_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
