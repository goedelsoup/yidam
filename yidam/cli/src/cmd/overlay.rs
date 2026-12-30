use anyhow::{bail, Context, Result};
use std::path::Path;

use crate::provenance::Provenance;

use super::clone::require_template_root;
use super::template_source::{count_seeds, TemplateSource};
use super::tracked;

/// The three subtrees `overlay` copies, in the order it reports them.
///
/// Named here rather than three times below because each one is now asked the same question —
/// what does git track under it — and a list of three is how that stays one question. What
/// makes them the three is that they are yidam's contribution to a repository that already
/// has its own content: the prelude and harness, the scaffold, and the seeds.
///
/// With [`BOOTSTRAP_FILE`] and [`TASK_LAYER_FILE`] this is a subset of what `clone` copies, and a test holds it to
/// [`super::payload::INHERITED`]: `overlay` reaches no path `clone` withholds.
const SUBTREES: &[&str] = &["yidam", "sadhana", "samudaya"];

/// The two files `overlay` copies from the template root, each under a rule of its own in
/// [`overlay`]. Named here so the test that holds `overlay` to `clone`'s list reads them.
const BOOTSTRAP_FILE: &str = "BOOTSTRAP.md";
const TASK_LAYER_FILE: &str = "mise.yidam.toml";

/// What `overlay` tells a reader to run instead.
///
/// Two lines rather than `clone`'s one, and the second names a path rather than `.`, because
/// the target of an overlay is a repository that already exists: the reader who reached this
/// refusal was standing *in* it, and the remedy has to move them out and then point back.
/// `docs/first-corpus-by-hand.md` gives the same route — clone the template, `cd` into it,
/// overlay the named project — and is the one place it was already written down correctly.
/// It differs in one detail: the clone lands in `/tmp` rather than beside the shell, because
/// the shell that reached *this* message is standing in the project being overlaid, and a
/// checkout cloned into it would become part of it.
const OVERLAY_REMEDY: &str = concat!(
    "      git clone https://github.com/goedelsoup/yidam /tmp/yidam\n",
    "      cd /tmp/yidam && yidam overlay <path-to-your-project>",
);

/// Every subtree that was not deliberately skipped is in the target, read off the target.
///
/// The marker gate above asks the *source* a question about its filesystem; the copy asks it
/// a different question — what does git track — and those two can disagree. A checkout whose
/// `yidam/prelude/` and `sadhana/` exist but hold nothing git tracks passes the first and
/// copies nothing, and the loop's `continue` on an empty path list is silent about it. So the
/// success banner is earned here, against the tree the banner is about, rather than inferred
/// from having reached the end of a loop.
///
/// `seedless` is the one legitimate absence: `samudaya/` travels only when the source holds
/// seeds of its own, and this repository's own must not (see [`count_seeds`]). It is passed
/// in rather than re-derived so that this function cannot disagree with the line that was
/// printed about it.
fn require_delivered(root: &Path, target: &Path, seedless: bool) -> Result<()> {
    let missing: Vec<&str> = SUBTREES
        .iter()
        .copied()
        .filter(|s| !(*s == "samudaya" && seedless))
        .filter(|s| !target.join(s).is_dir())
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    // What this says is what it looked at. It read the target and those directories are not
    // there; the sentence after names the mechanism that produces that, rather than claiming
    // to have measured it. Nor does it say the target is untouched — the subtrees that did
    // arrive are still in it, and a partial overlay is what the reader has to clear.
    bail!(
        "overlay delivered no {}: {} not in the target after the copy\n  \
         `overlay` copies what git tracks under each subtree of {}, so a source that tracks \
         nothing there delivers nothing — and the success banner would name infrastructure \
         that never arrived. Anything that did arrive is still in {}.",
        missing
            .iter()
            .map(|s| format!("`{s}/`"))
            .collect::<Vec<_>>()
            .join(", "),
        if missing.len() == 1 {
            "it is"
        } else {
            "they are"
        },
        root.display(),
        target.display(),
    )
}

/// A target the copy would write the template into is refused, before anything is copied
/// (#1880).
///
/// The copy puts each tracked file at the same relative path in the target. When the target
/// *is* the template, `src` and `dst` are one file and `std::fs::copy` truncates it before it
/// reads it: run from a template checkout as `yidam overlay .`, that emptied 2157 tracked
/// files and exited 0. When the template sits inside one of the target's subtrees — a clone
/// made in the project as `yidam/` and overlaid back onto it with `..` — the files land on the
/// template's own: its `README.md` is overwritten by `yidam/README.md`.
///
/// Both questions are asked of the directories, not of the strings: `.`, an absolute path,
/// `..` from a subdirectory and a symlink all name one directory, and canonicalizing resolves
/// each to the same path. Asked after [`require_template_root`], so an ordinary project — where
/// the discovered source is the target too — is still told that it is not a template.
fn refuse_the_template_as_target(root: &Path, target: &Path) -> Result<()> {
    let resolve =
        |p: &Path| std::fs::canonicalize(p).with_context(|| format!("resolving {}", p.display()));
    let source = resolve(root)?;
    let into = resolve(target)?;
    if source == into {
        bail!(
            "target is the template overlay copies from: {} is {}\n  \
             `overlay` copies each tracked file of the template onto the same path in the \
             target, so a target that is the template would have every one of those files \
             copied onto itself, which empties it. Name the repository to overlay instead:\n{}",
            target.display(),
            source.display(),
            OVERLAY_REMEDY
        );
    }
    for subtree in SUBTREES {
        let Ok(written) = std::fs::canonicalize(into.join(subtree)) else {
            continue;
        };
        if source.starts_with(&written) {
            bail!(
                "target holds the template overlay copies from: {} is inside {}/{subtree}/\n  \
                 `overlay` copies the template's `{subtree}/` into that directory, so it \
                 would write over the template's own files. Move the template checkout out \
                 of the target first:\n{}",
                source.display(),
                target.display(),
                OVERLAY_REMEDY
            );
        }
    }
    Ok(())
}

pub fn overlay(
    target: &Path,
    git_ref: Option<&str>,
    backfill: bool,
    backfill_ref: Option<&str>,
) -> Result<()> {
    // The target is what an overlay writes, so it is the target whose mode is asked.
    crate::projection::refuse_if_projection(target, "overlay")?;
    overlay_from(
        &crate::paths::working_root()?,
        target,
        git_ref,
        backfill,
        backfill_ref,
    )
}

/// `yidam overlay`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct OverlayArgs {
    /// Root of an existing git repository
    target: std::path::PathBuf,
    /// Copy the template at this tag, branch or commit of the checkout, not at its newest
    /// release. `HEAD` is the commit the checkout is on; uncommitted changes are left out
    #[arg(long = "ref", value_name = "REF")]
    git_ref: Option<String>,
    /// Scan the repo's git history and write a decision record into
    /// .yidam/decisions/ for each epistemic commit (heuristic verb
    /// classification; corpus nodes are not extracted)
    #[arg(long)]
    backfill: bool,
    /// Only scan history reachable from HEAD but not from this ref (e.g. v1.0.0, main~100)
    #[arg(long, value_name = "REF", requires = "backfill")]
    backfill_ref: Option<String>,
}

impl OverlayArgs {
    /// Run `yidam overlay` as these arguments ask.
    pub fn run(self) -> Result<()> {
        overlay(
            &self.target,
            self.git_ref.as_deref(),
            self.backfill,
            self.backfill_ref.as_deref(),
        )
    }
}

#[cfg(test)]
mod args_tests {
    use super::OverlayArgs;
    use clap::Parser;
    use std::path::Path;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: OverlayArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<OverlayArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("overlay").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn a_bare_target_is_overlaid_without_a_backfill() {
        let a = try_parse(&["existing"]).unwrap();
        assert_eq!(a.target, Path::new("existing"));
        assert!(a.git_ref.is_none());
        assert!(!a.backfill);
        assert!(a.backfill_ref.is_none());
    }

    #[test]
    fn each_flag_lands_in_its_own_field() {
        let a = try_parse(&[
            "--backfill",
            "existing",
            "--backfill-ref",
            "v1.0.0",
            "--ref",
            "HEAD",
        ])
        .unwrap();
        assert_eq!(a.target, Path::new("existing"));
        assert_eq!(a.git_ref.as_deref(), Some("HEAD"));
        assert!(a.backfill);
        assert_eq!(a.backfill_ref.as_deref(), Some("v1.0.0"));
    }

    #[test]
    fn a_ref_without_a_backfill_and_an_overlay_without_a_target_are_refused() {
        let e = try_parse(&["existing", "--backfill-ref", "v1.0.0"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
        let e = try_parse(&["--backfill"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }
}

/// The overlay itself, with the source named rather than discovered.
///
/// Split out of [`overlay`] so the refusals below can be asked of a fixture. The discovery is
/// the whole of what [`overlay`] adds, and it is what put a target-shaped answer — the
/// caller's own project — where the template belonged.
fn overlay_from(
    root: &Path,
    target: &Path,
    git_ref: Option<&str>,
    backfill: bool,
    backfill_ref: Option<&str>,
) -> Result<()> {
    if !target.exists() {
        bail!(
            "target does not exist: {}\n       use `yidam clone` to create a new repo from the template",
            target.display()
        );
    }
    if !target.join(".git").exists() {
        bail!("target is not a git repository: {}", target.display());
    }
    if target.join(".yidam").exists() {
        bail!(
            ".yidam/ already exists in {} — yidam is already bootstrapped",
            target.display()
        );
    }

    require_template_root(root, "overlay", OVERLAY_REMEDY)?;
    refuse_the_template_as_target(root, target)?;
    // The pin is written last, and the refusal has to come before the first copy.
    Provenance::require_replaceable(target)?;

    // What travels is what git tracks, asked once and sliced per subtree below (#984). The
    // copy used to walk the working tree and subtract a list of names, which is a list of
    // what somebody thought to ask about: measured against this checkout it carried
    // `yidam/editors/vscode/out/`, two `.astro/` build caches, two `junit.xml` reports and a
    // pytest cache into every repository `overlay` was run against — all gitignored, all
    // absent from `git ls-files` the whole time. This is the half of bootstrap where the
    // target already holds someone else's work, so it is the worse place to deposit debris.
    //
    // Asked of the commit the pin will name, and not of the checkout the shell is in.
    let template = TemplateSource::open(root, git_ref)?;
    let source = template.root();

    // The one absence [`require_delivered`] is allowed to forgive, recorded where it is
    // decided rather than asked again afterwards.
    let mut seedless = false;

    for subtree in SUBTREES {
        let paths = tracked::under(&template.tracked, subtree);

        // `samudaya/` is the one subtree with a condition beyond being tracked: it travels
        // only when this checkout holds seeds of its own, which this one must not. Asked
        // before the emptiness check below, so a `samudaya/` that git tracks nothing under
        // is reported as the skip it is rather than passed on to the refusal.
        if *subtree == "samudaya" {
            match count_seeds(&paths) {
                0 => {
                    println!("samudaya/ has no seeds — skipping");
                    seedless = true;
                    continue;
                }
                n => println!("samudaya/ has {n} seed file(s)"),
            }
        }

        if paths.is_empty() {
            continue;
        }

        // The whole subtree: its name is one `clone` inherits (`INHERITED`), which a test
        // below holds it to.
        let copied = tracked::copy_into(source, target, &paths)?;
        println!(
            "{subtree}/ → {}/{subtree}/ ({copied} tracked file(s))",
            target.display()
        );
    }

    require_delivered(root, target, seedless)?;

    // BOOTSTRAP.md — skip if target already has one
    let bootstrap_dst = target.join(BOOTSTRAP_FILE);
    let bootstrap_src = source.join(BOOTSTRAP_FILE);
    if bootstrap_src.exists() {
        if bootstrap_dst.exists() {
            println!("BOOTSTRAP.md already exists in target — skipping (existing file kept)");
        } else {
            std::fs::copy(&bootstrap_src, &bootstrap_dst).context("copying BOOTSTRAP.md")?;
            println!("BOOTSTRAP.md → {}/BOOTSTRAP.md", target.display());
        }
    }

    // mise.yidam.toml — yidam CLI task definitions
    let mise_src = source.join(TASK_LAYER_FILE);
    if mise_src.exists() {
        std::fs::copy(&mise_src, target.join(TASK_LAYER_FILE))
            .context("copying mise.yidam.toml")?;
        println!("mise.yidam.toml → {}/mise.yidam.toml", target.display());
    }

    // .yidam.toml — provenance pin (see VERSIONING.md, Layer 1)
    let provenance = &template.provenance;
    provenance.write(target)?;
    println!(
        ".yidam.toml → {}/.yidam.toml (pinned to {} · {})",
        target.display(),
        &provenance.commit[..provenance.commit.len().min(8)],
        provenance.release
    );

    println!();
    println!("yidam infrastructure overlaid on {}", target.display());
    println!();
    println!("Next steps:");
    println!("  1. Add to your mise.toml:  [task_config]");
    println!(
        "                             includes = [\"mise.yidam.toml\", \"mise.overrides.toml\"]"
    );
    println!("  2. Open {} in your IDE", target.display());
    // Not "the agent will read BOOTSTRAP.md" (#2276): overlay copies neither entry file, so the
    // agent reads this repository's own AGENTS.md or CLAUDE.md, and nothing there names it.
    println!("  3. Tell the agent to start at BOOTSTRAP.md, which enters existing-repo mode");
    println!("     (overlay leaves your own AGENTS.md and CLAUDE.md unchanged)");

    if backfill {
        println!();
        super::backfill::backfill_history(target, backfill_ref)?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #2710. `overlay` names what it copies and `clone` reads a list, so the two could
    /// come to disagree: a subtree added here would reach an existing repository while a
    /// new one went without it.
    #[test]
    fn overlay_copies_nothing_clone_does_not_inherit() {
        for name in SUBTREES.iter().chain(&[BOOTSTRAP_FILE, TASK_LAYER_FILE]) {
            assert!(
                crate::cmd::payload::INHERITED.contains(name),
                "`overlay` copies `{name}`, which `INHERITED` in cmd/payload.rs does not \
                 list: `clone` withholds it from a new repository"
            );
        }
    }
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    /// A template checkout holding the three subtrees, plus the gitignored debris a real
    /// working tree accumulates inside them.
    ///
    /// The debris is not invented: these are the paths `git status --ignored` reported under
    /// `yidam/` in this repository when #984 was filed, and not one of them was reached by
    /// any entry in the exclusion list the copy used to subtract.
    fn template(root: &Path, extras: &[&str]) {
        let write = |rel: &str, body: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        write("yidam/prelude/GRAPH.md", "the graph");
        write("yidam/prelude/skills/bootstrap.md", "the protocol");
        write("yidam/editors/vscode/src/extension.ts", "authored");
        write("sadhana/root/README.md", "the scaffold");
        write("sadhana/docs/README.md", "read by step 3");
        write("samudaya/README.md", "how seeds work");
        write("samudaya/examples/axioms.md", "a format stub");
        write("docs/rfcs/0001.md", "yidam's own");
        write("LICENSE", "MIT");
        write(
            ".gitignore",
            "junit.xml\nout/\n.astro/\n.pytest_cache/\ntarget/\n",
        );
        for rel in extras {
            write(rel, "a seed");
        }
        crate::git::fixture::init(root);
        crate::git::fixture::commit(root, "seed");

        // Written after the commit, so git tracks none of it.
        for rel in [
            "yidam/editors/vscode/junit.xml",
            "yidam/editors/vscode/out/extension.js",
            "yidam/editors/web/.astro/types.d.ts",
            "yidam/editors/web/junit.xml",
            "yidam/sdks/python/.pytest_cache/v/cache/lastfailed",
            "yidam/web/docs/.astro/settings.json",
            "sadhana/target/debris",
        ] {
            write(rel, "not the template");
        }
    }

    /// Every file under `dir`, as paths relative to `root`.
    fn delivered(root: &Path, dir: &Path) -> BTreeSet<String> {
        fn walk(at: &PathBuf, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(at) else {
                return;
            };
            for entry in entries.filter_map(|e| e.ok()) {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, out);
                } else {
                    out.push(path);
                }
            }
        }
        let mut found = Vec::new();
        walk(&dir.to_path_buf(), &mut found);
        found
            .iter()
            .map(|p| crate::paths::slash(p.strip_prefix(root).unwrap_or(p)))
            .collect()
    }

    /// An ordinary project — the reported case. `overlay` derives its source from the
    /// repository the shell is standing in, and in a project that is not a yidam checkout
    /// that source *is the target*: every subtree slice comes back empty, every copy is
    /// skipped, and what the reader was shown was a success banner over a tree holding their
    /// own work and a pin to a repository they have no copy of.
    ///
    /// The exit code alone was never the whole of it, so three things are asserted: that it
    /// refuses, that it says what to run instead, and — in two assertions, the pin by name
    /// and then the tree — that it leaves the target as it found it. A refusal added after
    /// the copy rather than before it would pass the first two and fail the last.
    #[test]
    fn an_ordinary_project_is_refused_and_left_alone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path().join("notes");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("README.md"), "hi").unwrap();
        crate::git::fixture::repo(&project, "init");

        let err = overlay_from(&project, &project, None, false, None)
            .unwrap_err()
            .to_string();

        assert!(
            err.contains("not a yidam template checkout"),
            "the refusal must name what the source is not: {err}"
        );
        assert!(
            err.contains("git clone https://github.com/goedelsoup/yidam"),
            "a refusal with no remedy leaves the reader where the success banner did: {err}"
        );
        assert!(
            !project.join(".yidam.toml").exists(),
            "a pin to a repository the tree has no copy of was written anyway"
        );
        assert_eq!(
            delivered(&project, &project)
                .into_iter()
                .filter(|p| !p.starts_with(".git/"))
                .collect::<BTreeSet<_>>(),
            ["README.md".to_string()]
                .into_iter()
                .collect::<BTreeSet<_>>(),
            "the refused overlay wrote into the target"
        );
    }

    /// The paired positive: from a real template checkout, the subtrees arrive and the run
    /// succeeds. Without this the refusal above is satisfied by an `overlay` that refuses
    /// everything.
    #[test]
    fn a_template_checkout_delivers_the_subtrees() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("existing-repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        template(&root, &[]);
        std::fs::write(dst.join("README.md"), "someone else's work").unwrap();
        crate::git::fixture::repo(&dst, "init");

        overlay_from(&root, &dst, None, false, None).expect("a template checkout overlays");

        assert!(dst.join("yidam/prelude/GRAPH.md").is_file());
        assert!(dst.join("sadhana/root/README.md").is_file());
        assert!(dst.join(".yidam.toml").is_file());
        assert!(
            !dst.join("samudaya").exists(),
            "this checkout holds no seeds of its own, so `samudaya/` must not travel"
        );
        assert!(
            dst.join("README.md").is_file(),
            "the target's own work survives the overlay"
        );
    }

    /// A `.yidam.toml` that holds anything a person wrote is refused before the first copy
    /// (#3131). The overlay used to write a new one over it and exit 0.
    #[test]
    fn a_pin_file_with_anything_added_is_refused_before_the_copy() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("existing-repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        template(&root, &[]);
        std::fs::write(dst.join("README.md"), "someone else's work").unwrap();
        crate::git::fixture::repo(&dst, "init");
        let pin = Provenance::read(&root).render();
        let build = "[build]\nfeatures = [\"export-graph\"]\n";

        for (what, text) in [
            (
                "the reported case",
                format!("[yidam]\norigin = \"x\"\ncommit = \"a1\"\n\n{build}"),
            ),
            ("a table after a generated pin", format!("{pin}\n{build}")),
            ("a comment", format!("{pin}# ours\n")),
            ("a sixth field", format!("{pin}mine = \"x\"\n")),
            ("another spelling of the pin", pin.replace("    = ", " = ")),
            ("no pin", build.to_string()),
            ("nothing", String::new()),
            ("not TOML", format!("{pin}<<<<<<< ours\n")),
        ] {
            std::fs::write(dst.join(".yidam.toml"), &text).unwrap();
            let err = overlay_from(&root, &dst, None, false, None)
                .expect_err(what)
                .to_string();
            assert!(
                err.starts_with(".yidam.toml already exists in ") && err.contains("move"),
                "{what}: the refusal names the file and the way on: {err}"
            );
            let left: BTreeSet<_> = delivered(&dst, &dst)
                .into_iter()
                .filter(|p| !p.starts_with(".git/"))
                .collect();
            let had = [".yidam.toml", "README.md"].map(str::to_string);
            assert_eq!(
                left,
                had.into(),
                "{what}: the refused overlay copied something"
            );
            let now = std::fs::read_to_string(dst.join(".yidam.toml")).unwrap();
            assert_eq!(now, text, "{what}");
        }
    }

    /// An overlay run twice, or run again from a newer template, still works: the first one's pin
    /// holds nothing to lose.
    #[test]
    fn a_pin_file_nobody_touched_is_moved_to_the_new_pin() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("existing-repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        template(&root, &[]);
        std::fs::write(dst.join("README.md"), "someone else's work").unwrap();
        crate::git::fixture::repo(&dst, "init");

        overlay_from(&root, &dst, None, false, None).expect("the first overlay");
        let first = Provenance::read(&root);
        std::fs::write(root.join("yidam/prelude/GRAPH.md"), "a newer graph").unwrap();
        crate::git::fixture::commit(&root, "later");
        overlay_from(&root, &dst, None, false, None).expect("a second overlay");

        let second = Provenance::read(&root);
        assert_ne!(first.commit, second.commit);
        let now = std::fs::read_to_string(dst.join(".yidam.toml")).unwrap();
        assert_eq!(now, second.render());
    }

    /// The reported case (#1880): a template checkout named as its own target, by three
    /// spellings of the one directory. Each must be refused before the copy, because the copy
    /// is what empties the files — so the assertions read a tracked file's bytes and the pin,
    /// not only the error.
    ///
    /// The template is a staged one under a temporary directory and nothing else: with the
    /// refusal removed, this test really does copy it onto itself.
    #[test]
    fn a_template_named_as_its_own_target_is_refused_and_left_alone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        std::fs::create_dir_all(&root).unwrap();
        template(&root, &[]);

        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut spellings = vec![
            ("the same path", root.clone()),
            (
                "a path through a subdirectory",
                root.join("yidam").join(".."),
            ),
        ];
        #[cfg(unix)]
        {
            let link = tmp.path().join("link-to-template");
            std::os::unix::fs::symlink(&root, &link).unwrap();
            spellings.push(("a symlink to it", link));
        }

        for (how, target) in spellings {
            let err = overlay_from(&root, &target, None, false, None)
                .unwrap_err()
                .to_string();
            assert!(
                err.starts_with("target is the template overlay copies from:"),
                "a target that is the template, named by {how}, must be refused as one: {err}"
            );
            assert_eq!(
                std::fs::read_to_string(root.join("yidam/prelude/GRAPH.md")).unwrap(),
                "the graph",
                "a tracked file of the template changed when it was named by {how}"
            );
            assert!(
                !root.join(".yidam.toml").exists(),
                "the pin was written into the template when it was named by {how}"
            );
        }
    }

    /// The case #1880 did not run, and the one that does harm: a template cloned into the
    /// project as `yidam/` and overlaid back onto the project. The template's `yidam/` is
    /// copied into the project's `yidam/`, which is the template's root, so
    /// `yidam/README.md` lands on the template's own `README.md`.
    #[test]
    fn a_template_inside_a_subtree_of_the_target_is_refused_and_left_alone() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("README.md"), "someone else's work").unwrap();
        crate::git::fixture::repo(&project, "init");
        let root = project.join("yidam");
        crate::git::fixture::write(&root, "README.md", "the template's front page");
        crate::git::fixture::write(&root, "yidam/README.md", "the yidam directory's page");
        template(&root, &[]);

        let err = overlay_from(&root, &project, None, false, None)
            .unwrap_err()
            .to_string();

        assert!(
            err.starts_with("target holds the template overlay copies from:"),
            "a template inside the target's `yidam/` must be refused as one: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("README.md")).unwrap(),
            "the template's front page",
            "the template's own README.md was overwritten"
        );
        assert!(
            !root.join("prelude").exists() && !project.join("sadhana").exists(),
            "the refused overlay wrote into the template or the target"
        );
    }

    /// And a template that is inside the target but outside every subtree the copy writes
    /// into is still overlaid: nothing it copies lands on the template.
    #[test]
    fn a_template_elsewhere_inside_the_target_still_overlays() {
        let tmp = tempfile::TempDir::new().unwrap();
        let project = tmp.path().join("project");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("README.md"), "someone else's work").unwrap();
        crate::git::fixture::repo(&project, "init");
        let root = project.join("vendor").join("yidam");
        std::fs::create_dir_all(&root).unwrap();
        template(&root, &[]);

        overlay_from(&root, &project, None, false, None)
            .expect("the copy lands outside the template");

        assert!(project.join("yidam/prelude/GRAPH.md").is_file());
        assert_eq!(
            std::fs::read_to_string(root.join("yidam/prelude/GRAPH.md")).unwrap(),
            "the graph"
        );
    }

    /// The gap the marker gate does not close on its own. [`TemplateSource`] asks the same
    /// question again of the commit, where a gitignored directory is not there to be found.
    ///
    /// `require_template_root` asks the filesystem whether two directories exist; the copy
    /// asks git what it tracks. A checkout where both markers are present and gitignored
    /// answers *yes* to the first and delivers nothing, which is the same empty target the
    /// reported case produced — reached by a different route, so a fix that only added the
    /// marker gate would still announce it as a success.
    #[test]
    fn a_source_that_tracks_nothing_under_a_subtree_is_refused() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("existing-repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        crate::git::fixture::write(&root, ".gitignore", "yidam/\nsadhana/\n");
        crate::git::fixture::write(&root, "LICENSE", "MIT");
        crate::git::fixture::repo(&root, "seed");
        // After the commit, so both markers are directories git tracks nothing under.
        crate::git::fixture::write(&root, "yidam/prelude/GRAPH.md", "the graph");
        crate::git::fixture::write(&root, "sadhana/root/README.md", "the scaffold");
        std::fs::write(dst.join("README.md"), "someone else's work").unwrap();
        crate::git::fixture::repo(&dst, "init");

        // The marker gate is satisfied — this is the state it cannot see.
        require_template_root(&root, "overlay", OVERLAY_REMEDY)
            .expect("both markers are directories here");

        let err = overlay_from(&root, &dst, None, false, None)
            .unwrap_err()
            .to_string();
        assert!(
            err.starts_with("the template at `HEAD` has no `yidam/prelude/` or `sadhana/`"),
            "the refusal must name what the commit does not hold: {err}"
        );
        assert!(!dst.join("yidam").exists(), "something was copied first");
        assert!(
            !dst.join(".yidam.toml").exists(),
            "the pin was written over a target the infrastructure never reached"
        );
    }

    /// `samudaya/` is the one subtree allowed to be absent, and only for the one declared
    /// reason. Both directions, because a postcondition that forgave it unconditionally
    /// would pass a target that received neither seeds nor the skip that explains them.
    #[test]
    fn only_a_seedless_samudaya_is_forgiven() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dst = tmp.path();
        std::fs::create_dir_all(dst.join("yidam")).unwrap();
        std::fs::create_dir_all(dst.join("sadhana")).unwrap();

        require_delivered(dst, dst, true).expect("a checkout with no seeds of its own");

        let err = require_delivered(dst, dst, false).unwrap_err().to_string();
        assert!(
            err.starts_with("overlay delivered no `samudaya/`: it is not in the target"),
            "a samudaya/ that was counted as having seeds and did not arrive, named in the \
             singular because it is the only one: {err}"
        );
    }

    /// The gate #912 got and this one did not: what each subtree delivers is *exactly* what
    /// git tracks under it. Equality in both directions — a copy that dropped an authored
    /// file would satisfy a one-sided "nothing untracked travelled" assertion.
    #[test]
    fn each_subtree_delivers_exactly_the_tracked_set() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("existing-repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        template(&root, &["samudaya/axioms.md"]);

        let all = tracked::paths(&root).unwrap();
        for subtree in SUBTREES {
            let paths = tracked::under(&all, subtree);
            tracked::copy_into(&root, &dst, &paths).unwrap();
            assert_eq!(
                delivered(&dst, &dst.join(subtree)),
                paths.iter().cloned().collect::<BTreeSet<_>>(),
                "`{subtree}/` does not deliver the tracked set under it"
            );
        }
    }

    /// The reported case, named file by file. Each of these is gitignored, each was reported
    /// by `git status --ignored` under `yidam/`, and each travelled into every repository
    /// `overlay` was run against because the list of names it subtracted did not spell it.
    #[test]
    fn the_gitignored_debris_under_a_subtree_does_not_travel() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("existing-repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        template(&root, &[]);

        let all = tracked::paths(&root).unwrap();
        for subtree in SUBTREES {
            tracked::copy_into(&root, &dst, &tracked::under(&all, subtree)).unwrap();
        }

        // The debris is in the source, so the loop below is asking a question with an answer.
        assert!(root.join("yidam/editors/vscode/out/extension.js").is_file());

        for rel in [
            "yidam/editors/vscode/junit.xml",
            "yidam/editors/vscode/out",
            "yidam/editors/web/.astro",
            "yidam/editors/web/junit.xml",
            "yidam/sdks/python/.pytest_cache",
            "yidam/web/docs/.astro",
            "sadhana/target",
        ] {
            assert!(
                !dst.join(rel).exists(),
                "`{rel}` is gitignored and is not part of the template, but it was overlaid \
                 onto a repository that already holds someone's work"
            );
        }
        // The paired assertion: a copy that delivered nothing would satisfy the loop above.
        assert!(dst.join("yidam/prelude/GRAPH.md").exists());
        assert!(dst.join("yidam/editors/vscode/src/extension.ts").exists());
    }

    /// What `overlay` does *not* copy is the rest of the repository. It names three subtrees,
    /// so a tracked file outside them — `LICENSE`, yidam's own `docs/` — has no route in, and
    /// needs no exclusion list to keep it out.
    #[test]
    fn nothing_outside_the_three_subtrees_travels() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("existing-repo");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        template(&root, &[]);

        let all = tracked::paths(&root).unwrap();
        for subtree in SUBTREES {
            tracked::copy_into(&root, &dst, &tracked::under(&all, subtree)).unwrap();
        }

        assert!(
            !dst.join("docs").exists(),
            "yidam's own docs/ are not yidam"
        );
        assert!(!dst.join("LICENSE").exists(), "the target has its own");
        assert!(
            dst.join("sadhana/docs/README.md").exists(),
            "`sadhana/docs/` is a different directory at a different depth from `docs/`, and \
             step 3 reads it"
        );
    }

    /// This repository's own `samudaya/` holds documentation and the four format stubs and
    /// nothing else, and `overlay` must keep printing *"samudaya/ has no seeds — skipping"*
    /// over it. Otherwise every repository overlaid from this template inherits three other
    /// domains' axioms as seeds for its own bootstrap to consume.
    #[test]
    fn the_example_seed_sets_are_not_seeds() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        std::fs::create_dir_all(&root).unwrap();
        template(
            &root,
            &[
                "samudaya/examples/genealogy/axioms.md",
                "samudaya/examples/genealogy/constraints.yml",
            ],
        );

        let paths = tracked::under(&tracked::paths(&root).unwrap(), "samudaya");
        assert_eq!(
            count_seeds(&paths),
            0,
            "a set under `samudaya/examples/` was counted as a live seed of this repository"
        );
    }

    /// And the converse, so the count above is not vacuous: a seed placed where a derived
    /// repository's own would go is counted, and `samudaya/` then travels.
    #[test]
    fn a_seed_outside_the_examples_is_counted() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        std::fs::create_dir_all(&root).unwrap();
        template(&root, &["samudaya/axioms.md", "samudaya/constraints.yml"]);

        let paths = tracked::under(&tracked::paths(&root).unwrap(), "samudaya");
        assert_eq!(count_seeds(&paths), 2);
    }
}
