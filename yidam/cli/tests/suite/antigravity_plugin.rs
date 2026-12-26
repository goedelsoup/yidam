//! `yidam/plugin/` is one folder that two tools install (#2553).
//!
//! Antigravity reads `.antigravity-plugin/plugin.json`, `mcp_config.json` and `hooks.json`;
//! Claude Code reads `.claude-plugin/plugin.json`, `.mcp.json` and `hooks/`. They share the
//! skills and the launcher, so what can rot is the pairing: a version bumped in one manifest, a
//! path one of them names that moved, or a hook command `yidam hook` no longer takes.
//!
//! What is *not* checked here: that Antigravity loads the folder. That needs Antigravity, and
//! `agy plugin validate` is the tool for it.

// The tests marked `unix` run the plugin's hook and launcher, which are POSIX shell.
#[cfg(unix)]
use std::path::Path;

use serde_json::Value;

#[cfg(unix)]
use crate::common;
use crate::common::canonical_repo_root;

const PLUGIN: &str = "yidam/plugin";

fn json(rel: &str) -> Value {
    let p = canonical_repo_root().join(PLUGIN).join(rel);
    let text = std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel} is not valid JSON ({e})"))
}

/// Every key both manifests carry says the same thing in each, `name` and `version` among them.
#[test]
fn the_two_manifests_agree_wherever_both_speak() {
    let claude = json(".claude-plugin/plugin.json");
    let antigravity = json(".antigravity-plugin/plugin.json");
    let ours = antigravity.as_object().expect("a manifest is an object");

    for key in ["name", "version"] {
        assert!(ours.contains_key(key), "no `{key}`: {antigravity}");
    }
    for (key, value) in ours {
        if let Some(theirs) = claude.get(key) {
            assert_eq!(value, theirs, "the two manifests disagree on `{key}`");
        }
    }
    let name = ours["name"].as_str().expect("a name");
    assert!(
        name.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
        "Antigravity takes no such plugin name: {name}"
    );
}

/// Both MCP configs register the same servers on the same launcher, which exists and runs.
#[test]
fn both_mcp_configs_start_the_one_launcher() {
    let plugin = canonical_repo_root().join(PLUGIN);
    let claude = json(".mcp.json");
    let antigravity = json("mcp_config.json");
    let ours = antigravity["mcpServers"].as_object().expect("servers");
    let theirs = claude["mcpServers"].as_object().expect("servers");
    assert!(!ours.is_empty(), "{antigravity}");
    assert_eq!(
        ours.keys().collect::<Vec<_>>(),
        theirs.keys().collect::<Vec<_>>()
    );

    for (name, server) in ours {
        // Antigravity documents `${PLUGIN_ROOT}` for `args` and not for `command`.
        assert_eq!(server["command"], "sh", "{name}");
        let args: Vec<&str> = server["args"]
            .as_array()
            .expect("args")
            .iter()
            .map(|a| a.as_str().expect("an argument is a string"))
            .collect();
        let [launcher, "--no-project-build"] = args[..] else {
            panic!("{name}: the launcher, told to run nothing from the folder: {args:?}");
        };
        let ours = launcher
            .strip_prefix("${PLUGIN_ROOT}/")
            .unwrap_or_else(|| panic!("{name}: {launcher} is not under the plugin"));
        let theirs = theirs[name]["command"]
            .as_str()
            .and_then(|c| c.strip_prefix("${CLAUDE_PLUGIN_ROOT}/"));
        assert_eq!(Some(ours), theirs, "{name}: two launchers");
        assert!(plugin.join(ours).is_file(), "{ours} does not exist");
    }
}

/// An installed plugin's server starts in whatever folder is opened, trusted or not, so the
/// command `mcp_config.json` registers runs `YIDAM_BIN` or `yidam` on `PATH` and nothing the
/// folder holds. Claude Code's registration keeps the project's `.local/bin/` build, which
/// `the_launcher_only_finds_the_binary` holds.
#[cfg(unix)]
#[test]
fn antigravitys_server_runs_no_binary_from_the_folder_it_opens() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let project = tmp.path().join("project");
    std::fs::create_dir_all(&project).expect("a project");
    common::git::git(&project, &["init", "-q"]);
    stub(
        &project.join(".local/bin/yidam"),
        "echo \"ran the folder's\"",
    );
    let named = tmp.path().join("named/yidam");
    stub(&named, "echo \"named: $*\"");

    let root = canonical_repo_root().join(PLUGIN);
    let config = json("mcp_config.json");
    let server = &config["mcpServers"]["yidam"];
    let args: Vec<String> = server["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|a| {
            a.as_str()
                .expect("an argument is a string")
                .replace("${PLUGIN_ROOT}", &root.display().to_string())
        })
        .collect();
    let start = |bin: Option<&Path>| {
        let mut cmd = common::cleared(server["command"].as_str().expect("a command"));
        cmd.args(&args)
            .current_dir(&project)
            .env("PATH", "/usr/bin:/bin")
            .stdin(std::process::Stdio::null());
        if let Some(bin) = bin {
            cmd.env("YIDAM_BIN", bin);
        }
        common::Run::of(&mut cmd)
    };

    let refused = start(None);
    assert_eq!(refused.code, 1, "{}", refused.said());
    assert_eq!(refused.stdout, "", "the folder's binary ran");
    assert!(
        refused.stderr.contains("binary is not on PATH"),
        "{}",
        refused.stderr
    );

    // The flag is the launcher's own, so `serve` is not handed it.
    let served = start(Some(&named));
    assert_eq!(served.stdout, "named: serve --mcp\n", "{}", served.stderr);
}

/// The one command `hooks.json` runs.
fn hook_command() -> String {
    let hooks = json("hooks.json");
    let named = hooks.as_object().expect("named hooks");
    let [hook] = named.values().collect::<Vec<_>>()[..] else {
        panic!("one named hook: {hooks}");
    };
    let events = hook.as_object().expect("events");
    assert_eq!(
        events.keys().collect::<Vec<_>>(),
        ["SessionStart"],
        "`stop` prints nothing Antigravity reads, so nothing else is wired"
    );
    let handlers = events["SessionStart"].as_array().expect("handlers");
    let [handler] = &handlers[..] else {
        panic!("one handler: {hooks}");
    };
    assert_eq!(handler["type"], "command");
    handler["command"].as_str().expect("a command").to_string()
}

/// Antigravity does not expand `${PLUGIN_ROOT}` in a hook command; it runs it in the plugin.
#[test]
fn the_hook_command_names_a_script_beside_it() {
    let command = hook_command();
    assert!(!command.contains("${"), "not expanded: {command}");
    let script = command
        .strip_prefix("sh ./")
        .unwrap_or_else(|| panic!("a relative script: {command}"));
    let path = canonical_repo_root().join(PLUGIN).join(script);
    assert!(path.is_file(), "{script} does not exist");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&path).expect("stat").permissions().mode();
        assert!(mode & 0o111 != 0, "{script} is not executable");
    }
}

#[cfg(unix)]
fn corpus(root: &Path) {
    let dir = root.join(".yidam/corpus/concept");
    std::fs::create_dir_all(&dir).expect("a corpus");
    std::fs::write(dir.join("lonely.yml"), "class: concept\nlabel: Lonely\n").expect("a node");
    common::git::git(root, &["init", "-q", "-b", "main"]);
}

/// Run the plugin's hook as Antigravity does: `sh -c` in the plugin folder, with `agent` as the
/// conversation's directory on stdin and no `yidam` on `PATH`.
#[cfg(unix)]
fn run_hook(input: &Value, bin: Option<&Path>) -> String {
    run_hook_on(input.to_string(), bin)
}

/// [`run_hook`], with the event's bytes as they are.
#[cfg(unix)]
fn run_hook_on(input: impl AsRef<[u8]>, bin: Option<&Path>) -> String {
    run_hook_in(&canonical_repo_root().join(PLUGIN), input.as_ref(), bin)
}

/// [`run_hook_on`], for a plugin installed at `plugin`.
#[cfg(unix)]
fn run_hook_in(plugin: &Path, input: &[u8], bin: Option<&Path>) -> String {
    use std::io::Write as _;

    let mut cmd = common::cleared("sh");
    cmd.args(["-c", &hook_command()])
        .current_dir(plugin)
        .env("PATH", "/usr/bin:/bin")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    if let Some(bin) = bin {
        cmd.env("YIDAM_BIN", bin);
    }
    let mut child = cmd.spawn().expect("run the hook");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input)
        .expect("write the input");
    let out = child.wait_with_output().expect("the hook finishes");
    assert!(out.status.success(), "a hook that fails: {out:?}");
    String::from_utf8(out.stdout).expect("utf-8")
}

#[cfg(unix)]
fn stub(path: &Path, body: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).expect("write the stub");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}

#[cfg(unix)]
fn carries_the_brief(out: &str) -> bool {
    let v: Value = serde_json::from_str(out).expect("JSON");
    v["injectSteps"][0]["systemMessage"]["systemMessage"]
        .as_str()
        .is_some_and(|b| b.starts_with("yidam cycle --brief"))
}

/// The hook reaches the corpus the conversation is in, not the plugin folder it runs in, and
/// answers `{}` wherever it has nothing to say.
#[cfg(unix)]
#[test]
fn the_plugin_hook_briefs_the_corpus_the_conversation_is_in() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("corpus");
    corpus(&root);
    std::fs::create_dir_all(root.join("src")).expect("a subdirectory");
    let built = tmp.path().join("built");
    common::install_pin(&built);
    let built = built.join(".yidam/bin/yidam");

    for input in [
        serde_json::json!({ "cwd": root.join("src"), "workspacePaths": [root] }),
        serde_json::json!({ "cwd": "", "workspacePaths": [root] }),
    ] {
        let out = run_hook(&input, Some(&built));
        assert!(carries_the_brief(&out), "{input}: {out}");
    }

    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).expect("an empty directory");
    let elsewhere = serde_json::json!({ "cwd": empty });
    assert_eq!(run_hook(&elsewhere, Some(&built)), "{}\n", "no corpus");
    let input = serde_json::json!({ "cwd": root });
    assert_eq!(run_hook(&input, None), "{}\n", "no binary");

    // What a release from before #2231 does with the flag: usage on stderr, exit 2.
    let older = tmp.path().join("older");
    stub(&older, "echo 'unexpected argument' >&2\nexit 2");
    assert_eq!(run_hook(&input, Some(&older)), "{}\n", "an older binary");

    // An event larger than a pipe holds is read to its end whether or not anything wants it, so
    // the harness's write does not fail.
    let large = serde_json::json!({ "cwd": root, "padding": "x".repeat(1 << 20) }).to_string();
    for bin in [None, Some(older.as_path())] {
        assert_eq!(run_hook_on(&large, bin), "{}\n", "a large event, {bin:?}");
    }

    // An installed plugin fires in every folder that is opened, so nothing in one is run.
    stub(&root.join(".yidam/bin/yidam"), "echo '{\"ran\":true}'");
    assert_eq!(run_hook(&input, None), "{}\n", "the workspace's binary ran");
}

/// A repository wired by `migrate scaffold` hands the brief out itself, so the plugin does not
/// hand it out a second time.
#[cfg(unix)]
#[test]
fn the_plugin_hook_stands_down_for_the_repositorys_own() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("corpus");
    corpus(&root);
    std::fs::create_dir_all(root.join("src")).expect("a subdirectory");
    let built = tmp.path().join("built");
    common::install_pin(&built);
    let built = built.join(".yidam/bin/yidam");
    let input = serde_json::json!({ "cwd": root.join("src") });

    std::fs::create_dir_all(root.join(".agents")).expect(".agents");
    std::fs::write(root.join(".agents/hooks.json"), "{}\n").expect("another tool's file");
    let out = run_hook(&input, Some(&built));
    assert!(carries_the_brief(&out), "an unrelated hooks file: {out}");

    std::fs::remove_file(root.join(".agents/hooks.json")).expect("remove");
    let wrote = common::run(
        &root,
        &["migrate", "scaffold", "--entry", "antigravity-hooks"],
    );
    assert_eq!(wrote.code, 0, "{}{}", wrote.stdout, wrote.stderr);
    assert_eq!(run_hook(&input, Some(&built)), "{}\n");
}

/// The stand-down reads the event as JSON (#2782): each of these once handed out a second brief,
/// or could, to a reader that matched the text instead.
#[cfg(unix)]
#[test]
fn the_plugin_hook_stands_down_however_the_event_is_written() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let built = tmp.path().join("built");
    common::install_pin(&built);
    let built = built.join(".yidam/bin/yidam");
    let other = tmp.path().join("other");
    std::fs::create_dir_all(other.join(".git")).expect("a repository with no corpus");

    // A quote, a backslash and a newline are each escaped inside a JSON string.
    for name in ["plain", "a \"quoted\" one", "back\\slash", "two\nlines"] {
        let root = tmp.path().join(name);
        corpus(&root);
        let root_json = serde_json::json!(root).to_string();
        let other_json = serde_json::json!(other).to_string();
        let inputs = [
            // A plain `cwd`, and whitespace a compact writer would not put there.
            format!("{{\"cwd\":{root_json}}}"),
            format!("\r\n {{\n\t\"cwd\"\n:\n\t{root_json}\n}} \n"),
            // Keys in another order, and the same key again in a nested object.
            format!("{{\"tool\":{{\"cwd\":{other_json}}},\"cwd\":{root_json}}}"),
            format!("{{\"cwd\":{root_json},\"tool\":{{\"cwd\":{other_json}}}}}"),
            // No `cwd`, and the corpus second in `workspacePaths`.
            format!("{{\"workspacePaths\":[{other_json},{root_json}]}}"),
            format!("{{\"workspacePaths\":[{other_json},{root_json}],\"cwd\":\"\"}}"),
        ];

        // Unwired, every one of them reaches the corpus, so `{}` below is the stand-down.
        for input in &inputs {
            let out = run_hook_on(input, Some(&built));
            assert!(carries_the_brief(&out), "{name}: {input}: {out}");
        }
        std::fs::create_dir_all(root.join(".agents")).expect(".agents");
        std::fs::write(
            root.join(".agents/hooks.json"),
            "{\"yidam\":{\"SessionStart\":[{\"command\":\"yidam hook session-start\"}]}}\n",
        )
        .expect("the repository's hook");
        for input in &inputs {
            assert_eq!(run_hook_on(input, Some(&built)), "{}\n", "{name}: {input}");
        }
    }

    for input in [
        &b""[..],
        b"not JSON",
        b"{\"cwd\":",
        b"null",
        b"[]",
        b"{\"cwd\":7}",
        b"{\"cwd\":\"\xff\xfe\"}",
    ] {
        assert_eq!(run_hook_on(input, Some(&built)), "{}\n", "{input:?}");
    }
}

/// The plugin folder is what the hook runs in, not where the conversation is: a hooks file at or
/// above it silences nothing once the event names a directory.
#[cfg(unix)]
#[test]
fn the_plugin_folder_is_asked_only_when_the_event_names_no_directory() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let built = tmp.path().join("built");
    common::install_pin(&built);
    let built = built.join(".yidam/bin/yidam");

    // A plugin run in place from inside a wired corpus.
    let wired = tmp.path().join("wired");
    corpus(&wired);
    let wrote = common::run(
        &wired,
        &["migrate", "scaffold", "--entry", "antigravity-hooks"],
    );
    assert_eq!(wrote.code, 0, "{}{}", wrote.stdout, wrote.stderr);
    let plugin = wired.join("plugin");
    std::fs::create_dir_all(plugin.join("scripts")).expect("a plugin folder");
    let script = "scripts/antigravity-hook.sh";
    std::fs::copy(
        canonical_repo_root().join(PLUGIN).join(script),
        plugin.join(script),
    )
    .expect("copy the script");

    let other = tmp.path().join("unwired");
    corpus(&other);
    let input = serde_json::json!({ "cwd": other }).to_string();
    let out = run_hook_in(&plugin, input.as_bytes(), Some(&built));
    assert!(carries_the_brief(&out), "another corpus: {out}");
    assert_eq!(run_hook_in(&plugin, b"{}", Some(&built)), "{}\n");

    // A conversation outside any corpus is not briefed on the one around the plugin, wired or not.
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(empty.join(".git")).expect("a repository with no corpus");
    let input = serde_json::json!({ "cwd": empty }).to_string();
    let run = || run_hook_in(&plugin, input.as_bytes(), Some(&built));
    assert_eq!(run(), "{}\n", "wired around the plugin");
    std::fs::remove_file(wired.join(".agents/hooks.json")).expect("unwire");
    assert_eq!(run(), "{}\n", "unwired around the plugin");
}
