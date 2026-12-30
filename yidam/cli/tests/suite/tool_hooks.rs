//! The optional hooks around a tool call (#2555): what `yidam migrate scaffold --entry …` writes,
//! run as each harness runs it.
//!
//! Every command comes out of the generated file, chosen by its own matcher, and goes to `sh -c`
//! from where that harness starts it, with the event that harness documents on stdin. No agent
//! is started here, so these hold the documented contracts and not a harness's behaviour.
#![cfg(unix)]

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::common;
use crate::migrate::Corpus;

const NODE: &str = ".yidam/corpus/concept/late.yml";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Agent {
    Claude,
    Codex,
    Antigravity,
}

const AGENTS: [Agent; 3] = [Agent::Claude, Agent::Codex, Agent::Antigravity];

/// What an agent is told or refused.
#[derive(Debug, PartialEq)]
enum Heard {
    Nothing,
    Denied(String),
    /// Let through, with a note that the check did not run.
    Unchecked(String),
    /// After the call.
    Told(String),
}

impl Agent {
    fn file(self) -> &'static str {
        match self {
            Self::Claude => ".claude/settings.json",
            Self::Codex => ".codex/hooks.json",
            Self::Antigravity => ".agents/hooks.json",
        }
    }

    fn entries(self) -> [&'static str; 2] {
        match self {
            Self::Claude => ["claude-guard-hooks", "claude-lint-hook"],
            Self::Codex => ["codex-guard-hooks", "codex-lint-hook"],
            Self::Antigravity => ["antigravity-guard-hooks", "antigravity-lint-hook"],
        }
    }

    /// The groups the file holds for `event`, across Antigravity's named members.
    fn groups(self, file: &Value, event: &str) -> Vec<Value> {
        let holders: Vec<&Value> = match self {
            Self::Antigravity => file.as_object().unwrap().values().collect(),
            _ => vec![&file["hooks"]],
        };
        holders
            .iter()
            .filter_map(|h| h.get(event)?.as_array())
            .flatten()
            .cloned()
            .collect()
    }

    /// The tool call an edit of `path` is, as this agent names it.
    fn edit(self, path: &str) -> (&'static str, Value) {
        match self {
            Self::Claude => ("Edit", json!({"file_path": path, "old_string": "a"})),
            Self::Codex => {
                let patch = format!("*** Begin Patch\n*** Update File: {path}\n+a\n*** End Patch");
                ("apply_patch", json!({"command": patch}))
            }
            Self::Antigravity => ("edit_file", json!({"Path": path})),
        }
    }

    fn shell(self, line: &str) -> (&'static str, Value) {
        match self {
            Self::Antigravity => ("run_command", json!({"CommandLine": line})),
            _ => ("Bash", json!({"command": line})),
        }
    }

    /// Run every hook the file holds for `event` on this call, and say what the agent hears.
    fn call(self, c: &Corpus, event: &str, call: (&str, Value)) -> Heard {
        self.call_from(c, "", event, call)
    }

    /// [`Self::call`], made by an agent working in `below`.
    fn call_from(self, c: &Corpus, below: &str, event: &str, (tool, args): (&str, Value)) -> Heard {
        let root = c.path().canonicalize().unwrap();
        let file: Value = serde_json::from_str(&c.read(self.file())).unwrap();
        let groups: Vec<Value> = self
            .groups(&file, event)
            .into_iter()
            .filter(|g| g["matcher"].as_str().unwrap().split('|').any(|t| t == tool))
            .collect();
        assert_eq!(groups.len(), 1, "{self:?}: hooks for {tool} on {event}");
        let command = groups[0]["hooks"][0]["command"].as_str().unwrap();
        let input = match self {
            Self::Antigravity => json!({
                "conversationId": "a", "workspacePaths": [root], "result": "edited",
                "toolCall": {"name": tool, "args": args},
            }),
            _ => json!({
                "session_id": "s", "cwd": root.join(below), "hook_event_name": event,
                "tool_name": tool, "tool_input": args,
            }),
        };
        // No `yidam` on `PATH`, so only the pin can answer.
        let mut sh = common::cleared("sh");
        sh.args(["-c", command]).env("PATH", "/usr/bin:/bin");
        match self {
            Self::Claude => sh.current_dir("/").env("CLAUDE_PROJECT_DIR", &root),
            Self::Codex => sh.current_dir(root.join(".yidam/corpus")),
            Self::Antigravity => sh.current_dir(root.join(".agents")),
        };
        let mut child = sh
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // A command with no binary to run may exit before it reads.
        let _ = child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes());
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{self:?}: {command}");
        self.hears(&String::from_utf8(out.stdout).unwrap())
    }

    fn hears(self, stdout: &str) -> Heard {
        if stdout.trim().is_empty() || stdout.trim() == "{}" {
            return Heard::Nothing;
        }
        let out: Value = serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}: {stdout}"));
        let text = |v: &Value| v.as_str().unwrap_or_else(|| panic!("{stdout}")).to_string();
        if self == Self::Antigravity {
            return match out["decision"].as_str() {
                Some("deny") => Heard::Denied(text(&out["reason"])),
                Some("allow") => Heard::Unchecked(text(&out["reason"])),
                None => Heard::Told(text(&out["overwriteResult"])),
                other => panic!("{other:?}: {stdout}"),
            };
        }
        if let Some(note) = out.get("systemMessage") {
            return Heard::Unchecked(text(note));
        }
        let said = &out["hookSpecificOutput"];
        match said["hookEventName"].as_str() {
            Some("PreToolUse") => {
                assert_eq!(said["permissionDecision"], "deny", "{stdout}");
                Heard::Denied(text(&said["permissionDecisionReason"]))
            }
            Some("PostToolUse") => Heard::Told(text(&said["additionalContext"])),
            other => panic!("{other:?}: {stdout}"),
        }
    }

    fn before_edit(self, c: &Corpus, path: &str) -> Heard {
        self.call(c, "PreToolUse", self.edit(path))
    }

    fn before_shell(self, c: &Corpus, line: &str) -> Heard {
        self.call(c, "PreToolUse", self.shell(line))
    }

    fn after_edit(self, c: &Corpus, path: &str) -> Heard {
        self.call(c, "PostToolUse", self.edit(path))
    }
}

/// A corpus with every hook of every agent, and the pinned binary.
fn wired() -> Corpus {
    let c = Corpus::new();
    let mut args = vec!["migrate", "scaffold"];
    for entry in AGENTS.iter().flat_map(|a| a.entries()) {
        args.extend(["--entry", entry]);
    }
    let (ok, out) = c.run(&args);
    assert!(ok, "{out}");
    common::install_pin(c.path());
    std::fs::create_dir_all(c.path().join(".yidam/.vendor/prelude")).unwrap();
    c
}

fn denied(heard: Heard, about: &str) {
    match heard {
        Heard::Denied(why) => assert!(why.contains(about), "{why}"),
        other => panic!("not denied: {other:?}"),
    }
}

/// A write to the vendored tree is refused, however the path is spelled, and no other is.
#[test]
fn an_edit_of_the_vendored_tree_is_refused() {
    let c = wired();
    let root = c.path().canonicalize().unwrap();
    std::os::unix::fs::symlink(".yidam/.vendor", root.join("shortcut")).unwrap();
    let absolute: PathBuf = root.join(".yidam/.vendor/prelude/x.md");
    for agent in AGENTS {
        for path in [
            ".yidam/.vendor/prelude/x.md",
            ".yidam/corpus/../.vendor/x.md",
            "shortcut/prelude/x.md",
            absolute.to_str().unwrap(),
        ] {
            denied(agent.before_edit(&c, path), "read-only");
        }
        for path in [NODE, "README.md", "../elsewhere.md"] {
            assert_eq!(agent.before_edit(&c, path), Heard::Nothing, "{path}");
        }
    }
    // A relative path starts from where the agent is, which need not be the root.
    let call = Agent::Codex.edit("../.vendor/x.md");
    let heard = Agent::Codex.call_from(&c, ".yidam/corpus", "PreToolUse", call);
    denied(heard, "read-only");
    // A patch is refused for any one of its files.
    let patch = "*** Begin Patch\n*** Update File: README.md\n+a\n*** Delete File: \
                 .yidam/.vendor/x.md\n*** End Patch";
    let call = ("apply_patch", json!({"command": patch}));
    denied(Agent::Codex.call(&c, "PreToolUse", call), "read-only");
}

/// A commit is refused before it is made when `yidam vocabulary --check` would refuse its
/// subject, and any other command is let through.
#[test]
fn a_commit_outside_the_vocabulary_is_refused() {
    let c = wired();
    for subject in ["revise: the notes", "tweaked some stuff"] {
        let (fine, out) = c.run(&["vocabulary", "--check", subject]);
        assert_eq!(fine, subject.starts_with("revise"), "{out}");
    }
    for agent in AGENTS {
        denied(
            agent.before_shell(&c, "git add -A && git commit -m 'tweaked some stuff'"),
            "tweaked some stuff",
        );
        denied(
            agent.before_shell(&c, "git commit -F - <<'EOF'\ntweaked it\n\nBody.\nEOF"),
            "tweaked it",
        );
        for line in [
            "git commit -m 'revise: the notes'",
            "git commit -m \"$MESSAGE\"",
            "git commit",
            "echo git commit -m 'tweaked some stuff'",
            "ls",
        ] {
            assert_eq!(agent.before_shell(&c, line), Heard::Nothing, "{line}");
        }
    }
    // A repository that is not a corpus has no vocabulary to hold its commits to.
    let other = tempfile::tempdir().unwrap();
    let line = format!(
        "cd '{}' && git commit -m 'tweaked some stuff'",
        other.path().display()
    );
    assert_eq!(Agent::Codex.before_shell(&c, &line), Heard::Nothing);
}

/// Which paths are the object's is decided by what is staged when the commit is made. So where
/// `[object]` is declared, a line that stages first is left to `yidam lint --commits`.
#[test]
fn a_line_that_stages_is_not_judged_where_an_object_is_declared() {
    let c = wired();
    let config = c.path().join(".yidam/config.toml");
    std::fs::write(config, "[object]\npaths = [\"src/\"]\n").unwrap();
    let staging = "git add src && git commit -m 'tweaked some stuff'";
    let not = "git commit -m 'tweaked some stuff'";
    assert_eq!(Agent::Claude.before_shell(&c, staging), Heard::Nothing);
    denied(Agent::Claude.before_shell(&c, not), "tweaked some stuff");
}

/// After an edit the agent hears what lint says of that file, and nothing of any other.
#[test]
fn an_edit_is_answered_with_its_own_findings() {
    let c = wired();
    let node = c.path().join(NODE);
    std::fs::create_dir_all(node.parent().unwrap()).unwrap();
    let text = "class: concept\nlabel: Late\ndescription: Late.\nlinks:\n  - target: \
                ../concept.ont.yml\n    relationship: instance-of\n  - target: ./gone.yml\n    \
                relationship: refines\n";
    std::fs::write(&node, text).unwrap();
    let clean = common::git::out(c.path(), &["ls-files", ".yidam/corpus"]);
    let clean = clean.lines().find(|l| l.ends_with(".yml")).unwrap();
    for agent in AGENTS {
        match agent.after_edit(&c, NODE) {
            Heard::Told(text) => {
                assert!(
                    text.contains("late.yml") && text.contains("gone.yml"),
                    "{text}"
                );
                // Antigravity's answer replaces the tool's, so it must still hold it.
                assert_eq!(text.starts_with("edited"), agent == Agent::Antigravity);
            }
            other => panic!("{agent:?}: {other:?}"),
        }
        for path in [clean, "README.md", ".yidam/.vendor/prelude/x.md"] {
            assert_eq!(agent.after_edit(&c, path), Heard::Nothing, "{path}");
        }
    }
    // What the baseline holds is not news.
    let (ok, out) = c.run(&["lint", "--bless"]);
    assert!(ok, "{out}");
    if let Heard::Told(text) = Agent::Claude.after_edit(&c, NODE) {
        assert!(!text.contains("gone.yml"), "{text}");
    }
}

/// With no `yidam`, and with one too old for these events, the call goes ahead and the note says
/// which check did not run. Antigravity takes no note after a call, so there it is silent.
#[test]
fn a_hook_that_cannot_run_says_so_and_blocks_nothing() {
    let c = wired();
    let pin = c.path().join(".yidam/bin/yidam");
    std::fs::remove_file(&pin).unwrap();
    let old = "#!/bin/sh\necho 'unrecognized subcommand' >&2\nexit 2\n";
    for older in [false, true] {
        if older {
            write_script(&pin, old);
        }
        for agent in AGENTS {
            for (heard, event) in [
                (agent.before_edit(&c, ".yidam/.vendor/x.md"), "vendor-guard"),
                (agent.before_shell(&c, "git commit -m x"), "commit-subject"),
                (agent.after_edit(&c, NODE), "lint-edit"),
            ] {
                if agent == Agent::Antigravity && event == "lint-edit" {
                    assert_eq!(heard, Heard::Nothing);
                    continue;
                }
                let Heard::Unchecked(note) = heard else {
                    panic!("{agent:?} {event}, older {older}: {heard:?}");
                };
                assert!(note.contains(&format!("yidam hook {event} did not run")));
                assert!(note.contains("PATH"), "{note}");
            }
        }
    }
}

fn write_script(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A call whose arguments this does not know is let through, and said to be unchecked.
#[test]
fn a_call_that_cannot_be_read_is_said_to_be_unchecked() {
    let c = wired();
    for agent in AGENTS {
        let (edit, _) = agent.edit("");
        let (shell, _) = agent.shell("");
        for tool in [edit, shell] {
            let heard = agent.call(&c, "PreToolUse", (tool, json!({"other": 1})));
            assert!(matches!(heard, Heard::Unchecked(_)), "{tool}: {heard:?}");
        }
    }
}

/// Nothing is written until asked for. Asked for, the hooks join the file's other hooks, a
/// second run changes nothing, and an owner's own list is refused with what to add.
#[test]
fn the_hooks_are_added_only_when_asked_for() {
    for agent in AGENTS {
        let file = agent.file();
        let [guards, lint] = agent.entries();
        let c = Corpus::new();
        // The session's hooks, as genesis installs them for Claude Code.
        if matches!(agent, Agent::Claude) {
            let settings = common::repo_root().join("sadhana/root/claude-settings.json");
            std::fs::create_dir_all(c.path().join(".claude")).unwrap();
            std::fs::copy(settings, c.path().join(file)).unwrap();
            c.git(&["add", "-A"]);
            c.git(&["commit", "-q", "-m", "scaffold: the loop's hooks"]);
        }

        let dry = ["migrate", "--dry-run", "scaffold", "--entry", guards];
        let (ok, out) = c.run(&dry);
        assert!(ok && out.contains(file), "{out}");
        assert!(!c.dirty(), "a dry run wrote");

        // The session's hooks are asked for beside them, and all three land in one file.
        let session = match agent {
            Agent::Claude => vec![],
            Agent::Codex => vec!["--entry", "codex-hooks"],
            Agent::Antigravity => vec!["--entry", "antigravity-hooks"],
        };
        let mut ask = vec!["migrate", "scaffold", "--entry", guards, "--entry", lint];
        ask.extend(session);
        let (ok, out) = c.run(&ask);
        assert!(ok, "{out}");
        let written = c.read(file);
        for event in [
            "session-start",
            "vendor-guard",
            "commit-subject",
            "lint-edit",
        ] {
            assert!(
                written.contains(&format!("yidam hook {event}")),
                "{written}"
            );
        }
        c.git(&["add", "-A"]);
        c.git(&["commit", "-q", "-m", "migrate: hooks"]);
        let (ok, out) = c.run(&ask);
        assert!(ok && !c.dirty(), "a second run wrote: {out}");

        let owner = match agent {
            Agent::Antigravity => "{ \"yidam-guards\": { \"PreToolUse\": [] } }\n",
            _ => "{ \"hooks\": { \"PreToolUse\": [] } }\n",
        };
        std::fs::write(c.path().join(file), owner).unwrap();
        c.git(&["commit", "-q", "-am", "edit: our hooks"]);
        let (ok, out) = c.run(&["migrate", "scaffold", "--entry", guards]);
        assert!(!ok && out.contains("yidam hook vendor-guard"), "{out}");
        assert_eq!(c.read(file), owner);
        assert!(!c.dirty(), "a refused migration wrote to the tree");
    }
}
