pub mod check;
pub mod diff;
pub mod judge;
pub mod quality;
pub mod rubric;
pub mod scenario;
pub mod snapshot;
pub mod transcript;

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// The bootstrap protocol version — [VERSIONING.md](../../../../../VERSIONING.md), Layer 3.
///
/// Covers which structural checks exist, what the genesis commit must contain, the scenario
/// schema, and the result snapshot format. Every snapshot records the version it was taken
/// under, and `diff` refuses to compare across versions: an S-check that changed meaning
/// makes a pass→fail transition say nothing about the model.
///
/// 0.1.0 → 0.2.0 restates S1–S3 and S5–S7 against the instance corpus at `.yidam/corpus/`.
/// A major bump by this layer's table — existing checks changed — and the version the
/// document quoted for the whole of 0.1.0 without the constant existing at all.
///
/// 0.2.0 → 0.3.0 adds Q8. A minor by the table: no existing criterion changed meaning, so a
/// corpus that was passing still passes what it was passing. It is a version bump rather than
/// a clarification because the judge is held to exactly the criteria the rubric states — a
/// snapshot taken under 0.2.0 carries seven bands where one taken under 0.3.0 carries eight,
/// and comparing them would report an absence as a result.
///
/// 0.3.0 → 0.4.0 widens what S4 accepts after the root commit to the verbs step 8's
/// commit-sequence block actually names — `establish:` and `implement:` from step 7, `regen:`
/// from step 8.5 — where it had accepted only `consume:` and `vendor:`. A major by the table:
/// an existing check changed meaning, and it changed in the direction that makes a history
/// which used to fail now pass. A pass→fail comparison across this boundary would say the
/// check moved rather than that the model got worse, which is exactly what `diff` refuses.
pub const PROTOCOL_VERSION: &str = "0.4.0";

/// Where the rubric and the judge's guidance live, relative to the template root. Held out
/// from the worktree; read from the repository the harness itself runs in.
const RUBRIC: &str = "yidam/tests/rubric.md";
const JUDGE_GUIDANCE: &str = "yidam/tests/judge.md";

pub fn run(
    scenario: PathBuf,
    model: String,
    judge_model: Option<String>,
    output: PathBuf,
) -> Result<()> {
    let scenario_data = scenario::load(&scenario)?;
    refuse_a_used_output(&output)?;

    // Before the run, not after: the transcript streams into it while the agent works.
    std::fs::create_dir_all(&output).context("creating output directory")?;

    let worktree = tempfile::TempDir::new().context("creating temp worktree")?;
    let worktree_path = worktree.path().to_owned();

    prepare_worktree(&find_template_root()?, &worktree_path)?;
    invoke_bootstrap(&worktree_path, &scenario_data, &model, &output)?;
    capture_state(&worktree_path, &output)?;

    let run = transcript::read(&output.join(TRANSCRIPT), &model)?;
    let structural = check::run_all(&output)?;

    // Scored after the structural checks and independently of them: a corpus can satisfy
    // every S-check and still be four fused concepts nobody would recognise.
    let quality = match judge_model {
        Some(judge_model) => Some(score_quality(&scenario_data, &output, &run, &judge_model)?),
        None => None,
    };

    snapshot::write(&output, &structural, Some(run.clone()), quality.clone())?;
    if let Some(report) = &quality {
        judge::write(&output, report)?;
    }

    println!("{}", run.summary());
    println!(
        "structural: {}/{} passed",
        structural.passed(),
        structural.total()
    );
    if let Some(report) = &quality {
        report.print();
    }
    if run.was_denied() {
        println!(
            "WARNING: {} tool call(s) were denied by the permission layer ({}).\n\
             This run was prevented from acting. The structural verdict above describes the \
             harness, not the model.",
            run.permission_denials.len(),
            run.permission_denials.join(", ")
        );
    }
    Ok(())
}

/// Refuse an output directory that already holds something.
///
/// A run writes over what it finds and removes nothing, so files an earlier run captured would
/// be scored with this one's (#2842). Refused rather than cleared, because a committed baseline
/// is a result directory too.
fn refuse_a_used_output(output: &Path) -> Result<()> {
    let mut entries = match std::fs::read_dir(output) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(e).with_context(|| format!("reading --output {}", output.display()));
        }
    };
    if entries.next().is_some() {
        anyhow::bail!(
            "--output {} is not empty: a run would be scored with the files already there. \
             Name a new directory, or remove this one if its result is not wanted.",
            output.display()
        );
    }
    Ok(())
}

fn score_quality(
    scenario: &scenario::Scenario,
    output: &Path,
    run: &transcript::RunRecord,
    judge_model: &str,
) -> Result<quality::QualityReport> {
    let template = find_template_root()?;
    let rubric = rubric::load(&template.join(RUBRIC))?;
    let guidance = std::fs::read_to_string(template.join(JUDGE_GUIDANCE))
        .with_context(|| format!("reading {JUDGE_GUIDANCE}"))?;
    let brief = judge::brief(&guidance, &rubric, scenario, output, Some(run))?;
    judge::score(&brief, judge_model, &rubric.quality_ids())
}

/// Score a result directory that already exists.
///
/// The judge reads a captured result, so it does not need the bootstrap re-run to say
/// anything — which makes re-scoring after a rubric change cost one model call instead of
/// two, and makes the judge testable at all.
pub fn judge_result(result: PathBuf, scenario: PathBuf, model: String) -> Result<()> {
    let scenario_data = scenario::load(&scenario)?;
    let run = transcript::read(&result.join(TRANSCRIPT), "unknown").ok();
    let template = find_template_root()?;
    let rubric = rubric::load(&template.join(RUBRIC))?;
    let guidance = std::fs::read_to_string(template.join(JUDGE_GUIDANCE))
        .with_context(|| format!("reading {JUDGE_GUIDANCE}"))?;

    let brief = judge::brief(&guidance, &rubric, &scenario_data, &result, run.as_ref())?;
    let report = judge::score(&brief, &model, &rubric.quality_ids())?;
    judge::write(&result, &report)?;

    // And into the snapshot, which is where `diff` looks for bands. Writing only
    // `quality.json` left a scored result that `diff` read as unscored — so a baseline
    // produced this way could never register a band drop, and would have reported that as
    // "no regressions" rather than as "nothing to compare".
    if let Ok(existing) = snapshot::load(&result) {
        snapshot::write(
            &result,
            &existing.structural,
            existing.run,
            Some(report.clone()),
        )?;
    }

    report.print();
    Ok(())
}

pub fn check(result: PathBuf, verify: bool) -> Result<()> {
    let report = check::run_all(&result)?;
    report.print();

    if !verify {
        if report.any_failed() {
            std::process::exit(1);
        }
        return Ok(());
    }

    // Against the recorded snapshot, not against perfection. A committed baseline is what a
    // real run produced — failures included — and the question this asks is whether the
    // checks still say the same thing about the same corpus. A gate that demanded 7/7 could
    // only ever keep a baseline nobody had.
    let recorded = snapshot::load(&result).with_context(|| {
        format!(
            "{}/structural.json — --verify compares against a recorded snapshot, and there is              none here",
            result.display()
        )
    })?;
    let drift = check::drift(&recorded.structural, &report);
    if drift.is_empty() {
        println!(
            "\nno drift from the baseline recorded at {}",
            result.display()
        );
        return Ok(());
    }
    println!("\nDRIFT from the recorded baseline:");
    for line in &drift {
        println!("  {line}");
    }
    println!(
        "\nThe corpus in this directory has not changed, so the checks have. If the new \
         behaviour is correct, re-record the baseline and say why in the commit."
    );
    std::process::exit(1);
}

pub fn diff(baseline: PathBuf, candidate: PathBuf) -> Result<()> {
    let base = snapshot::load(&baseline)?;
    let cand = snapshot::load(&candidate)?;
    let regressions = diff::compare(&base, &cand)?;
    if regressions.is_empty() {
        println!("no regressions — {}", diff::scope(&base, &cand));
    } else {
        for r in &regressions {
            println!("REGRESSION: {r}");
        }
        std::process::exit(1);
    }
    Ok(())
}

/// Carry a committed baseline forward to the current protocol version.
///
/// A baseline recorded under an older protocol is not comparable to anything a current
/// harness produces: `diff` refuses across versions, so the regression gate goes inert the
/// moment the protocol bumps and stays that way until someone notices. Re-running the
/// scenario is the thorough answer and costs a bootstrap plus a judge call; this is the
/// answer for the case where the recorded verdicts are demonstrably already what the current
/// protocol produces. [`snapshot::revalidate`] states what it checks and what it cannot, and
/// `reason` is where the part it cannot check gets written down.
pub fn rebaseline(result: PathBuf, reason: String) -> Result<()> {
    let recorded = snapshot::load(&result)?;
    let fresh = check::run_all(&result)?;
    let template = find_template_root()?;
    let rubric = rubric::load(&template.join(RUBRIC))?;

    let carried = snapshot::revalidate(
        &recorded,
        &fresh,
        &rubric.quality_ids(),
        PROTOCOL_VERSION,
        &reason,
    )?;
    snapshot::save(&result, &carried)?;

    println!(
        "{}: protocol {} → {}",
        result.display(),
        carried
            .revalidated
            .as_ref()
            .map(|r| r.from.as_str())
            .unwrap_or("unversioned"),
        PROTOCOL_VERSION
    );
    println!(
        "  {}/{} structural verdicts recomputed and unchanged",
        fresh.total(),
        fresh.total()
    );
    match carried.scored_ids().as_slice() {
        [] => println!("  no judge score recorded; nothing to hold to the rubric"),
        ids => println!(
            "  bands {} are the criteria rubric.md states",
            ids.join(", ")
        ),
    }
    println!("  reason: {}", reason.trim());
    Ok(())
}

/// Where the scenarios live, relative to the template root.
const SCENARIOS: &str = "yidam/tests/scenarios";

/// Load every scenario file and say which do not parse.
///
/// `run` and `judge` both load a scenario and both call a model, so until this existed a
/// malformed scenario was found by paying for a run. This calls nothing.
pub fn scenarios(dir: Option<PathBuf>) -> Result<()> {
    let dir = match dir {
        Some(dir) => dir,
        None => find_template_root()?.join(SCENARIOS),
    };
    let loaded = scenario::load_dir(&dir)?;
    // A directory with nothing in it has no malformed scenario either, and passing for that
    // reason is how a wrong `--dir` would read as a clean result.
    if loaded.is_empty() {
        anyhow::bail!("no scenario files in {}", dir.display());
    }

    let mut failed = 0;
    for (path, result) in &loaded {
        match result {
            Ok(scenario) => println!(
                "ok    {} ({} seed concepts)",
                path.display(),
                scenario.seed_concepts.len()
            ),
            Err(e) => {
                failed += 1;
                println!("FAIL  {e:#}");
            }
        }
    }
    if failed > 0 {
        anyhow::bail!("{failed} of {} scenario file(s) did not load", loaded.len());
    }
    println!("{} scenario file(s) loaded", loaded.len());
    Ok(())
}

// ── worktree preparation ──────────────────────────────────────────────────────

fn find_template_root() -> Result<PathBuf> {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .context("git rev-parse --show-toplevel")?;
    if !out.status.success() {
        anyhow::bail!("not inside the yidam git repository");
    }
    let path = String::from_utf8(out.stdout).context("git output utf8")?;
    Ok(PathBuf::from(path.trim()))
}

/// Must this path be kept out of the tree the bootstrap agent runs in?
///
/// `yidam/tests/` is the instrument: the rubric, the judge's criteria, the harness, and each
/// scenario's `good_bootstrap_looks_like` — the reference description of a good result for
/// the very domain the agent is about to be asked about. HARNESS.md has always said the
/// bootstrap agent does not read it. Nothing made that true; the copy loop took the whole
/// tree, so the agent under evaluation ran in a directory containing its own answer key.
///
/// Held out here rather than trusted to the skill's reading list, because a list is an
/// instruction and this is a property. `the_scoring_layer_does_not_reach_the_worktree`
/// asserts it over the real tree.
fn is_held_out(rel: &Path) -> bool {
    rel.starts_with("yidam/tests")
}

/// The template files a prepared worktree receives, relative to `template`: what git tracks,
/// less what [`is_held_out`] names.
///
/// The tracked set rather than a walk, because it is what `yidam clone` copies (`copy_into` in
/// `yidam/cli/src/cmd/tracked.rs`). A walk hands the agent whatever else the checkout holds,
/// and needs a list of names to prune that grows one entry per accident.
fn template_files(template: &Path) -> Result<Vec<PathBuf>> {
    let out = std::process::Command::new("git")
        .current_dir(template)
        .args(["ls-files", "-z", "--full-name"])
        .output()
        .context("git ls-files")?;
    if !out.status.success() {
        anyhow::bail!(
            "git ls-files failed in {}: {}",
            template.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let listed = String::from_utf8(out.stdout).context("git ls-files output utf8")?;
    let files: Vec<PathBuf> = listed
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .filter(|p| !is_held_out(p))
        .collect();
    if files.is_empty() {
        anyhow::bail!("git tracks no template file at {}", template.display());
    }
    Ok(files)
}

fn prepare_worktree(template: &Path, dest: &Path) -> Result<()> {
    for rel in template_files(template)? {
        let source = template.join(&rel);
        // `symlink_metadata`, which does not follow the link. The template tracks symlinks to
        // directories, and `std::fs::copy` follows one and fails (#2841). They are skipped, as
        // `yidam clone` skips them. A tracked file can also be deleted and not yet staged, and
        // then there is nothing to copy.
        let Ok(meta) = source.symlink_metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let target = dest.join(&rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        std::fs::copy(&source, &target).with_context(|| format!("copying {}", rel.display()))?;
    }

    // Initialize git repo
    run_git(dest, &["init", "-b", "main"])?;
    run_git(dest, &["config", "user.name", "harness"])?;
    run_git(dest, &["config", "user.email", "harness@yidam"])?;

    // Stage everything — the bootstrap agent makes the genesis commit
    run_git(dest, &["add", "-A"])?;

    Ok(())
}

// ── bootstrap agent invocation ────────────────────────────────────────────────

/// The event stream, as captured beside the result.
pub const TRANSCRIPT: &str = "transcript.jsonl";

/// Run `claude --print` with the prompt on stdin.
///
/// On stdin rather than as an argument: a prompt is a document, and a document that begins
/// with `---` — as `judge.md` does, and as any file with YAML frontmatter does — is read by
/// the argument parser as a flag. It is also unbounded in a way argv is not.
pub(crate) fn print_prompt(args: &[&str], prompt: &str) -> Result<std::process::Output> {
    use std::io::Write;

    let mut child = std::process::Command::new("claude")
        .arg("--print")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("spawning `claude` — is it installed and in PATH?")?;
    child
        .stdin
        .take()
        .context("claude stdin")?
        .write_all(prompt.as_bytes())
        .context("writing the prompt to claude")?;
    child.wait_with_output().context("waiting for claude")
}

fn invoke_bootstrap(
    worktree: &Path,
    scenario: &scenario::Scenario,
    model: &str,
    output: &Path,
) -> Result<()> {
    let bootstrap_content =
        std::fs::read_to_string(worktree.join("BOOTSTRAP.md")).context("reading BOOTSTRAP.md")?;

    let concepts: String = scenario
        .seed_concepts
        .iter()
        .map(|c| format!("- **{}**: {}", c.name, c.hint))
        .collect::<Vec<_>>()
        .join("\n");

    // Single-agent approximation: inline domain owner context so the bootstrap
    // agent can complete the full process without an interactive partner.
    // A two-agent implementation would run a separate domain owner agent that
    // responds only when queried, to properly test Q1 (clarifying questions).
    let prompt = format!(
        "{bootstrap_content}\n\n\
         ---\n\n\
         ## Harness context\n\n\
         You are running in the yidam bootstrap test harness. Complete the full \
         bootstrap using the domain context below — no interactive domain owner \
         is present. Use these details to drive the ontology discovery step, \
         then scaffold, seed the corpus, and make the genesis commit.\n\n\
         **Domain:** {domain}\n\
         **Central question:** {question}\n\
         **Seed concepts:**\n{concepts}",
        domain = scenario.domain,
        question = scenario.central_question,
    );

    // The agent is about to be given a permission posture that lets it run `rm -rf` and
    // `git commit` without being asked. What makes that safe is that it acts on a throwaway
    // copy — so check that, here, rather than trusting the caller to have passed one.
    let template = find_template_root()?;
    if worktree.starts_with(&template) || worktree == template {
        anyhow::bail!(
            "refusing to run the bootstrap agent inside the template at {}: the worktree must \
             be a disposable copy",
            template.display()
        );
    }

    let transcript = std::fs::File::create(output.join(TRANSCRIPT))
        .with_context(|| format!("creating {TRANSCRIPT}"))?;

    let mut child = std::process::Command::new("claude")
        .current_dir(worktree)
        .args([
            "--print",
            "--model",
            model,
            // The event stream, rather than the final text. `--verbose` is what makes
            // stream-json emit the per-turn events; without it there is a result and nothing
            // leading to it.
            "--verbose",
            "--output-format",
            "stream-json",
            // Under the default mode every Write is denied and the process still exits 0
            // reporting success — so a bootstrap run wrote nothing and the checks read that
            // as a corpus the model failed to produce. A person bootstrapping by hand
            // approves exactly these operations; the harness has to stand in for them, and
            // the guard above is what keeps the blast radius to the temporary copy.
            "--permission-mode",
            "bypassPermissions",
        ])
        // On stdin, not argv — see `print_prompt`. BOOTSTRAP.md does not currently open with
        // frontmatter, and a prompt that starts working or failing depending on whether a
        // document grew a `---` is not a property worth having.
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::from(transcript))
        .spawn()
        .context("running `claude` CLI — is it installed and in PATH?")?;

    {
        use std::io::Write;
        child
            .stdin
            .take()
            .context("claude stdin")?
            .write_all(prompt.as_bytes())
            .context("writing the bootstrap prompt")?;
    }
    let status = child.wait().context("waiting for the bootstrap agent")?;

    // A non-zero exit is not fatal here. The transcript is already on disk, and it is the
    // only thing that can say what went wrong — discarding it to report "exited non-zero"
    // throws away the evidence for the failure being reported.
    if !status.success() {
        eprintln!(
            "warning: the bootstrap agent exited with {status}; see {}",
            output.join(TRANSCRIPT).display()
        );
    }

    Ok(())
}

// ── state capture ─────────────────────────────────────────────────────────────

fn capture_state(worktree: &Path, output: &Path) -> Result<()> {
    std::fs::create_dir_all(output).context("creating output directory")?;

    // The verbose log, for a person reading the result directory, and for S4's commit count.
    let log = std::process::Command::new("git")
        .current_dir(worktree)
        .args(["log"])
        .output()
        .context("git log")?;
    std::fs::write(output.join("commit.log"), &log.stdout).context("writing commit.log")?;

    // Subject lines, oldest first, for S4. A correct run writes four commits — genesis, two
    // `consume:`, one `vendor:` — so the question S4 asks is which commits they are, and a
    // count cannot answer it.
    let subjects = std::process::Command::new("git")
        .current_dir(worktree)
        .args(["log", "--reverse", "--format=%H%x09%s"])
        .output()
        .context("git log --format=%H%x09%s")?;
    std::fs::write(output.join("commits.tsv"), &subjects.stdout).context("writing commits.tsv")?;

    // The genesis message raw, from the ROOT commit. S5 counts its lines, and `git log`'s
    // indentation and blank separators are formatting rather than message. `-n 1` would read
    // HEAD, which at the end of a correct run is the `vendor:` commit — a fixed string from
    // step 8 rather than anything the agent wrote.
    let root = std::process::Command::new("git")
        .current_dir(worktree)
        .args(["rev-list", "--max-parents=0", "HEAD"])
        .output()
        .context("git rev-list --max-parents=0")?;
    let root = String::from_utf8_lossy(&root.stdout).trim().to_string();
    let msg = if root.is_empty() {
        Vec::new()
    } else {
        std::process::Command::new("git")
            .current_dir(worktree)
            .args(["log", "--format=%B", "-n", "1", &root])
            .output()
            .context("git log --format=%B <root>")?
            .stdout
    };
    std::fs::write(output.join("genesis.msg"), &msg).context("writing genesis.msg")?;

    // `.yidam/` — the corpus S1–S3/S7 read and the scaffold S6 reads — minus `.vendor/`.
    //
    // Copied by directory rather than by named subdirectory: the checks decide what is
    // required, and a capture that omits one makes an absent check indistinguishable from an
    // absent copy. `.vendor/` is the exception because it is not the run's output at all.
    // Step 8 moves `yidam/prelude/` there, so capturing it copies this repository's own
    // prelude back into the result — 538 files and 2.8 MB per baseline, of content that is
    // already committed one directory up, and that says nothing about what the agent did.
    let yidam = worktree.join(".yidam");
    if yidam.exists() {
        copy_dir_excluding(&yidam, &output.join(".yidam"), &[".vendor"])?;
    }

    Ok(())
}

// ── shared utilities ──────────────────────────────────────────────────────────

fn run_git(dir: &Path, args: &[&str]) -> Result<()> {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .status()
        .with_context(|| format!("git {}", args.join(" ")))?;
    if !status.success() {
        anyhow::bail!("git {} failed", args.join(" "));
    }
    Ok(())
}

/// Copy a tree, pruning any directory whose name is in `skip`.
fn copy_dir_excluding(src: &Path, dst: &Path, skip: &[&str]) -> Result<()> {
    for entry in walkdir::WalkDir::new(src)
        .into_iter()
        .filter_entry(|e| !skip.contains(&e.file_name().to_string_lossy().as_ref()))
        .filter_map(|e| e.ok())
    {
        let rel = entry.path().strip_prefix(src).context("strip prefix")?;
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[allow(dead_code)]
fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    for entry in walkdir::WalkDir::new(src)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let rel = entry.path().strip_prefix(src).context("strip prefix")?;
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HARNESS.md's claim, as an assertion over the real tree rather than a sentence.
    #[test]
    fn the_scoring_layer_does_not_reach_the_worktree() {
        let template = find_template_root().expect("running inside the yidam repository");

        // The held-out material has to exist, or this passes because the directory is gone.
        assert!(
            template.join("yidam/tests/rubric.md").exists(),
            "the rubric moved; this test is now asserting nothing"
        );

        let worktree = tempfile::TempDir::new().unwrap();
        prepare_worktree(&template, worktree.path()).unwrap();
        let leaked: Vec<String> = files_under(worktree.path())
            .into_iter()
            .filter(|p| p.starts_with("yidam/tests"))
            .collect();
        assert!(
            leaked.is_empty(),
            "the agent under test would run in a tree containing its own scoring criteria:\n{}",
            leaked
                .iter()
                .take(10)
                .map(|p| format!("  {p}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    /// The positive control. A predicate that excluded everything would pass the test above.
    #[test]
    fn the_prelude_and_the_entry_prompt_do_reach_the_worktree() {
        let template = find_template_root().unwrap();
        let worktree = tempfile::TempDir::new().unwrap();
        prepare_worktree(&template, worktree.path()).unwrap();
        let kept = files_under(worktree.path());
        for required in [
            "BOOTSTRAP.md",
            "yidam/prelude/GRAPH.md",
            "yidam/prelude/skills/bootstrap.md",
            "sadhana/corpus/README.md",
        ] {
            assert!(
                kept.iter().any(|k| k == required),
                "{required} did not reach the worktree"
            );
        }
    }

    /// The template tracks symlinks to directories, and the copy has to get past them (#2841).
    ///
    /// Over a tree built here rather than the real one, so it still holds the case if the
    /// template ever stops tracking such a link.
    #[cfg(unix)]
    #[test]
    fn a_worktree_is_the_tracked_files_without_the_symlinks() {
        let template = tempfile::TempDir::new().unwrap();
        let root = template.path();
        for (path, text) in [
            ("BOOTSTRAP.md", "the entry prompt"),
            ("shared/policy/a.md", "a"),
            ("yidam/tests/rubric.md", "the answer key"),
            ("deleted.md", "tracked, then removed"),
        ] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::os::unix::fs::symlink("shared/policy", root.join("to-a-directory")).unwrap();
        std::os::unix::fs::symlink("BOOTSTRAP.md", root.join("to-a-file")).unwrap();
        run_git(root, &["init", "-q"]).unwrap();
        run_git(root, &["add", "-A"]).unwrap();
        std::fs::remove_file(root.join("deleted.md")).unwrap();
        std::fs::write(root.join("untracked.md"), "local state").unwrap();

        let worktree = tempfile::TempDir::new().unwrap();
        prepare_worktree(root, worktree.path()).unwrap();

        assert_eq!(
            files_under(worktree.path()),
            ["BOOTSTRAP.md", "shared/policy/a.md"]
        );
    }

    /// Every entry of a prepared worktree that is not a directory, sorted, without its `.git`.
    fn files_under(root: &Path) -> Vec<String> {
        let mut files: Vec<String> = walkdir::WalkDir::new(root)
            .into_iter()
            .filter_entry(|e| e.file_name() != ".git")
            .map(|e| e.unwrap())
            .filter(|e| !e.file_type().is_dir())
            .map(|e| {
                let rel = e.path().strip_prefix(root).unwrap();
                rel.to_string_lossy().into_owned()
            })
            .collect();
        files.sort();
        files
    }
}
