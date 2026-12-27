//! `yidam policy` — compile the rules, ask one, and test them.
//!
//! # Why a policy needs a command at all
//!
//! A committed `.rego` file is code a gate runs, and without a way to compile it, ask it, and
//! test it, the only way to learn what a rule does is to trip it — which for the disclosure
//! family means finding out at the moment somebody is trying to publish something.
//!
//! `check` answers *what are the rules and where did they come from*, `eval` answers *what would
//! they say about this*, and `test` answers *do they still say what somebody decided they
//! should*. RFC-0024 argues each; none of them gates anything in this phase.
//!
//! # No repository required
//!
//! Every subcommand works against the compiled-in default when there is no `.yidam/policy/`,
//! and `eval` reads its input from a file or stdin. That is deliberate: a person working out
//! why a push was refused should be able to ask the question without a checkout, and a person
//! writing a rule should be able to try it before committing it.
//!
//! # `--format json` is the report contract, and was not
//!
//! RFC-0024 names its dependency as *"RFC-0001 (the report contract `policy check --format
//! json` emits on)"*, and its definition of done asked for goldens of `check` and `eval`.
//! Neither shipped. All three JSON arms here printed `serde_json::to_string_pretty` directly,
//! so a consumer got the fields and none of the envelope — no `format_version`, no `yidam`
//! block, no `root` — while `--format`'s own help said *the machine-readable contract in this
//! module*.
//!
//! **Nothing caught it for as long as it was true**, and that is the part worth recording.
//! `report_goldens.rs` requires every `--format`-bearing command to have its fields checked,
//! and it discovered those commands by scanning top-level `--help`. clap does not print a
//! group's children's flags, so these four were never in its population (#893). The roster
//! was fixed first; this is what the fix found.
//!
//! The repair is additive. [`crate::report::Envelope`] carries the report `#[serde(flatten)]`,
//! so every key these arms already emitted keeps its place and its spelling — `tests/suite/policy.rs`
//! reads `v["ok"]` and `v["failed"]` and was not touched. What a consumer gains is the three
//! envelope fields it should have had since RFC-0024.
//!
//! `root` is `.` outside a repository rather than absent, which is what [`run`] already
//! resolves for the compiled-in default. A report that named no root would be the one shape a
//! consumer cannot act on.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::Subcommand;

use crate::policy::{Decision, Origin, Policies};
use crate::report::{Format, GateFailed};

#[derive(Debug, Subcommand)]
pub enum PolicyCommand {
    /// Compile every rule and report which decision each comes from
    Check {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Ask one decision about one situation
    Eval {
        /// `family/name` — see `yidam policy check` for the set
        #[arg(long)]
        decision: String,
        /// The decision input, as JSON. Reads stdin when absent
        #[arg(long)]
        input: Option<PathBuf>,
        /// Name every rule that fired, not just the verdict
        #[arg(long)]
        explain: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Ask a decision about this repository, and exit nonzero if it refuses
    ///
    /// The form a workflow calls. `eval` takes a document somebody built; this builds it from
    /// the working tree, so the directories a bundle carries are supplied by the binary that
    /// owns the bundle rather than copied into a shell script.
    Gate {
        /// `family/name` — see `yidam policy check` for the set
        decision: String,
        /// Which computed artifact, for `disclose/derived`
        #[arg(long, value_parser = ["index", "embeddings", "bundle"])]
        kind: Option<String>,
        /// This repository is publicly readable, for `disclose/at_rest`
        ///
        /// Absent means private, which refuses nothing. In CI this is
        /// `github.event.repository.private`, which the runner already has — no API call, so
        /// the job stays hermetic.
        #[arg(long)]
        public: bool,
        /// Accept a bundle whose manifest says `uncommitted: true`, for `--kind bundle`
        ///
        /// `.yidam/bundle.yiz` is refused otherwise, where it is there: the commit it names does
        /// not hold its contents.
        #[arg(long, requires = "kind")]
        allow_uncommitted: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Run every `test_*` rule in every `*_test.rego`
    Test {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

pub fn run(root: Option<&std::path::Path>, sub: PolicyCommand) -> Result<()> {
    // `unwrap_or_else` rather than `require_yidam_repo`: the compiled-in default is a complete
    // rule set, so every subcommand has something to answer with outside a repository. That
    // tolerance belongs to the *inferred* root only — a named `--root` holding no corpus is a
    // typo rather than a place to answer from, and swallowing its refusal here would answer
    // about the working directory the caller was explicitly not asking about (#1000).
    let root = match root {
        Some(_) => crate::paths::resolve_root(root)?,
        None => crate::paths::resolve_root(None).unwrap_or_else(|_| PathBuf::from(".")),
    };
    crate::paths::corpus_is_optional();
    match sub {
        PolicyCommand::Check { format } => check(&root, format),
        PolicyCommand::Eval {
            decision,
            input,
            explain,
            format,
        } => eval(&root, &decision, input.as_deref(), explain, format),
        PolicyCommand::Gate {
            decision,
            kind,
            public,
            allow_uncommitted,
            format,
        } => gate(
            &root,
            &decision,
            kind.as_deref(),
            public,
            allow_uncommitted,
            format,
        ),
        PolicyCommand::Test { format } => test(&root, format),
    }
}

/// Ask a decision about this repository and exit nonzero if it refuses.
///
/// Requires a repository, unlike every other subcommand here: there is nothing to build an
/// input from without one, and answering about an empty directory would be a pass that meant
/// nothing.
fn gate(
    root: &Path,
    decision: &str,
    kind: Option<&str>,
    public: bool,
    allow_uncommitted: bool,
    format: Format,
) -> Result<()> {
    crate::paths::require_yidam_repo(root)?;
    let of_bundle = decision == "disclose/derived" && kind == Some("bundle");
    if allow_uncommitted && !of_bundle {
        anyhow::bail!(
            "`--allow-uncommitted` is about a bundle — use it with `disclose/derived --kind bundle`"
        );
    }
    // A line it cannot apply refuses, `disclose/at_rest` included: read as "nothing declared",
    // the material it was meant to name would sit in a public repository with this job green.
    let declared =
        crate::vault::read_private_paths(root).with_context(|| format!("{decision} refused"))?;

    let doc = match decision {
        "disclose/at_rest" => crate::policy::input::at_rest(root, &declared, !public),
        "disclose/record" => anyhow::bail!(
            "`disclose/record` is about one artifact and this asks about the repository. \
             `yidam vault push` applies it to every record the catalog names"
        ),
        "disclose/derived" => {
            let kind = kind.context(
                "`disclose/derived` is about one computed artifact — pass `--kind index`,                  `--kind embeddings` or `--kind bundle`",
            )?;
            let d = crate::vault::Derived::ALL
                .into_iter()
                .find(|d| d.kind() == kind)
                .with_context(|| format!("`{kind}` is not an artifact this repository computes"))?;
            crate::policy::input::derived(root, d, &declared)
        }
        other => anyhow::bail!("`{other}` is not a decision this binary asks about"),
    };

    let mut policies = Policies::load(root)?;
    let mut verdict = policies.decide(decision, &doc)?;
    let by_rule = !verdict.allow;
    if of_bundle && !allow_uncommitted {
        if let Some(msg) = crate::cmd::bundle::refuse_uncommitted(root) {
            verdict.allow = false;
            verdict.deny.push(crate::policy::Denial {
                rule: "uncommitted-bundle".to_string(),
                msg,
            });
        }
    }
    render(root, decision, &verdict, true, format)?;
    if !verdict.allow && !by_rule {
        return Err(GateFailed::saying(format!(
            "{decision} refused. `--allow-uncommitted` accepts this bundle as it is"
        ))
        .into());
    }
    if !verdict.allow {
        return Err(GateFailed::saying(format!(
            "{decision} refused. The rule is `.yidam/policy/` or the default this binary \
             carries; `yidam policy check` says which"
        ))
        .into());
    }
    Ok(())
}

/// What the rules are, where each came from, and whether any of them names a builtin this build
/// does not carry.
fn check(root: &Path, format: Format) -> Result<()> {
    let policies = Policies::load(root)?;
    let disallowed = policies.disallowed_builtins()?;

    let overridden: Vec<(&str, &Origin)> =
        policies.origins().filter(|(_, o)| o.is_local()).collect();

    if format.is_json() {
        let rows: Vec<serde_json::Value> = policies
            .origins()
            .map(|(d, o)| {
                serde_json::json!({
                    "decision": d,
                    "origin": if o.is_local() { "local" } else { "inherited" },
                    "source": match o {
                        Origin::Local(p) => Some(p.to_string_lossy().to_string()),
                        Origin::Inherited => None,
                    },
                })
            })
            .collect();
        let out = serde_json::json!({
            "decisions": rows,
            "disallowed_builtins": disallowed.iter()
                .map(|(p, c)| serde_json::json!({"policy": p, "call": c}))
                .collect::<Vec<_>>(),
            "ok": disallowed.is_empty(),
        });
        crate::report::emit(root, out)?;
    } else {
        println!("Decisions");
        for (decision, origin) in policies.origins() {
            match origin {
                Origin::Inherited => println!("  {decision:<22} inherited"),
                Origin::Local(p) => println!("  {decision:<22} local     {}", p.display()),
            }
        }
        if overridden.is_empty() {
            println!("\nEvery decision is the one this binary shipped.");
        } else {
            // Named rather than merely counted, and not reported as a problem. A repository is
            // entitled to decide; #441 is what makes the decision visible elsewhere too.
            println!(
                "\n{} decision(s) are this repository's own and supersede the default.",
                overridden.len()
            );
            println!(
                "  `policy check` compares text. Whether a local rule is more permissive than\n  \
                 the one it replaced is a question about every possible input, and nothing here\n  \
                 claims to have answered it."
            );
        }
        if !disallowed.is_empty() {
            println!("\nBuiltins this build does not carry:");
            for (policy, call) in &disallowed {
                println!("  {policy}: {call}");
            }
        }
    }

    if !disallowed.is_empty() {
        return Err(GateFailed::saying(format!(
            "{} call(s) to a builtin this binary does not compile in. They parse and would fail \
             at the moment a decision is needed, which for a gate is the worst available time",
            disallowed.len()
        ))
        .into());
    }
    Ok(())
}

fn eval(
    root: &Path,
    decision: &str,
    input: Option<&Path>,
    explain: bool,
    format: Format,
) -> Result<()> {
    let text = match input {
        Some(p) => {
            std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?
        }
        None => {
            let mut buf = String::new();
            std::io::stdin()
                .read_to_string(&mut buf)
                .context("reading the decision input from stdin")?;
            buf
        }
    };
    let json: serde_json::Value =
        serde_json::from_str(&text).context("the decision input is not valid JSON")?;

    let mut policies = Policies::load(root)?;
    let verdict = policies.decide(decision, &json)?;
    render(root, decision, &verdict, explain, format)
}

fn render(
    root: &Path,
    decision: &str,
    verdict: &Decision,
    explain: bool,
    format: Format,
) -> Result<()> {
    if format.is_json() {
        let out = serde_json::json!({
            "decision": decision,
            "allow": verdict.allow,
            "deny": verdict.deny.iter()
                .map(|d| serde_json::json!({"rule": d.rule, "msg": d.msg}))
                .collect::<Vec<_>>(),
        });
        return crate::report::emit(root, out);
    }

    if verdict.allow {
        println!("allow  {decision}");
        return Ok(());
    }
    println!("refuse {decision}");
    for d in &verdict.deny {
        if explain {
            println!("  [{}] {}", d.rule, d.msg);
        } else {
            println!("  {}", d.msg);
        }
    }
    Ok(())
}

/// Every `test_*` rule in every `*_test.rego`, asserted true.
///
/// The format is Rego's own, so a rule written here is one an `opa test` reader recognises. A
/// test that evaluates to `Undefined` is a failure and not a skip: a rule whose body did not
/// hold asserted nothing, and reporting that as a pass is how a test suite comes to cover less
/// than it claims.
fn test(root: &Path, format: Format) -> Result<()> {
    let mut policies = Policies::load(root)?;
    let results = policies.run_tests()?;
    let failed: Vec<&crate::policy::TestOutcome> =
        results.iter().filter(|t| t.is_failure()).collect();
    let changed: Vec<&crate::policy::TestOutcome> = results
        .iter()
        .filter(|t| !t.passed && t.overridden)
        .collect();

    if format.is_json() {
        let out = serde_json::json!({
            "tests": results.iter().map(|t| serde_json::json!({
                "rule": t.rule,
                "passed": t.passed,
                "detail": t.detail,
                "covers": t.covers,
                "overridden": t.overridden,
            })).collect::<Vec<_>>(),
            // `passing`, not `passed`. The report contract gives `passed` one meaning —
            // **the gate verdict**, a boolean, in `graph-check`, `regen --check`,
            // `index-verify` and `doctor` — and a count under that name is the same key
            // carrying two types for two commands. Nothing said so while this arm emitted no
            // envelope and no golden read it (#893). `failed` stays: `doctor` already
            // declares it as a count of failing checks, which is exactly this.
            "passing": results.iter().filter(|t| t.passed).count(),
            "failed": failed.len(),
            "changed_by_override": changed.len(),
        });
        crate::report::emit(root, out)?;
    } else if results.is_empty() {
        println!(
            "No policy tests. A rule nobody has written a case for is a rule nobody has checked."
        );
    } else {
        for t in &results {
            let short = t.rule.rsplit('.').next().unwrap_or(&t.rule);
            match (t.passed, t.overridden, &t.detail) {
                (true, _, _) => println!("  ok       {short}"),
                (false, true, _) => println!("  changed  {short}"),
                (false, false, Some(w)) => println!("  FAIL     {short} — {w}"),
                (false, false, None) => println!("  FAIL     {short}"),
            }
        }
        println!(
            "\n{} passed, {} failed, {} changed by an override",
            results.iter().filter(|t| t.passed).count(),
            failed.len(),
            changed.len()
        );
        if !changed.is_empty() {
            // Not a failure, and the most useful thing this command says. `policy check`
            // compares text and cannot tell which way a local rule moved; an inherited case
            // that no longer holds names exactly what the override changed.
            println!();
            println!("The `changed` cases are the inherited expectations your own rules no longer");
            println!("meet. That is the override being visible rather than a defect — but it is");
            println!("the list to read before deciding the override says what you meant.");
        }
    }

    if !failed.is_empty() {
        return Err(GateFailed::saying(format!(
            "{} policy test(s) failed against a rule this repository did not override",
            failed.len()
        ))
        .into());
    }
    Ok(())
}

/// `yidam policy`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct PolicyArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    #[command(subcommand)]
    sub: PolicyCommand,
}

impl PolicyArgs {
    /// Run `yidam policy` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.root.as_deref(), self.sub)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::error::ErrorKind;
    use clap::Parser;
    use std::path::Path;

    use super::{PolicyArgs, PolicyCommand};

    #[derive(Parser)]
    struct PolicyArgsHarness {
        #[command(flatten)]
        args: PolicyArgs,
    }

    fn policy_args(argv: &[&str]) -> Result<PolicyArgs, clap::Error> {
        PolicyArgsHarness::try_parse_from(std::iter::once("policy").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn policy_declares_root_and_four_subcommands_one_of_which_is_required() {
        assert_eq!(
            crate::cmd::args::declared::<PolicyArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
        let (required, names) = crate::cmd::args::subcommands::<PolicyArgsHarness>();
        assert!(required);
        assert_eq!(names, ["check", "eval", "gate", "test"]);
    }

    #[test]
    fn policy_root_and_each_subcommand_land_in_their_own_fields() {
        let a = policy_args(&["--root", "there", "check", "--format", "json"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(matches!(a.sub, PolicyCommand::Check { format } if format.is_json()));
        match policy_args(&[
            "eval",
            "--decision",
            "a/b",
            "--input",
            "in.json",
            "--explain",
        ])
        .unwrap()
        .sub
        {
            PolicyCommand::Eval {
                decision,
                input,
                explain,
                format,
            } => {
                assert_eq!(decision, "a/b");
                assert_eq!(input.as_deref(), Some(Path::new("in.json")));
                assert!(explain);
                assert!(!format.is_json());
            }
            other => panic!("eval parsed as {other:?}"),
        }
        match policy_args(&["gate", "disclose/derived", "--kind", "index", "--public"])
            .unwrap()
            .sub
        {
            PolicyCommand::Gate {
                decision,
                kind,
                public,
                ..
            } => {
                assert_eq!(decision, "disclose/derived");
                assert_eq!(kind.as_deref(), Some("index"));
                assert!(public);
            }
            other => panic!("gate parsed as {other:?}"),
        }
        assert!(matches!(
            policy_args(&["test"]).unwrap().sub,
            PolicyCommand::Test { .. }
        ));
    }

    #[test]
    fn policy_refuses_no_subcommand_an_unknown_one_root_after_it_and_a_bad_kind() {
        let e = policy_args(&[]).unwrap_err();
        assert_eq!(
            e.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let e = policy_args(&["compile"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidSubcommand);
        let e = policy_args(&["check", "--root", "there"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnknownArgument);
        let e = policy_args(&["eval"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
        let e = policy_args(&["gate", "disclose/derived", "--kind", "weights"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidValue);
    }
}
