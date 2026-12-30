use anyhow::{Context, Result};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::env::{self, Env};

/// The repository this process stands in, for a command that **commits** — and for the few
/// readers whose question is that one: which repository a path a person reads is relative
/// to, or where a corpus-free report (`bench --scaling`) is filed.
///
/// Neither `--root` nor `YIDAM_ROOT` reaches it. #918 drew that line: a command that writes a
/// commit and takes a corpus to write it into is a design question, not a threading bug, and
/// a variable exported for a producer's read-only runs (RFC-0064 §7) must not move a rename
/// or a phase into another checkout. Named rather than inlined so that every caller of
/// [`repo_root`] outside this file is one of the two decisions — this, or [`resolve_root`] —
/// and `tests/gates` can hold it there.
pub fn working_root() -> Result<PathBuf> {
    repo_root()
}

/// [`working_root`] for a command that works on the corpus there, and so needs one.
///
/// A corpus in `sub/` is not at the toplevel, and these commands take no `--root`, so what they
/// said inside `sub/` was that the node named is not one (#2917). [`require_yidam_repo`] and
/// [`note_absent_corpus`] say which directory was read. Outside a git repository there is no
/// toplevel to speak of, and nothing is added to what the command says.
pub fn working_corpus() -> Result<PathBuf> {
    let root = working_root()?;
    if !root.join(".yidam").is_dir() && in_git(&root) {
        note_if_absent(&root, Named::Never);
    }
    Ok(root)
}

pub fn repo_root() -> Result<PathBuf> {
    // `Git::here()`, not `Git::new(dir)`: this *is* the question "which repository is this
    // process standing in", so it is the one caller with no directory to name.
    match crate::git::toplevel(crate::git::Git::here()) {
        Some(top) => Ok(top),
        None => std::env::current_dir().context("current dir fallback"),
    }
}

/// The corpus a server was told to serve, or the one its process happens to be standing in.
///
/// The three `serve` transports each resolved their own root by calling [`repo_root`], which
/// made the working directory load-bearing three times over: a server is spawned by a client,
/// so its working directory is whatever that client happened to use, and `docs/mcp-server.md`
/// had to document `sh -c 'cd … && exec …'` as the way to say which corpus you meant. `--root`
/// is that sentence as a flag (#421), and this is the one place that decides what it means, so
/// a fourth transport cannot quietly disagree with the other three.
///
/// **Without `--root`, nothing changes** — [`repo_root`] answers exactly as it always has,
/// working-directory fallback included, and a report run from nowhere in particular still
/// prints what it found there.
///
/// **With it, the nearest `.yidam/` at or above the named directory is the corpus.** Not
/// `git rev-parse --show-toplevel`, which is how the working directory is resolved and is
/// the wrong rule for a directory someone named: it overshoots every corpus that lives
/// inside another git repository — `examples/streamflow` in this one, and any corpus checked
/// out inside a larger workspace. Pointed straight at such a corpus, toplevel resolution
/// returns the *outer* repository, which has no `.yidam/`, so the flag whose whole job is to
/// end the ambiguity refuses a directory the person had correctly named. Measured, not
/// assumed. Walking up finds the same corpus `cd`-ing there would, in every nesting.
///
/// **And if that walk finds none, the call fails** (#1000). The two arms are different acts,
/// which is why only one of them is tolerant. A working directory is not an assertion: you
/// were somewhere, and the report says what it found there. A named root *is* one — the
/// caller said *that directory is the corpus* — so a typo, a stale path in an agent's MCP
/// config, or a `--root` one level too high is a mistake rather than an empty corpus.
/// Measured by deleting this call and running `tests/suite/root_flag.rs`: of the forty-one rooted
/// commands a default build can reach, **twenty-eight exit 0** against a git repository
/// holding no `.yidam/`. `status` prints **0 nodes**, `open-questions` prints *no open
/// questions*, and `regen` reports every generator current, because `update_file_regen`
/// no-ops on every absent file. Each of those lines is also the honest answer for a corpus
/// that is genuinely empty in that respect — the observation [`require_yidam_repo`]'s own doc
/// comment rejects, and a named root is where it applies to reports as well as gates.
///
/// The check and the messages are [`require_yidam_repo`]'s, unchanged: a named directory that
/// is an unbootstrapped `yidam clone` is told so by name, rather than reading as empty.
///
/// **`YIDAM_ROOT` names one when the flag does not** (RFC-0064 §7), and the flag wins when
/// both are given. It is the same assertion made once per shell instead of once per command —
/// a producer's CI sets it per site and runs the same commands against each — so it is
/// refused on the same terms. An empty value is unset, so `YIDAM_ROOT= yidam …` is the
/// working directory again.
///
/// **A relative root is made absolute first, by [`named_root`]** (#1967), as the unnamed root
/// already is: `repo_root` answers `git rev-parse --show-toplevel`, an absolute path. Every
/// path built from the root is then absolute, so the lexical `..` resolution a link goes
/// through ([`crate::corpus::resolve_target`]) has no leading `..` to drop. Under
/// `--root ../repo` it dropped one from every link, and `graph`, `graph-check` and `lint` asked
/// the filesystem about a path below the working directory instead of in the repository named;
/// a link that climbed past the root's parent into another directory named `repo` read as
/// inside the corpus. A root that is printed is printed absolute under a relative spelling.
///
/// **An absolute root is normalized by the same rule** (#1975), so the walk up starts from the
/// directory a `..` names. `<abs>/repo/../side` was walked as written, its lexical ancestors
/// included `<abs>/repo`, and a directory holding no corpus read that repository and exited 0.
/// A root that is printed is printed normalized under either spelling.
///
/// **An inferred root that holds no corpus is noted, not refused** (#2828).
/// [`note_absent_corpus`] says so once the command has run.
pub fn resolve_root(explicit: Option<&Path>) -> Result<PathBuf> {
    resolve_root_noted(explicit, &Env::process())
}

/// [`resolve_root`] against an environment passed in.
pub(crate) fn resolve_root_noted(explicit: Option<&Path>, env: &Env) -> Result<PathBuf> {
    let root = resolve_root_in(explicit, env)?;
    // A named root with no `.yidam/` was refused above, so this one was inferred.
    note_if_absent(&root, Named::ByFlag);
    Ok(root)
}

/// [`resolve_root`] for a command that reads `YIDAM_ROOT` and has no `--root`, as `cluster` has
/// none. What it says about a missing corpus names the variable.
pub fn resolve_root_without_flag() -> Result<PathBuf> {
    let root = resolve_root(None)?;
    if let Some(absent) = absent().as_mut() {
        absent.named = Named::ByVariable;
    }
    Ok(root)
}

/// [`resolve_root`] against an environment passed in (#2241).
///
/// The decision is this function's. [`resolve_root`] only supplies the process's own
/// environment, so a test names a `YIDAM_ROOT` without setting one on the process, and a
/// caller that already holds an [`Env`] decides from the same snapshot it reads elsewhere.
pub fn resolve_root_in(explicit: Option<&Path>, env: &Env) -> Result<PathBuf> {
    let from_env = env.path(&env::ROOT);
    let Some(dir) = explicit.map(Path::to_path_buf).or(from_env) else {
        return repo_root();
    };
    let named_by_env = explicit.is_none();
    let dir = named_root(&dir);
    let resolved = dir
        .ancestors()
        .find(|d| d.join(".yidam").is_dir())
        .unwrap_or(&dir)
        .to_path_buf();
    // A refusal for a root the variable named says so. The text underneath is about a
    // directory, and a client that was configured by hand and started in some project reads
    // it as though the project were the trouble (#2230).
    require_yidam_repo(&resolved).map_err(|e| {
        if named_by_env {
            anyhow::anyhow!(
                "{e}\n  {} named this directory. Point it at a yidam corpus, or unset it to \
                 use the project's git toplevel.",
                env::ROOT.name
            )
        } else {
            e
        }
    })?;
    Ok(resolved)
}

/// A named root as [`resolve_root`] reads it: absolute, a relative one joined onto the working
/// directory, and normalized lexically by [`crate::corpus::normalize`], whichever way it was
/// spelled.
///
/// **Normalized, so the walk up to a `.yidam/` only visits directories above the one named.**
/// `Path::ancestors` is lexical. For `../nothing-here` as written it visited `..` and then the
/// empty path, and `"".join(".yidam")` is the working directory's own `.yidam/`, which is no
/// ancestor of the named directory: run from inside a corpus, `--root ../nothing-here` read
/// that corpus and exited 0, its JSON `root` an empty string, where #1000 refuses a named
/// directory that holds no corpus. Joined and not normalized, `<cwd>/../nothing-here` would
/// visit `<cwd>` itself the same way, and so did an absolute `<abs>/repo/../side`, which read
/// `<abs>/repo` until #1975.
///
/// What normalizing does to an absolute root: a `..` takes off the component before it, and
/// one at the filesystem root stays there, as the kernel reads it; a `.`, a repeated separator
/// and a trailing separator are dropped. An absolute root spelled with none of those comes
/// back unchanged.
///
/// **Lexical, never `canonicalize`**, so no symlink is resolved and a directory that is not
/// there still gets [`require_yidam_repo`]'s refusal by name. The working directory is the
/// process's own, which the platform reports with its symlinks resolved, so a `..` at the
/// start of a relative value climbs where the kernel would climb. A `..` that follows a
/// symlinked directory *inside* the value does not, absolute or relative: `link/../repo` is
/// `<cwd>/repo` here, and the kernel reads it as `repo` beside wherever `link` points.
///
/// If the working directory cannot be read a relative value is returned as written, which is
/// how every named root was read before.
pub fn named_root(dir: &Path) -> PathBuf {
    std::path::absolute(dir)
        .map(|abs| crate::corpus::normalize(&abs))
        .unwrap_or_else(|_| dir.to_path_buf())
}

/// The directory whose `.yidam.toml` a command about the pin reads.
///
/// A root that is named is a corpus, by [`resolve_root`]'s rule. With none named it is the
/// nearest directory at or above this one that holds the pin or a `.yidam/`, and not git's
/// toplevel: `yidam-vendor-status` runs in the directory of the `mise.toml`, which may be below
/// it, and in a fresh `yidam clone`, which has a pin and no `.yidam/` yet.
pub(crate) fn pinned_root(explicit: Option<&Path>, env: &Env) -> Result<PathBuf> {
    if explicit.is_some() || env.path(&env::ROOT).is_some() {
        return resolve_root_noted(explicit, env);
    }
    let here = std::env::current_dir().context("reading the working directory")?;
    let holds =
        |d: &&Path| d.join(crate::provenance::MANIFEST).is_file() || d.join(".yidam").is_dir();
    let nearest = here.ancestors().find(holds).map(Path::to_path_buf);
    Ok(nearest.unwrap_or(here))
}

/// A repository `yidam clone` made, in which no bootstrap has run yet.
///
/// `clone` writes `.yidam.toml`, copies the template and runs `git init`. `.yidam/` is
/// written at *genesis* — step 8 of the bootstrap dialogue. Between those two moments a
/// repository has a pin and no corpus, and every gate reported that as "not a yidam
/// repository … Derive one with `yidam clone <target>`", naming the command whose output the
/// reader was standing in (#914). The state is not a fault: it is the one bootstrap starts
/// from, and it is recognisable.
///
/// Three conditions, and the last two are what stop this swallowing a real breakage:
///
/// - `.yidam.toml` present and `.yidam/` absent — the pin without the corpus.
/// - A git work tree. A template copied by hand with no `git init` is still "not inside a git
///   repository", which is a different problem with a different remedy.
/// - At most one commit. A repository worked in for months that has *lost* its `.yidam/` is
///   broken rather than new, and the older message is the right one for it. A fresh clone has
///   an unborn `HEAD`; one commit is allowed because the target may be committed before the
///   dialogue is run.
pub fn is_unbootstrapped_clone(root: &Path) -> bool {
    if !root.join(crate::provenance::MANIFEST).is_file() || root.join(".yidam").is_dir() {
        return false;
    }
    // Both questions go through [`crate::git::Git`], like the two spawns above and every
    // other production read since #929. It strips an inherited `GIT_DIR`, which would
    // otherwise answer both of them about whichever repository exported it rather than
    // about `root` — and this predicate exists precisely to tell two directories apart.
    if !crate::git::Git::new(root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .succeeded()
    {
        return false;
    }
    // An unborn `HEAD` makes `rev-list` fail, and that is zero commits rather than a
    // broken repository — it is also the common case, because `clone` runs `git init` and
    // commits nothing. The work-tree check above is what makes the distinction safe.
    match crate::git::Git::new(root)
        .args(["rev-list", "--count"])
        .rev("HEAD")
        .try_run()
    {
        None => true,
        Some(count) => count.parse::<u32>().is_ok_and(|n| n <= 1),
    }
}

/// The command that writes a corpus into a git repository yidam never bootstrapped. The
/// refusal below and `yidam doctor`'s `repository` row both name it, from here, so the two
/// cannot give a reader different next steps for the same state (#1884).
pub const INIT_COMMAND: &str = "yidam init";

/// The next step from a directory that is not inside any git repository: make it one, then
/// write a corpus. Built from [`INIT_COMMAND`] and shared the same way, so the refusal and
/// `doctor`'s row name the same two commands in the same order (#2270).
pub fn outside_git_remedy() -> String {
    format!("git init, then {INIT_COMMAND}")
}

/// What makes a directory the template, rather than something the template produced.
///
/// `clone` copies the directory it is run from, and nothing asked whether that directory was
/// the template (#913). Both answers it got wrong were reachable from the quickstart, which
/// ends in `/tmp/streamflow` and then says `yidam clone ~/my-corpus`: from an empty directory
/// it wrote a target holding one file, `.yidam.toml`; from a copy of `examples/streamflow` it
/// copied 21 files of someone else's domain and announced streamflow's own genesis sha as a
/// yidam pin. Both exited 0.
///
/// These two directories are the discovery predicate because they are what a derived
/// repository does **not** have. `yidam/prelude/` is vendored into `.yidam/.vendor/` and the
/// directory itself is deleted at genesis; `sadhana/` is the scaffold, consumed in step 3 and
/// deleted with it. A repository that came out of bootstrap therefore fails this test, which
/// is the point: it is not a template and cannot be cloned again.
pub const TEMPLATE_MARKERS: &[&str] = &["yidam/prelude", "sadhana"];

/// The [`TEMPLATE_MARKERS`] this directory lacks. Empty means it is the template.
pub fn missing_template_markers(root: &Path) -> Vec<&'static str> {
    TEMPLATE_MARKERS
        .iter()
        .copied()
        .filter(|m| !root.join(m).is_dir())
        .collect()
}

/// Whether `root` is a checkout of the template: both [`TEMPLATE_MARKERS`] directories are
/// present. One of the two is not enough — `clone` and `overlay` treat a single missing
/// marker as "not a template", and so does every other caller, from this one predicate.
///
/// A directory holding the `.yidam.toml` pin is never the template, whatever its commit
/// count: the pin is what `yidam clone` writes, so a directory with one is something the
/// template produced, and it may still carry both marker directories until genesis.
/// [`is_unbootstrapped_clone`] only recognises such a directory while it has at most one
/// commit; the pin is what keeps it from being read as the template afterwards.
pub fn is_template_root(root: &Path) -> bool {
    !root.join(crate::provenance::MANIFEST).is_file() && missing_template_markers(root).is_empty()
}

/// What a template checkout is told to run, in place of `init` (#1888). The gates' refusal,
/// `yidam doctor`'s `repository` row and `init`'s own refusal share it, so the three name
/// the same next step for the same directory.
pub const TEMPLATE_REMEDY: &str = "yidam clone <target>";

/// What a fresh clone is told to do next, before `.yidam/` exists (#2269). The gates' refusal
/// for an un-bootstrapped clone and `yidam clone`'s own last lines share it, so the reader who
/// runs a gate first and the reader who only ran `clone` are pointed at the same file.
pub const BOOTSTRAP_REMEDY: &str = "Open this repository with an agent and start at BOOTSTRAP.md.";

/// Fail unless this directory really is a yidam-derived repository.
///
/// Two callers, and they are the two ways a root is arrived at. [`resolve_root`] calls this
/// on a root that was **named** — every command, report or gate, because naming a directory
/// is an assertion that it is the corpus (#1000). A gate calls it on a root that was
/// **inferred**, for the reason below.
///
/// [`repo_root`] falls back to the working directory when `git rev-parse` fails, which is
/// what lets every report run somewhere no repository exists. For a *report* that is
/// tolerable — it prints that it found nothing. For a **gate** it is not: run
/// `yidam graph-check` from an empty directory and it prints "No corpus content found"
/// and **exits 0**. A misconfigured repository and a clean one were the same observation,
/// which is the one thing a gate must never allow. A derived repository that has never
/// been able to see itself passes every check it runs, forever, and nothing says so.
///
/// The test is `.yidam/`, not the corpus: a repository bootstrapped an hour ago has the
/// directory and no nodes in it yet, and that is a legitimate empty corpus rather than an
/// absent one. `.yidam/` is written at genesis and is what `repo_root` should have found.
pub fn require_yidam_repo(root: &Path) -> Result<()> {
    if root.join(".yidam").is_dir() {
        return Ok(());
    }
    // Every message below says it, so `note_absent_corpus` does not say it again.
    let inferred = absent().take().filter(|a| a.root == root);

    if is_unbootstrapped_clone(root) {
        anyhow::bail!(
            "not bootstrapped yet: {} was derived from yidam and has no .yidam/ directory\n  \
             `yidam clone` copied the template and pinned the commit it came from in \
             .yidam.toml. The ontology dialogue that writes .yidam/ has not run, so there is \
             no corpus for this command to read yet. {BOOTSTRAP_REMEDY}",
            root.display()
        )
    }

    // Before the remedies below, which are for a reader who has no corpus. `yidam init` would
    // write a second one, at the top (#2917).
    let here = std::env::current_dir().ok();
    let within = here.as_deref().and_then(|h| corpus_within(root, h));
    if let Some((corpus, absent)) = within.zip(inferred) {
        anyhow::bail!(
            "not a yidam repository: {} has no .yidam/ directory\n  {}\n  {}",
            root.display(),
            absent.named.rule(),
            absent.named.inside(corpus),
        )
    }

    // The template: both marker directories and no `.yidam/`. After the un-bootstrapped-clone
    // branch on purpose: a fresh `yidam clone` output carries the same two directories until
    // genesis, and what tells the two apart is the `.yidam.toml` pin `clone` writes and the
    // template does not have, which `is_unbootstrapped_clone` asks for first. Before the
    // generic git branch, which would tell a contributor to write a corpus into the template
    // (#1888).
    if is_template_root(root) {
        anyhow::bail!(
            "not a yidam repository: {} is the yidam template and has no .yidam/ directory\n  \
             This checkout is the template a corpus is derived from, not a corpus. Its gates \
             are the cargo tests under yidam/cli. To start a corpus, run `{TEMPLATE_REMEDY}` \
             from here and work in the clone; `yidam init` would write a placeholder corpus \
             into the template itself, so it refuses here.",
            root.display()
        )
    }

    // `-C root`, because the question is whether *this* directory is in a repository. Without
    // it this asked about the process's working directory and reported the answer as though it
    // were about `root` — invisible while the two were always the same directory, and wrong
    // the moment `--root` let them differ: a corpus-less directory named on the command line
    // was described as "not inside a git repository" on the strength of where the client
    // happened to start the server.
    if in_git(root) {
        anyhow::bail!(
            "not a yidam repository: {} has no .yidam/ directory\n  \
             This is a git repository, but not one yidam bootstrapped. Write the smallest \
             corpus here with `{INIT_COMMAND}`, then edit what it wrote. (`yidam clone` and \
             `yidam overlay` copy the template out of a yidam checkout, so they only run \
             from one — which is why they are not the first suggestion.)",
            root.display()
        )
    }
    anyhow::bail!(
        "not a yidam repository: {} is not inside a git repository\n  \
         yidam locates a repository with `git rev-parse --show-toplevel` and found none \
         here. To start a corpus here, run: {}.",
        root.display(),
        outside_git_remedy()
    )
}

/// How the command that inferred a root can be given another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Named {
    /// By `--root`, or by `YIDAM_ROOT`.
    ByFlag,
    /// By `YIDAM_ROOT` alone: [`resolve_root_without_flag`].
    ByVariable,
    /// In no way: [`working_corpus`].
    Never,
}

impl Named {
    /// Why the root is the one it is.
    fn rule(self) -> &'static str {
        match self {
            Self::ByFlag => "With no `--root`, that is where yidam looks for the corpus.",
            Self::ByVariable => {
                "With no `YIDAM_ROOT`, that is where this command looks for the corpus."
            }
            Self::Never => {
                "This command works on the corpus at the git toplevel, and takes no other root."
            }
        }
    }

    /// What a reader standing in `corpus` is told.
    fn inside(self, corpus: &Path) -> String {
        let at = format!(
            "The working directory is inside the corpus at {}",
            corpus.display()
        );
        match self {
            Self::ByFlag => format!("{at}. Pass `--root .` to read it."),
            Self::ByVariable => format!("{at}. Set `YIDAM_ROOT=.` to read it."),
            Self::Never => format!("{at}, which it did not read."),
        }
    }
}

/// The corpus that holds `here`: the one `--root .` reads, by the walk [`resolve_root_in`] makes.
fn corpus_around(here: &Path) -> Option<&Path> {
    here.ancestors().find(|d| d.join(".yidam").is_dir())
}

/// [`corpus_around`], where that corpus is inside `root`: the one a reader was working in when
/// the root overshot it. A corpus above `root` is another repository's, or holds a directory
/// that is in no repository, and the remedy there is for `root` itself.
pub(crate) fn corpus_within<'a>(root: &Path, here: &'a Path) -> Option<&'a Path> {
    // git and the process may spell one directory two ways.
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    corpus_around(here).filter(|corpus| real(corpus).starts_with(real(root)))
}

/// Whether `dir` is in a git work tree.
fn in_git(dir: &Path) -> bool {
    crate::git::Git::new(dir)
        .args(["rev-parse", "--show-toplevel"])
        .succeeded()
}

/// An inferred root that was handed to a command, and that held no `.yidam/`.
#[derive(Debug, Clone)]
struct Absent {
    root: PathBuf,
    named: Named,
    /// Whether the command has an answer without a corpus. See [`corpus_is_optional`].
    optional: bool,
}

/// What [`note_absent_corpus`] has to say, if anything.
///
/// Process state, because the two ends are apart. Only [`resolve_root`] knows that a root was
/// inferred and held nothing, and only `main` knows that the command is over. Printing from
/// `resolve_root` would put the note above the refusal of every gate, which says the same thing.
static ABSENT: Mutex<Option<Absent>> = Mutex::new(None);

fn absent() -> MutexGuard<'static, Option<Absent>> {
    ABSENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Remember that `root`, which was inferred, holds no `.yidam/`.
fn note_if_absent(root: &Path, named: Named) {
    if !root.join(".yidam").is_dir() {
        *absent() = Some(Absent {
            root: root.to_path_buf(),
            named,
            optional: false,
        });
    }
}

/// The command that is running answers without a corpus: `policy check` from the rules this
/// binary carries, `index verify --index` from the directory it is given. The absence is then
/// worth a line only where the working directory is inside a corpus. Call it after
/// [`resolve_root`].
pub fn corpus_is_optional() {
    if let Some(absent) = absent().as_mut() {
        absent.optional = true;
    }
}

/// Say on stderr that the command read a root holding no corpus (#2828).
///
/// `main` calls it after every command. A corpus in `sub/` of a git repository is not at the
/// toplevel, so `yidam status` run inside `sub/` printed 0 nodes and exited 0, and nothing said
/// that the corpus had not been read. The root is still the toplevel and the exit code does not
/// change.
///
/// Silent where the root was named or held a corpus, where [`require_yidam_repo`] already
/// refused, and for a command that takes its root another way: [`working_root`] itself, or
/// [`resolve_root_in`] as `doctor` and `hook` do.
pub fn note_absent_corpus() {
    let Some(absent) = absent().take() else {
        return;
    };
    let here = std::env::current_dir().ok();
    if let Some(note) = absent_corpus_note(&absent, here.as_deref()) {
        // Not `eprintln!`: an editor that has gone away must not turn `serve --lsp`'s exit
        // into a panic.
        crate::stderr::log_line!("{note}");
    }
}

/// The text of [`note_absent_corpus`], for a process standing in `here`.
///
/// The corpus it names is the one [`corpus_around`] finds. With none to name, the template and a
/// clone that has not been bootstrapped get no note: neither is meant to hold a corpus yet. A
/// bare repository gets none either way. It has no working tree for a `.yidam/` to be in, `diff`
/// reads its revisions all the same, and `--root` refuses it.
fn absent_corpus_note(absent: &Absent, here: Option<&Path>) -> Option<String> {
    let root = &absent.root;
    // The command may have written one since, as `tonpa add` does.
    if root.join(".yidam").is_dir() {
        return None;
    }
    let around = here.and_then(corpus_around);
    if around.is_none()
        && (absent.optional || is_template_root(root) || is_unbootstrapped_clone(root))
    {
        return None;
    }
    let bare = crate::git::Git::new(root)
        .args(["rev-parse", "--is-bare-repository"])
        .try_run();
    if bare.as_deref() == Some("true") {
        return None;
    }
    let next = match (around, absent.named) {
        (Some(corpus), named) => format!("\n      {}", named.inside(corpus)),
        (None, Named::ByFlag) => "\n      Pass `--root <DIR>` to name a corpus.".to_string(),
        (None, Named::ByVariable | Named::Never) => String::new(),
    };
    Some(format!(
        "note: {} has no .yidam/ directory. {}{next}",
        root.display(),
        absent.named.rule(),
    ))
}

pub fn yidam_corpus_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("corpus")
}

/// The class an instance belongs to, from its path: the first directory under the corpus.
///
/// `.yidam/corpus/person/x.yml` → `person`, and `.yidam/corpus/gage/sub/x.yml` → `gage`: a
/// subdirectory files a node, and does not make it a class of its own (#1958). The corpus is
/// found by the last `.yidam/corpus` in the path, or a fetched dependency's
/// `.yidam/tonpa/<name>/corpus`. A relative path with neither is read as relative to the
/// corpus — the key form `gage/sub/outlet` that a citation resolves.
///
/// A path with no directory between the corpus and the file keeps the old answer, the
/// directory holding it: `.yidam/corpus/x.yml` → `corpus`, and `x.yml` → `""`. The walker
/// never yields such a file as a node, so this is only what a stray caller sees.
///
/// **The one derivation, and it is one on purpose.** This rule is applied twice at different
/// times: `yidam embed` writes it onto every record, and so into every index row and every
/// vector pushed to a remote bucket; the query path recomputes it from the file on disk. Those
/// were two functions with the same body in two modules, and RFC-0033 §4.5 declined to push an
/// anchored step's class filter to a vector service on exactly that premise — that they agree
/// today and nothing holds them to it. One function is what holds them to it, for every index
/// this binary builds.
///
/// It does not, and cannot, hold an index some *other* binary built. That half is discharged
/// where it can be: `cmd/query/anchor.rs` checks the rows a pushed filter returned against
/// this function before trusting the narrowing, and falls back to the wide fetch when they
/// disagree.
pub fn class_of_path(path: &Path) -> String {
    let parts: Vec<&std::ffi::OsStr> = path
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s),
            _ => None,
        })
        .collect();
    let is_corpus = |i: usize| {
        parts[i] == "corpus"
            && ((i >= 1 && parts[i - 1] == ".yidam")
                || (i >= 3 && parts[i - 3] == ".yidam" && parts[i - 2] == "tonpa"))
    };
    let under = match (0..parts.len()).rev().find(|&i| is_corpus(i)) {
        Some(at) => &parts[at + 1..],
        None if !path.has_root() => &parts[..],
        None => &[][..],
    };
    match under {
        [class, _, ..] => class.to_string_lossy().into_owned(),
        _ => path
            .parent()
            .and_then(|d| d.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

/// Whether a record's recorded `class` is the one [`class_of_path`] derives from its path.
///
/// The check `index_build` runs over every record before an index is allowed to declare
/// `class_source` — see [`crate::embed_config::CLASS_SOURCE_TOP_DIRECTORY`]. It lives here
/// rather than beside its caller because its caller is behind `--features vector-read`, and this is
/// the decision, not the plumbing: a predicate only the heavy build can compile is one no pull
/// request checks.
///
/// **A catalog source is not a node and is not held to this.** A source's `class` is its
/// catalog `type` — `paper`, `dataset`, `api` — and it sits under `.yidam/catalog/`, so the
/// two were never the same quantity. The claim being made is about the corpus nodes an
/// anchored step narrows over, and the query path's ownership residual rejects a source row
/// before any class is compared.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
pub fn class_matches_path(path: &str, class: &str) -> bool {
    let path = Path::new(path);
    // [`Path::starts_with`] compares components rather than text. It matters on Windows,
    // where a record's separator is `\` and a textual prefix test against `.yidam/corpus`
    // would exempt every node — a check that passes having looked at nothing. Not asserted in
    // the tests below: such a path is a single component on the platforms CI runs, so the
    // assertion would pin this runner rather than the rule.
    if !path.starts_with(".yidam/corpus") {
        return true;
    }
    class_of_path(path) == class
}

/// What a repository-relative path names, as an RFC-0032 reference.
///
/// **The one derivation from a path to a reference.** `yidam migrate references`, which left in
/// `cli/v0.39.0`, had it as a private `locate` that rendered a string; #835 needed the same rule for a row that came back
/// from a shared vector index, where the path is all there is and the corpus is another
/// repository. Two functions mapping `.yidam/corpus/<class>/<name>.yml` to a `node` would be
/// the shape RFC-0032 §1 diagnoses — a reference form invented per surface — reintroduced by
/// the work that is supposed to end it.
///
/// `corpus` is the authority: `None` renders the relative form a corpus uses about itself, and
/// `Some(<genesis12>)` the absolute identifier for a node in another corpus. It is never
/// checked against anything here, because nothing on this side of a remote index can check it.
///
/// `None` for a path this repository's layout gives no kind to — a README, an ontology file, a
/// path outside the corpus. That is not a failure: a caller renders what it can name and says
/// nothing about what it cannot, which is what the resource surface already does for a kind it
/// cannot serve.
pub fn reference_of_path(corpus: Option<&str>, rel: &Path) -> Option<yidam_core::uri::Reference> {
    use yidam_core::uri::Kind;

    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    fn stem(s: &str) -> &str {
        s.strip_suffix(".yml")
            .or_else(|| s.strip_suffix(".md"))
            .unwrap_or(s)
    }
    let (kind, path, fragment) = match parts.as_slice() {
        // An `.ont.yml` is the class declaration, not an instance of one. It sits in the same
        // directory as the nodes and is not a node.
        [".yidam", "corpus", class, name] if !name.ends_with(".ont.yml") => {
            (Kind::Node, format!("{class}/{}", stem(name)), None)
        }
        [".yidam", "catalog", name] => (Kind::Catalog, stem(name).to_string(), None),
        [".yidam", "decisions", name] => (Kind::Decision, stem(name).to_string(), None),
        [".yidam", "skills", name] => (Kind::Skill, stem(name).to_string(), None),
        ["crates", name] => (Kind::Crate, (*name).to_string(), None),
        // A crate's `<path>` is one segment (RFC-0032 §4.1's arity rule), so a file inside one
        // is the fragment — which §4.4's amendment widened to admit exactly this.
        ["crates", name, rest @ ..] => (Kind::Crate, (*name).to_string(), Some(rest.join("/"))),
        _ => return None,
    };
    Some(yidam_core::uri::Reference {
        corpus: corpus.map(str::to_string),
        kind,
        path,
        rev: None,
        fragment,
    })
}

pub fn yidam_catalog_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("catalog")
}

pub fn yidam_skills_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("skills")
}

pub fn yidam_decisions_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("decisions")
}

/// Questions this repository addresses to a corpus it depends on (#1467), one directory per
/// dependency.
pub fn yidam_asks_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("asks")
}

/// The rules this repository writes about itself (RFC-0024).
///
/// Absent in every corpus until somebody overrides a decision, which is why nothing here
/// creates it: the binary carries the default policy, and this directory exists only to
/// disagree with it.
pub fn yidam_policy_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("policy")
}

/// The domain articles this repository was born with (#593): each one's prose, and where it
/// has one, its rule and the rule's test. Written in the genesis commit and never after, so
/// lint reads each rule from that commit and reports this directory's drift from it.
/// Absent in every repository whose bootstrap consumed no constitutional augmentation.
pub fn yidam_constitution_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("constitution")
}

/// The sangha's governance records: `PROTOCOL.md`, `electors.md`, `positions/`,
/// `resolutions/`. Absent in single-elector repositories, where collective mode is
/// opt-in — every caller must tolerate it not existing.
pub fn yidam_sangha_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("sangha")
}

pub fn yidam_embeddings_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("embeddings")
}

pub fn yidam_index_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("index")
}

/// What this corpus computed about itself — one file per calculator result (RFC-0026 §4.1).
///
/// Absent in most repositories, and nothing here creates it: a run writes it, and a corpus
/// that declares no calculator has nothing to put in it. It is committed, unlike
/// [`yidam_index_dir`], because a computed quantity is an assertion this repository is making
/// and the commit that landed it is the record of what it was computed from.
pub fn yidam_computed_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("computed")
}

/// The benchmark's fixed inputs — `goals.yml`, and later the scaling generator's config.
///
/// Absent in most repositories, and `bench` says so rather than inventing a goal set: a
/// benchmark that supplies its own goals is measuring whoever wrote the fallback.
pub fn yidam_bench_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("bench")
}

pub fn samudaya_dir(root: &Path) -> PathBuf {
    root.join("samudaya")
}

// Not gated on the `tonpa` feature, and that is the point: the feature buys the
// network — resolving a source, fetching an archive, writing a lock. READING a
// dependency that is already on disk needs none of it, and a derived repository
// installs the light build, so gating these made an installed dependency
// invisible to the only binary that repository has.
pub fn tonpa_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("tonpa")
}

// Ungated for the same reason as `tonpa_dir`. This was gated one commit ago on the argument
// that only the fetching commands read the declaration — which stopped being true the moment
// a *path* dependency existed, because a path dependency has nothing on disk under
// `.yidam/tonpa/` and the declaration is the only record that it exists at all.
pub fn tonpa_config_path(root: &Path) -> PathBuf {
    root.join(".yidam").join("tonpa.toml")
}

// Third in the same family, ungated for the same reason, and named here rather than spelled
// `dir.join("tonpa.lock")` at each call site — `doctor` is now a second reader of the lock
// and a second spelling of where it lives is how the two would drift apart.
pub fn tonpa_lock_path(root: &Path) -> PathBuf {
    tonpa_dir(root).join("tonpa.lock")
}

// ── the binary that is answering ──────────────────────────────────────────────
//
// The pin is per repository; an installed binary is per machine. `directories.md` records
// that hazard as an *installation* problem — `cargo install` with no `--root` making the
// last repository to build the winner. The same hazard arrives through *invocation* and
// needs no mis-installation at all: a `yidam` left in `~/.cargo/bin` by any earlier install
// shadows `.yidam/bin/yidam` for any process whose `PATH` puts cargo's directory first,
// which is what a shell sourcing a Rust environment does by default.
//
// The derived repository's `mise.toml` puts `.yidam/bin` first for anything mise runs —
// its own config, not the inherited task file, which cannot carry an `[env]` section and
// spent a while proving it. That guards a human shell. It does not guard a script, a CI
// step, or an agent assembling `PATH` itself, and those are increasingly what runs these
// commands.
//
// The failure is quiet in the way that matters. An older binary lacking a subcommand exits
// with `unrecognized subcommand`, and inside a script with output redirected — which is how
// a regen step is usually written — that is indistinguishable from success. It happened
// twice in one derived repository; neither time was it caught by the thing that failed.

/// The binary this repository pins, whether or not it is the one running.
pub fn yidam_bin_path(root: &Path) -> PathBuf {
    root.join(".yidam")
        .join("bin")
        .join(format!("yidam{}", std::env::consts::EXE_SUFFIX))
}

/// Which `yidam` is answering for a repository.
#[derive(Debug, PartialEq, Eq)]
pub enum Pinned {
    /// No `.yidam/bin/yidam`. The repository does not pin a binary, so nothing is shadowed.
    Unpinned,
    /// The running binary is the pinned one.
    Running,
    /// A different binary is answering for this repository.
    Shadowed { pinned: PathBuf, running: PathBuf },
}

/// Compare the running binary against the repository's pin.
///
/// `running` is passed rather than read so the comparison is testable; production callers
/// hand it [`std::env::current_exe`]. Both sides are canonicalized, because the interesting
/// case is two paths that name one file through a symlink and must not be reported as a
/// conflict.
pub fn pinned_binary(root: &Path, running: Option<&Path>) -> Pinned {
    let pinned = yidam_bin_path(root);
    if !pinned.exists() {
        return Pinned::Unpinned;
    }
    let Some(running) = running else {
        return Pinned::Unpinned;
    };
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if real(&pinned) == real(running) {
        Pinned::Running
    } else {
        Pinned::Shadowed {
            pinned,
            running: running.to_path_buf(),
        }
    }
}

/// The stderr warning for a shadowed pin, or `None` when nothing is wrong.
///
/// Text, and on stderr, so a `--format json` consumer reading stdout is unaffected.
pub fn shadowed_warning(status: &Pinned) -> Option<String> {
    let Pinned::Shadowed { pinned, running } = status else {
        return None;
    };
    Some(format!(
        "warning: this repository pins a yidam binary, and a different one is answering\n\
         \x20        running: {}\n\
         \x20         pinned: {}\n\
         \x20        Put `.yidam/bin` first on PATH. An older binary missing a subcommand \
         exits with\n\
         \x20        `unrecognized subcommand`, which a script with output redirected \
         cannot tell from success.",
        running.display(),
        pinned.display()
    ))
}

/// Say so on stderr when a binary other than the repository's pin is answering.
///
/// Called once per invocation rather than per command, because the routes that hit this are
/// the ones nobody anticipated. Failures to locate the repository or the running binary are
/// swallowed: this is a warning about a hazard, not a check anything depends on.
pub fn warn_if_shadowed() {
    let Ok(root) = repo_root() else { return };
    let running = std::env::current_exe().ok();
    if let Some(msg) = shadowed_warning(&pinned_binary(&root, running.as_deref())) {
        crate::stderr::log_line!("{msg}");
    }
}

/// Where the binary that just refused a command actually lives.
///
/// clap reports an unrecognized subcommand without saying who did not recognize it, and the
/// answer is often "a binary older than the command you typed, from somewhere you did not
/// mean". Naming the executable turns that into one line.
pub fn running_binary_note() -> String {
    let running = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "<unknown>".to_string());
    let mut note = format!("note: the binary that answered is {running}");
    if let Ok(root) = repo_root() {
        let pinned = yidam_bin_path(&root);
        if pinned.exists() {
            let _ = write!(
                note,
                "\nnote: this repository pins {}. If the command exists there and not here, \
                 `.yidam/bin` is not first on PATH.",
                pinned.display()
            );
        }
    }
    note
}

/// A path as the forward-slash string a report, an id or a comparison reads (#1637).
///
/// The separator is rewritten on Windows only. Elsewhere `\` is a character a file name may
/// hold, and a name that lost it is another file's (#2952). It is not a normalization: `./`,
/// `..` and a trailing separator survive. `tests/gates/path_separators.rs` holds the inline
/// form to the one copy in [`slash_str`].
pub fn slash(p: &Path) -> String {
    match cfg!(windows) {
        true => slash_str(&p.to_string_lossy()),
        false => p.to_string_lossy().into_owned(),
    }
}

/// Every `\` in text as `/`, on every system: for a path somebody wrote, such as a link's target
/// (#1951) or a declared path, which a Mac and Windows have to read alike. A path this machine
/// gave is [`slash`]'s.
pub fn slash_str(s: &str) -> String {
    s.replace('\\', "/")
}

/// `path` relative to `root`, as the string an id, a finding and a baseline key are written in:
/// [`slash`] of what is below `root`.
pub fn rel_to(root: &Path, path: &Path) -> String {
    slash(path.strip_prefix(root).unwrap_or(path))
}

/// Why a path a corpus file declares cannot be read as relative with `/` between its segments,
/// or `None` when it can. The caller still refuses a leading `/` and a `..` segment.
///
/// A check that splits on `/` alone reads `..\..\x`, `C:\x`, `C:x` and `\\server\share` as one
/// harmless name, and on Windows each of them leaves the corpus (#1673). They are refused on
/// **every** system and not only there: a corpus written on one is read on another, and a
/// declaration a person reviewed on a Mac must not mean another place on Windows. The cost is a
/// file whose name holds a `\`, or a top-level one such as `a:b`. Windows can hold neither.
pub fn foreign_path(path: &str) -> Option<&'static str> {
    if path.contains('\\') {
        return Some("it has a backslash; `/` is the only separator");
    }
    // Some callers drop a leading `./` or `/` before they join, so it does not hide a drive.
    let first = path.split('/').find(|s| !s.is_empty() && *s != ".")?;
    match first.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => {
            Some("it starts with a drive prefix such as `C:`")
        }
        _ => None,
    }
}

/// `path` as the path of a `file://` url: it starts with `/`, and nothing is escaped yet.
///
/// On Windows `C:\a` is `/C:/a`, and the verbatim `\\?\` that canonicalization adds is dropped,
/// because no other program reads it in a url. [`from_url_path`] is the way back.
pub fn to_url_path(path: &Path) -> String {
    match cfg!(windows) {
        true => windows_url_path(&slash(path)),
        false => slash(path),
    }
}

fn windows_url_path(slashed: &str) -> String {
    let bare = match slashed.strip_prefix("//?/UNC/") {
        Some(share) => format!("//{share}"),
        None => slashed.strip_prefix("//?/").unwrap_or(slashed).to_string(),
    };
    match has_drive(&bare) {
        true => format!("/{bare}"),
        false => bare,
    }
}

/// The path a decoded `file://` url path names. On Windows `/C:/a` is `C:\a`, with the
/// system's separator, because a message joins names onto it and prints the whole.
pub fn from_url_path(path: &str) -> String {
    match cfg!(windows) {
        true => windows_path_of_url(path).replace('/', r"\"),
        false => path.to_string(),
    }
}

fn windows_path_of_url(path: &str) -> &str {
    path.strip_prefix('/')
        .filter(|rest| has_drive(rest))
        .unwrap_or(path)
}

/// The byte a percent-escape names, given the bytes after its `%`. `None` unless the first two
/// are hex digits.
///
/// Not `from_str_radix`, which takes a sign and so read `%+1` as the byte 1 (#2824). Bytes and
/// not text, because two bytes on can be inside a character.
pub fn escaped_byte(after: &[u8]) -> Option<u8> {
    let [high, low, ..] = after else {
        return None;
    };
    Some(hex(*high)? << 4 | hex(*low)?)
}

fn hex(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// Whether `s` begins with a drive, `C:`, and a separator or nothing.
fn has_drive(s: &str) -> bool {
    matches!(s.as_bytes(), [d, b':'] | [d, b':', b'/', ..] if d.is_ascii_alphabetic())
}

#[cfg(test)]
mod foreign_path_tests {
    use super::*;

    /// Each spelling is refused here, whichever system the test runs on.
    #[test]
    fn a_windows_path_is_refused_everywhere() {
        for bad in [
            r"..\..\x",
            r"C:\x",
            "C:x",
            "c:/x",
            "./C:/x",
            r"\\server\share\x",
            r"\x",
            r"a/..\..\x",
        ] {
            assert!(foreign_path(bad).is_some(), "{bad}");
        }
        for good in ["a/b.yml", "./a", "web/**", "", "12:30.md", "ab:c", "a/b:c"] {
            assert_eq!(foreign_path(good), None, "{good}");
        }
    }

    /// Why it matters there: the join leaves the root, and no `/`-split sees it.
    #[cfg(windows)]
    #[test]
    fn each_refused_absolute_spelling_leaves_the_root_on_windows() {
        let root = Path::new(r"D:\corpus");
        for bad in [r"C:\x", "C:x", "c:/x", r"\\server\share\x", r"\x"] {
            assert!(!root.join(bad).starts_with(root), "{bad}");
        }
        assert!(Path::new(r"..\..\x")
            .components()
            .any(|c| c == std::path::Component::ParentDir));
    }
}

#[cfg(test)]
mod url_path_tests {
    use super::*;

    /// Both directions, for the Windows rules on any platform.
    #[test]
    fn a_windows_path_survives_the_trip_through_a_url_path() {
        for (path, url, back) in [
            ("C:/a/b c.yml", "/C:/a/b c.yml", "C:/a/b c.yml"),
            ("c:/", "/c:/", "c:/"),
            ("//?/C:/a", "/C:/a", "C:/a"),
            ("//?/UNC/host/share/a", "//host/share/a", "//host/share/a"),
            ("//host/share/a", "//host/share/a", "//host/share/a"),
            ("/a/b", "/a/b", "/a/b"),
        ] {
            assert_eq!(windows_url_path(path), url);
            assert_eq!(windows_path_of_url(url), back);
        }
    }

    /// A name that only looks like a drive is a name.
    #[test]
    fn only_a_drive_is_read_as_one() {
        for path in ["/ab:/c", "/1:/c", "/C:x/y", "/"] {
            assert_eq!(windows_path_of_url(path), path);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_unix_path_is_its_own_url_path() {
        for path in ["/C:/a", "/a\\b", "/a b"] {
            assert_eq!(to_url_path(Path::new(path)), path);
            assert_eq!(from_url_path(path), path);
        }
    }
}

#[cfg(test)]
mod slash_tests {
    use super::*;

    #[test]
    fn text_loses_every_backslash_and_a_path_loses_its_separators() {
        assert_eq!(slash_str(r"a\b\c.yml"), "a/b/c.yml");
        assert_eq!(slash_str("./a/../b/"), "./a/../b/");
        let path = if cfg!(windows) { "x/y" } else { r"x\y" };
        assert_eq!(slash(Path::new(r"x\y")), path);
        assert_eq!(rel_to(Path::new("a"), &Path::new("a").join(r"x\y")), path);
        assert_eq!(slash(Path::new("")), "");
    }
}

#[cfg(test)]
mod pinned_tests {
    use super::*;
    use tempfile::TempDir;

    fn repo_with_pin(tmp: &TempDir) -> PathBuf {
        let bin = yidam_bin_path(tmp.path());
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, b"#!/bin/sh\n").unwrap();
        bin
    }

    /// A repository that pins nothing cannot be shadowed, and must not be warned at.
    /// This is every repository that is not a yidam derivation, including yidam itself.
    #[test]
    fn a_repository_without_a_pin_is_never_shadowed() {
        let tmp = TempDir::new().unwrap();
        let elsewhere = tmp.path().join("cargo/bin/yidam");
        assert_eq!(
            pinned_binary(tmp.path(), Some(&elsewhere)),
            Pinned::Unpinned
        );
        assert_eq!(shadowed_warning(&Pinned::Unpinned), None);
    }

    #[test]
    fn the_pinned_binary_running_itself_is_silent() {
        let tmp = TempDir::new().unwrap();
        let bin = repo_with_pin(&tmp);
        assert_eq!(pinned_binary(tmp.path(), Some(&bin)), Pinned::Running);
        assert_eq!(shadowed_warning(&Pinned::Running), None);
    }

    /// The reported case: a `yidam` from `~/.cargo/bin` answering for a repository that
    /// pins its own. Both paths are named, because the useful part of the warning is which
    /// two files disagree.
    #[test]
    fn a_binary_from_elsewhere_is_reported_with_both_paths() {
        let tmp = TempDir::new().unwrap();
        let pinned = repo_with_pin(&tmp);
        let stale = tmp.path().join("home/.cargo/bin/yidam");
        std::fs::create_dir_all(stale.parent().unwrap()).unwrap();
        std::fs::write(&stale, b"#!/bin/sh\n").unwrap();

        let status = pinned_binary(tmp.path(), Some(&stale));
        assert_eq!(
            status,
            Pinned::Shadowed {
                pinned: pinned.clone(),
                running: stale.clone(),
            }
        );
        let msg = shadowed_warning(&status).expect("a shadowed pin warns");
        assert!(msg.contains(&stale.display().to_string()), "{msg}");
        assert!(msg.contains(&pinned.display().to_string()), "{msg}");
        // The quiet half is the point: say why a silent no-op is the shape to expect.
        assert!(msg.contains("unrecognized subcommand"), "{msg}");
    }

    /// One file reached by two paths is not two binaries. Without this, a repository whose
    /// `.yidam/bin/yidam` is a symlink to the build output warns on every invocation, and a
    /// warning that is always wrong is one nobody reads when it is right.
    #[test]
    fn a_symlink_to_the_pinned_binary_is_the_pinned_binary() {
        let tmp = TempDir::new().unwrap();
        let bin = repo_with_pin(&tmp);
        let link = tmp.path().join("link-to-yidam");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&bin, &link).unwrap();
        #[cfg(not(unix))]
        std::fs::copy(&bin, &link).unwrap();
        #[cfg(unix)]
        assert_eq!(pinned_binary(tmp.path(), Some(&link)), Pinned::Running);
    }

    /// Not knowing what is running is not evidence that it is wrong.
    #[test]
    fn an_unknown_running_binary_does_not_warn() {
        let tmp = TempDir::new().unwrap();
        repo_with_pin(&tmp);
        assert_eq!(pinned_binary(tmp.path(), None), Pinned::Unpinned);
    }
}

/// The template is told what it is, and the look-alikes keep the message they had (#1888).
#[cfg(test)]
mod template_refusal_tests {
    use super::*;
    use tempfile::TempDir;

    fn markers(at: &Path, which: &[&str]) {
        for m in which {
            std::fs::create_dir_all(at.join(m)).unwrap();
            std::fs::write(at.join(m).join("keep"), "x").unwrap();
        }
    }

    fn refusal(at: &Path) -> String {
        require_yidam_repo(at).unwrap_err().to_string()
    }

    fn names_init(err: &str) -> bool {
        err.contains(&format!("with `{INIT_COMMAND}`"))
    }

    #[test]
    fn both_markers_make_a_template_and_one_does_not() {
        let tmp = TempDir::new().unwrap();
        assert!(!is_template_root(tmp.path()));
        markers(tmp.path(), &["sadhana"]);
        assert!(!is_template_root(tmp.path()));
        assert_eq!(missing_template_markers(tmp.path()), vec!["yidam/prelude"]);
        markers(tmp.path(), &["yidam/prelude"]);
        assert!(is_template_root(tmp.path()));
        assert!(missing_template_markers(tmp.path()).is_empty());
    }

    #[test]
    fn a_template_checkout_is_named_and_not_sent_to_init() {
        let tmp = TempDir::new().unwrap();
        crate::git::fixture::git(tmp.path(), &["init", "-q"]);
        markers(tmp.path(), TEMPLATE_MARKERS);
        let err = refusal(tmp.path());
        assert!(err.starts_with("not a yidam repository: "), "{err}");
        assert!(err.contains("yidam template"), "{err}");
        assert!(err.contains(TEMPLATE_REMEDY), "{err}");
        assert!(err.contains("cargo tests"), "{err}");
        assert!(!names_init(&err), "{err}");
    }

    /// The template needs no git history to be told apart: the markers are the whole test.
    #[test]
    fn a_template_outside_git_is_still_the_template() {
        let tmp = TempDir::new().unwrap();
        markers(tmp.path(), TEMPLATE_MARKERS);
        assert!(refusal(tmp.path()).contains("yidam template"));
    }

    /// A fresh `yidam clone` carries both directories too; the pin is what separates it.
    #[test]
    fn an_unbootstrapped_clone_keeps_its_own_message_with_the_markers_present() {
        let tmp = TempDir::new().unwrap();
        crate::git::fixture::git(tmp.path(), &["init", "-q"]);
        markers(tmp.path(), TEMPLATE_MARKERS);
        std::fs::write(tmp.path().join(crate::provenance::MANIFEST), "").unwrap();
        let err = refusal(tmp.path());
        assert!(err.contains("not bootstrapped yet"), "{err}");
        assert!(!err.contains("yidam template"), "{err}");
    }

    #[test]
    fn an_ordinary_git_repository_is_still_sent_to_init() {
        let tmp = TempDir::new().unwrap();
        crate::git::fixture::git(tmp.path(), &["init", "-q"]);
        let err = refusal(tmp.path());
        assert!(names_init(&err), "{err}");
        assert!(!err.contains("yidam template"), "{err}");
    }

    /// A clone that has been committed to twice still carries the markers and the pin. It is
    /// not the template, so it keeps the ordinary message that names `init`.
    #[test]
    fn a_pinned_directory_with_a_history_is_not_the_template() {
        let tmp = TempDir::new().unwrap();
        crate::git::fixture::init(tmp.path());
        markers(tmp.path(), TEMPLATE_MARKERS);
        std::fs::write(tmp.path().join(crate::provenance::MANIFEST), "").unwrap();
        crate::git::fixture::commit(tmp.path(), "one");
        crate::git::fixture::write(tmp.path(), "later", "x");
        crate::git::fixture::commit(tmp.path(), "two");
        assert!(!is_unbootstrapped_clone(tmp.path()));
        let err = refusal(tmp.path());
        assert!(names_init(&err), "{err}");
        assert!(!err.contains("yidam template"), "{err}");
    }

    #[test]
    fn the_pin_makes_the_markers_not_a_template() {
        let tmp = TempDir::new().unwrap();
        markers(tmp.path(), TEMPLATE_MARKERS);
        assert!(is_template_root(tmp.path()));
        std::fs::write(tmp.path().join(crate::provenance::MANIFEST), "").unwrap();
        assert!(!is_template_root(tmp.path()));
        assert!(missing_template_markers(tmp.path()).is_empty());
    }

    /// One marker is not the template, as `require_template_root` has always held; the
    /// directory gets the ordinary message.
    #[test]
    fn a_directory_with_one_marker_is_an_ordinary_repository() {
        for only in TEMPLATE_MARKERS {
            let tmp = TempDir::new().unwrap();
            crate::git::fixture::git(tmp.path(), &["init", "-q"]);
            markers(tmp.path(), &[only]);
            let err = refusal(tmp.path());
            assert!(names_init(&err), "{only}: {err}");
            assert!(!err.contains("yidam template"), "{only}: {err}");
        }
    }

    #[test]
    fn outside_git_the_refusal_names_git_init_then_init() {
        let tmp = TempDir::new().unwrap();
        let err = refusal(tmp.path());
        assert!(err.contains("is not inside a git repository"), "{err}");
        assert!(err.contains(&outside_git_remedy()), "{err}");
        let git_init = err.find("git init").expect("names `git init`");
        let init = err.find(INIT_COMMAND).expect("names INIT_COMMAND");
        assert!(git_init < init, "`git init` must come first: {err}");
    }

    #[test]
    fn a_corpus_is_not_refused_even_with_the_markers() {
        let tmp = TempDir::new().unwrap();
        markers(tmp.path(), TEMPLATE_MARKERS);
        std::fs::create_dir_all(tmp.path().join(".yidam")).unwrap();
        assert!(require_yidam_repo(tmp.path()).is_ok());
    }
}

#[cfg(test)]
mod resolve_root_tests {
    use super::*;
    use tempfile::TempDir;

    fn corpus(at: &Path) -> &Path {
        std::fs::create_dir_all(at.join(".yidam")).unwrap();
        at
    }

    #[test]
    fn a_named_corpus_is_the_corpus() {
        let tmp = TempDir::new().unwrap();
        let root = corpus(tmp.path());
        assert_eq!(resolve_root(Some(root)).unwrap(), root);
    }

    /// The case that made toplevel resolution the wrong rule. `examples/streamflow` is a
    /// corpus inside this repository, and so is any corpus a person checks out inside a
    /// larger workspace: `git rev-parse --show-toplevel` from it answers with the *outer*
    /// repository, which has no `.yidam/`, so `--root` pointed exactly at the corpus refused
    /// it. Nothing about the outer directory is reachable from the answer.
    ///
    /// A real `git init`, not a `.git/` directory: git does not resolve a toplevel through a
    /// directory it cannot read as a repository, so the faked version of this test passed
    /// against the very rule it was written to reject — the mutation fell back to the named
    /// directory and looked correct.
    #[test]
    fn a_corpus_nested_inside_another_repository_resolves_to_itself() {
        let tmp = TempDir::new().unwrap();
        let outer = tmp.path();
        crate::git::fixture::git(outer, &["init", "-q"]);
        let inner = corpus(&outer.join("examples/streamflow")).to_path_buf();
        assert_eq!(resolve_root(Some(&inner)).unwrap(), inner);
    }

    /// Naming a subdirectory reaches the corpus above it, the way `cd`-ing there would.
    #[test]
    fn a_subdirectory_of_a_corpus_resolves_up_to_it() {
        let tmp = TempDir::new().unwrap();
        let root = corpus(tmp.path()).to_path_buf();
        let deep = root.join(".yidam/corpus/decision");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(resolve_root(Some(&deep)).unwrap(), root);
    }

    /// The nearest one, not the outermost: a corpus inside a corpus is served as itself.
    #[test]
    fn the_nearest_corpus_wins_over_an_enclosing_one() {
        let tmp = TempDir::new().unwrap();
        let outer = corpus(tmp.path()).to_path_buf();
        let inner = corpus(&outer.join("vendored/other")).to_path_buf();
        assert_eq!(resolve_root(Some(&inner)).unwrap(), inner);
    }

    /// A directory with no corpus at or above it is refused, and the refusal names *the
    /// directory that was named* rather than some ancestor the person never mentioned.
    #[test]
    fn a_directory_with_no_corpus_is_refused_by_name() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path().join("nowhere");
        std::fs::create_dir_all(&dir).unwrap();
        let err = resolve_root(Some(&dir)).unwrap_err().to_string();
        assert!(
            err.contains(&dir.display().to_string()),
            "the refusal must quote the directory the caller named, not an ancestor: {err}"
        );
        assert!(err.contains("not a yidam repository"), "{err}");
    }

    /// `to`, spelled relative to the working directory by climbing to the filesystem root and
    /// coming back down: a relative path that starts with `..`, as `--root ../repo` does, with
    /// no test having to change the process's working directory.
    #[cfg(unix)]
    fn climbing_to(to: &Path) -> PathBuf {
        let cwd = std::env::current_dir().unwrap();
        let mut rel = PathBuf::new();
        for _ in cwd.components().skip(1) {
            rel.push("..");
        }
        assert!(
            rel.starts_with(".."),
            "the working directory is the filesystem root"
        );
        rel.join(to.strip_prefix("/").unwrap())
    }

    /// A relative root comes back absolute (#1967), as the root nobody named does, so a path
    /// built from it has no leading `..` for a lexical resolver to drop.
    #[cfg(unix)]
    #[test]
    fn a_relative_root_resolves_to_an_absolute_one() {
        let tmp = TempDir::new().unwrap();
        let root = corpus(tmp.path());
        let rel = climbing_to(root);
        assert!(rel.is_relative());
        let resolved = resolve_root(Some(&rel)).unwrap();
        assert!(resolved.is_absolute(), "{}", resolved.display());
        assert_eq!(resolved, root);
        assert_eq!(named_root(&rel), root);
    }

    /// An absolute root spelled with no `.`, no `..` and no stray separator comes back as
    /// written, byte for byte, and is not resolved through a symlink, so every report under one
    /// prints what it printed before. One spelled with a `..` comes back as the directory it
    /// names (#1975), as a relative one does.
    #[test]
    fn an_absolute_root_is_unchanged_unless_it_holds_dot_components() {
        let tmp = TempDir::new().unwrap();
        let root = corpus(tmp.path());
        let plain = named_root(root);
        assert_eq!(plain.as_os_str(), root.as_os_str());
        assert_eq!(
            resolve_root(Some(root)).unwrap().as_os_str(),
            root.as_os_str()
        );

        let spelled = root.join("sub/..");
        assert_eq!(named_root(&spelled).as_os_str(), root.as_os_str());
        assert_eq!(
            resolve_root(Some(&spelled)).unwrap().as_os_str(),
            root.as_os_str()
        );
    }

    /// What [`crate::corpus::normalize`] does to an absolute root, measured on the spellings
    /// that are not a plain `..`: each lands where the kernel would read it, symlinks aside.
    #[cfg(unix)]
    #[test]
    fn an_absolute_root_normalizes_as_the_kernel_reads_it() {
        for (given, expect) in [
            ("/a/b", "/a/b"),
            ("/a/b/", "/a/b"),
            ("/a//b", "/a/b"),
            ("/a/./b/.", "/a/b"),
            ("/a/b/../c", "/a/c"),
            ("/a/b/../../c", "/c"),
            ("/..", "/"),
            ("/../../a", "/a"),
            ("/a/../..", "/"),
            ("/", "/"),
        ] {
            assert_eq!(
                named_root(Path::new(given)).as_os_str(),
                std::ffi::OsStr::new(expect),
                "{given}"
            );
        }
    }

    /// The issue's table (#1975): an absolute root that passes through a corpus on its way to a
    /// directory holding none is refused, naming the directory it lands on, whether that
    /// directory is there or not. Walked as written, both read the corpus they passed through.
    #[test]
    fn an_absolute_root_walks_up_from_where_it_lands() {
        let tmp = TempDir::new().unwrap();
        let repo = corpus(&tmp.path().join("repo")).to_path_buf();
        std::fs::create_dir_all(tmp.path().join("side")).unwrap();
        for (spelled, lands) in [
            (repo.join("../side"), tmp.path().join("side")),
            (
                repo.join(".yidam/corpus/../../../side"),
                tmp.path().join("side"),
            ),
            (
                repo.join("../nothing-here"),
                tmp.path().join("nothing-here"),
            ),
        ] {
            assert_eq!(named_root(&spelled), lands, "{}", spelled.display());
            let err = resolve_root(Some(&spelled)).unwrap_err().to_string();
            assert!(err.contains("not a yidam repository"), "{err}");
            assert!(
                err.contains(&format!("{} ", lands.display())),
                "the refusal names the directory as resolved: {err}"
            );
        }
        // Inside the corpus, a `..` still leaves the walk below it, and it walks up to it.
        std::fs::create_dir_all(repo.join(".yidam/corpus")).unwrap();
        for spelled in [repo.join(".yidam/../.yidam/corpus"), repo.join("x/..")] {
            assert_eq!(
                resolve_root(Some(&spelled)).unwrap(),
                repo,
                "{}",
                spelled.display()
            );
        }
    }

    /// The walk up to a `.yidam/` visits only directories above the one named, because the
    /// relative root is normalized before it is walked. `<corpus>/../nothing-here`, spelled
    /// relative, has `<corpus>` among its lexical ancestors; walked as written it resolved to
    /// that corpus, and a named directory holding none was read as one. It is refused.
    #[cfg(unix)]
    #[test]
    fn a_relative_root_walks_up_from_where_it_lands() {
        let tmp = TempDir::new().unwrap();
        let inside = corpus(&tmp.path().join("corpus")).to_path_buf();
        let rel = climbing_to(&inside.join("../nothing-here"));
        assert_eq!(named_root(&rel), tmp.path().join("nothing-here"));
        let err = resolve_root(Some(&rel)).unwrap_err().to_string();
        assert!(err.contains("not a yidam repository"), "{err}");
        assert!(
            err.contains(&tmp.path().join("nothing-here").display().to_string()),
            "the refusal names the directory as resolved: {err}"
        );
    }

    /// The refusal is [`require_yidam_repo`]'s, so the state `yidam clone` leaves behind is
    /// still told apart from a directory that never was a corpus (#914). Naming a fresh
    /// clone is the one case where "no `.yidam/`" is expected rather than a typo, and the
    /// reader is pointed at BOOTSTRAP.md instead of at `yidam clone`.
    #[test]
    fn a_named_unbootstrapped_clone_keeps_its_own_message() {
        let tmp = TempDir::new().unwrap();
        let dir = tmp.path();
        crate::git::fixture::git(dir, &["init", "-q"]);
        std::fs::write(dir.join(crate::provenance::MANIFEST), "").unwrap();
        let err = resolve_root(Some(dir)).unwrap_err().to_string();
        assert!(err.contains("not bootstrapped yet"), "{err}");
    }

    /// **The working directory is not gated.** `resolve_root(None)` is [`repo_root`], which
    /// falls back to the current directory precisely so a report run somewhere no corpus
    /// exists prints what it found. Asserted because gating the named arm is one `if` away
    /// from gating both, and the tolerant arm has nothing of its own to go red.
    ///
    /// This is the template repository, which has no `.yidam/` of its own — it is the
    /// prelude derived corpora are made *from*. So a `resolve_root` that gated both arms
    /// would refuse here, and the precondition is asserted rather than assumed: the day a
    /// `.yidam/` appears at this checkout's root, this test stops proving anything and says
    /// so instead of passing quietly.
    #[test]
    fn an_inferred_root_is_still_tolerant_of_nowhere() {
        let cwd = resolve_root(None).expect("the inferred root must not be gated");
        assert!(
            !cwd.join(".yidam").is_dir(),
            "{} now holds a .yidam/, so an inferred root resolves to a corpus and this test \
             can no longer tell a gated `resolve_root` from an ungated one. Point it at a \
             directory that is not a corpus instead.",
            cwd.display()
        );
    }
}

#[cfg(test)]
mod class_tests {
    use super::*;

    #[test]
    fn a_class_is_the_directory_the_instance_sits_in() {
        assert_eq!(
            class_of_path(Path::new(".yidam/corpus/person/ada.yml")),
            "person"
        );
    }

    /// A path with nothing above the file derives no class rather than a placeholder. The two
    /// derivations this replaced disagreed here — one answered `"unknown"`, the other `""` —
    /// and a placeholder that looks like a class name is the worse of the two: it can collide
    /// with a real one.
    #[test]
    fn a_path_with_no_directory_derives_no_class() {
        assert_eq!(class_of_path(Path::new("ada.yml")), "");
    }

    /// The case #1958 is about: a subdirectory files a node and is not a class.
    #[test]
    fn a_nested_instance_is_its_top_directory_s_class() {
        assert_eq!(
            class_of_path(Path::new(".yidam/corpus/gage/sub/outlet.yml")),
            "gage"
        );
        assert_eq!(
            class_of_path(Path::new("/r/.yidam/corpus/gage/a/b/c/outlet.yml")),
            "gage"
        );
    }

    /// A fetched dependency's corpus has no `.yidam/corpus` in its path, and a nested node in
    /// it is held to the same rule.
    #[test]
    fn a_fetched_dependency_s_instance_is_its_top_directory_s_class() {
        assert_eq!(
            class_of_path(Path::new("/r/.yidam/tonpa/upstream/corpus/gage/sub/x.yml")),
            "gage"
        );
        assert_eq!(
            class_of_path(Path::new("/r/.yidam/tonpa/upstream/corpus/gage/x.yml")),
            "gage"
        );
    }

    /// A repository checked out under another's corpus has two markers in its paths, and the
    /// corpus a node belongs to is the innermost one.
    #[test]
    fn the_last_corpus_marker_in_a_path_is_the_node_s_corpus() {
        assert_eq!(
            class_of_path(Path::new(
                "/r/.yidam/corpus/notes/inner/.yidam/corpus/gage/x.yml"
            )),
            "gage"
        );
        assert_eq!(
            class_of_path(Path::new(
                "/r/.yidam/corpus/notes/.yidam/tonpa/upstream/corpus/gage/sub/x.yml"
            )),
            "gage"
        );
    }

    /// The key form a citation resolves: relative to the corpus, without `.yml`.
    #[test]
    fn a_corpus_relative_key_is_its_first_segment_s_class() {
        assert_eq!(class_of_path(Path::new("gage/sub/outlet")), "gage");
        assert_eq!(class_of_path(Path::new("gage/outlet")), "gage");
        assert_eq!(class_of_path(Path::new("ada")), "");
    }

    /// A file directly in the corpus keeps the holding directory's name, as it always has.
    #[test]
    fn a_file_directly_in_the_corpus_keeps_the_old_answer() {
        assert_eq!(class_of_path(Path::new(".yidam/corpus/ada.yml")), "corpus");
        assert_eq!(
            class_of_path(Path::new("/r/.yidam/corpus/ada.yml")),
            "corpus"
        );
    }

    #[test]
    fn a_nested_record_matches_its_top_directory_and_not_its_holding_one() {
        assert!(class_matches_path(".yidam/corpus/gage/sub/x.yml", "gage"));
        assert!(!class_matches_path(".yidam/corpus/gage/sub/x.yml", "sub"));
    }

    #[test]
    fn a_record_filed_where_its_class_says_it_belongs_matches() {
        assert!(class_matches_path(".yidam/corpus/person/ada.yml", "person"));
    }

    /// The case RFC-0033 §4.5 refused to push a filter on: the right node under a name this
    /// corpus does not use. Nothing about the row looks wrong on its own.
    #[test]
    fn a_record_stamped_with_another_name_does_not_match() {
        assert!(!class_matches_path(
            ".yidam/corpus/person/ada.yml",
            "Person"
        ));
        assert!(!class_matches_path(
            ".yidam/corpus/person/ada.yml",
            "unknown"
        ));
    }

    /// A catalog source's `class` is its catalog `type`, which is not any directory. Held out
    /// of the check rather than failing it — and asserted, because a check that reported every
    /// corpus with a catalog would be switched off rather than fixed.
    #[test]
    fn a_catalog_source_is_not_held_to_a_node_s_rule() {
        assert!(class_matches_path(
            ".yidam/catalog/streamgage-api.md",
            "api"
        ));
        assert!(class_matches_path(".yidam/catalog/paper.md", "source"));
    }

    // ── path → reference ──────────────────────────────────────────────────────

    fn rendered(corpus: Option<&str>, rel: &str) -> Option<String> {
        reference_of_path(corpus, Path::new(rel))
            .as_ref()
            .map(yidam_core::uri::render_reference)
    }

    /// Each kind the repository's layout gives a path, relative and absolute.
    ///
    /// The absolute column is what a row from another corpus's half of a shared vector index
    /// renders as (#835), and it is asserted beside the relative one because the two must be
    /// the same derivation with a different authority — not two mappings that agree today.
    #[test]
    fn a_path_renders_as_the_reference_its_position_makes_it() {
        for (rel, relative, absolute) in [
            (
                ".yidam/corpus/concept/funding.yml",
                "concept/funding",
                "yidam://abc123def456/node/concept/funding",
            ),
            (
                ".yidam/catalog/ohio-lobbying-register.md",
                "catalog/ohio-lobbying-register",
                "yidam://abc123def456/catalog/ohio-lobbying-register",
            ),
            (
                ".yidam/decisions/due-clocks.md",
                "decision/due-clocks",
                "yidam://abc123def456/decision/due-clocks",
            ),
            (
                ".yidam/skills/bootstrap.md",
                "skill/bootstrap",
                "yidam://abc123def456/skill/bootstrap",
            ),
            (
                "crates/yidam",
                "crate/yidam",
                "yidam://abc123def456/crate/yidam",
            ),
            (
                "crates/yidam/src/lib.rs",
                "crate/yidam#src/lib.rs",
                "yidam://abc123def456/crate/yidam#src/lib.rs",
            ),
        ] {
            assert_eq!(rendered(None, rel).as_deref(), Some(relative), "{rel}");
            assert_eq!(
                rendered(Some("abc123def456"), rel).as_deref(),
                Some(absolute),
                "{rel}"
            );
        }
    }

    /// A rendered reference parses back to what was rendered, for every kind.
    ///
    /// The property RFC-0032 §4.6 rests on, asserted over this mapping's own output rather
    /// than over hand-written strings — which is the only way it can catch a path shape that
    /// renders into something the parser reads as a different thing.
    #[test]
    fn every_reference_a_path_renders_round_trips_through_the_parser() {
        for rel in [
            ".yidam/corpus/concept/funding.yml",
            ".yidam/catalog/source.md",
            ".yidam/decisions/d.md",
            ".yidam/skills/s.md",
            "crates/yidam",
            "crates/yidam/src/lib.rs",
        ] {
            for corpus in [None, Some("abc123def456")] {
                let reference = reference_of_path(corpus, Path::new(rel)).expect(rel);
                let text = yidam_core::uri::render_reference(&reference);
                assert_eq!(
                    yidam_core::uri::parse_reference(&text).as_ref(),
                    Some(&reference),
                    "{text} did not parse back to what rendered it"
                );
                assert!(
                    yidam_core::uri::reference_conforms(&reference),
                    "{text} is not a conforming reference"
                );
            }
        }
    }

    /// A path the layout gives no kind is `None` rather than a guess.
    ///
    /// The class declaration is the case worth naming: `.ont.yml` sits in the same directory
    /// as the nodes and is not one, so a reference minted for it would name an instance that
    /// does not exist.
    #[test]
    fn a_path_the_layout_does_not_name_renders_nothing() {
        for rel in [
            ".yidam/corpus/concept/concept.ont.yml",
            ".yidam/corpus/README.md",
            ".yidam/index/meta.json",
            "README.md",
            "",
        ] {
            assert_eq!(rendered(Some("abc123def456"), rel), None, "{rel}");
        }
    }

    /// A path that merely mentions the corpus directory deeper down is not a corpus path.
    #[test]
    fn only_a_path_rooted_at_the_corpus_is_checked() {
        assert!(class_matches_path(
            "vendor/.yidam/corpus/person/ada.yml",
            "Person"
        ));
    }
}

/// [`resolve_root_in`] decides from the flag and an environment it is handed (#2241), so each
/// case below names its own `YIDAM_ROOT` and none touches the process's.
#[cfg(test)]
mod root_resolution_tests {
    use super::*;
    use tempfile::TempDir;

    fn corpus() -> TempDir {
        let tmp = TempDir::new().unwrap();
        std::fs::create_dir(tmp.path().join(".yidam")).unwrap();
        tmp
    }

    fn named(dir: &Path) -> Env {
        Env::of(&[(env::ROOT.name, dir.as_os_str())])
    }

    #[test]
    fn the_variable_names_the_root_when_no_flag_does() {
        let there = corpus();
        let got = resolve_root_in(None, &named(there.path())).unwrap();
        assert_eq!(got, named_root(there.path()));
    }

    /// A directory below the corpus resolves up to it, as it does under the flag.
    #[test]
    fn the_variable_resolves_up_to_the_corpus_above_it() {
        let there = corpus();
        let below = there.path().join("a/b");
        std::fs::create_dir_all(&below).unwrap();
        let got = resolve_root_in(None, &named(&below)).unwrap();
        assert_eq!(got, named_root(there.path()));
    }

    #[test]
    fn the_flag_beats_the_variable() {
        let flagged = corpus();
        let exported = corpus();
        let got = resolve_root_in(Some(flagged.path()), &named(exported.path())).unwrap();
        assert_eq!(got, named_root(flagged.path()));
    }

    /// The flag wins even where the variable names nothing readable: it is never consulted.
    #[test]
    fn the_flag_is_not_refused_for_what_the_variable_names() {
        let flagged = corpus();
        let empty = TempDir::new().unwrap();
        let got = resolve_root_in(Some(flagged.path()), &named(empty.path())).unwrap();
        assert_eq!(got, named_root(flagged.path()));
    }

    #[test]
    fn a_variable_naming_no_corpus_is_refused_by_name() {
        let empty = TempDir::new().unwrap();
        let err = resolve_root_in(None, &named(empty.path()))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains(&named_root(empty.path()).display().to_string()),
            "{err}"
        );
    }

    /// Blank is unset: the answer is the one an environment without the variable gets,
    /// whatever checkout the test runs in.
    #[test]
    fn a_blank_variable_is_the_unnamed_root() {
        let unnamed = resolve_root_in(None, &Env::default()).ok();
        for blank in ["", " ", "\t \n"] {
            let got = resolve_root_in(None, &Env::of(&[(env::ROOT.name, blank)])).ok();
            assert_eq!(got, unnamed, "{blank:?}");
        }
    }
}
