//! Materializing a step's inputs, invoking it, and collecting what it produced.
//!
//! # The step never stands in the working tree
//!
//! This is what makes *the working tree is untouched* a structural property rather than a
//! promise. The declared `reads` are checked out of `HEAD` into a scratch directory with
//! `git checkout-index` against a temporary index, the process runs **there**, and it writes
//! into a second scratch directory it is handed by name. Nothing it does can reach the
//! checkout, because it is never pointed at one.
//!
//! Two things follow that were worth having anyway. A run's input state is a commit rather
//! than "whatever was on disk", which is the equality check RFC-0026 §1 asks for. And
//! `reads` becomes load-bearing on the same terms as `writes`: a step given only what it
//! declared cannot quietly depend on a file it did not name, so the declaration is checked by
//! the run rather than by review.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use anyhow::{bail, Context, Result};

use super::receipt::{sha256, File};
use crate::capabilities::{Capability, Run};
use crate::cmd::propose::write::{git, TempIndex};
use crate::env;
use crate::kuten::glob_covers;
use crate::table::{self, Declaration};

/// A scratch directory removed when the run ends, wherever it ends.
///
/// In the system temp directory and deliberately **not** inside `$GIT_DIR`, which is where
/// `TempIndex` puts its own file for a reason that does not transfer: an index must share a
/// filesystem with the object store, and a scratch tree a third-party process is pointed at
/// must not share a directory with it. The step's working directory is somewhere a misfiring
/// calculator can do no damage.
pub struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new(what: &str) -> Result<Self> {
        // Named rather than random: a leftover after a crash is attributable, which is the
        // same argument `TempIndex` makes about its own name. Unique per process, because
        // two runs in one repository is an ordinary thing to do.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "yidam-run-{what}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)
            .with_context(|| format!("creating the scratch directory {}", path.display()))?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    /// Said and not returned: what the command answered is decided by now, and does not depend on
    /// a directory it is done with.
    fn drop(&mut self) {
        match std::fs::remove_dir_all(&self.0) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => crate::stderr::log_line!(
                "warning: the scratch directory {} was not removed: {e}",
                self.0.display()
            ),
            _ => {}
        }
    }
}

/// What the step was given and where it stood while it ran.
pub struct Inputs {
    pub dir: Scratch,
    pub files: Vec<File>,
    /// Where the resolved corpus was written, and its digest (#1080).
    ///
    /// **Its own scratch directory, and not a file inside [`Self::dir`].** The input tree
    /// holding *exactly* what `reads` resolves to is the property the whole arrangement
    /// exists for, and a file the run put there would be one the step was given and did not
    /// declare — visible to a `find`, indistinguishable from an input, and a thing the next
    /// reader of this module would have to be told about. The step reaches it by the name it
    /// is handed, `$YIDAM_GRAPH`, which is the same contract the other four variables are.
    ///
    /// `None` where the declared `reads` admit no corpus node: a connector against an
    /// external source is given no resolved corpus rather than an empty one, because an empty
    /// document and *a corpus with nothing in it* are different answers and a step should not
    /// have to tell them apart.
    pub resolved: Option<ResolvedCorpus>,
    /// The script a typed calculator applies, read out of the input tree (RFC-0042).
    ///
    /// Read here rather than at invocation, out of the same tree every other input came from. A
    /// typed calculator's program is an input like any other — [`crate::capabilities::validate_gluon`]
    /// refuses a declaration that does not say so — and reading it anywhere but the materialized
    /// tree would be the one file the step was handed that `reads` did not bound.
    ///
    /// No digest here: it is already in [`Self::files`], and
    /// [`super::receipt::Receipt::script_sha256`] is where it is taken from, once, for both the run
    /// and `doctor`.
    ///
    /// `None` for the shell arm, whose program is an argv the process resolves for itself.
    ///
    /// Behind the feature, unlike everything the *declaration* needs: the shape, the validation and
    /// the refusal are ungated because a light build reads manifests that declare this arm — see
    /// [`crate::capabilities::Run`] — but reading a program that build cannot evaluate is work with no
    /// consumer, and a field nothing reads is the shape a warning is right about.
    #[cfg(feature = "calculators-gluon")]
    pub script: Option<Script>,
    /// Every table the commit's catalog declares, whether or not this step reads it (RFC-0059).
    ///
    /// All of them and not only the read ones, because [`check_tables_written`] holds what the
    /// step *wrote* to the same declarations, and a step's writes are rarely among its reads.
    pub(crate) tables: Vec<Declaration>,
    /// The declarations of the tables this step reads, as `$YIDAM_TABLES` names them (§2.4).
    ///
    /// Its own scratch directory, for the reason [`Self::resolved`] gives. `None` where `reads`
    /// cover no declared table, and the variable is then not set.
    pub tables_file: Option<DeclaredTables>,
    /// The declarations' digest for the input state, see [`table::input_digest`]. Taken over
    /// the tables the step writes as well as those it reads, so it can be `Some` where
    /// [`Self::tables_file`] is `None`.
    pub tables_sha256: Option<String>,
}

/// The `$YIDAM_TABLES` document as it was handed over.
pub struct DeclaredTables {
    /// A lifetime and not a value, as [`ResolvedCorpus`]'s is.
    _dir: Scratch,
    pub path: PathBuf,
}

impl DeclaredTables {
    fn build(decls: &[Declaration], covered: &dyn Fn(&str) -> bool) -> Result<Option<Self>> {
        let Some(text) = table::document(decls, covered) else {
            return Ok(None);
        };
        let dir = Scratch::new("tables")?;
        let path = dir.path().join("tables.json");
        std::fs::write(&path, text.as_bytes())
            .with_context(|| format!("writing the table declarations to {}", path.display()))?;
        Ok(Some(Self { _dir: dir, path }))
    }
}

/// The tables `commit`'s catalog declares, read out of the commit and not the working tree.
///
/// The catalog is checked out on its own, because a step's `reads` rarely cover it and the
/// declarations are not the step's input. They are the run's, and they are the commit's.
///
/// # Read once per catalog, not once per step
///
/// Every step of a plan is materialized at the same commit, and each asked for the same
/// declarations: a checkout of the whole catalog, a parse of it, and its removal. On a corpus
/// of 2,954 entries and seven steps that was 4 s of a 15 s `cycle` read, and `hook stop` makes
/// that read inside a 30 s timeout. So the answer is kept for the process, under the catalog's
/// tree id as the index holds it. The id names the bytes, so a later commit in the same process
/// — `yidam run` writes one per step — is a different key exactly when its catalog differs.
fn declarations_at(root: &Path, index: &Path, tracked: &[&str]) -> Result<Vec<Declaration>> {
    let catalog: Vec<&str> = tracked
        .iter()
        .copied()
        .filter(|p| p.starts_with(CATALOG) && p.ends_with(".md"))
        .collect();
    if catalog.is_empty() {
        return Ok(Vec::new());
    }
    // A tree that cannot be named is read as it always was, and not remembered.
    let tree = git(
        root,
        Some(index),
        &["write-tree", "--prefix", CATALOG],
        None,
    )
    .ok()
    .filter(|id| !id.is_empty());
    let kept = |tree: &str| DECLARATIONS.lock().ok()?.get(tree).cloned();
    if let Some(decls) = tree.as_deref().and_then(kept) {
        return Ok(decls);
    }
    let decls = read_declarations(root, index, &catalog)?;
    if let (Some(tree), Ok(mut read)) = (tree, DECLARATIONS.lock()) {
        read.insert(tree, decls.clone());
    }
    Ok(decls)
}

/// Where a commit keeps its catalog, as a `write-tree --prefix` and a path filter both want it.
const CATALOG: &str = ".yidam/catalog/";

/// What [`declarations_at`] has read in this process, by the catalog's tree id.
static DECLARATIONS: Mutex<BTreeMap<String, Vec<Declaration>>> = Mutex::new(BTreeMap::new());

/// The declarations `catalog`'s entries make, checked out of `index` and parsed.
fn read_declarations(root: &Path, index: &Path, catalog: &[&str]) -> Result<Vec<Declaration>> {
    let dir = Scratch::new("catalog")?;
    let prefix = format!("{}/", dir.path().display());
    git(
        root,
        Some(index),
        &["checkout-index", "-f", "--stdin", "-z", "--prefix", &prefix],
        Some(&catalog.join("\0")),
    )?;
    Ok(table::declarations(
        crate::corpus::Corpus::open(dir.path()).sources(),
    ))
}

/// The first findings against a table, for a refusal that sends its reader to `lint` for the rest.
fn first_departures(departures: &[table::Departure]) -> String {
    const SHOWN: usize = 5;
    let mut lines: Vec<String> = departures
        .iter()
        .take(SHOWN)
        .map(|d| format!("  {d}"))
        .collect();
    if departures.len() > SHOWN {
        lines.push(format!(
            "  and {} more; `yidam lint` reports them",
            departures.len() - SHOWN
        ));
    }
    lines.join("\n")
}

/// Refuse a step whose `reads` cover a declared table that departs from its declaration.
///
/// RFC-0059 §2.3: a calculator should not compute from a file its own corpus would reject.
/// Called just before the step is invoked, and not in [`materialize`], so `--dry-run` and a
/// fresh step still report rather than refuse. Read from the materialized tree, which holds the
/// bytes the step would have been handed.
pub(crate) fn check_tables_read(inputs: &Inputs) -> Result<()> {
    for decl in &inputs.tables {
        if !inputs.files.iter().any(|f| f.path == decl.path) {
            continue;
        }
        let bytes = std::fs::read(inputs.dir.path().join(&decl.path))
            .with_context(|| format!("reading back the materialized {}", decl.path))?;
        let departures = table::departures(decl, &bytes);
        if !departures.is_empty() {
            bail!(
                "`{}` departs from the table `{}` declares, and the step was not run.\n{}",
                decl.path,
                decl.entry,
                first_departures(&departures)
            );
        }
    }
    Ok(())
}

/// Refuse a step that wrote a declared table its declaration does not describe (RFC-0059 §2.3).
///
/// Beside [`check_declared`] and after it: that one asks whether a step wrote where it said, this
/// one whether a table it wrote is the table the catalog says is there.
pub(crate) fn check_tables_written(
    tables: &[Declaration],
    produced: &[(String, Vec<u8>)],
) -> Result<()> {
    for (path, bytes) in produced {
        let Some(decl) = tables.iter().find(|d| &d.path == path) else {
            continue;
        };
        let departures = table::departures(decl, bytes);
        if !departures.is_empty() {
            bail!(
                "the step wrote `{path}`, which departs from the table `{}` declares, and \
                 nothing was committed.\n{}",
                decl.entry,
                first_departures(&departures)
            );
        }
    }
    Ok(())
}

/// A typed calculator's program, as the run read it.
#[cfg(feature = "calculators-gluon")]
pub struct Script {
    /// Repository-relative, as the manifest declared it.
    pub path: String,
    pub text: String,
}

/// The resolved corpus as it was handed over.
pub struct ResolvedCorpus {
    /// Kept so the directory outlives the step: dropping it removes the file. Underscored
    /// because nothing reads it and that is the point — it is a lifetime and not a value.
    _dir: Scratch,
    pub path: PathBuf,
    /// Recorded in the receipt, so a run states what it actually read and not only which
    /// bytes it read it from — see [`super::receipt::Input::resolved_graph_sha256`].
    pub sha256: String,
}

impl ResolvedCorpus {
    /// Build it from the materialized tree, checking existence against the whole commit.
    ///
    /// The nodes come from the scratch tree, so the document is bounded by `reads` without a
    /// second filter that could fall out of step with the first. Existence is asked of
    /// `tracked` — every path the commit holds — for the reason
    /// [`super::resolved::render`] gives: a link out of this step's view is not a broken
    /// edge, and answering it from the sliced tree would say it was.
    fn build(dir: &Scratch, tracked: &[&str]) -> Result<Option<Self>> {
        let read = crate::corpus::Corpus::open(dir.path());
        let held: BTreeSet<&str> = tracked.iter().copied().collect();
        // `keep` is everything: the tree this reads *is* the declaration resolved, so a second
        // filter here would be a second reading of `reads` that could fall out of step with
        // the `checkout-index` above.
        let Some(text) = super::resolved::build(&read, &|_| true, &|p| held.contains(p)) else {
            return Ok(None);
        };

        let out = Scratch::new("graph")?;
        let path = out.path().join("corpus.tsv");
        std::fs::write(&path, text.as_bytes())
            .with_context(|| format!("writing the resolved corpus to {}", path.display()))?;
        Ok(Some(Self {
            _dir: out,
            path,
            sha256: sha256(text.as_bytes()),
        }))
    }
}

/// Check the declared `reads` out of `commit` into a scratch directory.
///
/// `git ls-files` against a temporary index seeded from the commit, filtered by the
/// declaration, then `git checkout-index` of exactly that set. Two plumbing calls and no
/// checkout: `.git/index` is never read or written, so this is safe mid-edit for the same
/// reason `propose` is.
pub fn materialize(root: &Path, commit: &str, cap: &Capability) -> Result<Inputs> {
    let scratch = TempIndex::new(root, "run")?;
    let index = scratch.path().to_path_buf();
    git(root, Some(&index), &["read-tree", commit], None)?;

    let listed = git(root, Some(&index), &["ls-files", "-z"], None)?;
    let mut wanted: Vec<String> = listed
        .split('\0')
        .filter(|p| !p.is_empty())
        .filter(|p| cap.reads.iter().any(|g| glob_covers(g, p)))
        .map(str::to_string)
        .collect();
    wanted.sort();

    if wanted.is_empty() {
        bail!(
            "nothing at {} matches this capability's `reads` ({}) — a step with no input \
             would compute over an empty tree and commit the result",
            &commit[..commit.len().min(12)],
            cap.reads.join(", ")
        );
    }

    // A step's own implementation is a file it depends on, so it is a file it must declare.
    //
    // The process stands in the scratch tree, so a relative `run` argument resolves there and
    // nowhere else — which is the isolation the whole arrangement exists for, and which makes
    // an undeclared script a certain failure rather than a risk. Left to the invocation it
    // surfaces as `sh: no such file or directory` and exit 127, blaming the shell for a
    // declaration the manifest is missing.
    //
    // Decided by what is tracked rather than by what looks like a path: a token is checked
    // only when the commit itself holds a file by that name, so `cargo`, `-p` and `sh` are not
    // candidates and no rule about which arguments are paths has to be invented.
    let tracked: Vec<&str> = listed.split('\0').filter(|p| !p.is_empty()).collect();
    for arg in cap.run.file_candidates() {
        if tracked.contains(&arg.as_str()) && !wanted.iter().any(|w| w == arg) {
            bail!(
                "`{arg}` is in this repository and is not in this capability's `reads` ({}).\n  \
                 A step is invoked in a tree holding exactly what it declares, so it would \
                 stand in a directory that does not contain the file it was told to run.\n  \
                 Declare it: a step's own implementation is an input, and reading it there is \
                 also what makes editing it change the input state.",
                cap.reads.join(", ")
            );
        }
    }

    // The other half of the same failure: the manifest is read from the working tree and the
    // step's files from `commit`, so a script that exists on disk and not in the commit is
    // planned and then exits 127. Same rule as above — decided by what exists, with the
    // working tree as the second place to look. Relative names only, so `/bin/sh` is not one.
    for arg in cap.run.file_candidates() {
        let rel = Path::new(arg);
        let local = rel.is_relative()
            && rel
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
        if local && !tracked.contains(&arg.as_str()) && root.join(rel).is_file() {
            bail!(
                "`{arg}` exists in the working tree and is not in {}, the commit this run reads \
                 its files from.\n  A step is invoked in a tree built from that commit, so it \
                 would stand in a directory that does not contain the file it was told to run \
                 and exit 127.\n  Commit it, then run again.",
                &commit[..commit.len().min(12)]
            );
        }
    }

    let dir = Scratch::new("in")?;
    // `--prefix` wants a trailing separator, and the paths arrive on stdin so that a corpus
    // with more files than an argv can hold is not a different case.
    let prefix = format!("{}/", dir.path().display());
    git(
        root,
        Some(&index),
        &["checkout-index", "-f", "--stdin", "-z", "--prefix", &prefix],
        Some(&wanted.join("\0")),
    )?;

    let tables = declarations_at(root, &index, &tracked)?;
    let reads = |p: &str| wanted.iter().any(|w| w == p);
    let tables_file = DeclaredTables::build(&tables, &reads)?;
    let tables_sha256 = table::input_digest(&tables, &reads, &|p| {
        cap.writes.iter().any(|g| glob_covers(g, p))
    });

    let mut files = Vec::new();
    for path in wanted {
        let bytes = std::fs::read(dir.path().join(&path))
            .with_context(|| format!("reading back the materialized {path}"))?;
        files.push(File {
            sha256: sha256(&bytes),
            path,
        });
    }
    let resolved = ResolvedCorpus::build(&dir, &tracked)?;
    #[cfg(feature = "calculators-gluon")]
    let script = cap
        .run
        .gluon()
        .map(|(path, _)| -> Result<Script> {
            let text = std::fs::read_to_string(dir.path().join(path)).with_context(|| {
                format!(
                    "reading the calculator script {path} out of the materialized tree — it is \
                     covered by this capability's `reads`, so it should be there"
                )
            })?;
            Ok(Script {
                path: path.to_string(),
                text,
            })
        })
        .transpose()?;
    Ok(Inputs {
        dir,
        files,
        resolved,
        #[cfg(feature = "calculators-gluon")]
        script,
        tables,
        tables_file,
        tables_sha256,
    })
}

/// The names in `names` a step's or an elector's process is handed (RFC-0082, #2245): the base
/// in [`env::CHILD_BASE`], the locale categories, and what its declaration names in `pass_env`.
///
/// Everything else is cleared, the caller's credentials among them (#2237). A declared name is
/// handed on even when it is a credential, because a committed declaration that names it is the
/// consent the caller's shell alone never gave.
///
/// Pure over the names it is given, so it is tested without touching this process's
/// environment. [`process`] passes it the parent's.
fn passed(names: impl Iterator<Item = String>, pass_env: &[String]) -> Vec<String> {
    names
        .filter(|n| {
            env::CHILD_BASE.contains(&n.as_str())
                || env::CHILD_BASE_PREFIXES.iter().any(|p| n.starts_with(p))
                || pass_env.iter().any(|d| d == n)
        })
        .collect()
}

/// What a step wrote, and what it said while doing it.
pub struct Produced {
    pub outputs: Vec<(String, Vec<u8>)>,
    pub stderr: String,
}

/// Invoke the capability, by whichever arm it declared.
///
/// The two arms differ in what the step is handed and in nothing else the executor does: the same
/// input tree is materialized, the same `writes` declaration is enforced against what came back,
/// the same receipt is written. RFC-0042's claim is that the difference is *what the step could
/// have read*, and that is where it lives — a process is handed a directory and can read the whole
/// of it, a typed calculator is handed a value and there is nothing else.
pub fn invoke(cap: &Capability, inputs: &Inputs, step: &str, commit: &str) -> Result<Produced> {
    match &cap.run {
        Run::Argv(argv) => process(argv, inputs, step, commit, &[], &cap.pass_env),
        // The budget is resolved inside, where the default lives — see [`crate::capabilities::Run`].
        Run::Gluon { calls, .. } => typed::evaluate(cap, inputs, step, *calls),
        // Every plan refuses an unbuilt step before materializing anything, so this is the
        // pre-pass bypassed — a defect here, not in the manifest — and it says so rather than
        // panicking in a corpus's hands.
        Run::Unbuilt => bail!(
            "`{step}` declares no `run` and nothing was run.\n  A plan holding this step is \
             refused before anything is materialized, so reaching here means that pre-pass was \
             bypassed — which is a defect in this binary and not in the manifest."
        ),
    }
}

/// The shell arm with variables of the caller's own beside the six, for a producer that is not a
/// manifest step (#477).
///
/// `yidam dispatch` runs an elector through exactly this arm — the same materialized tree, the
/// same scratch output, the same refusal of an undeclared write — and hands it the seat, the
/// question and the path its position is expected at. Those are not part of a capability's
/// contract, so they are passed here rather than added to [`process`] for every step.
pub(crate) fn invoke_argv(
    argv: &[String],
    inputs: &Inputs,
    step: &str,
    commit: &str,
    extra: &[(&str, &str)],
    pass_env: &[String],
) -> Result<Produced> {
    process(argv, inputs, step, commit, extra, pass_env)
}

/// The shell arm: a process, standing in the input tree, writing into a scratch output tree.
///
/// The contract is six environment variables and a working directory, and it is deliberately
/// small enough to implement in a shell script — the first calculator is one, because a
/// vertical slice that needed a build system to demonstrate would be demonstrating the build
/// system.
///
/// `YIDAM_GRAPH` is the fifth (#1080), and it is the only one that is sometimes absent: it
/// names the resolved corpus, and a step whose `reads` admit no corpus node is handed no
/// resolved corpus at all. A script that wants it tests for it — `[ -n "${YIDAM_GRAPH:-}" ]`
/// — rather than assuming the file is there, which is the same shape as the other four and is
/// what the manifest doc states.
///
/// `YIDAM_TABLES` is the sixth (RFC-0059 §2.4), absent in the same way: it names the
/// declarations of the tables the step's `reads` cover, and a step that reads none has none.
///
/// Beside the contract the process is handed [`env::CHILD_BASE`], the `LC_*` categories and the
/// names in `pass_env`, and nothing else of the caller's environment (RFC-0082).
fn process(
    argv: &[String],
    inputs: &Inputs,
    step: &str,
    commit: &str,
    extra: &[(&str, &str)],
    pass_env: &[String],
) -> Result<Produced> {
    let out = Scratch::new("out")?;
    let mut command = Command::new(&argv[0]);
    // The child is handed a fixed base, what its declaration names, and the contract, and
    // nothing else of the caller's (RFC-0082, #2245). What a calculator sees no longer depends
    // on who ran it: the caller's credentials, a stray `YIDAM_GRAPH` and every variable a
    // vendored calculator might read without saying so are cleared together. The clear comes
    // first, because it also clears whatever was set on `command` before it.
    command.env_clear();
    let parent = env::Env::process();
    for name in passed(parent.names().map(str::to_string), pass_env) {
        if let Some(value) = parent.raw_named(&name) {
            command.env(&name, value);
        }
    }
    command
        .args(&argv[1..])
        .current_dir(inputs.dir.path())
        .env(env::STEP_IN.name, inputs.dir.path())
        .env(env::STEP_OUT.name, out.path())
        .env(env::STEP.name, step)
        .env(env::STEP_INPUT_COMMIT.name, commit)
        .envs(extra.iter().copied())
        .stdin(Stdio::null());
    // Set only where there is one. A step whose `reads` admit no corpus node, or no declared
    // table, is handed no variable at all, and the clear above means none is inherited either.
    if let Some(r) = &inputs.resolved {
        command.env(env::STEP_GRAPH.name, &r.path);
    }
    // The same argument, for the table declarations (RFC-0059 §2.4).
    if let Some(t) = &inputs.tables_file {
        command.env(env::STEP_TABLES.name, &t.path);
    }
    let status = command
        .output()
        .with_context(|| format!("invoking `{}`", argv.join(" ")))?;

    let stderr = String::from_utf8_lossy(&status.stderr).trim().to_string();
    if !status.status.success() {
        bail!(
            "`{}` exited {}{}",
            argv.join(" "),
            status
                .status
                .code()
                .map_or_else(|| "on a signal".to_string(), |c| c.to_string()),
            if stderr.is_empty() {
                String::new()
            } else {
                format!("\n{stderr}")
            }
        );
    }

    let mut outputs = BTreeMap::new();
    for entry in walkdir::WalkDir::new(out.path()).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = crate::paths::slash(
            entry
                .path()
                .strip_prefix(out.path())
                .context("a file the step wrote is not under the directory it was given")?,
        );
        let bytes = std::fs::read(entry.path())
            .with_context(|| format!("reading the step's output {rel}"))?;
        outputs.insert(rel, bytes);
    }
    Ok(Produced {
        outputs: outputs.into_iter().collect(),
        stderr,
    })
}

/// Refuse a step that wrote outside what it declared.
///
/// Fails closed and names both sides. RFC-0026 §4: `writes` *"is what lets the executor
/// refuse a step that wrote outside its declaration"* — a rule that only ever describes is
/// the surface-with-no-consumer shape one level down.
pub fn check_declared(cap: &Capability, produced: &[(String, Vec<u8>)]) -> Result<()> {
    let undeclared: Vec<&str> = produced
        .iter()
        .map(|(p, _)| p.as_str())
        .filter(|p| !cap.writes.iter().any(|g| glob_covers(g, p)))
        .collect();
    if undeclared.is_empty() {
        return Ok(());
    }
    bail!(
        "the step wrote outside its declaration and nothing was committed.\n  \
         wrote:    {}\n  declared: {}",
        undeclared.join(", "),
        cap.writes.join(", ")
    );
}

/// The typed arm (RFC-0042): a script applied to the corpus as a value, in this process.
///
/// # Two implementations, and the light one refuses rather than panics
///
/// `calculators-gluon` is outside the default set, so the real module is compiled out of the binary
/// `install.sh` downloads. The plan pre-pass in [`super::plan_and_write`] refuses a typed step
/// before anything is materialized — [`crate::capabilities::Run::unrunnable_because`] is where that
/// answer comes from — so this function is unreachable in a light build.
///
/// It refuses anyway, rather than panicking. "Unreachable because a check two modules away is in
/// place" is a claim about code that changes, and the cost of being wrong about it is a panic in a
/// released binary instead of the sentence that check was already going to print. It asks the
/// declaration for that sentence rather than repeating it, so the two cannot come apart.
#[cfg(feature = "calculators-gluon")]
mod typed {
    use anyhow::{Context, Result};

    use super::{Capability, Inputs, Produced};
    use crate::gluon_arm::{budget, marshal};

    pub fn evaluate(
        _cap: &Capability,
        inputs: &Inputs,
        step: &str,
        calls: Option<usize>,
    ) -> Result<Produced> {
        let script = inputs
            .script
            .as_ref()
            .context("a typed calculator was invoked with no script read — see `materialize`")?;

        // The corpus is read from the materialized tree, which is the tree `ResolvedCorpus` parses
        // and the tree the shell arm's process stands in. That is what makes the two arms answer
        // about one corpus: `reads` bounds the value exactly as it bounds the directory, with no
        // second reading of the declaration that could fall out of step with the first.
        let read = crate::corpus::Corpus::open(inputs.dir.path());
        // `in_reads` and not `load`: the tree holds what this step declared and not the corpus,
        // so whether a signal's node file is there is a question about the declaration rather
        // than about the table. `crate::computed::Tree` carries that argument.
        let signals = crate::computed::Signals::in_reads(inputs.dir.path());
        let corpus = marshal::project(read.nodes(), read.classes(), read.edges(), &signals);
        let nodes = corpus.nodes.len();
        let told = corpus.signals.len();

        let budget = calls.unwrap_or(budget::DEFAULT_CALLS);
        let outcome = crate::gluon_arm::evaluate(step, &script.text, corpus, budget)?;

        let rel = format!(".yidam/computed/{step}.yml");
        let text = marshal::render(step, &script.path, &outcome.computed)
            .with_context(|| format!("rendering what `{step}` computed as {rel}"))?;

        // The one line a run of this arm has to say about itself, on the channel a shell
        // calculator's own account arrives on. Not written into the committed file: the number of
        // calls a VM charged is a fact about this gluon and not about the corpus, and a committed
        // file carrying it would churn on an upgrade that computed the identical answer.
        // `told` is on this line because a second stage that was handed nothing is the failure
        // this arm's projection exists to make visible: a calculator whose input is a previous
        // step's answer and whose `reads` do not resolve to it computes over `[]` and commits a
        // plausible, empty table. The number a person reads has to say which happened.
        let stderr = format!(
            "{step}: {nodes} nodes, {told} signal rows read, {} written, {} of {budget} calls",
            outcome.computed.signals.len(),
            outcome.calls
        );
        Ok(Produced {
            outputs: vec![(rel, text.into_bytes())],
            stderr,
        })
    }
}

#[cfg(not(feature = "calculators-gluon"))]
mod typed {
    use anyhow::{bail, Result};

    use super::{Capability, Inputs, Produced};

    pub fn evaluate(
        cap: &Capability,
        _inputs: &Inputs,
        step: &str,
        _calls: Option<usize>,
    ) -> Result<Produced> {
        bail!(
            "`{step}` declares {} and nothing was run.\n  {}.\n  \
             A plan holding this step is refused before anything is materialized, so reaching here \
             means that pre-pass was bypassed — which is a defect in this binary and not in the \
             manifest.",
            cap.run.declared(),
            cap.unrunnable_because()
                .map(|u| u.because)
                .unwrap_or("the typed calculator arm is compiled out of this binary")
        );
    }
}

/// Remove every scratch tree and scratch index this process made, whoever holds them.
///
/// For a process about to exit that left a read behind on another thread (#2724), where `Drop`
/// never runs.
pub(crate) fn clear_own_scratch(root: &Path) {
    let git_dir = git(root, None, &["rev-parse", "--absolute-git-dir"], None);
    let dirs = [Some(std::env::temp_dir()), git_dir.ok().map(PathBuf::from)];
    for entry in dirs
        .into_iter()
        .flatten()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(Iterator::flatten)
    {
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|n| scratch_of(std::process::id(), n))
        {
            let path = entry.path();
            let _ = std::fs::remove_dir_all(&path).or_else(|_| std::fs::remove_file(&path));
        }
    }
}

/// Whether `name` is a scratch name process `pid` wrote: `yidam-run-<what>-<pid>-<n>` from
/// [`Scratch::new`], or `yidam-run-<pid>-<n>-index` from [`TempIndex::new`].
///
/// The whole name is matched, because the count at its end can be another process's id.
fn scratch_of(pid: u32, name: &str) -> bool {
    let Some(rest) = name.strip_prefix("yidam-run-") else {
        return false;
    };
    let (owner, count) = match rest.strip_suffix("-index") {
        Some(index) => match index.split_once('-') {
            Some(parts) => parts,
            None => return false,
        },
        None => {
            let mut parts = rest.rsplitn(3, '-');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(count), Some(owner), Some(_)) => (owner, count),
                _ => return false,
            }
        }
    };
    owner == pid.to_string() && !count.is_empty() && count.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod declarations_tests {
    use std::path::Path;

    use super::{declarations_at, git, Declaration, TempIndex, CATALOG, DECLARATIONS};
    use crate::git::fixture;

    /// A `dataset` entry declaring one table whose second column is in `unit`.
    fn entry(unit: &str) -> String {
        format!(
            "---\nname: gage-readings\ndescription: Daily discharge at the gages.\n\
             type: dataset\nobtained: true\nlocation:\n  - kind: file\n    \
             value: data/gage-readings.tsv\ncolumns:\n  - {{ name: reading, type: string }}\n  \
             - {{ name: discharge, type: number, unit: {unit} }}\nkey: reading\n---\n\n\
             # Gage readings\n"
        )
    }

    /// `HEAD`'s catalog tree id, and its declarations as a step's materializing reads them.
    fn at_head(root: &Path) -> (String, Vec<Declaration>) {
        let index = TempIndex::new(root, "run").unwrap();
        git(root, Some(index.path()), &["read-tree", "HEAD"], None).unwrap();
        let listed = git(root, Some(index.path()), &["ls-files", "-z"], None).unwrap();
        let tracked: Vec<&str> = listed.split('\0').filter(|p| !p.is_empty()).collect();
        let tree = git(
            root,
            Some(index.path()),
            &["write-tree", "--prefix", CATALOG],
            None,
        )
        .unwrap();
        (tree, declarations_at(root, index.path(), &tracked).unwrap())
    }

    fn kept(tree: &str) -> Option<Vec<Declaration>> {
        DECLARATIONS.lock().unwrap().get(tree).cloned()
    }

    #[test]
    fn a_catalog_is_read_once_and_answers_the_same_the_second_time() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fixture::init(root);
        fixture::write(root, ".yidam/catalog/gage-readings.md", &entry("cfs"));
        fixture::commit(root, "fix: declare the gage readings in cfs, read once");

        let (tree, first) = at_head(root);
        assert_eq!(first.len(), 1, "the entry declares one table: {first:?}");
        assert_eq!(kept(&tree).as_ref(), Some(&first));

        // What the second read answers is what was kept, and not a second parse: the kept
        // answer is replaced with a marked one, and the marked one is what comes back.
        let mut marked = first.clone();
        marked[0].entry = "kept".to_string();
        DECLARATIONS
            .lock()
            .unwrap()
            .insert(tree.clone(), marked.clone());
        let (again, second) = at_head(root);
        assert_eq!(again, tree);
        assert_eq!(second, marked);
    }

    #[test]
    fn a_catalog_that_changed_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fixture::init(root);
        fixture::write(root, ".yidam/catalog/gage-readings.md", &entry("m3/s"));
        fixture::commit(root, "fix: declare the gage readings in cubic metres");
        let (before, first) = at_head(root);

        fixture::write(root, ".yidam/catalog/gage-readings.md", &entry("acre-feet"));
        fixture::commit(root, "fix: declare the gage readings in acre-feet");
        let (after, second) = at_head(root);

        assert_ne!(before, after, "the tree id names the catalog's bytes");
        assert_ne!(
            first, second,
            "the later commit's declaration is the one read"
        );
        assert_eq!(kept(&after).as_ref(), Some(&second));
    }

    #[test]
    fn a_commit_with_no_catalog_declares_nothing_and_keeps_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fixture::repo(root, "genesis");
        let index = TempIndex::new(root, "run").unwrap();
        git(root, Some(index.path()), &["read-tree", "HEAD"], None).unwrap();
        assert_eq!(
            declarations_at(root, index.path(), &[]).unwrap(),
            Vec::new()
        );
    }
}

#[cfg(test)]
mod passed_tests {
    use super::passed;

    fn names(v: &[&str]) -> impl Iterator<Item = String> {
        v.iter()
            .map(|s| (*s).to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn the_base_the_locale_and_the_declared_names_are_passed_and_nothing_else() {
        let got = passed(
            names(&[
                "PATH",
                "HOME",
                "TMPDIR",
                "LANG",
                "LC_ALL",
                "LC_CTYPE",
                "TZ",
                "TERM",
                "LC",
                "PATHS",
                "AWS_SECRET_ACCESS_KEY",
                "AWS_PROFILE",
                "YIDAM_VAULT_SOURCES_ACCESS_KEY_ID",
                "YIDAM_SERVE_TOKEN",
                "YIDAM_GRAPH",
                "COURTLISTENER_TOKEN",
                "PYTHONPATH",
                "MISE_SHELL",
            ]),
            &["AWS_PROFILE".to_string(), "PYTHONPATH".to_string()],
        );
        assert_eq!(
            got,
            [
                "PATH",
                "HOME",
                "TMPDIR",
                "LANG",
                "LC_ALL",
                "LC_CTYPE",
                "TZ",
                "TERM",
                "AWS_PROFILE",
                "PYTHONPATH",
            ]
        );
    }

    #[test]
    fn nothing_is_passed_that_a_declaration_does_not_name_beyond_the_base() {
        assert!(passed(names(&["AWS_PROFILE", "SECRET"]), &[]).is_empty());
    }
}

#[cfg(test)]
mod scratch_tests {
    use super::{scratch_of, Scratch, TempIndex};

    /// Both kinds of name are matched as they are really written, and another process's never is,
    /// though its count can be this one's id.
    #[test]
    fn only_a_scratch_name_of_the_process_is_its_own() {
        let dir = tempfile::tempdir().unwrap();
        crate::git::fixture::init(dir.path());
        let name = |p: &std::path::Path| p.file_name().unwrap().to_str().unwrap().to_string();
        let tree = Scratch::new("land-drafts").unwrap();
        let index = TempIndex::new(dir.path(), "run").unwrap();
        for own in [name(tree.path()), name(index.path())] {
            assert!(scratch_of(std::process::id(), &own), "{own}");
            assert!(!scratch_of(std::process::id() + 1, &own), "{own}");
        }
        for other in [
            "yidam-run-in-4000-7",
            "yidam-run-4000-7-index",
            "yidam-run-in-7",
            "yidam-run-7-index",
            "yidam-propose-7-1-index",
            "yidam-7-1",
        ] {
            assert!(!scratch_of(7, other), "{other}");
        }
    }
}
