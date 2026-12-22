//! `yidam/plugin/` installs into ChatGPT's desktop app and Codex too (#2559).
//!
//! Codex reads `.agents/plugins/marketplace.json` at the root, then
//! `.codex-plugin/plugin.json` and `codex.mcp.json` in the folder. The skills and the launcher
//! are the ones Claude Code uses, so what can rot is the pairing: a version bumped in one
//! manifest, or in one place and not in the path the server command spells out.
//!
//! That command names the installed copy by path, because Codex (0.179.0) starts a plugin
//! server of this kind in the session's directory, which is what corpus resolution needs, and
//! gives it no variable for the plugin's own folder.
//!
//! What is *not* checked here: that Codex installs the plugin and starts the server. That needs
//! Codex; the plugin's README says how to look.

use serde_json::Value;

#[cfg(unix)]
use crate::common;
use crate::common::canonical_repo_root;

const PLUGIN: &str = "yidam/plugin";
const MARKETPLACE: &str = ".agents/plugins/marketplace.json";

fn json(rel: &str) -> Value {
    let p = canonical_repo_root().join(rel);
    let text = std::fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{} is unreadable ({e})", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel} is not valid JSON ({e})"))
}

fn manifest() -> Value {
    json(&format!("{PLUGIN}/.codex-plugin/plugin.json"))
}

fn server() -> Value {
    let named = manifest()["mcpServers"]
        .as_str()
        .and_then(|p| p.strip_prefix("./"))
        .expect("the manifest names its MCP file")
        .to_string();
    json(&format!("{PLUGIN}/{named}"))["mcpServers"]["yidam"].clone()
}

/// The marketplace offers the one plugin folder, under the name its manifest gives it.
#[test]
fn the_codex_marketplace_resolves_to_the_plugin() {
    let marketplace = json(MARKETPLACE);
    let plugins = marketplace["plugins"].as_array().expect("plugins");
    let [entry] = &plugins[..] else {
        panic!("one plugin: {marketplace}");
    };
    assert_eq!(entry["name"], manifest()["name"]);
    assert_eq!(entry["source"]["source"], "local");
    assert_eq!(entry["source"]["path"], format!("./{PLUGIN}"));
    for key in ["installation", "authentication"] {
        assert!(entry["policy"][key].is_string(), "no `{key}`: {entry}");
    }
    assert!(entry["category"].is_string(), "{entry}");
}

/// Every key both manifests carry says the same thing in each, save the description, which
/// names what only Claude Code gets.
#[test]
fn the_codex_manifest_agrees_with_claudes() {
    let claude = json(&format!("{PLUGIN}/.claude-plugin/plugin.json"));
    let codex = manifest();
    let ours = codex.as_object().expect("a manifest is an object");

    for key in ["name", "version"] {
        assert!(ours.contains_key(key), "no `{key}`: {codex}");
    }
    for (key, value) in ours.iter().filter(|(k, _)| *k != "description") {
        if let Some(theirs) = claude.get(key) {
            assert_eq!(value, theirs, "the two manifests disagree on `{key}`");
        }
    }
    assert_eq!(codex["skills"], "./skills/");
    assert!(canonical_repo_root().join(PLUGIN).join("skills").is_dir());
}

/// Without a `hooks` key Codex reads `hooks/hooks.json`, which is Claude Code's module list,
/// and warns that it cannot parse it. An empty one replaces the default and wires nothing, so
/// a repository's scaffolded `.codex/hooks.json` is the only hook that fires.
#[test]
fn the_codex_manifest_wires_no_hook() {
    assert_eq!(manifest()["hooks"], serde_json::json!({}));
}

/// The variables a person sets to choose the corpus, the binary and the tools reach the
/// server. Codex clears a server's environment of everything not listed.
#[test]
fn the_codex_server_is_handed_the_variables_it_reads() {
    let server = server();
    let listed: Vec<&str> = server["env_vars"]
        .as_array()
        .expect("env_vars")
        .iter()
        .map(|v| v.as_str().expect("a name"))
        .collect();
    for name in ["CODEX_HOME", "YIDAM_ROOT", "YIDAM_BIN", "YIDAM_SERVE_TOOLS"] {
        assert!(
            listed.contains(&name),
            "`{name}` is not handed on: {server}"
        );
    }
}

/// The command reaches the launcher where Codex puts an installed plugin, at the version the
/// manifest declares, and runs no binary from the folder the session opened.
#[cfg(unix)]
#[test]
fn the_codex_command_starts_the_installed_launcher() {
    let marketplace = json(MARKETPLACE);
    let manifest = manifest();
    let installed = format!(
        "plugins/cache/{}/{}/{}",
        marketplace["name"].as_str().expect("a name"),
        manifest["name"].as_str().expect("a name"),
        manifest["version"].as_str().expect("a version"),
    );
    let server = server();
    let command = server["command"].as_str().expect("a command");
    let args: Vec<&str> = server["args"]
        .as_array()
        .expect("args")
        .iter()
        .map(|a| a.as_str().expect("an argument is a string"))
        .collect();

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

    let launcher =
        std::fs::read(canonical_repo_root().join(PLUGIN).join("scripts/serve.sh")).expect("read");
    // A space, as a home directory may hold one.
    let home = tmp.path().join("a home");
    let moved = tmp.path().join("codex home");
    for codex_home in [home.join(".codex"), moved.clone()] {
        let scripts = codex_home.join(&installed).join("scripts");
        std::fs::create_dir_all(&scripts).expect("the installed plugin");
        std::fs::write(scripts.join("serve.sh"), &launcher).expect("copy the launcher");
    }

    for codex_home in [None, Some(&moved)] {
        let start = |bin: Option<&std::path::Path>| {
            let mut cmd = common::cleared(command);
            cmd.args(&args)
                .current_dir(&project)
                .env("HOME", &home)
                .env("PATH", "/usr/bin:/bin")
                .stdin(std::process::Stdio::null());
            if let Some(dir) = codex_home {
                cmd.env("CODEX_HOME", dir);
            }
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

        let served = start(Some(&named));
        assert_eq!(served.stdout, "named: serve --mcp\n", "{}", served.stderr);
    }
}

#[cfg(unix)]
fn stub(path: &std::path::Path, body: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).expect("write the stub");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}
