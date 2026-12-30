//! `cluster step` — one capability, against one pinned bundle, producing one unlanded commit.
//!
//! This is `cmd/run`'s loop body with the ref write taken out of it. Everything up to the
//! commit object is the same code — `materialize`, `invoke`, `check_declared`, the receipt,
//! `build_commit` — because RFC-0026 §5 names the four properties a run inherits from the
//! proposal machinery and two implementations of them would be two answers to whether a
//! run is safe. What differs is where the commit goes: nowhere. It is written to the
//! object store of a clone that lives in a scratch directory, pointed at by a ref that is
//! not a branch, bundled, and put in the vault. The pod exits, the scratch is gone, and the
//! commit exists in exactly one place that outlives it: a content-addressed file whose name
//! is its digest.
//!
//! # The step does not know about proposal branches
//!
//! `cmd/run` decides, before an epistemic step is invoked, whether `propose/<head>` already
//! exists and builds on its tip if so. This does not, and cannot: it has no remote to ask.
//! Every commit a step builds has the pinned input as its parent, and the lander — which
//! does have the remote — re-parents it onto the proposal branch's tip if there is one. That
//! is the same split the module doc describes: the step computes, the lander decides where.

use std::path::Path;

use anyhow::{bail, Result};

use super::builtin::{self, Builtin};
use super::{
    bundle, class_of, deliver, StepOutcome, StepOutput, VaultArgs, CONTRACT_VERSION, OUT_REF,
};
use crate::capabilities::Manifest;
use crate::cmd::catalog;
use crate::cmd::propose::write::{commit_tree, git, short_of, TempIndex};
use crate::cmd::run::exec::{self, Scratch};
use crate::cmd::run::receipt::{self, sha256, File, Input, Receipt};
use crate::cmd::run::{build_commit, digest_of, plan_and_write, Freshness};
use crate::report::Format;
use crate::vault::Store;

pub(super) fn run(
    name: &str,
    digest: &str,
    columns: Option<&str>,
    image: Option<&str>,
    vault: &VaultArgs,
    out: Option<&Path>,
    format: Format,
) -> Result<()> {
    let store = vault.open()?;
    let scratch = Scratch::new("step")?;
    let file = scratch.path().join("in.bundle");
    bundle::fetch(store.as_ref(), digest, &file)?;
    let (input, branch) = bundle::pinned_branch(scratch.path(), &file)?;
    let root = scratch.path().join("corpus");
    bundle::clone(&file, &branch, &root)?;
    super::commits_as_the_pod(&root)?;
    let image_digest = image.and_then(receipt::image_digest);
    let record = match columns {
        Some(columns) => super::intersect::collate_in(
            &root,
            name,
            &input,
            columns,
            store.as_ref(),
            scratch.path(),
            &super::gather::fetch_url,
        )?,
        None => step_in(
            &root,
            name,
            &input,
            image_digest,
            store.as_ref(),
            scratch.path(),
        )?,
    };
    deliver(&root, format, out, record, render)
}

/// Invoke `name` in the clone at `root`, whose branch tip is `input`, and bundle what it built.
pub(super) fn step_in(
    root: &Path,
    name: &str,
    input: &str,
    image_digest: Option<String>,
    store: &dyn Store,
    scratch: &Path,
) -> Result<StepOutput> {
    if let Some(b) = builtin::find(name) {
        return builtin_in(root, b, input, image_digest, store, scratch);
    }
    if let Some(binding) = name.strip_prefix(super::intersect::PREFIX) {
        return super::intersect::step_in(
            root,
            binding,
            input,
            store,
            scratch,
            &super::gather::fetch_url,
        );
    }
    let m = Manifest::load(root)?;
    let cap = m.get(name)?;
    // The whole declaration, not the kind alone: an unbuilt calculator is the right kind and
    // has nothing to invoke (#1184).
    if let Some(why) = cap.unrunnable_because() {
        bail!(
            "`{name}` declares {}, which this binary does not invoke.\n  {}.",
            why.declared,
            why.because
        );
    }
    let route = cap.route();
    let receipt_path = Receipt::path(name);
    let short = short_of(root, input);

    // The plan this step is the end of, resolved as a dry run: every step it waits for must
    // be up to date at this input, and this step itself may already be.
    //
    // On one machine `run` invokes the upstream first and this step reads what it landed.
    // On a cluster the upstream ran in another pod and its output reached this one only if
    // the lander landed it and a new pin was taken — which is the order the generated
    // workflow imposes. This is the check that the order held: a step invoked against a pin
    // its upstream had not landed on would compute from stale inputs and record a receipt
    // saying so, and refusing is cheaper than landing that.
    let dry = plan_and_write(root, Some(name), true)?;
    for s in &dry.steps {
        if s.step == name {
            if s.freshness == Freshness::Fresh {
                return Ok(StepOutput {
                    format_version: CONTRACT_VERSION,
                    step: name.to_string(),
                    outcome: StepOutcome::Fresh,
                    sha: None,
                    class: class_of(route).to_string(),
                    verb: cap.verb.clone(),
                    receipt: receipt_path,
                    input: input.to_string(),
                    bundle: None,
                });
            }
            continue;
        }
        if s.freshness != Freshness::Fresh {
            bail!(
                "`{}` is not up to date at {short}: {}.\n  \
                 `{name}` waits for it, so this pin is not one `{name}` can run against. The \
                 workflow lands `{}` and pins again before this step; a bundle handed to it \
                 out of that order is refused here rather than computed from.",
                s.step,
                s.because,
                s.step
            );
        }
    }

    let manifest_sha256 = digest_of(root, crate::capabilities::MANIFEST);
    let config_sha256 = digest_of(root, ".yidam/config.toml");
    let inputs = exec::materialize(root, input, cap)?;
    let resolved_digest = inputs.resolved.as_ref().map(|r| r.sha256.clone());
    let script_digest = Receipt::script_sha256(cap, &inputs.files);
    let tables_digest = inputs.tables_sha256.clone();
    let input_state = Receipt::input_state(
        cap,
        &manifest_sha256,
        &config_sha256,
        &inputs.files,
        resolved_digest.as_deref(),
        script_digest.as_deref(),
        tables_digest.as_deref(),
    )?;

    exec::check_tables_read(&inputs)?;
    let produced = exec::invoke_in_pod(cap, &inputs, name, input)?;
    exec::check_declared(cap, &produced.outputs)?;
    exec::check_tables_written(&inputs.tables, &produced.outputs)?;
    // The same reading `yidam run` gives a step's outputs, against the commit this one is
    // built on, so a pod lands nothing a local run would refuse (RFC-0056 §2.1).
    crate::cmd::run::outputs::check_readable(root, input, &produced.outputs)?;
    if !produced.stderr.is_empty() {
        // Passed through, not recorded: a pod's log is not provenance, and the receipt is.
        crate::stderr::log_text!("{}", produced.stderr);
    }

    let receipt = Receipt {
        format_version: receipt::FORMAT_VERSION,
        step: name.to_string(),
        kind: cap.kind.as_str(),
        verb: cap.verb.clone(),
        run: cap.run.clone(),
        input_state,
        input: Input {
            commit: input.to_string(),
            manifest_sha256,
            config_sha256,
            reads: cap.reads.clone(),
            files: inputs.files.clone(),
            resolved_graph_sha256: resolved_digest,
            script_sha256: script_digest,
            tables_sha256: tables_digest,
        },
        writes: cap.writes.clone(),
        outputs: produced
            .outputs
            .iter()
            .map(|(path, bytes)| File {
                path: path.clone(),
                sha256: sha256(bytes),
            })
            .collect(),
        model: None,
        version: cap.run.gluon().and_then(|_| receipt::this_version()),
        config: None,
        image_digest,
    };
    let mut landing: Vec<(String, Vec<u8>)> = produced.outputs.clone();
    landing.push((receipt_path.clone(), receipt.to_yaml()?.into_bytes()));

    let Some(built) = build_commit(root, input, cap, name, &landing, &short, route, false)? else {
        return Ok(StepOutput {
            format_version: CONTRACT_VERSION,
            step: name.to_string(),
            outcome: StepOutcome::Unchanged,
            sha: None,
            class: class_of(route).to_string(),
            verb: cap.verb.clone(),
            receipt: receipt_path,
            input: input.to_string(),
            bundle: None,
        });
    };

    let digest = ship(root, input, &built.sha, store, scratch)?;
    Ok(StepOutput {
        format_version: CONTRACT_VERSION,
        step: name.to_string(),
        outcome: StepOutcome::Ran,
        sha: Some(built.sha),
        class: class_of(route).to_string(),
        verb: cap.verb.clone(),
        receipt: receipt_path,
        input: input.to_string(),
        bundle: Some(digest),
    })
}

/// Bundle `sha` against `input` and put it in the vault; the digest is what the lander fetches.
pub(super) fn ship(
    root: &Path,
    input: &str,
    sha: &str,
    store: &dyn Store,
    scratch: &Path,
) -> Result<String> {
    // A ref that is not a branch, so the bundle has a name to carry the commit under. The
    // prerequisite is the input: the lander already holds it, and a bundle without one would
    // carry the corpus's whole history back through the vault on every step.
    git(root, None, &["update-ref", OUT_REF, sha], None)?;
    let file = scratch.join("out.bundle");
    bundle::create(root, &file, &[&format!("{input}..{OUT_REF}")])?;
    bundle::put(store, &file)
}

/// A built-in step: the catalog command, detached on `input`, folded into one commit with its
/// receipt.
///
/// # No freshness check
///
/// A calculator is skipped when its committed receipt matches the input state, because its
/// result is a function of that state. A connector's is not — it reads a world the
/// repository does not hold — so a matching input state says nothing about whether a fetch
/// would find something new. Whether one is owed is `due`'s catalog clocks, read at
/// admission; once admitted, a built-in runs, and an unchanged world is an unchanged result.
///
/// # One commit, whatever the command wrote
///
/// `catalog-fetch` commits once per entry it changed. The step folds that chain into one
/// commit on `input`, carrying every entry's message in its body and the receipt in its
/// tree, because the lander's contract is one commit whose parent is the pin: that is what
/// its parent check, its re-parent and its "already holds this result" decision are about.
/// The subject is classified again after the fold, by the check the writer used.
fn builtin_in(
    root: &Path,
    b: &Builtin,
    input: &str,
    image_digest: Option<String>,
    store: &dyn Store,
    scratch: &Path,
) -> Result<StepOutput> {
    let cap = b.capability();
    let receipt_path = Receipt::path(b.name);
    let record = |outcome, sha: Option<String>, bundle: Option<String>| StepOutput {
        format_version: CONTRACT_VERSION,
        step: b.name.to_string(),
        outcome,
        sha,
        class: class_of(cap.route()).to_string(),
        verb: cap.verb.clone(),
        receipt: receipt_path.clone(),
        input: input.to_string(),
        bundle,
    };

    // An argv step is held to this by the plan it is the end of. A built-in has none (#3281).
    crate::cmd::run::refuse_later(
        root,
        &[format!("{input}:{receipt_path}")],
        crate::cmd::run::NOTHING_RAN,
        &crate::newer::PinAt::Disk(root.to_path_buf()),
    )?;
    let chain = b.invoke_detached(root, input)?;
    if !chain.moved() {
        return Ok(record(StepOutcome::Unchanged, None, None));
    }

    let manifest_sha256 = digest_of(root, crate::capabilities::MANIFEST);
    let config_sha256 = digest_of(root, ".yidam/config.toml");
    let inputs = exec::materialize(root, input, &cap)?;
    let input_state = Receipt::input_state(
        &cap,
        &manifest_sha256,
        &config_sha256,
        &inputs.files,
        None,
        None,
        None,
    )?;
    let receipt = Receipt {
        format_version: receipt::FORMAT_VERSION,
        step: b.name.to_string(),
        kind: cap.kind.as_str(),
        verb: cap.verb.clone(),
        run: cap.run.clone(),
        input_state,
        input: Input {
            commit: input.to_string(),
            manifest_sha256,
            config_sha256,
            reads: cap.reads.clone(),
            files: inputs.files.clone(),
            resolved_graph_sha256: None,
            script_sha256: None,
            tables_sha256: None,
        },
        writes: cap.writes.clone(),
        outputs: chain
            .written()
            .iter()
            .map(|(path, bytes)| File {
                path: path.clone(),
                sha256: sha256(bytes),
            })
            .collect(),
        model: None,
        version: receipt::this_version(),
        config: None,
        image_digest,
    };

    let sha = fold(
        root,
        input,
        chain.tip(),
        b.verb,
        &receipt_path,
        &receipt.to_yaml()?,
    )?;
    let digest = ship(root, input, &sha, store, scratch)?;
    Ok(record(StepOutcome::Ran, Some(sha), Some(digest)))
}

/// One commit on `input` holding `tip`'s tree and the receipt, with every message on the way.
fn fold(
    root: &Path,
    input: &str,
    tip: &str,
    verb: &str,
    receipt_path: &str,
    receipt: &str,
) -> Result<String> {
    let log = git(
        root,
        None,
        &[
            "log",
            "--reverse",
            "--format=%B%x00",
            &format!("{input}..{tip}"),
        ],
        None,
    )?;
    let messages: Vec<&str> = log
        .split('\0')
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect();
    let message = match messages.as_slice() {
        [one] => one.to_string(),
        many => format!(
            "{verb}: {} catalog entries\n\n{}",
            many.len(),
            many.join("\n\n")
        ),
    };
    catalog::refuse_epistemic(message.lines().next().unwrap_or_default())?;

    let index = TempIndex::new(root, "step")?;
    let at = Some(index.path());
    git(root, at, &["read-tree", tip], None)?;
    let blob = git(root, at, &["hash-object", "-w", "--stdin"], Some(receipt))?;
    git(
        root,
        at,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{blob},{receipt_path}"),
        ],
        None,
    )?;
    let tree = git(root, at, &["write-tree"], None)?;
    commit_tree(root, &tree, input, &message, catalog::who().pair())
}

pub(super) fn render(s: &StepOutput) -> String {
    let input = &s.input[..s.input.len().min(12)];
    match s.outcome {
        StepOutcome::Fresh => format!(
            "{}: fresh at {input} — the committed receipt matches this input state; nothing built\n",
            s.step
        ),
        StepOutcome::Unchanged => format!(
            "{}: ran at {input} and produced the tree already there; nothing built\n",
            s.step
        ),
        StepOutcome::Ran => format!(
            "{}: built {} ({} `{}:`) on {input}, unlanded\n  receipt {}\n  bundle {}\n",
            s.step,
            s.sha.as_deref().map_or("?", |x| &x[..x.len().min(12)]),
            s.class,
            s.verb,
            s.receipt,
            s.bundle.as_deref().unwrap_or("?")
        ),
    }
}
