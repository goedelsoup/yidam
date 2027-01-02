//! `--staged`: a corpus gate run over the tree the next commit would hold (RFC-0070).
//!
//! `graph-check`, `lint` and `regen --check` read the working tree, and a commit is made from
//! the index. A pre-commit hook that runs a gate as written checks the wrong tree: an
//! unstaged fix hides a staged break, and an unstaged break fails a clean commit (#1519).
//!
//! A staged run writes the index as a tree, checks that tree out over a detached scratch
//! worktree of HEAD, and runs the same command again there, rooted at the scratch tree. The
//! scratch worktree shares the repository's objects and refs, so every check that reads
//! history still reads it, and the staged changes are the scratch tree's difference from
//! HEAD. The child's output names the scratch tree; this module rewrites it to name the
//! repository before printing, so a staged report reads as one made in the repository.
//!
//! Running the command again, rather than calling the gate in-process, is what lets one
//! module serve all three gates: each prints its own paths in its own places, and none of them
//! needs to know a staged run exists.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};

use crate::env::{self, Env};
use crate::git::{Git, GIT_LOCATION_VARS};

/// Git LFS's switch for leaving each LFS file as its pointer. `core.hooksPath` stops hooks, not
/// filters, and a checkout that smudged would fetch LFS objects on every staged run and fail
/// an offline commit. No corpus gate reads LFS content (RFC-0070 §2).
const LFS_SKIP_SMUDGE: &str = "GIT_LFS_SKIP_SMUDGE";

/// Git's switch for leaving an object that a partial clone lacks unfetched.
const NO_LAZY_FETCH: &str = "GIT_NO_LAZY_FETCH";

/// What a hook exports that [`GIT_LOCATION_VARS`] does not: `GIT_PREFIX`, the hook's cwd below
/// the top-level. git never reads it to locate a repository, so [`Git`] has no reason to strip
/// it, but this child is a `yidam`, not a git, and would pass the prefix of the *real* tree on
/// to a run over the scratch one.
const HOOK_EXTRA: &str = "GIT_PREFIX";

/// Run the command this process was invoked as over the staged tree of `root`'s repository.
///
/// `args` is the invocation without the program name. `--staged` and any `--root` are taken
/// out of it, and the child is given the scratch tree's root instead.
///
/// `reads` answers for a gate that would be wrong without the files of a submodule: what of its
/// reads them, given the corpus roots to look in and what is missing. Where it names anything the
/// run is refused, and elsewhere the submodule is only warned of (#2946).
pub(crate) fn rerun(
    root: Option<&Path>,
    args: Vec<OsString>,
    env: &Env,
    reads: &dyn Fn(&[PathBuf; 2], &Unread) -> Vec<String>,
) -> Result<()> {
    let resolved = match crate::paths::resolve_root_in(root, env) {
        Ok(resolved) => resolved,
        Err(none) => return Err(deleted_below(root, env).unwrap_or(none)),
    };
    let top = toplevel(&resolved)?;
    let tree = staged_tree(&top, env)?;
    let scratch = Scratch::add(&top)?;
    Git::new(&scratch.path)
        .env(LFS_SKIP_SMUDGE, "1")
        .args(["read-tree", "-u", "--reset"])
        .revs([tree.as_str()])
        .run()
        .context("checking the staged tree out into the scratch worktree")?;
    let Filled { mut unread, links } = scratch.fill_submodules(&tree, Fetch::Never)?;
    scratch.open_merge()?;

    let below = canonical(&resolved)
        .strip_prefix(&top)
        .map(Path::to_path_buf)
        .unwrap_or_default();
    // Joining an empty path appends a separator, and the envelope's `root` would then end in
    // one that a working-tree run's does not.
    let child_root = if below.as_os_str().is_empty() {
        scratch.path.clone()
    } else {
        scratch.path.join(&below)
    };
    // The child is given a `--root`, and walks up from it to the nearest corpus. With none here it
    // would pass the scratch tree and read the working tree's, or another repository's (#2957).
    // A link can lead there too.
    let corpus = child_root.join(".yidam");
    let home = below.join(".yidam");
    refuse_unread_corpus(&unread, &home, &scratch, &resolved)?;
    unread.retain(|u| u.matters);
    let links = Links::sort(&scratch, &home, &links);
    refuse_links(&links.corpus, &resolved, &top)?;
    let index = hook_index(&top, env);
    if !corpus.is_dir() {
        if let Some(deleted) = refused_deletion(&top, &home, &resolved, index.as_deref()) {
            return Err(deleted);
        }
        // Where the working tree has none either, the refusal is the one it gets without
        // `--staged`, and an inferred root is said to be inferred (#2917).
        let root = crate::paths::resolve_root_noted(root, env)?;
        crate::paths::require_yidam_repo(&root)?;
        return Err(not_staged(&scratch, &home, &resolved, index.as_deref()));
    }
    // A link to instances that are here and not in the index leaves none to check, and each gate
    // passes on that.
    let instances = home.join("corpus");
    if scratch.path.join(&instances).is_symlink()
        && !scratch.path.join(&instances).exists()
        && top.join(&instances).exists()
    {
        return Err(not_staged(
            &scratch,
            &instances,
            &resolved,
            index.as_deref(),
        ));
    }
    unread.extend(scratch.leave_out(&links.elsewhere)?);
    refuse_unread(&unread, &links.within, &below, &scratch.path, &top, reads)?;
    let exe = std::env::current_exe().context("finding this yidam binary to run again")?;
    let mut cmd = Command::new(exe);
    cmd.args(forwarded(args))
        .arg("--root")
        .arg(&child_root)
        .current_dir(&scratch.path)
        .env_remove(env::ROOT.name)
        .stdin(Stdio::null());
    for k in GIT_LOCATION_VARS.iter().copied().chain([HOOK_EXTRA]) {
        cmd.env_remove(k);
    }
    let out = cmd
        .output()
        .context("running the gate over the staged tree")?;

    // The child's root is named as this process resolved it, so the envelope's `root` reads
    // as a working-tree run's would, a relative `--root` included. Everything else under the
    // scratch tree is named under the top level.
    let pairs = spellings(&[(&child_root, &resolved), (&scratch.path, &top)]);
    // Rewritten as bytes, so output that is not UTF-8 passes through as the child wrote it.
    // The two streams are captured apart, so all of stdout prints before any of stderr; each
    // keeps its own order, and a gate's report is on stdout and its failures on stderr.
    {
        use std::io::Write;
        let _ = std::io::stdout().write_all(&renamed(&out.stdout, &pairs));
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().write_all(&renamed(&out.stderr, &pairs));
    }
    drop(scratch);
    // The child printed its own reason, and its code says which kind it was.
    match out.status.code() {
        Some(0) => Ok(()),
        Some(1) => crate::report::verdict(false),
        _ => Err(crate::report::CouldNotRun.into()),
    }
}

/// Refuse the run where the corpus itself is in a submodule of `unread`. git leaves an empty
/// directory there, and every gate passes on that (#2995).
///
/// `home` is the `.yidam`, from the top level. A submodule at its `corpus/` holds every instance, so
/// it counts too. One anywhere else under it is left to [`refuse_unread`].
fn refuse_unread_corpus(
    unread: &[Unread],
    home: &Path,
    scratch: &Scratch,
    resolved: &Path,
) -> Result<()> {
    let dirs = [home.to_path_buf(), home.join("corpus")].map(|dir| scratch.leads_to(&dir));
    let held = |u: &&Unread| {
        let within = dirs.iter().flatten().filter(|dir| dir.starts_with(&u.path));
        let lacks = |dir: &PathBuf| {
            let missing = |file| Path::new(&u.path).join(file).starts_with(dir);
            u.files.is_empty() || u.files.iter().any(missing)
        };
        within.into_iter().any(lacks)
    };
    let Some(u) = unread.iter().find(held) else {
        return Ok(());
    };
    let around = scratch.top.join(&u.path);
    let path = crate::git::argument::at_top(&u.path);
    let opens = || {
        let git = Git::new(&around).args(["rev-parse", "--git-dir"]);
        git.succeeded()
    };
    let step = if around
        .parent()
        .is_some_and(|dir| in_submodule(&scratch.top, dir))
    {
        "A staged run does not read a submodule inside another. Run the gate without --staged."
            .to_string()
    } else if around.join(".git").exists() && !opens() {
        // git refuses to check it out again while that file is there.
        format!(
            "The .git in {path} leads nowhere. Move {path} out of the way, then run `git \
             submodule update --init {path}` at the top of the repository. Or run the gate \
             without --staged."
        )
    } else {
        format!(
            "Run `git submodule update --init {path}` at the top of the repository, or run the \
             gate without --staged."
        )
    };
    bail!(
        "the corpus at {} is in a submodule that could not be read whole: {} at {}, the commit in \
         the index\n  \
         --staged checks what the next commit would hold. {step}",
        resolved.display(),
        u.path,
        u.short(),
    )
}

/// Whether `dir`, in the working tree of `top`, belongs to a submodule of it.
fn in_submodule(top: &Path, dir: &Path) -> bool {
    crate::git::toplevel(Git::new(dir)).is_some_and(|own| canonical(&own) != canonical(top))
}

/// Why what is at a path is not in the index, for the step that puts it there.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unstaged {
    /// `git add` stages it.
    Plain,
    /// git ignores it, and `git add` refuses it without `-f`.
    Ignored,
    /// `HEAD` has it, and neither the index nor the working tree does. An ignored file beside where
    /// it was does not count.
    Deleted,
    /// No file is there.
    Empty,
}

impl Unstaged {
    /// Ask git about `rel`, which is from the top level and not in the index.
    fn of(top: &Path, rel: &str, index: Option<&Path>) -> Self {
        let at = format!("HEAD:{rel}");
        let known = Git::new(top).args(["rev-parse", "--verify", "--quiet"]);
        if known.rev(&at).succeeded() {
            let listed = Git::new(top).args(["ls-tree", "-r", "--name-only"]);
            // A link or a submodule is one name, and git lists no tree for it.
            let files = listed.rev(&at).nul_fields();
            let files = files.unwrap_or_else(|_| vec![String::new()]);
            let at = top.join(rel);
            if !files.iter().any(|f| at.join(f).symlink_metadata().is_ok()) {
                return Self::Deleted;
            }
        }
        let lists = |ignored: &[&str]| {
            let others = ["ls-files", "--others", "--exclude-standard", "--directory"];
            let mut git = Git::new(top)
                .args(others)
                .arg("--no-empty-directory")
                .args(ignored)
                .paths([rel]);
            if let Some(index) = index {
                git = git.env("GIT_INDEX_FILE", index);
            }
            git.nul_fields().is_ok_and(|files| !files.is_empty())
        };
        if lists(&[]) {
            Self::Plain
        } else if lists(&["--ignored"]) {
            Self::Ignored
        } else {
            Self::Empty
        }
    }
}

/// The refusal of a corpus whose part at `path`, from the top level, is not in the index. Where
/// `path` is a link, what it leads to is what has to be staged (#2995).
fn not_staged(
    scratch: &Scratch,
    path: &Path,
    resolved: &Path,
    index: Option<&Path>,
) -> anyhow::Error {
    let top = &scratch.top;
    let to = scratch.leads_to(path).unwrap_or_else(|| path.to_path_buf());
    let (what, dir, place) = if to == path {
        (
            "is not staged: the index holds no .yidam/ directory there".to_string(),
            ".yidam".to_string(),
            "in that directory",
        )
    } else {
        let (link, to) = (crate::paths::slash(path), crate::paths::slash(&to));
        (
            format!(
                "is not staged whole: {link} is a link to {to}, and the index holds nothing there"
            ),
            crate::git::argument::at_top(&to),
            "at the top of the repository",
        )
    };
    if let Some(deleted) = refused_deletion(top, &to, resolved, index) {
        return deleted;
    }
    let step = match Unstaged::of(top, &crate::paths::slash(&to), index) {
        // git stages nothing of another repository, with `-f` or without, and can say nothing.
        _ if in_submodule(top, &top.join(&to)) => format!(
            "{dir} is in another git repository. Add that one as a submodule, or run the gate \
             without --staged."
        ),
        Unstaged::Ignored => format!(
            "git ignores it, so -f is needed. Run `git add -f {dir}` {place}, or run the gate \
             without --staged."
        ),
        Unstaged::Empty => {
            format!("There is no file in {dir} to stage. Run the gate without --staged.")
        }
        Unstaged::Plain | Unstaged::Deleted => {
            format!("Run `git add {dir}` {place}, or run the gate without --staged.")
        }
    };
    anyhow::anyhow!(
        "the corpus at {} {what}\n  \
         --staged checks what the next commit would hold. {step}",
        resolved.display()
    )
}

/// The refusal where the commit about to be made deletes the corpus at `path`, from the top level,
/// or `None` where it does not. `git add` has nothing to stage there, and `yidam init` writes
/// another corpus (#2995).
fn refused_deletion(
    top: &Path,
    path: &Path,
    resolved: &Path,
    index: Option<&Path>,
) -> Option<anyhow::Error> {
    let rel = crate::paths::slash(path);
    if Unstaged::of(top, &rel, index) != Unstaged::Deleted {
        return None;
    }
    Some(anyhow::anyhow!(
        "the corpus at {} is staged for deletion: HEAD holds {rel}, and neither the index nor the \
         working tree does\n  \
         To keep it, run `git restore --source=HEAD --staged --worktree {}` at the top of the \
         repository. A commit that deletes it leaves no corpus to check, so make that one with \
         `git commit --no-verify`.",
        resolved.display(),
        crate::git::argument::at_top(&rel)
    ))
}

/// [`refused_deletion`] for a root that was named and holds no corpus now. A deletion can take the
/// directory with it.
fn deleted_below(root: Option<&Path>, env: &Env) -> Option<anyhow::Error> {
    let named = root
        .map(Path::to_path_buf)
        .or_else(|| env.path(&env::ROOT))?;
    let named = crate::paths::named_root(&named);
    let there = named.ancestors().find(|dir| dir.is_dir())?;
    let top = toplevel(there).ok()?;
    let below = canonical(there).strip_prefix(&top).ok()?.to_path_buf();
    let home = below.join(named.strip_prefix(there).ok()?).join(".yidam");
    refused_deletion(&top, &home, &named, hook_index(&top, env).as_deref())
}

/// A link of the staged tree that leads out of it, by itself or through others.
#[derive(Debug, Clone, PartialEq)]
struct Exit {
    /// The link, from the top level.
    link: PathBuf,
    /// The link that leaves, which is `link` itself or one it leads through.
    by: PathBuf,
    /// Where it leads from the repository. The scratch tree is elsewhere, so a relative link that
    /// climbs out leads to another place from there.
    to: PathBuf,
}

/// Where a path of the staged tree leads once its links are followed.
#[derive(Debug, PartialEq)]
enum Leads {
    /// To this path from the top level, whether or not anything is there.
    Within(PathBuf),
    Out(Exit),
}

/// Follow `path`, from the top level, through the links in `root`, a checkout of a tree of `top`.
///
/// By the text of each link, and not by what is on this disk. A link out of the commit is one
/// whether or not it leads to something here. `.git` is no part of a commit. Where git writes a
/// link as a plain file, as it does on Windows by default, no gate follows it and nor does this.
fn follow(root: &Path, top: &Path, path: &Path) -> Leads {
    use std::path::Component;
    let parts = |p: &Path| -> Vec<OsString> {
        let named = p.components().filter(|c| *c != Component::CurDir);
        named.map(|c| c.as_os_str().to_owned()).rev().collect()
    };
    let out = |by: &Path, to: PathBuf| {
        Leads::Out(Exit {
            link: path.to_path_buf(),
            by: by.to_path_buf(),
            to: crate::corpus::normalize(&to),
        })
    };
    let (mut at, mut by) = (PathBuf::new(), path.to_path_buf());
    let mut rest = parts(path);
    let mut hops = 0;
    while let Some(part) = rest.pop() {
        let ahead = || rest.iter().rev().collect::<PathBuf>();
        if part == ".." {
            if !at.pop() {
                return out(&by, top.join("..").join(ahead()));
            }
            continue;
        }
        at.push(&part);
        if at == Path::new(".git") {
            return out(&by, top.join(".git").join(ahead()));
        }
        let Ok(text) = root.join(&at).read_link() else {
            continue;
        };
        hops += 1;
        // As the system gives up on a loop. It leads nowhere, and nothing is read through it.
        if hops > 40 {
            break;
        }
        by = at.clone();
        if text.has_root() || text.is_absolute() {
            return out(&by, text.join(ahead()));
        }
        at.pop();
        rest.extend(parts(&text));
    }
    Leads::Within(at)
}

/// The links of a staged tree that matter to a gate (#2985).
#[derive(Debug, Default)]
struct Links {
    /// Each corpus link that stays in the commit, and where it leads.
    within: Vec<(PathBuf, PathBuf)>,
    /// The corpus links that lead out. The corpus is `.yidam`, and whatever a link in it leads to.
    corpus: Vec<Exit>,
    /// Every other link that leads out.
    elsewhere: Vec<Exit>,
}

impl Links {
    /// Sort `links`, each from the top level, for the corpus whose `.yidam` is at `corpus`.
    fn sort(scratch: &Scratch, corpus: &Path, links: &[String]) -> Self {
        let follow = |path: &Path| follow(&scratch.path, &scratch.top, path);
        let mut sorted = Self::default();
        let mut left: Vec<&Path> = links.iter().map(Path::new).collect();
        left.retain(|link| *link != corpus);
        // `.yidam` is followed whether or not it is a link, since a directory above it can be one.
        let mut held = vec![corpus];
        let mut areas = vec![corpus.to_path_buf()];
        let mut next = 0;
        while let Some(area) = areas.get(next).cloned() {
            next += 1;
            let (inside, outside): (Vec<_>, Vec<_>) =
                left.into_iter().partition(|link| link.starts_with(&area));
            left = outside;
            held.extend(inside);
            for link in held.drain(..) {
                match follow(link) {
                    Leads::Out(exit) => sorted.corpus.push(exit),
                    Leads::Within(to) => {
                        if !areas.iter().any(|area| to.starts_with(area)) {
                            areas.push(to.clone());
                        }
                        sorted.within.push((link.to_path_buf(), to));
                    }
                }
            }
        }
        let others = left.into_iter().map(follow);
        sorted.elsewhere = others
            .filter_map(|leads| match leads {
                Leads::Out(exit) => Some(exit),
                Leads::Within(_) => None,
            })
            .collect();
        sorted
    }
}

/// Refuse the run where `links` of the corpus lead out of the commit. What is behind one is not
/// what the commit holds, and no commit says when it changes (#2985).
fn refuse_links(links: &[Exit], resolved: &Path, top: &Path) -> Result<()> {
    use std::fmt::Write as _;
    const NAMED: usize = 10;
    if links.is_empty() {
        return Ok(());
    }
    let (mut named, mut copy) = (String::new(), links.len() > NAMED);
    for exit in links.iter().take(NAMED) {
        let (link, by) = (
            crate::paths::slash(&exit.link),
            crate::paths::slash(&exit.by),
        );
        let _ = write!(named, "\n    {link} leads to {}", exit.to.display());
        if link != by {
            let _ = write!(named, ", through {by}");
        }
        match exit.relative(top) {
            Some(text) => {
                let _ = write!(
                    named,
                    "\n      That is in the working tree. Write {by} as a link to {text}, and \
                     stage it with what it leads to."
                );
            }
            None => copy = true,
        }
    }
    if let Some(more) = links.len().checked_sub(NAMED).filter(|n| *n > 0) {
        let _ = write!(named, "\n    and {more} more");
    }
    let step = match copy {
        true => {
            "Put a copy of what a link leads to in its place and stage that, or run the gate \
             without --staged."
        }
        false => "Or run the gate without --staged.",
    };
    bail!(
        "the corpus at {} is not all in the commit, for a link leads out of it:{named}\n  \
         --staged checks what the next commit would hold, and that is the link alone. {step}",
        resolved.display(),
    )
}

impl Exit {
    /// The text of a relative link that leads where this one does, where that is a path of `top`
    /// that a commit can hold.
    fn relative(&self, top: &Path) -> Option<String> {
        let to = canonical(&self.to);
        let to = to.strip_prefix(top).ok()?;
        let dir = self.by.parent()?;
        if to.as_os_str().is_empty() || to.starts_with(".git") {
            return None;
        }
        let shared = dir.components().zip(to.components());
        let shared = shared.take_while(|(a, b)| a == b).count();
        let up = dir.components().skip(shared).map(|_| "..");
        let text = up.map(PathBuf::from).collect::<PathBuf>();
        let text = text.join(to.components().skip(shared).collect::<PathBuf>());
        Some(crate::paths::slash(&text))
    }
}

/// Refuse the run where something the gate checks reads what is in `unread`, and warn of the
/// others. `below` is the corpus root under the top level, and `within` the links of the corpus.
fn refuse_unread(
    unread: &[Unread],
    within: &[(PathBuf, PathBuf)],
    below: &Path,
    scratch: &Path,
    top: &Path,
    reads: &dyn Fn(&[PathBuf; 2], &Unread) -> Vec<String>,
) -> Result<()> {
    let roots = [scratch.join(below), top.join(below)];
    let mut refused = String::new();
    let (mut submodule, mut link) = (false, false);
    for u in unread {
        // A gate names what it reads from the corpus root, and a link there can lead to `u`.
        let linked = within.iter().filter_map(|(link, to)| u.behind(link, to));
        let mut readers: Vec<String> = [u.clone()]
            .into_iter()
            .chain(linked)
            .filter_map(|u| u.under(below))
            .flat_map(|u| reads(&roots, &u))
            .collect();
        readers.sort_unstable();
        readers.dedup();
        let (path, commit) = (&u.path, u.short());
        let what = match &u.leads {
            None => format!("the submodule at {path} at {commit}"),
            Some(to) => format!("the link at {path} to {}", to.display()),
        };
        if !readers.is_empty() {
            link |= u.leads.is_some();
            submodule |= u.leads.is_none();
        } else if u.leads.is_some() {
            crate::stderr::log_line!(
                "warning: {what} leads out of the commit. The gate ran without what is there."
            );
        } else {
            crate::stderr::log_line!(
                "warning: not every file of the submodule at {path} could be read at {commit}, \
                 the commit in the index. The gate ran without the rest."
            );
        }
        for reader in readers {
            use std::fmt::Write as _;
            let _ = write!(refused, "\n  {what}, read by {reader}");
        }
    }
    if refused.is_empty() {
        return Ok(());
    }
    let mut steps = String::new();
    if submodule {
        steps.push_str(
            "\nCheck the submodule out whole at the commit in the index, or stage a commit that is \
             here. Then run this again. Nothing is fetched for a staged run.",
        );
    }
    if link {
        steps.push_str(
            "\nThe commit holds a link alone. Put a copy of what it leads to in its place and \
             stage that, or run the gate without --staged.",
        );
    }
    bail!("a staged run could not read all that the gate reads:{refused}{steps}")
}

/// The invocation, less `--staged` and any `--root` with its value.
fn forwarded(args: Vec<OsString>) -> Vec<OsString> {
    let mut out = Vec::with_capacity(args.len());
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if a == OsStr::new("--staged") {
            continue;
        }
        if a == OsStr::new("--root") {
            it.next();
            continue;
        }
        if a.to_string_lossy().starts_with("--root=") {
            continue;
        }
        out.push(a);
    }
    out
}

/// Every spelling of each scratch path, paired with the repository's path in the same form
/// (RFC-0070 §2).
///
/// A path is spelled as it was made and as it canonicalizes, so `/var/…` and `/private/var/…`
/// are both caught, and a symlinked git directory beside its target. Each is spelled with and
/// without the verbatim `\\?\` prefix Windows canonicalization adds, and each of those as
/// JSON escapes it. The longest comes first, so a spelling that is a prefix of another does
/// not split it.
fn spellings(paths: &[(&Path, &Path)]) -> Vec<(String, String)> {
    const VERBATIM: &str = r"\\?\";
    let mut out: Vec<(String, String)> = vec![];
    let mut add = |from: String, to: String| {
        if !from.is_empty() && !out.iter().any(|(f, _)| *f == from) {
            out.push((from, to));
        }
    };
    for (from, to) in paths {
        for (f, t) in [
            (from.to_path_buf(), to.to_path_buf()),
            (canonical(from), canonical(to)),
        ] {
            let (f, t) = (f.display().to_string(), t.display().to_string());
            let bare = |s: &str| s.strip_prefix(VERBATIM).unwrap_or(s).to_string();
            let (bf, bt) = (bare(&f), bare(&t));
            for (f, t) in [
                (f, t),
                (format!("{VERBATIM}{bf}"), format!("{VERBATIM}{bt}")),
                (bf, bt),
            ] {
                add(f.replace('\\', r"\\"), t.replace('\\', r"\\"));
                add(f, t);
            }
        }
    }
    out.sort_by_key(|(f, _)| std::cmp::Reverse(f.len()));
    out
}

/// `bytes` with every spelling of a scratch path replaced by the repository's.
///
/// On bytes, not text: a gate may print a file's name or content that is not UTF-8, and a
/// lossy decode would print U+FFFD where a working-tree run prints what is there.
fn renamed(bytes: &[u8], pairs: &[(String, String)]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    for (from, to) in pairs {
        let (from, to) = (from.as_bytes(), to.as_bytes());
        let mut next = Vec::with_capacity(out.len());
        let mut i = 0;
        while i < out.len() {
            if out[i..].starts_with(from) {
                next.extend_from_slice(to);
                i += from.len();
            } else {
                next.push(out[i]);
                i += 1;
            }
        }
        out = next;
    }
    out
}

fn canonical(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

/// The repository's top level, canonical, with a commit at HEAD to stage against.
fn toplevel(root: &Path) -> Result<PathBuf> {
    let Some(top) = crate::git::toplevel(Git::new(root)) else {
        bail!(
            "--staged reads the git index, and {} is not inside a git working tree",
            root.display()
        );
    };
    let top = canonical(&top);
    let born = Git::new(&top)
        .args(["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .succeeded();
    if !born {
        bail!(
            "nothing is committed yet, so there is no HEAD to stage against; run the gate \
             without --staged"
        );
    }
    Ok(top)
}

/// The index `GIT_INDEX_FILE` names, or `None` where git exported none.
///
/// Git may hand a hook a path relative to the top level. Made absolute against it, so a
/// `--root` below the top level, or a hook that changed directory, does not move it.
fn hook_index(top: &Path, env: &Env) -> Option<PathBuf> {
    env.path(&env::GIT_INDEX_FILE).map(|index| top.join(index))
}

/// The index written as a tree object.
///
/// A hook git runs for `git commit <paths>` or `git commit -a` exports `GIT_INDEX_FILE`
/// naming the temporary index the commit is made from, not `.git/index`. [`Git`] strips it
/// from every call, so it is read here on purpose: the tree a staged gate checks is the one
/// the commit will hold.
///
/// `write-tree` writes its cache-tree back into the index it reads, and a staged run writes
/// nothing of the person's (RFC-0070 §2). So it reads a copy, made beside the scratch
/// worktrees under the git directory and removed before this returns.
fn staged_tree(top: &Path, env: &Env) -> Result<String> {
    let named = hook_index(top, env);
    let own = named.is_none();
    let index = match named {
        Some(index) => index,
        None => top.join(
            Git::new(top)
                .args(["rev-parse", "--git-path", "index"])
                .run()
                .context("finding the index a staged run reads")?
                .trim(),
        ),
    };
    let copy = IndexCopy(git_dir(top)?.join(format!("yidam-staged-{}-index", std::process::id())));
    match std::fs::copy(&index, &copy.0) {
        // A repository where nothing was ever staged has no index file. git reads that as an
        // empty index, and so it reads a copy that is not there.
        Err(e) if own && e.kind() == std::io::ErrorKind::NotFound => {}
        copied => {
            copied.with_context(|| {
                format!("copying the index at {} for a staged run", index.display())
            })?;
        }
    }
    // The only location variable a staged run sets, and only for these two calls.
    let at_copy = || Git::new(top).env("GIT_INDEX_FILE", &copy.0);
    if let Some(tree) = at_copy().args(["write-tree"]).try_run() {
        return Ok(tree.trim().to_string());
    }
    let unmerged = at_copy()
        .args(["ls-files", "--unmerged"])
        .lines()
        .is_some_and(|l| !l.is_empty());
    if unmerged {
        bail!("the index holds unmerged paths; finish or abort the merge before a staged run");
    }
    bail!("git could not write the index as a tree");
}

/// A copy of the index, removed when dropped.
struct IndexCopy(PathBuf);

impl Drop for IndexCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The repository's git directory, absolute.
fn git_dir(top: &Path) -> Result<PathBuf> {
    let dir = Git::new(top)
        .args(["rev-parse", "--absolute-git-dir"])
        .run()
        .context("finding the git directory a scratch worktree goes under")?;
    Ok(PathBuf::from(dir.trim()))
}

/// A submodule that a scratch checkout does not hold whole, though it may be read here. Or a link
/// that leads out of the commit, and what is behind it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Unread {
    /// Where it is, from the top level with `/` between.
    pub path: String,
    /// The commit that was asked for.
    pub commit: String,
    /// The files that are missing, from the submodule's own top level. Empty where all of it is.
    /// An empty name is `path` itself, for a link to one file.
    pub files: Vec<String>,
    /// Whether the commit about to be made can be judged differently without it, as [`matters`]
    /// answers. The corpus itself is refused either way (#2995).
    pub matters: bool,
    /// Where it leads, for a link. It has no commit.
    pub leads: Option<PathBuf>,
}

impl Unread {
    /// The commit, as it is named to a person.
    pub(crate) fn short(&self) -> &str {
        &self.commit[..self.commit.len().min(8)]
    }

    fn whole(path: &str, commit: &str) -> Self {
        Self {
            path: path.to_string(),
            commit: commit.to_string(),
            files: vec![],
            matters: true,
            leads: None,
        }
    }

    /// What of it a link at `link` that leads to `to` leads to, named from the link. `None` where
    /// that is nothing.
    fn behind(&self, link: &Path, to: &Path) -> Option<Self> {
        let at = Path::new(&self.path);
        let named = |path: PathBuf, files: Vec<String>| Self {
            path: crate::paths::slash(&path),
            files,
            ..self.clone()
        };
        if let Ok(rest) = at.strip_prefix(to) {
            return Some(named(link.join(rest), self.files.clone()));
        }
        let dir = to.strip_prefix(at).ok()?;
        let files = self.files.iter().filter_map(|f| {
            let rest = Path::new(f).strip_prefix(dir).ok()?;
            Some(crate::paths::slash(rest))
        });
        let files: Vec<String> = files.collect();
        let held = self.files.is_empty() || !files.is_empty();
        held.then(|| named(link.to_path_buf(), files))
    }

    /// Whether what is missing is in one of `dirs` of `.yidam/`, where it is named from the corpus
    /// root.
    pub(crate) fn in_corpus(&self, dirs: &[&str]) -> bool {
        let at = Path::new(&self.path);
        dirs.iter().any(|dir| {
            let dir = Path::new(".yidam").join(dir);
            match self.files.is_empty() {
                true => dir.starts_with(at) || at.starts_with(&dir),
                false => self.files.iter().any(|f| at.join(f).starts_with(&dir)),
            }
        })
    }

    /// The same, named from `below`, or `None` where it is not under it.
    fn under(&self, below: &Path) -> Option<Self> {
        let path = Path::new(&self.path).strip_prefix(below).ok()?;
        Some(Self {
            path: crate::paths::slash(path),
            ..self.clone()
        })
    }
}

/// What [`Scratch::fill_submodules`] found in the tree it lists.
struct Filled {
    /// Each submodule the checkout lacks, in whole or in part.
    unread: Vec<Unread>,
    /// Each symbolic link, from the top level, those in a submodule it wrote out included.
    links: Vec<String>,
}

/// Whether filling a scratch checkout may fetch what this clone lacks.
#[derive(Clone, Copy, PartialEq)]
enum Fetch {
    /// As any checkout of the person's would.
    AsConfigured,
    /// Not at all: a staged run is a hook's, and has to work offline (RFC-0070 §2).
    Never,
}

/// A detached worktree under the git directory, removed when dropped.
///
/// An interrupt drops nothing, so [`sweep`] removes what a killed run left, at the next run.
pub(crate) struct Scratch {
    top: PathBuf,
    path: PathBuf,
    /// What [`Scratch::checkout`] could not put in it.
    unread: Vec<Unread>,
}

impl Scratch {
    /// The submodules of the commit that [`Scratch::checkout`] left out, in whole or in part, and
    /// whose absence can change an answer.
    pub(crate) fn unread(&self) -> impl Iterator<Item = &Unread> {
        self.unread.iter().filter(|u| u.matters)
    }

    /// The directory it is checked out in.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Where `path` of this checkout leads, both from the top level. `None` where that is out of it.
    fn leads_to(&self, path: &Path) -> Option<PathBuf> {
        match follow(&self.path, &self.top, path) {
            Leads::Within(to) => Some(to),
            Leads::Out(_) => None,
        }
    }

    /// A name under the git directory that nothing holds, before anything is written there.
    fn reserve(top: &Path, kind: &str) -> Result<Self> {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let git_dir = git_dir(top)?;
        sweep(top, &git_dir);
        let path = git_dir.join(format!("{kind}{}-{n}", std::process::id()));
        let scratch = Self {
            top: top.to_path_buf(),
            path,
            unread: Vec::new(),
        };
        // A leftover from an interrupted run would make `worktree add` refuse the path.
        scratch.remove();
        Ok(scratch)
    }

    /// `rev`, checked out whole: what REGEN blocks are generated in (RFC-0054 §2.2).
    ///
    /// Large files are fetched as any checkout of the person's would fetch them. A generator can
    /// read one, and a pointer in its place would give another block.
    pub(crate) fn checkout(top: &Path, rev: &str) -> Result<Self> {
        let mut scratch = Self::reserve(top, FOLD)?;
        Git::new(top)
            // A checkout runs `post-checkout`, and a hook is the person's, for their checkouts.
            .for_scratch()
            .args(["worktree", "add", "--detach", "--quiet"])
            .arg(&scratch.path)
            .arg(rev)
            .run()
            .context("checking out the commit to generate its REGEN blocks")?;
        scratch.unread = scratch.fill_submodules(rev, Fetch::AsConfigured)?.unread;
        Ok(scratch)
    }

    /// Say in this checkout that the merge open in the one it was made from is open. `MERGE_HEAD`
    /// belongs to one worktree, and [`crate::git::next_parents`] reads it. Without it a gate here
    /// would take every commit of the other branch for one that is gone (#3270).
    fn open_merge(&self) -> Result<()> {
        let file = |dir: &Path| -> Result<PathBuf> {
            let said = Git::new(dir)
                .args(["rev-parse", "--git-path", "MERGE_HEAD"])
                .run()?;
            Ok(dir.join(said.trim_end_matches(['\r', '\n'])))
        };
        // Copied as a file, since git refuses to write this one through `update-ref`.
        match std::fs::read(file(&self.top)?) {
            Ok(theirs) => std::fs::write(file(&self.path)?, theirs)
                .context("opening the merge in the scratch worktree"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e).context("reading the merge that is open"),
        }
    }

    /// Put the files of each submodule that is checked out here into this checkout, at the commit
    /// `rev` records for it. git leaves the directory of a submodule empty in a new worktree.
    /// `rev` is a commit, or the tree a staged run made of the index (#2946).
    ///
    /// `crates-index` lists a manifest inside one, so without its files the row reads as a count
    /// of something no commit holds (#2919). They are written with no `.git` beside them, and git
    /// then takes the submodule as unchanged and stages nothing under it.
    ///
    /// One that is not checked out here stays empty, as it is for a generator run here. So does
    /// one whose recorded commit this clone has not fetched, and a submodule inside a submodule.
    ///
    /// Answers each one that this checkout lacks. One that is empty here and is the one `HEAD` has
    /// does not matter, and says so: the commit does not change it, and a run over the working tree
    /// reads nothing there either.
    ///
    /// The one listing names the links of the tree too, for [`Links::sort`].
    fn fill_submodules(&self, rev: &str, fetch: Fetch) -> Result<Filled> {
        let listing = Git::new(&self.top)
            .args(["ls-tree", "-r", "-z", "--full-tree"])
            .rev(rev)
            .run()
            .context("listing the submodules of the commit")?;
        // `160000 commit <sha>`, a tab and the path, each entry ended by a NUL. A link's mode is
        // 120000.
        let (mut submodules, mut links) = (Vec::new(), Vec::new());
        for entry in listing.split('\0') {
            let Some((meta, rel)) = entry.split_once('\t') else {
                continue;
            };
            if let Some(commit) = meta.strip_prefix("160000 commit ") {
                submodules.push((commit, rel));
            } else if meta.starts_with("120000 ") {
                links.push(rel.to_string());
            }
        }
        let mut unread = Vec::new();
        for (commit, rel) in submodules {
            let from = self.top.join(rel);
            if !from.join(".git").exists() {
                unread.push(Unread {
                    matters: matters(&self.top, rel, commit),
                    ..Unread::whole(rel, commit)
                });
                continue;
            }
            let into = self.path.join(rel);
            // A path that leaves the scratch checkout is skipped.
            if outside(&self.path, &into) {
                unread.push(Unread::whole(rel, commit));
                continue;
            }
            // An index of its own, so the submodule's is not touched.
            let index = IndexCopy(self.path.with_extension("index"));
            // git reads `.gitattributes` in its work tree before the one the commit holds. So the
            // work tree is the directory to fill, which is empty, and not the person's: a file
            // they have not committed there could run a filter over what the commit holds (#2974).
            std::fs::create_dir_all(&into)
                .with_context(|| format!("making room for the submodule at {rel}"))?;
            let git = || {
                let git = Git::new(&into)
                    .for_scratch()
                    .env("GIT_DIR", from.join(".git"))
                    .env("GIT_WORK_TREE", &into)
                    .env("GIT_INDEX_FILE", &index.0);
                match fetch {
                    Fetch::AsConfigured => git,
                    Fetch::Never => git.env(LFS_SKIP_SMUDGE, "1").env(NO_LAZY_FETCH, "1"),
                }
            };
            if !git().arg("read-tree").rev(commit).succeeded() {
                unread.push(Unread::whole(rel, commit));
                continue;
            }
            let filled = git().args(["checkout-index", "--all"]).run();
            // git writes the files it has and fails for the rest.
            if let Err(e) = filled {
                let mut files = git().arg("ls-files").nul_fields()?;
                files.retain(|f| into.join(f).symlink_metadata().is_err());
                // With none missing, two names are one file on a disk that ignores case, and git
                // wrote the first. The checkout of the person's is as it is here (#2995).
                match (files.is_empty(), fetch) {
                    (true, _) => {}
                    (false, Fetch::Never) => unread.push(Unread {
                        files,
                        ..Unread::whole(rel, commit)
                    }),
                    (false, Fetch::AsConfigured) => {
                        return Err(e.context(format!("checking out the submodule at {rel}")))
                    }
                }
            }
            // `160000 <sha> <stage>`, a tab and the path: a submodule of this one, left empty.
            for entry in git().args(["ls-files", "--stage"]).nul_fields()? {
                if let (true, Some((_, path))) =
                    (entry.starts_with("120000 "), entry.split_once('\t'))
                {
                    links.push(format!("{rel}/{path}"));
                }
                let inner = entry
                    .strip_prefix("160000 ")
                    .and_then(|e| e.split_once('\t'));
                let Some((meta, path)) = inner else {
                    continue;
                };
                let commit = meta.split(' ').next().unwrap_or_default();
                unread.push(Unread {
                    matters: matters(&from, path, commit),
                    ..Unread::whole(&format!("{rel}/{path}"), commit)
                });
            }
        }
        Ok(Filled { unread, links })
    }

    /// Take each link of `exits` out of the checkout, so that no gate reads through it. Answers
    /// those that lead to something from the repository: a run without `--staged` reads that.
    ///
    /// A gate then finds nothing at the link, as in a clone that has only the commit (#2985).
    fn leave_out(&self, exits: &[Exit]) -> Result<Vec<Unread>> {
        let mut unread = Vec::new();
        for exit in exits {
            let at = self.path.join(&exit.link);
            // Two links whose names this disk takes for one are gone together.
            if at.symlink_metadata().is_ok() {
                remove_link(&at)?;
            }
            if let Ok(there) = self.top.join(&exit.link).metadata() {
                unread.push(Unread {
                    files: if there.is_dir() {
                        vec![]
                    } else {
                        vec![String::new()]
                    },
                    leads: Some(exit.to.clone()),
                    ..Unread::whole(&crate::paths::slash(&exit.link), "")
                });
            }
        }
        Ok(unread)
    }

    /// HEAD with nothing checked out, for a staged run to read its tree into.
    fn add(top: &Path) -> Result<Self> {
        let scratch = Self::reserve(top, STAGED)?;
        Git::new(top)
            // A checkout runs `post-checkout`, and a hook is the person's, for their checkouts.
            .for_scratch()
            .env(LFS_SKIP_SMUDGE, "1")
            .args(["worktree", "add", "--detach", "--no-checkout", "--quiet"])
            .arg(&scratch.path)
            .arg("HEAD")
            .run()
            .context("adding the scratch worktree a staged run checks")?;
        Ok(scratch)
    }

    fn remove(&self) {
        remove_worktree(&self.top, &self.path);
        let _ = Git::new(&self.top).args(["worktree", "prune"]).run();
    }
}

/// Remove the scratch worktree at `path`, and git's record of it once `prune` has run.
///
/// A run killed while git was making the checkout leaves git's own lock on the record. One
/// `--force` does not pass a lock, and `prune` keeps a locked record for good (#2893).
fn remove_worktree(top: &Path, path: &Path) {
    let git = |args: &[&str]| {
        let _ = Git::new(top).args(args).arg(path).run();
    };
    git(&["worktree", "unlock"]);
    git(&["worktree", "remove", "--force", "--force"]);
    let _ = std::fs::remove_dir_all(path);
}

/// Whether `path` is a scratch checkout, or inside one.
pub(crate) fn in_scratch(path: &Path) -> bool {
    path.components().any(|c| {
        let name = c.as_os_str().to_str();
        name.is_some_and(|n| n.starts_with(STAGED) || n.starts_with(FOLD))
    })
}

/// Whether writing `path` would write outside the [`Scratch::checkout`] it is named in.
///
/// A commit can hold a link to a file anywhere on this machine, and a generator writes the file
/// it leads to. What is outside the checkout is not the commit's, and may be the person's (#2919).
pub(crate) fn leads_out(path: &Path) -> bool {
    let named = |p: &&Path| {
        let name = p.file_name().and_then(OsStr::to_str);
        name.is_some_and(|n| n.starts_with(FOLD))
    };
    path.ancestors()
        .find(named)
        .is_some_and(|root| outside(root, path))
}

/// Whether leaving the submodule at `rel` of `repo` empty can change an answer: there are files
/// where it goes, or `HEAD` does not record this `commit` for it.
///
/// One with neither is empty for a run over the working tree too, and the two agree (#2946).
fn matters(repo: &Path, rel: &str, commit: &str) -> bool {
    let files = std::fs::read_dir(repo.join(rel));
    files.is_ok_and(|mut entries| entries.next().is_some()) || {
        let at = format!("HEAD:{rel}");
        let git = Git::new(repo).args(["rev-parse", "--verify", "--quiet"]);
        git.rev(at).try_run().is_none_or(|sha| sha != commit)
    }
}

/// Whether `path`, named under `root`, is somewhere else once links are followed.
fn outside(root: &Path, path: &Path) -> bool {
    // The nearest part of it that is there. A link that leads nowhere is there and does not
    // resolve, and a write would make the file it names.
    let there = path.ancestors().find(|p| p.symlink_metadata().is_ok());
    let resolved = there.and_then(|p| p.canonicalize().ok());
    resolved.is_none_or(|p| !p.starts_with(canonical(root)))
}

/// Remove the link or the file at `at`, and nothing that it leads to.
fn remove_link(at: &Path) -> Result<()> {
    // A link to a directory is removed as a directory on Windows, and as a file elsewhere.
    std::fs::remove_file(at)
        .or_else(|e| std::fs::remove_dir(at).map_err(|_| e))
        .with_context(|| format!("removing {}", at.display()))
}

/// Make way for a file at `rel` in the scratch checkout `tree`, and answer its path.
///
/// Nothing is written through a link: one the commit holds can lead to a file of the person's
/// (#2919). So whatever is at `rel` is removed, as is anything but a directory in the place of
/// one of its parents.
pub(crate) fn make_way(tree: &Path, rel: &str) -> Result<PathBuf> {
    use std::path::Component;
    let parts: Vec<&OsStr> = Path::new(rel)
        .components()
        .map(|c| match c {
            Component::Normal(part) => Ok(part),
            _ => bail!("{rel} is not a path inside the scratch checkout"),
        })
        .collect::<Result<_>>()?;
    let Some((_, parents)) = parts.split_last() else {
        bail!("no path was given to write in the scratch checkout");
    };
    let mut at = tree.to_path_buf();
    for part in parents {
        at.push(part);
        match at.symlink_metadata() {
            Ok(m) if m.is_dir() => continue,
            Ok(_) => remove_link(&at)?,
            Err(_) => {}
        }
        std::fs::create_dir(&at).with_context(|| format!("creating {}", at.display()))?;
    }
    let at = tree.join(rel);
    match at.symlink_metadata() {
        Ok(m) if m.is_dir() => {
            std::fs::remove_dir_all(&at).with_context(|| format!("removing {}", at.display()))?
        }
        Ok(_) => remove_link(&at)?,
        Err(_) => {}
    }
    Ok(at)
}

/// How the scratch entries of a staged run begin, before the pid.
const STAGED: &str = "yidam-staged-";
/// How the checkouts REGEN blocks are generated in begin.
const FOLD: &str = "yidam-fold-";

/// Remove what a run killed before its cleanup left: each [`STAGED`] or [`FOLD`] entry under
/// the git directory whose process is gone, worktree or index copy, and then the worktree
/// records that pointed at them. A live run's entries are left alone.
fn sweep(top: &Path, git_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(git_dir) else {
        return;
    };
    let mine = std::process::id();
    let mut removed = false;
    for e in entries.filter_map(Result::ok) {
        let name = e.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|n| n.strip_prefix(STAGED).or_else(|| n.strip_prefix(FOLD)))
            .and_then(|rest| rest.split('-').next())
            .and_then(|p| p.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == mine || alive(pid, &e.path()) {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            remove_worktree(top, &path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
        removed = true;
    }
    if removed {
        let _ = Git::new(top).args(["worktree", "prune"]).run();
    }
}

/// Is the run that made `path` still going? On unix, whether `pid` is a live process. Where
/// that cannot be asked, whether the entry is less than a day old.
///
/// A pid outside `1..=i32::MAX` names no process, and is asked nothing: `kill` reads 0 as its
/// own process group, and Linux's reads 4294967295 as -1, every process, so either would
/// answer that it is alive.
///
/// `kill -0` fails alike for a pid that names no process and for another user's process, so
/// only its "No such process" reads as exited (#1703). This answer gates a deletion: a `kill`
/// that cannot run, or says anything else, reads as running. `LC_ALL=C` keeps the message
/// untranslated.
pub(crate) fn alive(pid: u32, path: &Path) -> bool {
    if pid == 0 || i32::try_from(pid).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        let _ = path;
        let Ok(out) = Command::new("kill")
            .args(["-0", &pid.to_string()])
            .env("LC_ALL", "C")
            .env_remove("LANGUAGE")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
        else {
            return true;
        };
        out.status.success()
            || !String::from_utf8_lossy(&out.stderr)
                .to_ascii_lowercase()
                .contains("no such process")
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|age| age < std::time::Duration::from_secs(24 * 60 * 60))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        self.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    /// `GIT_INDEX_FILE` is read from the environment handed in (#2241). Git hands a hook a
    /// path relative to the top level, so a relative one is joined onto it and an absolute
    /// one is itself.
    #[test]
    fn the_hook_index_is_found_against_the_top_level() {
        let top = Path::new("/repo");
        let set = |v: &str| Env::of(&[(env::GIT_INDEX_FILE.name, v)]);
        assert_eq!(
            hook_index(top, &set(".git/index.lock")),
            Some(PathBuf::from("/repo/.git/index.lock"))
        );
        assert_eq!(
            hook_index(top, &set("/elsewhere/next-index-1.lock")),
            Some(PathBuf::from("/elsewhere/next-index-1.lock"))
        );
    }

    /// Blank is unset, so the repository's own index is asked for instead.
    #[test]
    fn a_blank_hook_index_is_none() {
        let top = Path::new("/repo");
        assert_eq!(hook_index(top, &Env::default()), None);
        for blank in ["", "  "] {
            let env = Env::of(&[(env::GIT_INDEX_FILE.name, blank)]);
            assert_eq!(hook_index(top, &env), None, "{blank:?}");
        }
    }

    #[test]
    fn the_flag_and_the_root_are_not_forwarded() {
        assert_eq!(
            forwarded(os(&["lint", "--staged", "--root", "x", "--warn"])),
            os(&["lint", "--warn"])
        );
        assert_eq!(
            forwarded(os(&[
                "graph-check",
                "--root=x",
                "--staged",
                "--format",
                "json"
            ])),
            os(&["graph-check", "--format", "json"])
        );
    }

    fn r(text: &str, pairs: &[(String, String)]) -> String {
        String::from_utf8(renamed(text.as_bytes(), pairs)).unwrap()
    }

    #[test]
    fn the_scratch_tree_is_named_as_the_repository() {
        let s = Path::new("/r/.git/yidam-staged-1-0");
        let sub = Path::new("/r/.git/yidam-staged-1-0/sub");
        let pairs = spellings(&[(sub, Path::new("sub")), (s, Path::new("/r"))]);
        assert_eq!(
            r(
                "/r/.git/yidam-staged-1-0/.yidam/corpus/a.yml: broken",
                &pairs
            ),
            "/r/.yidam/corpus/a.yml: broken"
        );
        assert_eq!(r("root: /r/.git/yidam-staged-1-0/sub", &pairs), "root: sub");
    }

    /// A Windows path, as printed and as JSON escapes it, with and without the verbatim prefix.
    #[test]
    fn every_spelling_of_a_windows_path_is_renamed() {
        let pairs = spellings(&[(Path::new(r"C:\r\.git\yidam-staged-1-0"), Path::new(r"C:\r"))]);
        for (text, want) in [
            (r"C:\r\.git\yidam-staged-1-0\a.yml", r"C:\r\a.yml"),
            (r"C:\\r\\.git\\yidam-staged-1-0\\a.yml", r"C:\\r\\a.yml"),
            (r"\\?\C:\r\.git\yidam-staged-1-0\a.yml", r"\\?\C:\r\a.yml"),
            (
                r"\\\\?\\C:\\r\\.git\\yidam-staged-1-0\\a.yml",
                r"\\\\?\\C:\\r\\a.yml",
            ),
        ] {
            assert_eq!(r(text, &pairs), want, "{text}");
        }
    }

    /// Output that is not UTF-8 is renamed and otherwise passes through as written.
    #[test]
    fn bytes_that_are_not_utf8_pass_through() {
        let pairs = spellings(&[(Path::new("/r/.git/yidam-staged-1-0"), Path::new("/r"))]);
        let mut text = b"/r/.git/yidam-staged-1-0/caf".to_vec();
        text.push(0xe9);
        let mut want = b"/r/caf".to_vec();
        want.push(0xe9);
        assert_eq!(renamed(&text, &pairs), want);
    }

    /// Judged by the nearest part of the path that is there, with links followed.
    #[cfg(unix)]
    #[test]
    fn a_path_through_a_link_out_of_the_root_is_outside_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        std::fs::create_dir_all(root.join("crates")).unwrap();
        std::os::unix::fs::symlink(tmp.path(), root.join("away")).unwrap();
        assert!(!outside(&root, &root.join("crates/held")));
        assert!(!outside(&root, &root.join("not/made/yet")));
        assert!(outside(&root, &root.join("away/held")));
    }

    /// By the text of each link, from where the link is once the links before it are followed.
    #[cfg(unix)]
    #[test]
    fn a_link_is_followed_within_the_tree_and_out_of_it() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        for (link, text) in [
            ("a/in", "../kb/./c"),
            ("a/deep", "b"),
            ("a/b/up", "../../../x/y"),
            ("a/b/abs", "/x/../y"),
            ("loop", "loop"),
        ] {
            std::os::unix::fs::symlink(text, root.join(link)).unwrap();
        }
        let top = Path::new("/r/top");
        let ends = |path: &str| follow(root, top, Path::new(path));
        let within = |to: &str| Leads::Within(PathBuf::from(to));
        assert_eq!(ends("not/here"), within("not/here"));
        assert_eq!(ends("a/in/d.yml"), within("kb/c/d.yml"));
        assert_eq!(ends("loop"), within("loop"));
        let out = |link: &str, by: &str, to: &str| {
            Leads::Out(Exit {
                link: link.into(),
                by: by.into(),
                to: to.into(),
            })
        };
        assert_eq!(ends("a/b/up"), out("a/b/up", "a/b/up", "/r/x/y"));
        assert_eq!(
            ends("a/deep/up/z"),
            out("a/deep/up/z", "a/b/up", "/r/x/y/z")
        );
        assert_eq!(ends("a/b/abs"), out("a/b/abs", "a/b/abs", "/y"));
        assert_eq!(
            ends(".git/HEAD"),
            out(".git/HEAD", ".git/HEAD", "/r/top/.git/HEAD")
        );
    }

    /// A run killed before its cleanup leaves its worktree and index copy; the next run's
    /// sweep removes them and leaves a live run's.
    #[cfg(unix)]
    #[test]
    fn a_dead_runs_scratch_is_swept() {
        let tmp = tempfile::tempdir().unwrap();
        crate::git::fixture::init(tmp.path());
        let git_dir = tmp.path().join(".git");
        let dead_tree = git_dir.join(format!("yidam-staged-{}-0", u32::MAX));
        let dead_index = git_dir.join(format!("yidam-staged-{}-index", u32::MAX));
        let live = git_dir.join(format!("yidam-staged-{}-index", std::process::id()));
        let dead_fold = git_dir.join(format!("yidam-fold-{}-0", u32::MAX));
        std::fs::create_dir_all(dead_tree.join("x")).unwrap();
        std::fs::create_dir_all(dead_fold.join("x")).unwrap();
        std::fs::write(&dead_index, "").unwrap();
        std::fs::write(&live, "").unwrap();
        sweep(tmp.path(), &git_dir);
        assert!(!dead_tree.exists());
        assert!(!dead_fold.exists());
        assert!(!dead_index.exists());
        assert!(live.exists());
    }

    /// pid 1 always runs, and unless the tests run as root it may not be signalled (#1703).
    /// Either way it is running.
    #[cfg(unix)]
    #[test]
    fn a_process_this_user_may_not_signal_reads_as_running() {
        assert!(alive(1, Path::new("unused")));
    }

    #[cfg(unix)]
    #[test]
    fn this_process_reads_as_running() {
        assert!(alive(std::process::id(), Path::new("unused")));
    }

    #[cfg(unix)]
    #[test]
    fn a_process_that_has_exited_reads_as_exited() {
        let mut child = Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        assert!(!alive(pid, Path::new("unused")));
    }
}
