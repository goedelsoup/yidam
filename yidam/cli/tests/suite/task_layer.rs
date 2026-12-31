//! The inherited task layer must be loadable by the repositories that inherit it.
//!
//! `mise.yidam.toml` is shipped verbatim into every derived repository and pulled in by
//! `[task_config] includes`. **Nothing in this repository loads it** — yidam's own tasks live
//! in `mise.toml` — so it is exactly the artifact that can ship broken and stay broken, and
//! it did: it failed to parse at all, and every derived repo taking the update lost all 35
//! inherited tasks including `graph-check`, `regen`, `yidam-build` and `yidam-vendor-update`.
//!
//! Two defects put it there and both are shapes rather than typos, which is what makes them
//! worth a test rather than a proofreading pass:
//!
//! 1. **A comment with task definitions spliced into it.** The header opened a parenthetical
//!    at ``(`[rename]`` and never closed it, so `[rename]`'s table header was swallowed by
//!    the comment and its `description`/`run` became bare top-level keys, `[graph]` and
//!    `[neighbors]` became real tables inside what reads as prose, and the parenthetical
//!    closed on a second `[graph-check]` that duplicated the real one 300 lines down. Three
//!    commits had anchored edits on the comment's literal `[graph-check]`.
//! 2. **`[env]` is not a legal table in a task file.** mise reads it as a task *named* `env`
//!    and rejects `_.path` as an unknown field. The block was there to put `.yidam/bin` first
//!    on `PATH` — the guarantee the conventions cite by name — so the one file that promised
//!    it was the one file that could not deliver it.
//!
//! Both are caught by one rule: **every top-level value is a table, and every table is a
//! task.** A spliced comment leaves bare keys; `[env]` and `[tools]` leave tables that are
//! not tasks. Neither needs the checker to know what went wrong.

use crate::common;
use crate::common::{repo_root, Run};
use crate::vendor_status::{run_task, Installed};

use std::collections::BTreeSet;

pub(crate) fn parse(rel: &str) -> toml::Table {
    let path = repo_root().join(rel);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{rel}: {e}"));
    text.parse::<toml::Table>()
        .unwrap_or_else(|e| panic!("{rel} does not parse as TOML, so mise loads none of it:\n{e}"))
}

/// A task file's tables are tasks. Anything else is a config section in the wrong file.
///
/// mise does not reject these loudly — `[tools]` and `[env]` become tasks named `tools` and
/// `env`, and the failure surfaces as an unknown-field error that orphans the whole file.
const NOT_TASKS: &[&str] = &[
    "env",
    "tools",
    "settings",
    "plugins",
    "task_config",
    "alias",
];

#[test]
fn the_inherited_task_file_parses() {
    let tasks = parse("mise.yidam.toml");
    assert!(
        tasks.len() > 30,
        "only {} tables — the file parsed but lost most of itself",
        tasks.len()
    );
}

/// Every top-level value is a table, and every table has something to run.
///
/// This is the rule that catches a comment with tasks spliced into it: the swallowed table
/// header leaves `description` and `run` as bare top-level strings.
#[test]
fn every_top_level_entry_is_a_runnable_task() {
    let tasks = parse("mise.yidam.toml");
    let mut bare = Vec::new();
    let mut inert = Vec::new();
    for (name, value) in &tasks {
        let Some(table) = value.as_table() else {
            bare.push(name.clone());
            continue;
        };
        if !table.contains_key("run") && !table.contains_key("depends") {
            inert.push(name.clone());
        }
    }
    assert!(
        bare.is_empty(),
        "mise.yidam.toml has top-level keys that are not tables: {bare:?}\n\
         A bare `description`/`run` at the top level means a `[task]` header was swallowed — \
         usually by an unclosed parenthetical in the header comment."
    );
    assert!(
        inert.is_empty(),
        "mise.yidam.toml tables with neither `run` nor `depends`: {inert:?}\n\
         In a task file every table is a task. A config section here (`[env]`, `[tools]`) is \
         read as a task by that name and its fields rejected, which orphans the whole file."
    );
}

#[test]
fn the_task_file_holds_no_config_sections() {
    let tasks = parse("mise.yidam.toml");
    let found: Vec<&str> = NOT_TASKS
        .iter()
        .copied()
        .filter(|k| tasks.contains_key(*k))
        .collect();
    assert!(
        found.is_empty(),
        "mise.yidam.toml declares {found:?}, which belong in a mise *config* file. \
         `[env] _.path` in particular belongs in the derived repo's own mise.toml — see \
         sadhana/root/mise.toml."
    );
}

/// What opens a Tera tag. mise renders a task's `run` (and `env`, `dir`, `sources`, tool
/// versions) through Tera before the shell sees it, so any of these in a string is a template
/// tag whether or not it was meant as one.
const TERA_OPENERS: &[&str] = &["{{", "{%", "{#"];

/// Every string value in `value`, with the dotted key path that reaches it.
fn strings<'a>(path: &str, value: &'a toml::Value, out: &mut Vec<(String, &'a str)>) {
    match value {
        toml::Value::String(s) => out.push((path.to_string(), s)),
        toml::Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                strings(&format!("{path}[{i}]"), v, out);
            }
        }
        toml::Value::Table(t) => {
            for (k, v) in t {
                let next = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                strings(&next, v, out);
            }
        }
        _ => {}
    }
}

/// No string in a mise file opens a Tera tag.
///
/// #1367: `${#at}` in `yidam-vendor-update` opened a Tera comment, so mise refused to render
/// the script and the task failed before its first line — in every derived repository, and
/// in the one task that could have delivered the fix. The tests above run these scripts
/// under `sh` directly, which skips the render, so the script passed them.
///
/// Every string and not only `run`: mise renders more fields than `run`, and a delimiter in
/// one it does not render costs a rewording. The files are found by walking, not listed, so
/// a new `mise.toml` under a tool is covered the day it lands.
#[test]
fn no_mise_file_opens_a_tera_tag() {
    let root = repo_root();
    let files: Vec<String> = common::repo_walk(&root)
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            let name = e.file_name().to_string_lossy();
            let name = name.trim_start_matches('.');
            name.starts_with("mise") && name.ends_with(".toml")
        })
        .map(|e| {
            e.path()
                .strip_prefix(&root)
                .expect("walk is under the root")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    // The two files #1367 is about. Without them the walk is looking at the wrong tree.
    for required in ["mise.yidam.toml", "sadhana/root/mise.toml"] {
        assert!(
            files.iter().any(|f| f == required),
            "the walk did not find {required}: {files:?}"
        );
    }

    let mut found = Vec::new();
    for rel in &files {
        let doc = toml::Value::Table(parse(rel));
        let mut values = Vec::new();
        strings("", &doc, &mut values);
        for (key, text) in values {
            for (n, line) in text.lines().enumerate() {
                for opener in TERA_OPENERS.iter().filter(|o| line.contains(**o)) {
                    found.push(format!(
                        "{rel}: {key} line {}: `{opener}` in {line:?}",
                        n + 1
                    ));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "mise renders these strings through Tera, where these open a tag, so the task fails \
         to render before the shell runs it. Rewrite without the delimiter — `${{#var}}` as \
         `$(expr \"$var\" : '.*')`, a brace-heavy awk or jq program with a space after the \
         `{{`:\n{}",
        found.join("\n")
    );
}

/// The `.yidam/bin` guarantee has to be declared somewhere a repository actually reads.
///
/// `directories.md` tells a reader that mise resolves the pinned binary first, and the CLI's
/// shadow warning is written on the assumption that mise-run commands are already correct.
/// Both were true of a declaration that no config file contained.
#[test]
fn the_derived_config_puts_the_pinned_binary_first() {
    let cfg = parse("sadhana/root/mise.toml");

    let includes = cfg
        .get("task_config")
        .and_then(|t| t.get("includes"))
        .and_then(|i| i.as_array())
        .expect("sadhana/root/mise.toml declares [task_config] includes");
    assert!(
        includes
            .iter()
            .any(|v| v.as_str() == Some("mise.yidam.toml")),
        "the derived config must include the inherited task layer: {includes:?}"
    );

    let path = cfg
        .get("env")
        .and_then(|e| e.get("_"))
        .and_then(|u| u.get("path"))
        .and_then(|p| p.as_array())
        .expect(
            "sadhana/root/mise.toml must declare [env] _.path — this is where the \
             `.yidam/bin` first guarantee lives, and it cannot live in the task file",
        );
    assert_eq!(
        path.first().and_then(|v| v.as_str()),
        Some(".yidam/bin"),
        "the pinned binary must come FIRST; anything ahead of it can answer instead"
    );
}

/// The overrides file is the last include, ships empty, and no vendor update writes it.
///
/// Each of the three is what makes it an override point rather than a file (#1064). A task
/// in `mise.toml` loses to one from an include, and the later include wins, so the file only
/// overrides from after `mise.yidam.toml`. It ships with no tasks because any it held would
/// replace inherited ones in every repository at genesis. And a vendor update that wrote it
/// would take the repository's overrides with it. `derived_repo_smoke` runs mise against it.
#[test]
fn the_overrides_file_is_the_last_include_and_stays_the_repositorys() {
    const OVERRIDES: &str = "mise.overrides.toml";

    let cfg = parse("sadhana/root/mise.toml");
    let includes: Vec<&str> = cfg["task_config"]["includes"]
        .as_array()
        .expect("[task_config] includes is an array")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let inherited = includes.iter().position(|i| *i == "mise.yidam.toml");
    assert!(
        inherited.is_some() && includes.last() == Some(&OVERRIDES),
        "sadhana/root/mise.toml must include {OVERRIDES} LAST, after mise.yidam.toml. \
         An earlier include loses to a later one, so anywhere else it overrides nothing: \
         {includes:?}"
    );

    let shipped = parse(&format!("sadhana/root/{OVERRIDES}"));
    assert!(
        shipped.is_empty(),
        "sadhana/root/{OVERRIDES} must ship with no tasks. Each table in it is a task that \
         replaces an inherited one in every repository at genesis: {:?}",
        shipped.keys().collect::<Vec<_>>()
    );

    let inherited_tasks = parse("mise.yidam.toml");
    let writers: Vec<&String> = inherited_tasks
        .iter()
        .filter(|(_, t)| {
            t.get("run")
                .and_then(|r| r.as_str())
                .is_some_and(|r| r.contains(OVERRIDES))
        })
        .map(|(name, _)| name)
        .collect();
    assert!(
        writers.is_empty(),
        "{writers:?} in mise.yidam.toml touch {OVERRIDES}. It is the repository's own file; \
         a vendor update that writes it discards the overrides it exists to keep"
    );
}

/// A task the derived CI invokes must exist in the layer that defines it.
///
/// `sadhana/root/mise.toml`'s `ci` task runs `mise run graph-check`, which comes from the
/// inherited file. When that file failed to parse, this was the command a derived repo's
/// gate reported as unknown.
#[test]
fn tasks_the_derived_config_invokes_are_defined() {
    let inherited: BTreeSet<String> = parse("mise.yidam.toml").keys().cloned().collect();
    let cfg = parse("sadhana/root/mise.toml");
    let own: BTreeSet<String> = cfg
        .get("tasks")
        .and_then(|t| t.as_table())
        .map(|t| t.keys().cloned().collect())
        .unwrap_or_default();

    /// Every command string a TOML value can hold: a bare string, or a list of them.
    fn commands(v: Option<&toml::Value>) -> Vec<String> {
        match v {
            Some(toml::Value::String(s)) => vec![s.clone()],
            Some(toml::Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => vec![],
        }
    }

    // Every place the derived config can name a task, discovered rather than listed.
    // `[tasks]` was the only one read here, and then `[hooks] postinstall` became a second —
    // a call site the walk did not cover, so a hook naming a task that does not exist would
    // fail at `mise install` in someone's fresh clone rather than here. That is the shape
    // this file already guards against one level up; it is worth not reintroducing it in the
    // guard itself.
    let mut call_sites: Vec<(String, Vec<String>)> = Vec::new();
    if let Some(tasks) = cfg.get("tasks").and_then(|t| t.as_table()) {
        for (name, task) in tasks {
            call_sites.push((format!("task `{name}`"), commands(task.get("run"))));
        }
    }
    let hooks = cfg
        .get("hooks")
        .and_then(|h| h.as_table())
        .unwrap_or_else(|| {
            panic!(
                "sadhana/root/mise.toml declares no [hooks]; `postinstall` is what makes \
                 `mise install` leave a fresh clone with its corpora rather than with an \
                 empty .yidam/tonpa/"
            )
        });
    for (name, value) in hooks {
        call_sites.push((format!("hook `{name}`"), commands(Some(value))));
    }

    let mut missing = Vec::new();
    for (site, lines) in &call_sites {
        for line in lines {
            let Some(rest) = line.trim().strip_prefix("mise run ") else {
                continue;
            };
            let called = rest.split_whitespace().next().unwrap_or_default();
            if !called.is_empty() && !inherited.contains(called) && !own.contains(called) {
                missing.push(format!(
                    "{site} runs `mise run {called}`, which is defined nowhere"
                ));
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));

    // ...and the walk must have found the call sites it claims to read. A scan that reaches
    // neither table reports no missing tasks and passes.
    let checked: usize = call_sites.iter().map(|(_, l)| l.len()).sum();
    assert!(
        checked > 0 && call_sites.iter().any(|(s, _)| s.starts_with("hook")),
        "the walk read {checked} command(s) across {} call site(s) and no hook among them; \
         it is not reading what it claims to",
        call_sites.len()
    );
}

/// `mise install` must leave a fresh clone with its corpora, not just its toolchains.
///
/// Three separate things have to hold together, and each one is silent on its own.
///
/// The hook has to be in the **consumer's** `mise.toml`. mise reads `[hooks]` in a
/// task-config include as a task named `hooks` and fails the entire file to parse — the same
/// constraint as `[env] _.path` and `[tools]`, and the one that orphaned all 35 inherited
/// tasks once already. So a well-meaning move of this block into `mise.yidam.toml` does not
/// degrade, it takes everything with it; `the_task_file_holds_no_config_sections` above is
/// what catches that direction.
///
/// It has to run **after** the tools are installed, or a repository whose pin is released has
/// no `yidam` yet when the hook fires. Verified against mise 2026.7.0: postinstall runs after
/// installation and with the newly installed tools on PATH, on a first install and on a
/// repeat one alike.
///
/// And the task it names has to tolerate **no binary at all**. A pin with no release has
/// nothing on PATH until `yidam-build` compiles one, and failing `mise install` because the
/// step after it has not run yet would make provisioning depend on its own output.
#[test]
fn the_install_hook_fetches_corpora_and_survives_a_repo_with_no_binary() {
    let cfg = parse("sadhana/root/mise.toml");
    let hook = cfg["hooks"]["postinstall"]
        .as_str()
        .expect("[hooks] postinstall is a string");
    assert_eq!(
        hook, "mise run tonpa-install",
        "the postinstall hook must call the named task rather than inlining a command, so a \
         contributor has something to run by hand and one definition backs both"
    );

    let task = &parse("mise.yidam.toml")["tonpa-install"];
    let run = task["run"].as_str().expect("tonpa-install.run");
    assert!(
        run.contains("yidam tonpa install"),
        "tonpa-install does not run `yidam tonpa install`:\n{run}"
    );
    assert!(
        run.contains("command -v yidam") && run.contains("exit 0"),
        "tonpa-install must exit 0 when no `yidam` is on PATH. A repository whose pin carries \
         no release has no binary until `mise run yidam-build` compiles one, and the hook \
         runs during `mise install` — so without this, provisioning toolchains fails because \
         the step that comes after it has not happened yet:\n{run}"
    );
    // The absence of the binary is the ONLY thing swallowed. A dependency that cannot be
    // fetched must still return non-zero.
    //
    // What the task returns and what `mise install` returns are different questions, and the
    // issue this came from assumed they were the same. Measured against mise 2026.7.0: a
    // failing postinstall hook is logged `mise WARN Postinstall hook … failed` and
    // `mise install` exits 0 regardless. So this assertion is not protecting `mise install`'s
    // exit code — nothing can — it is protecting the only signal that survives, which is the
    // task's own error output.
    assert!(
        !run.contains("yidam tonpa install || true") && !run.contains("|| exit 0"),
        "tonpa-install swallows `tonpa install`'s exit code. A dependency that cannot be \
         fetched is exactly what this hook exists to surface:\n{run}"
    );
}

/// The tasks a derived repository cannot function without.
///
/// Named rather than counted: a count drifts every time a subcommand is added, and the
/// failure this guards against was losing *all* of them at once.
#[test]
fn the_load_bearing_tasks_survive() {
    let tasks = parse("mise.yidam.toml");
    for required in [
        "yidam-build",
        "yidam-vendor-update",
        "yidam-vendor-status",
        "graph-check",
        "graph",
        "neighbors",
        "rename",
        "regen",
    ] {
        assert!(
            tasks.contains_key(required),
            "mise.yidam.toml no longer defines `{required}`"
        );
    }
}

/// Reinstalling must overwrite, not refuse.
///
/// `cargo install` exits 101 with "binary `yidam` already exists in destination" whenever the
/// install root holds a binary its own metadata does not account for. `.yidam/bin/` is
/// git-ignored and the metadata beside it is not, so they drift apart on a fresh clone. A
/// task whose whole purpose is to make the binary match the pin must not fail because a
/// binary is already there.
#[test]
fn both_build_tasks_force_the_install() {
    let inherited = parse("mise.yidam.toml");
    // The compile lives in `yidam-build-source` since #408 — `yidam-build` itself downloads
    // and never invokes cargo. Read whichever of the two actually runs it, so this test
    // follows the code instead of naming a task that stopped compiling.
    let compiling: Vec<&str> = ["yidam-build", "yidam-build-source"]
        .iter()
        .filter_map(|t| inherited.get(*t))
        .filter_map(|t| t["run"].as_str())
        .filter(|run| run.contains("cargo install"))
        .collect();
    assert_eq!(
        compiling.len(),
        1,
        "exactly one inherited task must run `cargo install` — two would be two definitions \
         of how this repository's binary is built, and zero means the source path is gone"
    );
    // Commands only. The comment above the flag explains `--force` BY NAME — three sentences
    // of it — so `run.contains("--force")` was answered by the prose describing the fix and
    // stayed green with the flag deleted. Found by mutation, not by reading; it had been
    // true since the test was written.
    fn commands_only(run: &str) -> String {
        run.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n")
    }

    let derived_run = commands_only(compiling[0]);
    assert!(
        derived_run.contains("--force"),
        "mise.yidam.toml's source build must pass --force. A comment naming the flag is not \
         the flag:\n{derived_run}"
    );

    // The same lesson, in this repository's own copy — the destination a port forgets.
    let own = parse("mise.toml");
    let own_run = commands_only(own["tasks"]["yidam-build"]["run"].as_str().unwrap());
    assert!(
        own_run.contains("--force"),
        "mise.toml's yidam-build must pass --force too:\n{own_run}"
    );
}

/// The pin must cross into the source build, and the source build must refuse without it.
///
/// Splitting the compile into its own task bought a toolchain nobody provisions on the
/// download path, and cost a boundary. `$origin` and `$commit` are read from `.yidam.toml`
/// by `yidam-build`; `yidam-build-source` runs in a different process and gets them through
/// the environment.
///
/// A source build that quietly defaulted to origin/HEAD would install a binary that is not
/// this repository's pin — silently, and looking exactly like success. That is the failure
/// `.yidam/bin` and the whole per-repository install exist to prevent, so the sub-task
/// refuses rather than guesses.
#[test]
fn the_pin_crosses_into_the_source_build_and_is_not_guessed() {
    let inherited = parse("mise.yidam.toml");
    let build = inherited["yidam-build"]["run"].as_str().unwrap();
    let source = inherited["yidam-build-source"]["run"].as_str().unwrap();

    assert!(
        build.contains("mise run yidam-build-source"),
        "yidam-build never hands off to yidam-build-source, so an untagged pin has no \
         source path at all:\n{build}"
    );
    for var in ["YIDAM_SOURCE_ORIGIN", "YIDAM_SOURCE_COMMIT"] {
        assert!(
            build.contains(var),
            "yidam-build invokes yidam-build-source without passing `{var}`; the sub-task \
             cannot read .yidam.toml's pin from another process"
        );
        assert!(
            source.contains(var),
            "yidam-build-source never reads `{var}`, so the pin yidam-build passes is \
             discarded"
        );
    }
    // Refuses rather than defaults. `${VAR:-}` and then a check — not `${VAR:-HEAD}`.
    assert!(
        source.contains("exit 1"),
        "yidam-build-source does not fail when the pin is absent. Defaulting would compile \
         whatever the origin's HEAD happens to be and install it as this repository's \
         pinned binary:\n{source}"
    );
    for wrong in ["YIDAM_SOURCE_COMMIT:-HEAD", "YIDAM_SOURCE_COMMIT:-main"] {
        assert!(
            !source.contains(wrong),
            "yidam-build-source defaults the commit to `{wrong}` — a source build that \
             falls back to a branch tip installs a binary that is not the pin"
        );
    }
}

/// `yidam-build`'s tag resolver must match a pin against the *commit*, not the tag object.
///
/// The pin in `.yidam.toml` is a commit sha; a release is a tag. `yidam-build` reconciles
/// them with `git ls-remote --tags`, which prints two lines for an **annotated** tag:
///
/// ```text
/// <tag-object-sha>  refs/tags/cli/v0.2.0
/// <commit-sha>      refs/tags/cli/v0.2.0^{}
/// ```
///
/// `git tag -s` — the spelling VERSIONING.md's release process prescribes — makes annotated
/// tags. So a resolver that reads the bare line compares a commit against a tag object and
/// never matches, and the failure is invisible: it silently takes the source-build path,
/// forever, looking exactly like a pin with no release.
///
/// The awk program is read out of `mise.yidam.toml` rather than copied here, so the thing
/// under test is the thing that ships. A copy would pass while the file rotted.
#[test]
fn the_tag_resolver_matches_the_commit_and_not_the_tag_object() {
    let run = parse("mise.yidam.toml")["yidam-build"]["run"]
        .as_str()
        .expect("yidam-build.run")
        .to_string();

    let marker = "resolve_tag='";
    let start = run.find(marker).expect("yidam-build defines resolve_tag") + marker.len();
    let program = &run[start..start + run[start..].find('\'').expect("unterminated awk")];

    // Exactly what `git ls-remote --tags` prints: cli/v0.2.0 annotated (tag object `a…`,
    // commit `b…`), cli/v0.1.0 lightweight (`c…`).
    let a = "a".repeat(40);
    let b = "b".repeat(40);
    let c = "c".repeat(40);
    let d = "d".repeat(40);
    let listing = format!(
        "{a}\trefs/tags/cli/v0.2.0\n{b}\trefs/tags/cli/v0.2.0^{{}}\n{c}\trefs/tags/cli/v0.1.0\n"
    );

    let resolve = |commit: &str| -> String {
        let dir = tempfile::tempdir().unwrap();
        let listing_path = dir.path().join("ls");
        let prog_path = dir.path().join("prog.awk");
        std::fs::write(&listing_path, &listing).unwrap();
        std::fs::write(&prog_path, program).unwrap();
        let out = std::process::Command::new("awk")
            .arg("-v")
            .arg(format!("c={commit}"))
            .arg("-f")
            .arg(&prog_path)
            .arg(&listing_path)
            .output()
            .expect("awk");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    assert_eq!(
        resolve(&b),
        "cli/v0.2.0",
        "an annotated tag must resolve from its peeled commit sha"
    );
    assert_eq!(
        resolve(&a),
        "",
        "the tag OBJECT sha must not resolve — a pin is never a tag object, and matching \
         one would install a release for a commit that is not the pin"
    );
    assert_eq!(
        resolve(&c),
        "cli/v0.1.0",
        "a lightweight tag must still resolve from its only line"
    );
    assert_eq!(
        resolve(&d),
        "",
        "a commit with no release must resolve to nothing, so the build falls through to \
         the source path"
    );
}

/// The tag refspec must keep its trailing `*`, or the peeled refs never arrive.
///
/// [`the_tag_resolver_matches_the_commit_and_not_the_tag_object`] drives the awk over a
/// fixture listing, so it says nothing about how that listing is *obtained*. And the
/// obtaining is where the second half of the same trap lives: `git ls-remote` applies its
/// pattern before emitting peeled refs, so a refspec naming one tag exactly returns only
/// that tag's bare line — the tag object — and never the `^{}` commit the resolver matches.
///
/// Measured against the real origin while verifying the first release:
///
/// ```text
/// $ git ls-remote --tags <origin> 'cli/v0.2.0'
/// fe01247…  refs/tags/cli/v0.2.0
/// $ git ls-remote --tags <origin> 'cli/v*'
/// fe01247…  refs/tags/cli/v0.2.0
/// ee3a7f6…  refs/tags/cli/v0.2.0^{}
/// ```
///
/// Narrowing the refspec therefore looks like a tidy-up and silently retires the download
/// path. This is the assertion that makes it fail instead.
#[test]
fn the_tag_refspec_globs_so_peeled_refs_are_returned() {
    let run = parse("mise.yidam.toml")["yidam-build"]["run"]
        .as_str()
        .expect("yidam-build.run")
        .to_string();

    // Skip comment lines. The comment above the command quotes both spellings as worked
    // examples, so a naive scan finds the exact-tag one being warned about and reports the
    // documentation as the defect.
    let line = run
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .find(|l| l.contains("ls-remote --tags") && l.contains("cli/v"))
        .unwrap_or_else(|| panic!("yidam-build no longer lists cli/v tags"));

    let start = line.find("'").expect("refspec is quoted") + 1;
    let refspec = &line[start..start + line[start..].find('\'').expect("unterminated refspec")];

    assert!(
        refspec.ends_with('*'),
        "the tag refspec is `{refspec}`; it must end in `*` or `git ls-remote` returns no \
         `^{{}}` peeled refs, and the resolver — which matches on the peeled commit — can \
         never find a release again"
    );
}

/// A re-vendor vendors exactly the domain libraries this repository declared.
///
/// `yidam/domains/` is fifteen libraries in three languages, and the common derived
/// repository can build none of them. They sit beside the prelude rather than inside it
/// (#934), so the wholesale prelude copy never brings them; this block copies the ones a
/// step 5 calculator named into `.yidam/.vendor/domains/`. Before the move, the copy put
/// all fifteen back and a prune took them out again — the mechanism #808 added after a
/// re-vendor silently reversed a genesis decision.
///
/// The fragment is read out of `mise.yidam.toml` and run by `sh`, for the reason the tag
/// resolver above gives: a copy here would pass while the file rotted. Nothing in this
/// repository runs this task — `mise.yidam.toml` has no consumer here at all — so a
/// mistake in it is invisible until a derived repository takes the update.
#[test]
fn a_re_vendor_copies_only_the_domains_this_repository_declared() {
    let run = parse("mise.yidam.toml")["yidam-vendor-update"]["run"]
        .as_str()
        .expect("yidam-vendor-update.run")
        .to_string();

    let begin = "# VENDOR-DOMAINS BEGIN\n";
    let start = run.find(begin).expect("the domain copy is marked") + begin.len();
    let end = run[start..]
        .find("# VENDOR-DOMAINS END")
        .expect("unterminated domain copy");
    // The list is read by a block of its own, which runs before anything is replaced (#3317).
    let fragment = &format!(
        "{}{}",
        vendor_fragment("VENDOR-LISTS"),
        &run[start..start + end]
    );

    // It has to run after the prelude copy, or an old ref's `prelude/domains/` arrives
    // after the block that removes it.
    assert!(
        run.find("cp -R \"$tmp/yidam/yidam/prelude\"")
            .expect("the prelude is copied")
            < start,
        "the domain copy runs before the prelude copy"
    );

    const LIBRARIES: &[&str] = &[
        "causal",
        "economics",
        "energy",
        "finance",
        "geodesics",
        "graph-metrics",
        "graph-topology",
        "group-theory",
        "hydrology",
        "information-theory",
        "parity",
        "set-theory",
        "similarity",
        "statistics",
        "trade",
    ];

    /// Run the fragment against an upstream checkout holding all fifteen and report what
    /// `.yidam/.vendor/domains/` holds afterwards.
    ///
    /// `proposals` is the decision record's content, or `None` for a repository that has
    /// none. `vendored` is what the task captured before the replacement. `legacy` lays the
    /// upstream out as a ref from before #934 did — inside the prelude, which the task has
    /// just copied — and asserts that nothing is left there.
    fn vendor(
        fragment: &str,
        proposals: Option<&str>,
        vendored: &str,
        legacy: bool,
    ) -> (String, Option<Vec<String>>) {
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("tmp");
        let repo = dir.path().join("repo");
        let upstream = if legacy {
            tmp.join("yidam/yidam/prelude/domains")
        } else {
            tmp.join("yidam/yidam/domains")
        };
        let copied = repo.join(".yidam/.vendor/prelude/domains");
        for root in std::iter::once(&upstream).chain(legacy.then_some(&copied)) {
            std::fs::create_dir_all(root).unwrap();
            for lib in LIBRARIES {
                std::fs::create_dir(root.join(lib)).unwrap();
                std::fs::write(root.join(lib).join("README.md"), lib).unwrap();
            }
            std::fs::write(root.join("README.md"), "the index").unwrap();
        }
        std::fs::create_dir_all(&repo).unwrap();
        if let Some(body) = proposals {
            let decisions = repo.join(".yidam/decisions");
            std::fs::create_dir_all(&decisions).unwrap();
            std::fs::write(decisions.join("proposals.yml"), body).unwrap();
        }

        let script = format!(
            "set -eu\ntmp='{}'\nvendored='{vendored}'\n{fragment}",
            tmp.display()
        );
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&script)
            .current_dir(&repo)
            .output()
            .expect("sh");
        assert!(
            out.status.success(),
            "the domain copy failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !copied.exists(),
            "the libraries were left inside the vendored prelude"
        );

        let domains = repo.join(".yidam/.vendor/domains");
        let kept = domains.is_dir().then(|| {
            let mut names: Vec<String> = std::fs::read_dir(&domains)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                .collect();
            names.sort();
            // A library is copied whole, and not nested inside itself.
            for name in names.iter().filter(|n| *n != "README.md") {
                assert_eq!(
                    std::fs::read_to_string(domains.join(name).join("README.md")).unwrap(),
                    *name
                );
            }
            names
        });
        (
            String::from_utf8_lossy(&out.stdout).trim().to_string(),
            kept,
        )
    }

    // The common case, and the form the bootstrap skill writes — trailing comment included.
    let (say, kept) = vendor(
        fragment,
        Some("id: proposals\nprelude_domains: []          # domains selected in step 8; [] is the common case\n"),
        "",
        false,
    );
    assert_eq!(
        kept, None,
        "an empty declaration must vendor no directory, not fifteen libraries: {say}"
    );

    // A flow list, which is what the skill's template becomes when a domain is added to it.
    let (_, kept) = vendor(
        fragment,
        Some("prelude_domains: [causal, finance]\n"),
        "",
        false,
    );
    assert_eq!(
        kept.as_deref(),
        Some(
            &[
                "README.md".into(),
                "causal".into(),
                "finance".into(),
                "parity".into()
            ][..]
        ),
        "a flow list must vendor exactly what it names, plus the index and the parity harness"
    );

    // A block list, because YAML has two spellings and a reader will use either.
    let (_, kept) = vendor(
        fragment,
        Some("prelude_domains:\n  - causal\n  - trade  # the one the calculator calls\nrationale: |\n  prose\n"),
        "",
        false,
    );
    assert_eq!(
        kept.as_deref(),
        Some(
            &[
                "README.md".into(),
                "causal".into(),
                "parity".into(),
                "trade".into()
            ][..]
        ),
        "a block list must be read the same as a flow list"
    );

    // No declaration to read — a repository bootstrapped before the record existed, or one
    // whose proposals.yml never got the key. The re-vendor may not decide it: what was
    // here stays here, and what was not does not arrive.
    let (say, kept) = vendor(fragment, None, "", false);
    assert_eq!(
        kept, None,
        "with nothing vendored and nothing declared, the re-vendor vendored libraries \
         this repository never had: {say}"
    );

    let (_, kept) = vendor(fragment, None, " causal", false);
    assert_eq!(
        kept.as_deref(),
        Some(&["README.md".into(), "causal".into(), "parity".into()][..]),
        "a repository that vendors one domain and declares nothing must keep that one — \
         and only that one"
    );

    // A ref from before the move carries the libraries inside its prelude. Pinning one
    // must still honour the declaration, and must not leave fifteen behind in the copy.
    let (_, kept) = vendor(fragment, Some("prelude_domains: [trade]\n"), "", true);
    assert_eq!(
        kept.as_deref(),
        Some(&["README.md".into(), "parity".into(), "trade".into()][..]),
        "an older ref's domains must be taken from its prelude"
    );
    let (_, kept) = vendor(fragment, Some("prelude_domains: []\n"), "", true);
    assert_eq!(kept, None, "an older ref must not reinstate any domain");
}

/// A re-vendor never leaves the SDKs in the prelude, whichever side of the move the ref is on.
///
/// `yidam/sdks/` sat inside the prelude until #1311, so every derived repository carried
/// 66–377 of its files and built none of them. It now sits beside the prelude, and the copy
/// never brings it — except from a ref older than the move, whose prelude still holds it.
/// Pinning one of those is legitimate, so the fragment has to take it out again.
///
/// Run from the shipped task for the reason the domain test gives: nothing here runs it.
#[test]
fn a_re_vendor_leaves_no_sdks_in_the_prelude() {
    let fragment = vendor_fragment("VENDOR-PRELUDE");

    for legacy in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("tmp");
        let repo = dir.path().join("repo");
        let upstream = tmp.join("yidam/yidam/prelude");
        std::fs::create_dir_all(upstream.join("guidelines")).unwrap();
        std::fs::write(upstream.join("GRAPH.md"), "graph").unwrap();
        std::fs::write(upstream.join("guidelines/agent-conduct.md"), "conduct").unwrap();
        if legacy {
            std::fs::create_dir_all(upstream.join("sdks/rust")).unwrap();
            std::fs::write(upstream.join("sdks/rust/Cargo.toml"), "[package]").unwrap();
        }
        // What the previous vendor left: a repository on a pre-move pin has the SDKs already.
        let stale = repo.join(".yidam/.vendor/prelude/sdks/parity");
        std::fs::create_dir_all(&stale).unwrap();
        std::fs::write(stale.join("VERSION"), "0.1.0").unwrap();

        run_fragment(&fragment, &repo, &tmp);

        let prelude = repo.join(".yidam/.vendor/prelude");
        assert!(
            !prelude.join("sdks").exists(),
            "the SDKs survived a re-vendor (ref from {} the move)",
            if legacy { "before" } else { "after" }
        );
        // A fragment that deleted the prelude would pass the line above.
        assert_eq!(
            std::fs::read_to_string(prelude.join("guidelines/agent-conduct.md")).unwrap(),
            "conduct",
            "the rest of the prelude must still be copied"
        );
    }
}

/// A re-vendor drops the bootstrap skill, and only it, from the prelude.
///
/// The skill made the repository and is never run in it again, so genesis leaves it out; a
/// re-vendor copies the prelude whole and has to leave it out too. Nothing else under
/// `skills/` may go with it: a prelude skill written for derived repositories would sit there.
#[test]
fn a_re_vendor_drops_the_bootstrap_skill_and_nothing_else() {
    let fragment = vendor_fragment("VENDOR-PRELUDE");

    for other_skill in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let tmp = dir.path().join("tmp");
        let repo = dir.path().join("repo");
        let upstream = tmp.join("yidam/yidam/prelude");
        std::fs::create_dir_all(upstream.join("skills")).unwrap();
        std::fs::write(upstream.join("GRAPH.md"), "graph").unwrap();
        std::fs::write(upstream.join("skills/bootstrap.md"), "bootstrap").unwrap();
        std::fs::write(upstream.join("skills/bootstrap.evidence.md"), "evidence").unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        if other_skill {
            std::fs::write(upstream.join("skills/kept.md"), "kept").unwrap();
        }

        run_fragment(&fragment, &repo, &tmp);

        let prelude = repo.join(".yidam/.vendor/prelude");
        for gone in ["skills/bootstrap.md", "skills/bootstrap.evidence.md"] {
            assert!(!prelude.join(gone).exists(), "{gone} survived a re-vendor");
        }
        if other_skill {
            assert_eq!(
                std::fs::read_to_string(prelude.join("skills/kept.md")).unwrap(),
                "kept",
                "a skill other than bootstrap must survive"
            );
        } else {
            assert!(
                !prelude.join("skills").exists(),
                "an emptied skills/ must not be left behind"
            );
        }
        // A fragment that deleted the prelude would pass the lines above.
        assert_eq!(
            std::fs::read_to_string(prelude.join("GRAPH.md")).unwrap(),
            "graph",
            "the rest of the prelude must still be copied"
        );
    }
}

/// The `[tools]` entry is derived from the pin, and touches nothing else in the file.
///
/// `.yidam.toml` pins a **commit**; a mise `[tools]` entry names a **version**. VERSIONING.md
/// argues against carrying both as "a third thing to get out of step", and it is right — so
/// the version is not stored anywhere. `yidam-vendor-update` derives it from the commit it
/// already writes, and rewrites one marked region of the consumer's `mise.toml`.
///
/// That file is the one thing this task must not replace wholesale: everything outside the
/// markers is domain-owned. And the region has to live *inside* the existing `[tools]` table
/// rather than appending a second one, because TOML rejects a duplicate table outright —
/// verified against mise 2026.7.0, which reports `TOML parse error … [tools]` and loads no
/// settings at all.
///
/// The awk is read out of `mise.yidam.toml` rather than copied here, for the reason the tag
/// resolver above gives: a copy would pass while the file rotted.
#[test]
fn the_tools_block_is_written_from_the_pin_and_only_between_its_markers() {
    let run = parse("mise.yidam.toml")["yidam-vendor-update"]["run"]
        .as_str()
        .expect("yidam-vendor-update.run")
        .to_string();

    let marker = "tools_block='";
    let start = run
        .find(marker)
        .expect("yidam-vendor-update defines tools_block")
        + marker.len();
    let program = &run[start..start + run[start..].find('\'').expect("unterminated awk")];
    assert!(
        !program.contains('\\'),
        "the tools_block awk contains a backslash. It is embedded in a TOML multi-line \
         string, extracted by this test, and run through sh — three escaping layers, and \
         every one of them a different set of rules. Keep it backslash-free:\n{program}"
    );

    let dir = tempfile::tempdir().unwrap();
    let prog = dir.path().join("tools.awk");
    std::fs::write(&prog, program).unwrap();

    let rewrite = |input: &str, body: &str| -> String {
        let src = dir.path().join("in.toml");
        std::fs::write(&src, input).unwrap();
        let out = std::process::Command::new("awk")
            .arg("-v")
            .arg(format!("body={body}"))
            .arg("-f")
            .arg(&prog)
            .arg(&src)
            .output()
            .expect("awk");
        assert!(
            out.status.success(),
            "awk failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    // A derived repository's mise.toml: a `[tools]` table that already has domain content,
    // and tasks after it that must survive untouched.
    const DERIVED: &str = "[task_config]\nincludes = [\"mise.yidam.toml\"]\n\n\
                           [tools]\nrust = { version = \"1.88.0\" }\n\n\
                           [tasks.build]\nrun = \"echo domain\"\n";
    let released = "\"github:rigpai/yidam\" = { version = \"0.6.0\", version_prefix = \"cli/v\" }";
    let unreleased = "# no cli/v* release at this pin";

    let first = rewrite(DERIVED, released);
    assert!(
        first.contains(released),
        "a pin with a release must produce a [tools] entry:\n{first}"
    );
    // `version_prefix` is asserted against the SHIPPED entry, not against the fixture body
    // above — that would be this test grading its own input. The entry is built by a printf
    // in the task, and it is the task that has to carry the option.
    assert!(
        run.contains(r#"version_prefix = "cli/v""#),
        "yidam-vendor-update writes a [tools] entry without `version_prefix = \"cli/v\"`. \
         Without it mise resolves this repository's four-layer release list repository-wide: \
         `@latest` picks up `editor/v*`, whose release ships only a .vsix, and a pinned bare \
         version 404s on releases/tags/rigpai/yidam@<v>. It does not degrade — it fails."
    );
    assert!(
        run.contains("github:rigpai/yidam"),
        "yidam-vendor-update names no backend for the [tools] entry"
    );
    // The tag lookup must filter by the CLI layer's prefix. Four layers tag onto one
    // history and they land on the same commit: `cli/v0.6.0`, `editor/v0.2.0` and `v0.1.1`
    // all point at c29ba9f. An unfiltered `git tag --points-at` returns all three, and the
    // one it happens to return first would decide which version this entry names.
    assert!(
        run.contains("--points-at") && run.contains("'cli/v*'"),
        "yidam-vendor-update resolves the pin's tag without filtering to `cli/v*`. Three \
         layers tag the same commit in this repository, so an unfiltered lookup names \
         whichever ref sorts first — and `editor/v*` is not a version the CLI backend can \
         resolve to an asset."
    );
    // The entry belongs to the table that is already there. A second `[tools]` is not a
    // cosmetic problem: TOML refuses the file.
    assert_eq!(
        first.matches("[tools]").count(),
        1,
        "the rewrite produced a second [tools] table; TOML rejects a duplicate table and \
         mise loads none of the file:\n{first}"
    );
    assert!(
        first.contains("rust = { version = \"1.88.0\" }") && first.contains("echo domain"),
        "the rewrite dropped domain-owned content outside the markers:\n{first}"
    );

    // Running it again with the same pin must change nothing at all. A task that rewrites a
    // file on every invocation puts a diff in front of someone who changed nothing.
    assert_eq!(
        rewrite(&first, released),
        first,
        "the rewrite is not idempotent"
    );

    // A bump replaces the entry rather than stacking a second one.
    let bumped = rewrite(
        &first,
        "\"github:rigpai/yidam\" = { version = \"0.7.0\", version_prefix = \"cli/v\" }",
    );
    assert_eq!(
        bumped.matches("github:rigpai/yidam").count(),
        1,
        "re-pinning left two entries; mise would read whichever TOML resolves last:\n{bumped}"
    );
    assert!(bumped.contains("0.7.0") && !bumped.contains("0.6.0"));

    // Most commits carry no release. The block is emptied and KEPT: it is the anchor the
    // next re-vendor edits, and its absence is indistinguishable from a repository that
    // predates the mechanism.
    let none = rewrite(&bumped, unreleased);
    assert!(
        !none.contains("github:rigpai/yidam"),
        "an untagged pin must not leave a version entry behind — it would name a release \
         that is not the pin:\n{none}"
    );
    assert!(
        none.contains("# <!-- YIDAM:TOOLS -->") && none.contains("# <!-- /YIDAM:TOOLS -->"),
        "the markers must survive an untagged pin, or the next re-vendor has nothing to \
         edit:\n{none}"
    );
    // ...and it fills again when a release does exist at the new pin.
    assert!(rewrite(&none, released).contains(released));
}

/// The scaffolded `mise.toml` must ship the markers, and must not ship a Rust toolchain.
///
/// Two halves of one change. The markers are the anchor `yidam-vendor-update` edits, so a
/// repository born without them gets the entry only once someone re-vendors — and the whole
/// point is that a fresh clone runs `mise install` and has its binary.
///
/// The toolchain is #396's actual complaint: `[tools]` carried Rust unconditionally so that
/// `yidam-build` had a chance of compiling the CLI, on every machine, for a binary that in
/// the common case was released as a tarball. `sadhana/crates/` ships only a README, so a
/// freshly bootstrapped repository has no `crates/Cargo.toml` and every domain task below
/// no-ops. `yidam-build` declares Rust as a per-task tool instead, which mise provisions
/// when that task runs rather than on `mise install` — verified: with rust declared only
/// there, `mise install` answers "all tools are installed" and provisions nothing.
#[test]
fn the_scaffolded_config_anchors_the_block_and_carries_no_compiler() {
    let text = std::fs::read_to_string(repo_root().join("sadhana/root/mise.toml"))
        .expect("sadhana/root/mise.toml");

    for m in ["# <!-- YIDAM:TOOLS -->", "# <!-- /YIDAM:TOOLS -->"] {
        assert!(
            text.contains(m),
            "sadhana/root/mise.toml does not ship `{m}`, so yidam-vendor-update has no \
             region to write the [tools] entry into and a fresh repository never gets one"
        );
    }
    // Inside `[tools]`, not beside it. The rewrite edits in place precisely because a second
    // `[tools]` table would make the file unparseable.
    let tools_at = text
        .find("\n[tools]")
        .expect("sadhana/root/mise.toml has [tools]");
    let marker_at = text.find("# <!-- YIDAM:TOOLS -->").unwrap();
    let next_table = text[tools_at + 1..]
        .find("\n[")
        .map(|i| tools_at + 1 + i)
        .unwrap_or(text.len());
    assert!(
        marker_at > tools_at && marker_at < next_table,
        "the YIDAM:TOOLS markers are not inside the [tools] table; the entry written there \
         would land in whatever table encloses them"
    );

    let scaffolded = parse("sadhana/root/mise.toml");
    let tools = scaffolded["tools"].as_table().expect("[tools] is a table");
    assert!(
        !tools.contains_key("rust"),
        "sadhana/root/mise.toml declares rust in [tools], so every derived repository \
         provisions a Rust toolchain on every machine at `mise install` — including the \
         ones with no crates/ workspace, to give yidam-build a chance of compiling a binary \
         its pin was released as. yidam-build declares its own."
    );

    // The compiler is declared on the task that compiles, and on no other. `yidam-build`
    // downloads a built binary; a `tools` declaration there provisions a Rust toolchain on
    // the path that never uses one, which is what #408 was.
    let inherited = parse("mise.yidam.toml");
    let source = &inherited["yidam-build-source"];
    let per_task = source
        .get("tools")
        .and_then(|t| t.as_table())
        .unwrap_or_else(|| {
            panic!(
                "yidam-build-source declares no `tools`, and the template no longer provides \
                 one — so an untagged pin has nothing to compile with"
            )
        });
    assert!(
        per_task.contains_key("rust"),
        "yidam-build-source's per-task tools do not include rust, which its `cargo install` \
         needs: {per_task:?}"
    );
    assert!(
        inherited["yidam-build"].get("tools").is_none(),
        "yidam-build declares `tools`. It downloads an already-compiled binary and hands the \
         compiling to yidam-build-source, so a declaration here provisions a toolchain on \
         the path that never invokes a compiler — for most repositories, every time."
    );
}

/// The shell `<task>` runs.
pub(crate) fn task_run(task: &str) -> String {
    let tasks = parse("mise.yidam.toml");
    let run = tasks[task]["run"].as_str();
    run.unwrap_or_else(|| panic!("{task}.run")).to_string()
}

/// The fragment between `# <name> BEGIN` and `# <name> END` in the re-vendor task.
pub(crate) fn vendor_fragment(name: &str) -> String {
    let run = parse("mise.yidam.toml")["yidam-vendor-update"]["run"]
        .as_str()
        .expect("yidam-vendor-update.run")
        .to_string();
    let begin = format!("# {name} BEGIN\n");
    let start = run
        .find(&begin)
        .unwrap_or_else(|| panic!("the {name} fragment is marked"))
        + begin.len();
    let end = run[start..]
        .find(&format!("# {name} END"))
        .unwrap_or_else(|| panic!("unterminated {name} fragment"));
    run[start..start + end].to_string()
}

/// Run `fragment` under `sh` in `dir`, with `$tmp` pointing at `tmp`. Stdout, trimmed.
fn run_fragment(fragment: &str, dir: &std::path::Path, tmp: &std::path::Path) -> String {
    let script = format!("set -eu\ntmp='{}'\n{fragment}", tmp.display());
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(&script)
        .current_dir(dir)
        .output()
        .expect("sh");
    assert!(
        out.status.success(),
        "the fragment failed: {}\n{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A re-vendor rewrites the yidam region of `ci.yml` and `CLAUDE.md`, and nothing else (#1054).
///
/// Both files were installed once at genesis and never again, so a gate added upstream never
/// reached a derived repository's CI: nine workflows were 225 to 715 lines behind the
/// scaffold. The region is the part of each file that is the template's. Everything outside
/// it is the repository's, and a re-vendor that touched it would destroy the jobs and sections
/// a domain added.
///
/// Run from the shipped task, against the shipped scaffold, for the reason the prune test
/// gives: nothing in this repository runs this task.
#[test]
fn a_re_vendor_rewrites_the_scaffold_regions_and_nothing_outside_them() {
    let fragment = vendor_fragment("SPLICE-SCAFFOLD");
    assert!(
        !fragment.contains('\\'),
        "the splice contains a backslash; keep it backslash-free, for the reason the tools \
         block test gives:\n{fragment}"
    );

    let dir = tempfile::tempdir().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let scaffold_ci = tmp.path().join("yidam/sadhana/github/workflows/ci.yml");
    let scaffold_claude = tmp.path().join("yidam/sadhana/root/CLAUDE.md");
    std::fs::create_dir_all(scaffold_ci.parent().unwrap()).unwrap();
    std::fs::create_dir_all(scaffold_claude.parent().unwrap()).unwrap();
    std::fs::copy(
        repo_root().join("sadhana/github/workflows/ci.yml"),
        &scaffold_ci,
    )
    .unwrap();
    std::fs::copy(repo_root().join("sadhana/root/CLAUDE.md"), &scaffold_claude).unwrap();

    let ci = dir.path().join(".github/workflows/ci.yml");
    let claude = dir.path().join(".claude/CLAUDE.md");
    std::fs::create_dir_all(ci.parent().unwrap()).unwrap();
    std::fs::create_dir_all(claude.parent().unwrap()).unwrap();

    // A derivation from before a gate existed: its region holds an old corpus job, and it
    // has a job of its own on each side.
    let derived_ci = "\
name: ci
jobs:
  ours-first:
    runs-on: ubuntu-latest
  # <!-- YIDAM:CI --> an older scaffold's header
  corpus:
    steps:
      - run: yidam graph-check
  # <!-- /YIDAM:CI -->

  ours-last:
    runs-on: ubuntu-latest
";
    std::fs::write(&ci, derived_ci).unwrap();
    let derived_claude = "\
# Working in this repository

This repository studies rivers.

<!-- YIDAM:CLAUDE -->
## The short version

- stale advice
<!-- /YIDAM:CLAUDE -->

## Ours

Domain notes.
";
    std::fs::write(&claude, derived_claude).unwrap();

    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(say.contains("rewrote the YIDAM:CI region"), "{say}");
    assert!(say.contains("rewrote the YIDAM:CLAUDE region"), "{say}");

    let region = |text: &str, name: &str| -> String {
        let open = text
            .find(&format!("<!-- YIDAM:{name} -->"))
            .expect("open marker");
        let line = text[..open].rfind('\n').map_or(0, |i| i + 1);
        let shut = format!("<!-- /YIDAM:{name} -->");
        let close = text.find(&shut).expect("close marker") + shut.len();
        text[line..close].to_string()
    };
    let ci_after = std::fs::read_to_string(&ci).unwrap();
    let scaffold = std::fs::read_to_string(&scaffold_ci).unwrap();
    assert_eq!(
        region(&ci_after, "CI"),
        region(&scaffold, "CI"),
        "the region is not the scaffold's"
    );
    assert!(
        ci_after.starts_with("name: ci\njobs:\n  ours-first:\n"),
        "{ci_after}"
    );
    assert!(
        ci_after.ends_with("\n\n  ours-last:\n    runs-on: ubuntu-latest\n"),
        "{ci_after}"
    );
    assert!(
        ci_after.contains("yidam gates run regen"),
        "a gate the old region lacked did not arrive"
    );

    let claude_after = std::fs::read_to_string(&claude).unwrap();
    assert!(!claude_after.contains("stale advice"), "{claude_after}");
    assert!(claude_after.contains("This repository studies rivers."));
    assert!(claude_after.ends_with("<!-- /YIDAM:CLAUDE -->\n\n## Ours\n\nDomain notes.\n"));

    // Idempotent: a second pass writes nothing and says so.
    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(say.contains("the YIDAM:CI region is current"), "{say}");
    assert_eq!(std::fs::read_to_string(&ci).unwrap(), ci_after);

    // No markers: reported, and the file is left exactly as it was.
    std::fs::write(&ci, "name: ci\njobs:\n  corpus:\n    steps: []\n").unwrap();
    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(say.contains("no YIDAM:CI markers"), "{say}");
    assert!(say.contains("yidam doctor"), "{say}");
    assert_eq!(
        std::fs::read_to_string(&ci).unwrap(),
        "name: ci\njobs:\n  corpus:\n    steps: []\n"
    );

    // A CLAUDE.md with none of the template's sections is the owner's whole, which
    // `doctor` does not ask about: sending the owner there would be a loop.
    let owned = "# Working in rivers\n\n## Our constraints\n\n- one\n";
    std::fs::write(&claude, owned).unwrap();
    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(!say.contains("YIDAM:CLAUDE"), "{say}");
    assert_eq!(std::fs::read_to_string(&claude).unwrap(), owned);
    // One that carries a template section is reported.
    std::fs::write(&claude, "# W\n\n## Before committing\n\n- one\n").unwrap();
    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(say.contains("no YIDAM:CLAUDE markers"), "{say}");

    // An opening marker with no close: left alone rather than truncated to the end.
    let open_only = "jobs:\n  # <!-- YIDAM:CI -->\n  corpus: {}\n  ours: {}\n";
    std::fs::write(&ci, open_only).unwrap();
    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(say.contains("no closing marker"), "{say}");
    assert_eq!(std::fs::read_to_string(&ci).unwrap(), open_only);

    // A pin whose scaffold predates the regions: nothing to write, and nothing said.
    std::fs::write(&scaffold_ci, "jobs:\n  corpus: {}\n").unwrap();
    std::fs::write(&ci, derived_ci).unwrap();
    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(!say.contains("YIDAM:CI"), "{say}");
    assert_eq!(std::fs::read_to_string(&ci).unwrap(), derived_ci);
}

/// A re-vendor names each cited upstream issue that the new pin carries a fix for (#1054).
///
/// A derived repository still carried workarounds for two issues closed upstream, and
/// nothing told it. The citation `yidam#N` is the record; a commit at the pin naming the
/// issue the way this project does is the fix.
#[test]
fn a_re_vendor_names_the_cited_issues_its_pin_fixes() {
    let fragment = vendor_fragment("WORKAROUNDS");
    use common::git::git;
    let repo = |dir: &std::path::Path| {
        git(dir, &["init", "-q"]);
        git(dir, &["config", "user.name", "t"]);
        git(dir, &["config", "user.email", "t@yidam.test"]);
    };

    let tmp = tempfile::tempdir().unwrap();
    let upstream = tmp.path().join("yidam");
    std::fs::create_dir_all(&upstream).unwrap();
    repo(&upstream);
    for message in [
        "fix(cli): read the pin (#587)",
        "feat: a thing\n\nCloses #647",
        "docs: mention #5870 in passing",
        "fix: the vendored one (#44)",
    ] {
        git(&upstream, &["commit", "-q", "--allow-empty", "-m", message]);
    }

    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    std::fs::write(
        dir.path().join("mise.toml"),
        "# works around rigpai/yidam#587 until it ships\n\
         # and https://github.com/rigpai/yidam/issues/647\n\
         # and yidam#587 again, and yidam#999, which is open\n\
         # and yidam#587, whose number is a prefix of #5870\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join(".yidam/.vendor/prelude")).unwrap();
    std::fs::write(dir.path().join(".yidam/.vendor/prelude/x.md"), "yidam#44\n").unwrap();
    std::fs::create_dir_all(dir.path().join(".yidam/corpus/c")).unwrap();
    std::fs::write(dir.path().join(".yidam/corpus/c/n.yml"), "note: yidam#44\n").unwrap();
    // The task layer is upstream's text, copied in by the same re-vendor; its own comment
    // cites an issue as an example, and that is not this repository's workaround (#1605).
    std::fs::write(
        dir.path().join("mise.yidam.toml"),
        "# records it by citing the issue, `yidam#44`\n",
    )
    .unwrap();
    // An untracked file is not a record.
    git(
        dir.path(),
        &["add", "mise.toml", "mise.yidam.toml", ".yidam"],
    );
    std::fs::write(dir.path().join("scratch.md"), "yidam#44\n").unwrap();

    let say = run_fragment(&fragment, dir.path(), tmp.path());
    assert!(say.contains("yidam#587  fixed at this pin by"), "{say}");
    assert!(say.contains("(#587)"), "{say}");
    assert!(say.contains("yidam#647  fixed at this pin by"), "{say}");
    assert!(
        !say.contains("yidam#999"),
        "an open issue is reported as fixed: {say}"
    );
    assert!(
        !say.contains("yidam#44"),
        "a citation in the vendored tree, the task layer, the corpus or an untracked file is read: {say}"
    );
    assert_eq!(
        say.matches("yidam#587").count(),
        1,
        "one line per issue: {say}"
    );

    // Nothing cited, nothing said.
    std::fs::write(dir.path().join("mise.toml"), "# clean\n").unwrap();
    git(dir.path(), &["add", "mise.toml"]);
    assert_eq!(run_fragment(&fragment, dir.path(), tmp.path()), "");
}

/// Stdout of git in `dir`, through the one spawning helper tests may use (#929).
/// The two ways a vendoring task runs: over a `yidam` older than `vendor status`, and this one.
const BOTH: [Installed; 2] = [Installed::Older, Installed::Built];

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    common::git::out(dir, args)
}

/// A fresh repository whose own config pins identity and turns signing off, so a global
/// `tag.gpgSign` or `commit.gpgSign` cannot make `git tag -a` prompt for a key.
pub(crate) fn init_fixture_repo(dir: &std::path::Path) {
    git(dir, &["init", "--quiet", "--initial-branch=main"]);
    for (key, value) in [
        ("user.name", "t"),
        ("user.email", "t@example.com"),
        ("commit.gpgSign", "false"),
        ("tag.gpgSign", "false"),
    ] {
        git(dir, &["config", key, value]);
    }
}

/// An origin with three commits, tagged across layers the way yidam tags itself.
///
/// `cli/v0.9.0` is lightweight on the first commit; `cli/v0.10.0` is annotated on the
/// second, so its ref names a tag object and only the peeled line names the commit. The
/// third commit is untagged main. `v1.0.0`, `editor/v2.0.0` and `cli/v0.11.0-rc.1` are all
/// numerically "newer" and none of them is a cli release. Returns the three commit shas.
fn tagged_origin(dir: &std::path::Path) -> [String; 3] {
    init_fixture_repo(dir);
    let mut shas = Vec::new();
    for n in 1..=3 {
        git(
            dir,
            &["commit", "--quiet", "--allow-empty", "-m", &format!("c{n}")],
        );
        shas.push(git(dir, &["rev-parse", "HEAD"]));
    }
    git(dir, &["tag", "cli/v0.9.0", &shas[0]]);
    git(dir, &["tag", "-a", "-m", "r", "cli/v0.10.0", &shas[1]]);
    git(dir, &["tag", "v1.0.0", &shas[2]]);
    git(dir, &["tag", "editor/v2.0.0", &shas[2]]);
    git(dir, &["tag", "cli/v0.11.0-rc.1", &shas[2]]);
    shas.try_into().unwrap()
}

/// The `NEWEST-RELEASE` fragment as `<task>` ships it.
fn newest_release_fragment(task: &str) -> String {
    task_fragment(task, "NEWEST-RELEASE")
}

/// A re-vendor adopts the newest `cli/v*` release by default, not the origin's HEAD (#1308).
///
/// A pin is only downloadable when a `cli/v*` tag points at it, and main is rarely tagged —
/// so a HEAD default sent nearly every re-vendor down `yidam-build-source`: a clone and a
/// cold ~560-crate compile, per repository, queued on cargo's package-cache lock. "Newest"
/// is by version over this layer's tags only: the numerically larger template, editor and
/// pre-release tags must not answer, `0.10` must beat `0.9`, and an annotated tag must
/// resolve to its commit, never its tag object.
#[test]
fn a_re_vendor_defaults_to_the_newest_cli_release() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin");
    std::fs::create_dir(&origin).unwrap();
    let [_, released, head] = tagged_origin(&origin);

    let resolve = |yidam_ref: Option<&str>, origin: &std::path::Path| -> String {
        let script = format!(
            "{}{}\necho \"$ref\"",
            newest_release_fragment("yidam-vendor-update"),
            vendor_fragment("RESOLVE-REF")
        );
        let mut cmd = std::process::Command::new("sh");
        cmd.arg("-c")
            .arg(format!("set -eu\norigin='{}'\n{script}", origin.display()))
            .current_dir(dir.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env_remove("YIDAM_REF");
        if let Some(r) = yidam_ref {
            cmd.env("YIDAM_REF", r);
        }
        let out = cmd.output().expect("sh");
        assert!(
            out.status.success(),
            "the ref resolution failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    assert_eq!(
        resolve(None, &origin),
        "cli/v0.10.0",
        "with no YIDAM_REF the re-vendor must take the newest cli release by version"
    );
    assert_eq!(
        resolve(Some("HEAD"), &origin),
        "HEAD",
        "YIDAM_REF=HEAD must still pin unreleased main — a repository is entitled to it"
    );

    let release = format!(
        "set -eu\n{}newest_release '{}'",
        newest_release_fragment("yidam-vendor-update"),
        origin.display()
    );
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(&release)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("sh");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("cli/v0.10.0 {released}"),
        "an annotated release must resolve to its peeled commit, not its tag object"
    );
    assert_ne!(released, head);

    let bare = dir.path().join("unreleased");
    std::fs::create_dir(&bare).unwrap();
    init_fixture_repo(&bare);
    git(&bare, &["commit", "--quiet", "--allow-empty", "-m", "c"]);
    assert_eq!(
        resolve(None, &bare),
        "HEAD",
        "an origin with no cli release must fall back to HEAD rather than fail"
    );
}

/// The status task and the update task ask "which release?" with the same words.
///
/// Two resolvers would be two answers: status could call a repository current while the
/// update moved it, or the reverse. One fragment, carried byte-for-byte by both tasks
/// (a task file has no shared functions), is the only form that cannot disagree.
#[test]
fn status_and_update_resolve_the_release_identically() {
    assert_eq!(
        newest_release_fragment("yidam-vendor-status"),
        newest_release_fragment("yidam-vendor-update"),
        "yidam-vendor-status and yidam-vendor-update carry different NEWEST-RELEASE fragments"
    );
}

/// The release default never rolls a repository back without being asked (#1308).
///
/// A repository pinned with `YIDAM_REF=HEAD` sits ahead of the newest release, and taking the
/// default would quietly hand it an older prelude and binary. The guard refuses that, and
/// only that: moving forward, re-vendoring the same pin, naming a ref, and a previous pin the
/// clone cannot order all proceed.
#[test]
fn a_re_vendor_refuses_to_roll_back_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let tmp = dir.path().join("tmp");
    let clone = tmp.join("yidam");
    std::fs::create_dir_all(&clone).unwrap();
    let [first, released, head] = tagged_origin(&clone);
    let fragment = vendor_fragment("NO-ROLLBACK");

    let guard = |previous: &str, yidam_ref: Option<&str>| -> bool {
        let script = format!(
            "set -eu\ntmp='{}'\nprevious='{previous}'\ncommit='{released}'\nref='cli/v0.10.0'\n{fragment}",
            tmp.display()
        );
        let mut cmd = std::process::Command::new("sh");
        cmd.arg("-c")
            .arg(&script)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env_remove("YIDAM_REF");
        if let Some(r) = yidam_ref {
            cmd.env("YIDAM_REF", r);
        }
        cmd.output().expect("sh").status.success()
    };

    assert!(
        !guard(&head, None),
        "a pin ahead of the release must not be rolled back by default"
    );
    assert!(
        guard(&head, Some("cli/v0.10.0")),
        "a rollback named by YIDAM_REF must proceed"
    );
    assert!(
        guard(&first, None),
        "moving forward to the release must proceed"
    );
    assert!(
        guard(&released, None),
        "re-vendoring the same pin must proceed"
    );
    assert!(
        guard("unknown", None),
        "a previous pin the clone cannot order must not block"
    );
    assert!(
        guard("", None),
        "a repository with no previous pin must not block"
    );
}

/// A re-vendor that leaves the old pin behind says so, and still succeeds (#2791).
///
/// The whole task is run, not a fragment: it replaces `mise.yidam.toml` partway through, and the
/// line has to survive that. An older tag, a branch beside the pin, a pin with no `release` key
/// and a pin the clone does not hold each print one `note:` line. Moving forward prints none.
#[test]
fn a_re_vendor_says_when_the_new_pin_leaves_the_old_one_behind() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin");
    std::fs::create_dir_all(origin.join("yidam/prelude")).unwrap();
    init_fixture_repo(&origin);
    let commit = |text: &str| -> String {
        std::fs::write(origin.join("yidam/prelude/GRAPH.md"), text).unwrap();
        std::fs::write(origin.join("mise.yidam.toml"), format!("# {text}\n")).unwrap();
        git(&origin, &["add", "."]);
        git(&origin, &["commit", "--quiet", "-m", text]);
        git(&origin, &["rev-parse", "HEAD"])
    };
    let old = commit("one");
    git(&origin, &["tag", "cli/v0.9.0"]);
    let new = commit("two");
    git(&origin, &["tag", "-a", "-m", "r", "cli/v0.10.0"]);
    git(&origin, &["checkout", "--quiet", "-b", "side", &old]);
    let side = commit("side");
    git(&origin, &["checkout", "--quiet", "main"]);

    let run = parse("mise.yidam.toml")["yidam-vendor-update"]["run"]
        .as_str()
        .expect("yidam-vendor-update.run")
        .to_string();
    let origin_url = origin.display().to_string().replace('\\', "/");
    let vendor = |name: &str, pin: &str, release: Option<&str>, yidam_ref: &str| -> Vec<String> {
        let repo = dir.path().join(name);
        std::fs::create_dir(&repo).unwrap();
        let release = release.map_or(String::new(), |r| format!("release = \"{r}\"\n"));
        std::fs::write(
            repo.join(".yidam.toml"),
            format!("[yidam]\norigin = \"{origin_url}\"\ncommit = \"{pin}\"\n{release}"),
        )
        .unwrap();
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&run)
            .current_dir(&repo)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("YIDAM_REF", yidam_ref)
            .output()
            .expect("sh");
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            out.status.success(),
            "{name}: the re-vendor failed: {}\n{stdout}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            std::fs::read_to_string(repo.join("mise.yidam.toml")).is_ok(),
            "{name}: the task file was not replaced, so this proves nothing about replacing it"
        );
        stdout
            .lines()
            .filter(|l| l.starts_with("note: "))
            .map(str::to_string)
            .collect()
    };

    assert_eq!(
        vendor("back", &new, Some("cli/v0.10.0"), "cli/v0.9.0"),
        [format!(
            "note: this repository was on {new} (cli/v0.10.0) and is now on {old} (cli/v0.9.0), \
             which does not contain the old pin."
        )]
    );
    assert_eq!(
        vendor("unrecorded", &new, None, "cli/v0.9.0"),
        [format!(
            "note: this repository was on {new} (release unrecorded) and is now on {old} \
             (cli/v0.9.0), which does not contain the old pin."
        )]
    );
    assert_eq!(
        vendor("sideways", &new, Some("cli/v0.10.0"), "side"),
        [format!(
            "note: this repository was on {new} (cli/v0.10.0) and is now on {side} \
             (cli/v0.9.0+1), which does not contain the old pin."
        )]
    );
    let absent = "0123456789abcdef0123456789abcdef01234567";
    for (name, pin) in [("absent", absent), ("unknown", "unknown")] {
        assert_eq!(
            vendor(name, pin, None, "cli/v0.9.0"),
            [format!(
                "note: this repository was on {pin} (release unrecorded) and is now on {old} \
                 (cli/v0.9.0). Could not tell whether the new pin contains the old one: the clone \
                 of {origin_url} does not hold it."
            )]
        );
    }
    let none: [String; 0] = [];
    assert_eq!(
        vendor("forward", &old, Some("cli/v0.9.0"), "cli/v0.10.0"),
        none
    );
    assert_eq!(
        vendor("same", &new, Some("cli/v0.10.0"), "cli/v0.10.0"),
        none
    );
}

/// A `YIDAM_REF` that names no ref or commit fails before anything is vendored (#2856).
///
/// `git checkout yidam` in the clone reads a top-level directory as a path to restore, and
/// `git checkout -f` reads an option. Each succeeds and moves nothing, so the task vendored HEAD.
/// A branch that shares its name with a directory is still a branch.
#[test]
fn a_re_vendor_refuses_a_ref_that_names_a_path_or_an_option() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin");
    std::fs::create_dir_all(origin.join("yidam/prelude")).unwrap();
    std::fs::create_dir(origin.join("docs")).unwrap();
    init_fixture_repo(&origin);
    let commit = |text: &str| -> String {
        for file in ["yidam/prelude/GRAPH.md", "docs/index.md", "mise.yidam.toml"] {
            std::fs::write(origin.join(file), format!("# {text}\n")).unwrap();
        }
        git(&origin, &["add", "."]);
        git(&origin, &["commit", "--quiet", "-m", text]);
        git(&origin, &["rev-parse", "HEAD"])
    };
    let old = commit("one");
    git(&origin, &["tag", "cli/v0.9.0"]);
    git(&origin, &["branch", "docs"]);
    let head = commit("two");

    let run = parse("mise.yidam.toml")["yidam-vendor-update"]["run"]
        .as_str()
        .expect("yidam-vendor-update.run")
        .to_string();
    let repo = dir.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let pin = format!(
        "[yidam]\norigin = \"{}\"\ncommit = \"{old}\"\n",
        origin.display().to_string().replace('\\', "/")
    );
    let vendor = |yidam_ref: &str| -> (bool, String) {
        std::fs::write(repo.join(".yidam.toml"), &pin).unwrap();
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&run)
            .current_dir(&repo)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("YIDAM_REF", yidam_ref)
            .output()
            .expect("sh");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };
    let pinned = || std::fs::read_to_string(repo.join(".yidam.toml")).unwrap();

    for name in ["yidam", "mise.yidam.toml", ".", "nope", "-f", "--detach"] {
        let (ok, stderr) = vendor(name);
        assert!(!ok, "{name} names no commit and must fail");
        assert!(
            stderr.contains(&format!("ERROR: cannot check out '{name}' from ")),
            "{name}: {stderr}"
        );
        assert_eq!(pinned(), pin, "{name}: the pin must not move");
        let left: Vec<_> = std::fs::read_dir(&repo)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, [".yidam.toml"], "{name}: nothing may be vendored");
    }
    for (name, commit) in [("docs", &old), ("cli/v0.9.0", &old), ("main", &head)] {
        let (ok, stderr) = vendor(name);
        assert!(ok, "{name}: {stderr}");
        assert!(
            pinned().contains(&format!("\"{commit}\"")),
            "{name}: {}",
            pinned()
        );
    }
}

/// `yidam-vendor-update` takes a branch given in full, default or not (#2832).
///
/// A clone holds only the default branch under `refs/heads/`, so `git checkout refs/heads/work`
/// failed where `work` succeeded. Every other form a ref can take still means what it did.
#[test]
fn a_re_vendor_takes_a_branch_given_in_full() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin");
    std::fs::create_dir_all(origin.join("yidam/prelude")).unwrap();
    init_fixture_repo(&origin);
    let commit = |text: &str| -> String {
        std::fs::write(origin.join("yidam/prelude/GRAPH.md"), text).unwrap();
        std::fs::write(origin.join("mise.yidam.toml"), format!("# {text}\n")).unwrap();
        git(&origin, &["add", "."]);
        git(&origin, &["commit", "--quiet", "-m", text]);
        git(&origin, &["rev-parse", "HEAD"])
    };
    let one = commit("one");
    git(&origin, &["tag", "light"]);
    git(&origin, &["tag", "both"]);
    let two = commit("two");
    git(&origin, &["tag", "-a", "-m", "r", "cli/v0.10.0"]);
    for branch in ["work", "both", "team/work"] {
        git(&origin, &["branch", branch]);
    }
    let head = commit("three");

    let run = parse("mise.yidam.toml")["yidam-vendor-update"]["run"]
        .as_str()
        .expect("yidam-vendor-update.run")
        .to_string();
    let repo = dir.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let pin = format!(
        "[yidam]\norigin = \"{}\"\ncommit = \"{one}\"\n",
        origin.display().to_string().replace('\\', "/")
    );
    let vendor = |yidam_ref: &str| -> (bool, String, String) {
        std::fs::write(repo.join(".yidam.toml"), &pin).unwrap();
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&run)
            .current_dir(&repo)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("YIDAM_REF", yidam_ref)
            .output()
            .expect("sh");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).to_string(),
            std::fs::read_to_string(repo.join(".yidam.toml")).unwrap(),
        )
    };

    for name in [
        "refs/heads/nope",
        "heads/nope",
        "refs/heads/HEAD",
        "refs/heads/",
    ] {
        let (ok, stderr, pinned) = vendor(name);
        assert!(!ok, "{name} names no branch and must fail");
        assert!(
            stderr.contains(&format!("ERROR: cannot check out '{name}' from ")),
            "{name}: {stderr}"
        );
        assert_eq!(pinned, pin, "{name}: the pin must not move");
    }
    for (name, expected) in [
        ("refs/heads/work", &two),
        ("heads/work", &two),
        ("refs/heads/team/work", &two),
        ("refs/heads/main", &head),
        ("work", &two),
        ("main", &head),
        ("HEAD", &head),
        // A tag and a branch share this name: the bare form is the tag, the full one the branch.
        ("both", &one),
        ("refs/heads/both", &two),
        ("refs/tags/both", &one),
        ("light", &one),
        ("cli/v0.10.0", &two),
        ("refs/tags/cli/v0.10.0", &two),
        (two.as_str(), &two),
        (&two[..12], &two),
    ] {
        let (ok, stderr, pinned) = vendor(name);
        assert!(ok, "{name}: {stderr}");
        assert!(
            pinned.contains(&format!("commit = \"{expected}\"")),
            "{name}: {pinned}"
        );
    }
}

/// `yidam-vendor-status` compares the pin with the commit `yidam-vendor-update` would take (#2742).
///
/// `git ls-remote <origin> <name>` matches any path suffix, and an annotated tag's line names the
/// tag object. So a tag was answered by another layer's, and a current pin read as ahead. The
/// whole task runs; for each name the commit it prints is the one a clone checks out.
#[test]
fn vendor_status_resolves_a_named_ref_as_the_update_task_checks_it_out() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin");
    std::fs::create_dir(&origin).unwrap();
    init_fixture_repo(&origin);
    let commit = |m: &str| -> String {
        git(&origin, &["commit", "--quiet", "--allow-empty", "-m", m]);
        git(&origin, &["rev-parse", "HEAD"])
    };
    let [c1, c2, c3] = [commit("c1"), commit("c2"), commit("c3")];
    let tag = |name: &str, at: &str| git(&origin, &["tag", name, at]);
    let annotated = |name: &str, at: &str| git(&origin, &["tag", "-a", "-m", "r", name, at]);
    tag("light", &c1);
    annotated("cli/v0.9.0", &c2);
    // A suffix of another tag's name, in both directions; the longer one sorts first.
    tag("cli/v1.0.0", &c1);
    annotated("v1.0.0", &c2);
    tag("cli/only", &c1);
    git(&origin, &["branch", "work", &c2]);
    tag("both", &c1);
    git(&origin, &["branch", "both", &c2]);
    // The default branch's name, as a tag too.
    tag("main", &c1);

    let repo = dir.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    // The answer both ways: the task's own shell, and the command it calls (#2711).
    let status = |from: &std::path::Path, pin: &str, yidam_ref: &str| -> [Run; 2] {
        let url = from.display().to_string().replace('\\', "/");
        std::fs::write(
            repo.join(".yidam.toml"),
            format!("[yidam]\norigin = \"{url}\"\ncommit = \"{pin}\"\n"),
        )
        .unwrap();
        BOTH.map(|yidam| run_task("yidam-vendor-status", &repo, yidam, Some(yidam_ref)))
    };

    let checked_out = |name: &str| -> String {
        let clone = dir.path().join("clone");
        let _ = std::fs::remove_dir_all(&clone);
        git(
            dir.path(),
            &["clone", "--quiet", "origin", &clone.display().to_string()],
        );
        if name != "HEAD" {
            git(&clone, &["checkout", "--quiet", name, "--"]);
        }
        git(&clone, &["rev-parse", "HEAD"])
    };

    let short = &c2[..12];
    for (name, expected) in [
        ("light", &c1),
        ("cli/v0.9.0", &c2),
        ("cli/v1.0.0", &c1),
        ("v1.0.0", &c2),
        ("work", &c2),
        ("HEAD", &c3),
        ("both", &c1),
        ("main", &c3),
        ("refs/tags/cli/v0.9.0", &c2),
        ("refs/tags/both", &c1),
        ("v1.0.0~1", &c1),
        (c2.as_str(), &c2),
        (short, &c2),
    ] {
        assert_eq!(&checked_out(name), expected, "{name}: git checkout");
        for run in status(&origin, expected, name) {
            let stdout = &run.ok().stdout;
            assert!(
                stdout.contains(&format!("\n{name}  {expected}\n"))
                    && stdout.ends_with("up to date\n"),
                "{name} at its own commit must read up to date:\n{stdout}"
            );
        }
    }
    // A branch given in full is not local to a fresh clone, so the update task maps it (#2832).
    for name in ["refs/heads/work", "heads/work", "refs/heads/both"] {
        for Run { stdout, .. } in status(&origin, &c2, name) {
            assert!(stdout.ends_with("up to date\n"), "{name}: {stdout}");
        }
    }

    for Run { stdout, .. } in status(&origin, &c1, "cli/v0.9.0") {
        assert!(
            stdout.contains("cli/v0.9.0 is newer than the pin"),
            "{stdout}"
        );
    }

    let absent = "0123456789abcdef0123456789abcdef01234567";
    for name in ["nope", "only", "v0.9.0", "refs/tags/nope", absent] {
        for run in status(&origin, &c3, name) {
            let Run { stdout, stderr, .. } = run.failed();
            assert!(
                stderr.contains(&format!("has no branch, tag or commit named {name}.")),
                "{name}: {stderr}"
            );
            assert!(!stdout.contains("than the pin"), "{name}:\n{stdout}");
        }
    }

    for run in status(&dir.path().join("gone"), &c3, "light") {
        let stdout = &run.ok().stdout;
        assert!(
            stdout.ends_with("unreachable — cannot compare\n"),
            "{stdout}"
        );
    }
}

/// `yidam-vendor-status` says a ref is newer only when it contains the pin (#2857).
///
/// A ref on another line of history, and a pin the origin does not hold, both read as newer, and
/// the update task then contradicted the advice. So each case runs the command that status
/// printed, against the same pin, and compares what the update task says of the move.
#[test]
fn vendor_status_tells_newer_from_diverged_from_a_pin_the_origin_lacks() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin");
    std::fs::create_dir_all(origin.join("yidam/prelude")).unwrap();
    init_fixture_repo(&origin);
    let commit = |text: &str| -> String {
        std::fs::write(origin.join("yidam/prelude/GRAPH.md"), text).unwrap();
        std::fs::write(origin.join("mise.yidam.toml"), format!("# {text}\n")).unwrap();
        git(&origin, &["add", "."]);
        git(&origin, &["commit", "--quiet", "-m", text]);
        git(&origin, &["rev-parse", "HEAD"])
    };
    let base = commit("base");
    let released = commit("released");
    git(&origin, &["tag", "-a", "-m", "r", "cli/v0.10.0"]);
    git(&origin, &["checkout", "--quiet", "-b", "side", &base]);
    let side = commit("side");
    git(&origin, &["checkout", "--quiet", "main"]);

    let origin_url = origin.display().to_string().replace('\\', "/");
    let repo = dir.path().join("repo");
    // Stdout and stderr of `<task>` with the pin at `pin`, and whether it exited 0.
    let run = |task: &str, pin: &str, yidam_ref: Option<&str>| -> (bool, String) {
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir(&repo).unwrap();
        std::fs::write(
            repo.join(".yidam.toml"),
            format!("[yidam]\norigin = \"{origin_url}\"\ncommit = \"{pin}\"\n"),
        )
        .unwrap();
        let shell = run_task(task, &repo, Installed::Older, yidam_ref);
        // The report writes nothing, so the command can be asked over the same repository (#2711).
        if task == "yidam-vendor-status" {
            let command = run_task(task, &repo, Installed::Built, yidam_ref);
            assert_eq!(shell.said(), command.said(), "{pin} against {yidam_ref:?}");
        }
        (shell.success(), shell.said())
    };
    // What status says, then what the update task says when its advice is followed.
    let follow = |pin: &str, yidam_ref: Option<&str>| -> (String, String) {
        let (ok, status) = run("yidam-vendor-status", pin, yidam_ref);
        assert!(ok, "{status}");
        let advice = status
            .split('\'')
            .find(|s| s.ends_with("mise run yidam-vendor-update"))
            .unwrap_or_else(|| panic!("status names no command:\n{status}"));
        let named = advice
            .strip_suffix("mise run yidam-vendor-update")
            .unwrap()
            .trim();
        let named = named.strip_prefix("YIDAM_REF=");
        let (ok, update) = run("yidam-vendor-update", pin, named);
        assert!(ok, "'{advice}' failed:\n{update}");
        let expected = if yidam_ref == Some("side") {
            &side
        } else {
            &released
        };
        let pinned = std::fs::read_to_string(repo.join(".yidam.toml")).unwrap();
        assert!(
            pinned.contains(&format!("\"{expected}\"")),
            "'{advice}' did not adopt the ref status reported:\n{pinned}"
        );
        (status, update)
    };

    for (pin, yidam_ref, name) in [
        (&base, None, "cli/v0.10.0"),
        (&base, Some("side"), "side"),
        (&base, Some("cli/v0.10.0"), "cli/v0.10.0"),
    ] {
        let (status, update) = follow(pin, yidam_ref);
        assert!(
            status.contains(&format!("{name} is newer than the pin")),
            "{status}"
        );
        assert!(
            status.contains("prelude   1 file(s) changed since the pin"),
            "{status}"
        );
        assert!(!update.contains("note: "), "{update}");
    }

    for (pin, yidam_ref, name) in [
        (&released, Some("side"), "side"),
        (&side, Some("cli/v0.10.0"), "cli/v0.10.0"),
        (&side, None, "cli/v0.10.0"),
    ] {
        let (status, update) = follow(pin, yidam_ref);
        assert!(
            status.contains(&format!(
                "{name} has diverged from the pin — the pin has 1 commit(s) that {name} does not \
                 contain"
            )),
            "{status}"
        );
        assert!(!status.contains("newer than the pin"), "{status}");
        assert!(
            status.contains("prelude   1 file(s) differ from the pin"),
            "{status}"
        );
        assert!(update.contains("does not contain the old pin."), "{update}");
        assert_eq!(
            status.contains("(without YIDAM_REF the update task refuses this move)"),
            yidam_ref.is_none(),
            "{status}"
        );
    }
    let (ok, refusal) = run("yidam-vendor-update", &side, None);
    assert!(
        !ok && refusal.contains("ERROR: this repository is pinned at"),
        "status says a bare update refuses a diverged release:\n{refusal}"
    );

    let zeros = "0".repeat(40);
    for (pin, yidam_ref) in [
        (zeros.as_str(), Some("side")),
        (zeros.as_str(), None),
        ("unknown", None),
    ] {
        let (status, update) = follow(pin, yidam_ref);
        let name = yidam_ref.unwrap_or("cli/v0.10.0");
        assert!(
            status.contains(&format!(
                "cannot compare {name} with the pin — {origin_url} does not hold the pinned commit"
            )),
            "{status}"
        );
        for absent in ["newer than the pin", "diverged", "file(s)"] {
            assert!(!status.contains(absent), "{absent}: {status}");
        }
        assert!(
            update.contains("Could not tell whether the new pin contains the old one"),
            "{update}"
        );
    }
}

/// The scaffolded CI staleness report measures against the same release the re-vendor adopts.
///
/// It measured against origin/HEAD, so once the re-vendor defaulted to the newest release
/// (#1308) every repository at that release would have been reported behind and told to run
/// an update that changes nothing. The resolver is carried in the workflow verbatim.
#[test]
fn the_ci_staleness_report_resolves_the_release_as_the_task_does() {
    let ci = std::fs::read_to_string(repo_root().join("sadhana/github/workflows/ci.yml"))
        .expect("read the scaffold ci.yml");
    let begin = ci
        .find("# NEWEST-RELEASE BEGIN\n")
        .expect("ci.yml carries no NEWEST-RELEASE fragment");
    let line_start = ci[..begin].rfind('\n').map_or(0, |i| i + 1);
    let indent = &ci[line_start..begin];
    let end = ci[begin..]
        .find("# NEWEST-RELEASE END")
        .expect("unterminated NEWEST-RELEASE fragment in ci.yml")
        + begin;
    // Back to the start of the END marker's line, so its indent is not read as a line.
    let end = ci[..end].rfind('\n').map_or(end, |i| i + 1);
    let carried: String = ci[line_start..end]
        .lines()
        .map(|l| l.strip_prefix(indent).unwrap_or(l.trim_start()))
        .map(|l| format!("{l}\n"))
        .collect();
    let carried = carried
        .strip_prefix("# NEWEST-RELEASE BEGIN\n")
        .expect("fragment opens with its marker")
        .to_string();
    assert_eq!(
        carried,
        newest_release_fragment("yidam-vendor-update"),
        "the ci.yml staleness report and yidam-vendor-update resolve the release differently"
    );
    assert!(
        !ci.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .any(|l| l.contains("origin/HEAD")),
        "ci.yml still measures something against origin/HEAD"
    );
}

/// The shell's `satisfies` admits exactly what `yidam source check` admits (RFC-0048 §3).
///
/// The vendor step checks a pin before it copies a pack, and `source check` checks it again
/// against the copy. If the two read `^0.1` differently, one refuses what the other took.
#[test]
fn the_vendor_step_reads_a_range_as_source_check_does() {
    let satisfies = vendor_fragment("SATISFIES");
    let dir = tempfile::tempdir().unwrap();
    // What neither grammar reads, after the shared table: each must be refused.
    let refused = [
        ("0.1", "^0.1"),
        ("0.1.0-pre", "^0.1"),
        ("0.1.0", ">=0.1"),
        ("0.1.0", "^0.x"),
        ("", "^0.1"),
    ];
    let script: String = yidam::sources::version::CASES
        .iter()
        .map(|(v, r, _)| (*v, *r))
        .chain(refused)
        .map(|(v, r)| format!("if satisfies '{v}' '{r}'; then echo y; else echo n; fi\n"))
        .collect();
    let out = run_fragment(&format!("{satisfies}{script}"), dir.path(), dir.path());
    let got: Vec<&str> = out.lines().collect();
    let cases = yidam::sources::version::CASES;
    for (i, (v, r, want)) in cases.iter().enumerate() {
        assert_eq!(
            got[i] == "y",
            *want,
            "the shell reads {v} against {r} differently"
        );
    }
    assert!(
        got[cases.len()..].iter().all(|l| *l == "n"),
        "the shell admitted what the grammar refuses: {got:?}"
    );
}

/// Write a minimal pack named `name` at `version` into `dir`.
pub(crate) fn write_pack(dir: &std::path::Path, name: &str, version: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("pack.toml"),
        format!(
            "[pack]\nname = \"{name}\"\nversion = \"{version}\" # the pack's own\n\n\
             [scheme.{name}]\npattern = '^[0-9]+$'\ntype = \"paper\"\n\
             resolve = {{ template = \"https://example.org/{{id}}\" }}\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("entry.md"), "# entry\n").unwrap();
}

/// Run the source vendoring against `repo`, with the template checkout under `tmp/yidam`.
/// Returns whether it succeeded, and stdout plus stderr.
fn vendor_sources(repo: &std::path::Path, tmp: &std::path::Path) -> (bool, String) {
    let script = format!(
        "set -eu\ntmp='{}'\norigin=https://github.com/rigpai/yidam\n\
         commit=1111111111111111111111111111111111111111\n{}{}",
        tmp.display(),
        vendor_fragment("VENDOR-LISTS"),
        vendor_fragment("VENDOR-SOURCES")
    );
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(&script)
        .current_dir(repo)
        .output()
        .expect("sh");
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn set_pins(repo: &std::path::Path, body: &str) {
    let decisions = repo.join(".yidam/decisions");
    std::fs::create_dir_all(&decisions).unwrap();
    std::fs::write(decisions.join("proposals.yml"), body).unwrap();
}

/// A template pin copies the pack wholesale and records what it satisfied; a pin the pack's
/// version does not meet refuses the update and changes nothing.
#[test]
fn a_re_vendor_copies_the_pinned_packs_and_refuses_an_unsatisfied_pin() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, tmp) = (dir.path().join("repo"), dir.path().join("tmp"));
    std::fs::create_dir_all(&repo).unwrap();
    write_pack(
        &tmp.join("yidam/yidam/sources/scholarly"),
        "scholarly",
        "0.1.4",
    );
    write_pack(&tmp.join("yidam/yidam/sources/archive"), "archive", "0.2.0");
    std::fs::create_dir_all(tmp.join("yidam/yidam/sources/scholarly/fixtures")).unwrap();
    std::fs::write(
        tmp.join("yidam/yidam/sources/scholarly/fixtures/a.json"),
        "{}",
    )
    .unwrap();

    // Block list, with a comment, and a pack upstream ships but nothing pins.
    set_pins(
        &repo,
        "id: proposals\nprelude_sources:\n  - scholarly@^0.1  # the papers\nrationale: x\n",
    );
    let (ok, out) = vendor_sources(&repo, &tmp);
    assert!(ok, "{out}");
    let vendored = repo.join(".yidam/.vendor/sources");
    let manifest = std::fs::read_to_string(vendored.join("scholarly/pack.toml")).unwrap();
    assert!(
        manifest.contains("[vendored]\npin = \"scholarly@^0.1\"\n"),
        "{manifest}"
    );
    assert!(
        manifest.contains("from = \"https://github.com/rigpai/yidam\""),
        "{manifest}"
    );
    assert!(
        vendored.join("scholarly/fixtures/a.json").is_file(),
        "copied wholesale"
    );
    assert!(
        !vendored.join("archive").exists(),
        "an unpinned pack was copied"
    );
    let toml: toml::Table = toml::from_str(&manifest).expect("the stamped manifest parses");
    assert_eq!(
        toml["vendored"]["commit"].as_str(),
        Some("1111111111111111111111111111111111111111")
    );

    // Flow list; one pin unsatisfied. The earlier copy survives untouched.
    set_pins(&repo, "prelude_sources: [scholarly@^0.1, archive@^0.1]\n");
    let (ok, out) = vendor_sources(&repo, &tmp);
    assert!(!ok, "an unsatisfied pin was taken: {out}");
    assert!(out.contains("0.2.0") && out.contains("^0.1"), "{out}");
    assert!(!vendored.join("archive").exists());
    assert_eq!(
        std::fs::read_to_string(vendored.join("scholarly/pack.toml")).unwrap(),
        manifest
    );

    // A pack upstream does not ship is refused as well.
    set_pins(&repo, "prelude_sources: [nope@^0.1]\n");
    let (ok, out) = vendor_sources(&repo, &tmp);
    assert!(!ok && out.contains("no nope pack"), "{out}");

    // An empty list vendors none, and takes the earlier copy away.
    set_pins(&repo, "prelude_sources: []\n");
    let (ok, out) = vendor_sources(&repo, &tmp);
    assert!(ok, "{out}");
    assert!(!vendored.exists(), "an empty list left packs behind");

    // So does a record with no key at all.
    set_pins(&repo, "prelude_domains: []\n");
    assert!(vendor_sources(&repo, &tmp).0);
    std::fs::remove_dir_all(repo.join(".yidam/decisions")).unwrap();
    assert!(vendor_sources(&repo, &tmp).0);
}

/// The vendor step refuses a pin whose pack name `yidam source check` would refuse, before
/// the name reaches a path (#1333).
///
/// Each name runs through the whole step, so a name the shell lets past is caught by what it
/// does next: `a/b` dies on a raw `cp` error, and `../x` writes outside the staging directory.
#[test]
fn the_vendor_step_reads_a_pack_name_as_source_check_does() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, tmp) = (dir.path().join("repo"), dir.path().join("tmp"));
    std::fs::create_dir_all(&repo).unwrap();
    // Both would resolve to a pack upstream, so an unchecked name gets as far as `cp`.
    let sources = tmp.join("yidam/yidam/sources");
    write_pack(&sources.join("a/b"), "b", "0.1.0");
    write_pack(&sources.join("../x"), "x", "0.1.0");
    for name in [
        "a/b", "../x", "..", ".", "Upper", "9lives", "-x", "_x", "a_b", "a.b", "é", "x", "a-1",
    ] {
        set_pins(&repo, &format!("prelude_sources: [{name}@^0.1]\n"));
        let (ok, out) = vendor_sources(&repo, &tmp);
        assert!(!ok, "{name}: {out}");
        assert!(
            !tmp.join("x").exists(),
            "{name} escaped the staging directory"
        );
        assert!(
            out.contains("a prelude_sources pin was refused"),
            "{name} did not reach the refusal: {out}"
        );
        assert!(!repo.join(".yidam/.vendor").exists(), "{name}: {out}");
        let refused = out.contains(&format!(
            "ERROR: prelude_sources: '{name}@^0.1': '{name}' is not a pack name"
        ));
        assert_eq!(
            refused,
            !yidam::sources::pin::is_pack_name(name),
            "the shell reads `{name}` differently: {out}"
        );
    }
}

/// A `from` pin copies a pack another corpus wrote, at the commit it names, and checks the
/// range against that one commit rather than looking for another.
#[test]
fn a_re_vendor_copies_a_peer_pack_at_its_commit() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, tmp, peer) = (
        dir.path().join("repo"),
        dir.path().join("tmp"),
        dir.path().join("peer"),
    );
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::create_dir_all(&peer).unwrap();
    init_fixture_repo(&peer);
    write_pack(&peer.join(".yidam/sources/oh-leg"), "oh-leg", "0.3.1");
    git(&peer, &["add", "."]);
    git(&peer, &["commit", "--quiet", "-m", "0.3.1"]);
    let old = git(&peer, &["rev-parse", "HEAD"]);
    write_pack(&peer.join(".yidam/sources/oh-leg"), "oh-leg", "0.4.0");
    git(&peer, &["commit", "--quiet", "-am", "0.4.0"]);
    let new = git(&peer, &["rev-parse", "HEAD"]);
    let from = peer.display().to_string();

    set_pins(
        &repo,
        &format!("prelude_sources:\n  - oh-leg@^0.3 from {from}@{old}\n"),
    );
    let (ok, out) = vendor_sources(&repo, &tmp);
    assert!(ok, "{out}");
    let manifest =
        std::fs::read_to_string(repo.join(".yidam/.vendor/sources/oh-leg/pack.toml")).unwrap();
    assert!(manifest.contains("version = \"0.3.1\""), "{manifest}");
    assert!(
        manifest.contains(&format!("commit = \"{old}\"")),
        "{manifest}"
    );
    assert!(
        manifest.contains(&format!("from = \"{from}\"")),
        "{manifest}"
    );

    // The newer commit holds 0.4.0, which ^0.3 does not admit, though the older one would.
    set_pins(
        &repo,
        &format!("prelude_sources:\n  - oh-leg@^0.3 from {from}@{new}\n"),
    );
    let (ok, out) = vendor_sources(&repo, &tmp);
    assert!(!ok && out.contains("0.4.0"), "{out}");
    assert!(
        std::fs::read_to_string(repo.join(".yidam/.vendor/sources/oh-leg/pack.toml"))
            .unwrap()
            .contains("0.3.1"),
        "a refusal replaced the copy"
    );

    // A short sha is refused before anything is cloned.
    set_pins(
        &repo,
        &format!(
            "prelude_sources:\n  - oh-leg@^0.3 from {from}@{}\n",
            &old[..7]
        ),
    );
    let (ok, out) = vendor_sources(&repo, &tmp);
    assert!(!ok && out.contains("40-hex"), "{out}");
}

/// The fragment between `# <name> BEGIN` and `# <name> END` in `<task>`'s `run`.
fn task_fragment(task: &str, name: &str) -> String {
    let run = parse("mise.yidam.toml")[task]["run"]
        .as_str()
        .unwrap_or_else(|| panic!("{task}.run"))
        .to_string();
    let begin = format!("# {name} BEGIN\n");
    let start = run
        .find(&begin)
        .unwrap_or_else(|| panic!("{task} carries no {name} fragment"))
        + begin.len();
    let end = run[start..]
        .find(&format!("# {name} END"))
        .unwrap_or_else(|| panic!("unterminated {name} fragment in {task}"));
    run[start..start + end].to_string()
}

/// Every task that reads `[build] features` reads it with one program, and none with a `sed`.
///
/// A task cannot source another, so each carries a copy. Four that differed would be four answers
/// to what a repository declared, and the build tasks' own was wrong until #3132.
#[test]
fn every_task_reads_the_pin_file_with_one_program() {
    let first = vendor_fragment("PIN-FILE");
    for (task, body) in parse("mise.yidam.toml") {
        let Some(run) = body.get("run").and_then(|r| r.as_str()) else {
            continue;
        };
        assert!(
            !run.contains("s/^ *features"),
            "{task} reads `[build] features` with a `sed`, one line at a time"
        );
        if run.contains("pin_value ") {
            assert_eq!(
                task_fragment(&task, "PIN-FILE"),
                first,
                "{task} and yidam-vendor-update carry different PIN-FILE fragments"
            );
        }
    }
    for task in ["yidam-build", "yidam-build-source", "worktree-setup"] {
        assert!(
            task_run(task).contains("$(pin_value features)"),
            "{task} no longer asks for the declared features"
        );
    }
}

/// The tasks that clone with `--filter=blob:none`, each carrying its own copy of the guard.
const CLONING_TASKS: [&str; 3] = [
    "yidam-build-source",
    "yidam-vendor-status",
    "yidam-vendor-update",
];

/// Every filtered clone asks `shallow_local` about its source first, with one guard (#2175).
///
/// `git clone --filter=blob:none` against a shallow local repository never finishes: each
/// promisor fetch starts another, until the machine runs out of processes. A clone site
/// without the guard is a hang for anyone whose origin is a `--depth` checkout, so the scan is
/// over every line of the task file, and a fifth site added later fails here.
#[test]
fn every_filtered_clone_refuses_a_shallow_origin_first() {
    let first = task_fragment(CLONING_TASKS[0], "SHALLOW-ORIGIN");
    for task in &CLONING_TASKS[1..] {
        assert_eq!(
            task_fragment(task, "SHALLOW-ORIGIN"),
            first,
            "{task} and {} carry different SHALLOW-ORIGIN fragments",
            CLONING_TASKS[0]
        );
    }

    let text = std::fs::read_to_string(repo_root().join("mise.yidam.toml")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let mut sites = 0;
    for (i, line) in lines.iter().enumerate() {
        let code = line.trim_start();
        if code.starts_with('#') || code.starts_with("echo ") || !code.contains("git clone") {
            continue;
        }
        if !code.contains("--filter=blob:none") {
            continue;
        }
        sites += 1;
        let source = if code.contains("\"$url\"") {
            "\"$url\""
        } else {
            "\"$origin\""
        };
        let guarded = code.contains(&format!("shallow_local {source}"))
            || (i > 0
                && lines[i - 1].trim() == format!("if shallow_local {source}; then exit 1; fi"))
            || (i > 1
                && lines[i - 1].trim_start().starts_with("echo ")
                && lines[i - 2].trim() == format!("if shallow_local {source}; then exit 1; fi"));
        assert!(
            guarded,
            "mise.yidam.toml:{} clones {source} with --filter=blob:none without asking \
             `shallow_local {source}` first; against a shallow local repository that clone \
             never finishes (#2175)",
            i + 1
        );
    }
    assert_eq!(
        sites, 4,
        "the scan found {sites} filtered clones, not the four it guards"
    );
}

/// `shallow_local` names a shallow local repository, by path or `file://`, and nothing else.
///
/// It must never answer for a remote URL (that would cost a network round trip, or refuse a
/// GitHub origin, which is never shallow), nor for a full local repository.
#[test]
fn a_shallow_local_origin_is_refused_before_the_clone() {
    let dir = tempfile::tempdir().unwrap();
    let full = dir.path().join("full");
    std::fs::create_dir(&full).unwrap();
    init_fixture_repo(&full);
    for n in 1..=2 {
        git(
            &full,
            &["commit", "--quiet", "--allow-empty", "-m", &format!("c{n}")],
        );
    }
    let shallow = dir.path().join("shallow");
    git(
        dir.path(),
        &[
            "clone",
            "--quiet",
            "--depth",
            "1",
            &format!("file://{}", full.display()),
            &shallow.display().to_string(),
        ],
    );
    assert_eq!(
        git(&shallow, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );

    let fragment = task_fragment("yidam-vendor-update", "SHALLOW-ORIGIN");
    let ask = |source: &str| -> (bool, String) {
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("set -eu\n{fragment}shallow_local '{source}'"))
            .current_dir(dir.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .expect("sh");
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).to_string(),
        )
    };

    for source in [
        shallow.display().to_string(),
        format!("file://{}", shallow.display()),
    ] {
        let (refused, why) = ask(&source);
        assert!(refused, "{source} is shallow and must be refused");
        assert!(
            why.contains("fetch --unshallow"),
            "the refusal for {source} must name the fix: {why}"
        );
    }
    for source in [
        full.display().to_string(),
        format!("file://{}", full.display()),
        "git@github.com:rigpai/yidam.git".to_string(),
        "https://github.com/rigpai/yidam.git".to_string(),
        dir.path().join("absent").display().to_string(),
    ] {
        let (refused, why) = ask(&source);
        assert!(
            !refused,
            "{source} is not a shallow local repository: {why}"
        );
        assert!(why.is_empty(), "{source} must pass silently: {why}");
    }
}
