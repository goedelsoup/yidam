//! `yidam migrate scaffold --entry <name>`: another harness's entry point, or the hooks around an
//! agent's tool calls.
//!
//! Until `cli/v0.39.0` this also marked the regions of `ci.yml` and `CLAUDE.md` that a re-vendor
//! rewrites (#1054), and added the loop's two hooks to `.claude/settings.json` (#1444). Genesis has
//! installed both since, so they were one-time lifts, and #3229 removed them. `yidam doctor` still
//! asks for each. What a new repository's `.claude/settings.json` holds is here, because Codex's
//! hooks are made from it.
//!
//! # Other harnesses' entry points (#2232)
//!
//! Codex, Cursor and Copilot read `AGENTS.md` themselves. Gemini CLI reads `GEMINI.md` unless
//! its `context.fileName` is set, and VS Code reads MCP servers from `.vscode/mcp.json`. Each
//! is **asked for** with `--entry`, and nothing here writes one unasked. `GEMINI.md` is one line, `@AGENTS.md`,
//! which Gemini CLI's memory import resolves, so `AGENTS.md` stays the one copy and a re-vendor
//! has nothing to update in it. A file the owner already wrote is refused with what to add: this
//! does not edit an owner's own.
//!
//! Antigravity reads its hooks from `.agents/hooks.json` (#2554), so `--entry antigravity-hooks`
//! writes one. It wires `SessionStart` alone: `yidam hook stop` tells an Antigravity session
//! nothing. The command differs from Claude Code's because Antigravity runs it in `.agents/` and
//! wants a JSON object back, but both run the pinned binary, spelled once in this module's tests.
//!
//! Codex reads `.codex/hooks.json` (#2561), so `--entry codex-hooks` writes one. Its file shape,
//! its hook input and what it takes back are Claude Code's, so the file is Claude Code's hooks
//! with one change: Codex sets no `$CLAUDE_PROJECT_DIR` and runs a hook in the session's working
//! directory, so the command asks git for the root. `yidam hook` needs no Codex format.
//!
//! Codex reads MCP servers from `.codex/config.toml` in a trusted project (#2560), so
//! `--entry codex-mcp` writes one. The command is a shell line rather than a bare `yidam`: Codex
//! starts the server in the session's directory with its own `PATH`, so the line finds the root
//! from git and puts that root's pin first, as the hooks do. It holds no absolute path, so it
//! moves with the repository. Codex passes a server only a short list of variables, so the three
//! that choose a corpus, a binary or a tool list are named in `env_vars`.
//!
//! The six `-guard-hooks` and `-lint-hook` entries add the hooks around a tool call (#2555) to
//! the same three files. They are the only entries that edit a file that is there, and
//! [`super::migrate_tool_hooks`] says how. `native-skills` writes the README that turns on
//! `yidam regen native-skills` (#2562).

use std::path::Path;

use super::migrate::write_record;
use super::migrate::MigrateReport;
use super::migrate_op::{self, Counted, Migration, Site};
use super::migrate_tool_hooks::{Set, CLAUDE_ROOT, CODEX_ROOT};
use super::native_skills;
use super::rename_filters::Change;
use std::fmt::Write as _;

/// The Claude Code settings, relative to the repository root.
pub(crate) const SETTINGS: &str = ".claude/settings.json";

/// Gemini CLI's entry point, relative to the repository root.
pub(crate) const GEMINI: &str = "GEMINI.md";

/// The MCP servers VS Code reads, relative to the repository root.
pub(crate) const VSCODE_MCP: &str = ".vscode/mcp.json";

/// The workspace hooks Antigravity reads, relative to the repository root.
pub(crate) const ANTIGRAVITY_HOOKS: &str = ".agents/hooks.json";

/// The project hooks Codex reads, relative to the repository root.
pub(crate) const CODEX_HOOKS: &str = ".codex/hooks.json";

/// The project configuration Codex reads MCP servers from, relative to the repository root.
pub(crate) const CODEX_MCP: &str = ".codex/config.toml";

/// An optional entry point `yidam migrate scaffold --entry <name>` writes.
#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// `GEMINI.md`, importing `AGENTS.md`, for Gemini CLI
    Gemini,
    /// `.vscode/mcp.json`, registering `yidam serve --mcp`, for VS Code
    VscodeMcp,
    /// `.agents/hooks.json`, running `yidam hook session-start`, for Antigravity
    AntigravityHooks,
    /// `.codex/hooks.json`, running the loop's two `yidam hook` entries, for Codex
    CodexHooks,
    /// `.codex/config.toml`, registering `yidam serve --mcp` at this root's pin, for Codex
    CodexMcp,
    /// `.agents/skills/README.md`, listing built skills for Codex and Antigravity
    NativeSkills,
    /// Refuse vendored edits and off-vocabulary commits, in `.claude/settings.json`
    ClaudeGuardHooks,
    /// Lint a corpus file after an edit, in `.claude/settings.json`
    ClaudeLintHook,
    /// Refuse vendored edits and off-vocabulary commits, in `.codex/hooks.json`
    CodexGuardHooks,
    /// Lint a corpus file after an edit, in `.codex/hooks.json`
    CodexLintHook,
    /// Refuse vendored edits and off-vocabulary commits, in `.agents/hooks.json`
    AntigravityGuardHooks,
    /// Lint a corpus file after an edit, in `.agents/hooks.json`
    AntigravityLintHook,
}

impl Entry {
    /// The file this writes.
    fn rel(self) -> &'static str {
        match self {
            Self::Gemini => GEMINI,
            Self::VscodeMcp => VSCODE_MCP,
            Self::AntigravityHooks | Self::AntigravityGuardHooks | Self::AntigravityLintHook => {
                ANTIGRAVITY_HOOKS
            }
            Self::CodexHooks | Self::CodexGuardHooks | Self::CodexLintHook => CODEX_HOOKS,
            Self::CodexMcp => CODEX_MCP,
            Self::NativeSkills => native_skills::README,
            Self::ClaudeGuardHooks | Self::ClaudeLintHook => SETTINGS,
        }
    }
}

/// The text of `GEMINI.md`: an import of `AGENTS.md`, and the scaffold's copy is this.
pub(crate) const GEMINI_SCAFFOLD: &str = "@AGENTS.md\n";

/// The text of `.vscode/mcp.json`; the scaffold's copy is this.
pub(crate) const VSCODE_MCP_SCAFFOLD: &str = "{
  \"servers\": {
    \"yidam\": {
      \"type\": \"stdio\",
      \"command\": \"yidam\",
      \"args\": [\"serve\", \"--mcp\"]
    }
  }
}
";

/// Whether `GEMINI.md` imports `AGENTS.md`, on a line of its own.
pub(crate) fn gemini_imports_agents(text: &str) -> bool {
    text.lines().any(|l| l.trim() == "@AGENTS.md")
}

/// Whether VS Code's MCP file declares a `yidam` server.
pub(crate) fn vscode_has_server(text: &str) -> bool {
    vscode_config(text).is_ok_and(|v| v.pointer("/servers/yidam").is_some())
}

/// VS Code's MCP file, read as VS Code reads it: JSON with comments and trailing commas (#2574).
fn vscode_config(text: &str) -> serde_json::Result<serde_json::Value> {
    serde_json::from_str(&strict_json(text))
}

/// `text` without its byte-order mark, comments and trailing commas. Anything else that is not
/// JSON is left for the parser to refuse.
fn strict_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    // Where in `out` a comma waits to learn whether a `}` or `]` follows it.
    let mut comma = None;
    // The last character that was neither space nor comment.
    let mut last = ' ';
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'/') => {
                while chars.next_if(|&c| c != '\n').is_some() {}
                out.push(' ');
                continue;
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut star = false;
                let closed = chars.any(|c| std::mem::replace(&mut star, c == '*') && c == '/');
                // Unclosed, it is not a comment, and the file is not readable.
                out.push_str(if closed { " " } else { "/*" });
                continue;
            }
            c if c.is_whitespace() => {
                out.push(c);
                continue;
            }
            '}' | ']' => {
                if let Some(at) = comma {
                    out.replace_range(at..=at, " ");
                }
            }
            _ => {}
        }
        // `[,]` is not a trailing comma, so one with no value before it stays.
        comma = (c == ',' && !matches!(last, '{' | '[' | ',')).then_some(out.len());
        last = c;
        out.push(c);
        if c == '"' {
            let mut escaped = false;
            for c in chars.by_ref() {
                out.push(c);
                if c == '"' && !escaped {
                    break;
                }
                escaped = c == '\\' && !escaped;
            }
        }
    }
    out
}

/// `GEMINI.md`, created holding the import; a file with text of its own is not edited.
fn wrap_gemini(text: &str) -> Planned {
    if text.trim().is_empty() {
        return Ok((GEMINI_SCAFFOLD.to_string(), vec!["@AGENTS.md".to_string()]));
    }
    Err(format!(
        "{GEMINI} has text of its own, and this does not edit it — add a line `@AGENTS.md` \
         to it by hand"
    ))
}

/// `.vscode/mcp.json`, created holding the server; a file with servers of its own is not edited.
fn wrap_vscode_mcp(text: &str) -> Planned {
    if text.trim().is_empty() {
        return Ok((VSCODE_MCP_SCAFFOLD.to_string(), vec!["yidam".to_string()]));
    }
    if let Err(e) = vscode_config(text) {
        return Err(format!(
            "{VSCODE_MCP} is not JSON this can read ({e}), so it cannot tell whether it has a \
             `yidam` server — fix the file, or add the server under `servers` by hand"
        ));
    }
    Err(format!(
        "{VSCODE_MCP} exists without a `yidam` server, and this does not edit it — add one \
         under `servers` by hand"
    ))
}

/// The member `.agents/hooks.json` holds: a hook named `yidam`. It is the whole file
/// [`antigravity_scaffold`] writes, and what a refusal tells an owner to add.
///
/// Antigravity runs the command in `.agents/`, so it starts with `cd ..`. It wants a JSON object
/// from every hook, so a missing binary, or one too old for `--harness`, answers `{}`: that
/// injects nothing, where printing nothing would be logged as invalid output.
const ANTIGRAVITY_HOOK: &str = r#""yidam": {
    "SessionStart": [
      {
        "type": "command",
        "command": "cd .. && PATH=\".yidam/bin:$PATH\" yidam hook session-start --harness antigravity 2>/dev/null || echo '{}'; exit 0",
        "timeout": 30
      }
    ]
  }"#;

/// The text of `.agents/hooks.json`.
pub(crate) fn antigravity_scaffold() -> String {
    format!("{{\n  {ANTIGRAVITY_HOOK}\n}}\n")
}

/// Whether any named hook in Antigravity's file runs `yidam hook session-start` at SessionStart.
pub(crate) fn antigravity_has_hook(text: &str) -> bool {
    let Ok(serde_json::Value::Object(hooks)) = serde_json::from_str(text) else {
        return false;
    };
    hooks.values().any(|hook| {
        hook.get("SessionStart")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|handlers| {
                handlers.iter().any(|h| {
                    h.get("command")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|c| c.contains("yidam hook session-start"))
                })
            })
    })
}

/// `.agents/hooks.json`, created holding the hook; a file with text of its own is not edited.
fn wrap_antigravity(text: &str) -> Planned {
    if text.trim().is_empty() {
        return Ok((antigravity_scaffold(), vec!["SessionStart".to_string()]));
    }
    Err(format!(
        "{ANTIGRAVITY_HOOKS} has no SessionStart hook running `yidam hook session-start`, and \
         this does not edit it — add this member to its top-level object by hand, under another \
         name if `yidam` is taken:\n  {ANTIGRAVITY_HOOK}"
    ))
}

/// `.agents/skills/README.md`, created holding the block; a file with text of its own is not
/// edited.
fn wrap_native_skills(text: &str) -> Planned {
    if text.trim().is_empty() {
        let wrote = vec!["native-skills".to_string()];
        return Ok((native_skills::README_SCAFFOLD.to_string(), wrote));
    }
    Err(format!(
        "{} has text of its own, and this does not edit it — add this where the list belongs:\n\
         <!-- REGEN: yidam native-skills -->\n<!-- /REGEN -->",
        native_skills::README
    ))
}

/// The shell line Codex's server runs. The pin in `.yidam/bin` is ahead of `PATH`, and
/// `.local/bin` behind it, as the plugin's launcher resolves them; `YIDAM_BIN` beats all three.
const CODEX_LAUNCH: &str = "root=$(git rev-parse --show-toplevel 2>/dev/null || pwd); \
     PATH=\"$root/.yidam/bin:$PATH:$root/.local/bin\"; exec \"${YIDAM_BIN:-yidam}\" serve --mcp";

/// The table `.codex/config.toml` holds. It is the whole file [`codex_mcp_scaffold`] writes,
/// and what a refusal tells an owner to add.
pub(crate) fn codex_mcp_scaffold() -> String {
    format!(
        "[mcp_servers.yidam]\ncommand = \"sh\"\nargs = [\"-c\", '{CODEX_LAUNCH}']\n\
         env_vars = [\"YIDAM_ROOT\", \"YIDAM_BIN\", \"YIDAM_SERVE_TOOLS\"]\n"
    )
}

/// Codex's `yidam` server in this file, `None` where it declares none or does not parse.
fn codex_server(text: &str) -> Option<toml::Value> {
    let config: toml::Table = toml::from_str(text).ok()?;
    config.get("mcp_servers")?.get("yidam").cloned()
}

/// Whether the server is a bare `yidam`, which Codex resolves on `PATH`, past any pin.
pub(crate) fn codex_server_skips_the_pin(text: &str) -> bool {
    codex_server(text).is_some_and(|s| s.get("command").and_then(|c| c.as_str()) == Some("yidam"))
}

/// Whether Codex's configuration has a `yidam` server to leave alone: a `url`, or a command
/// other than a bare `yidam`. Either is a choice the owner made.
pub(crate) fn codex_has_server(text: &str) -> bool {
    codex_server(text).is_some_and(|s| {
        s.get("url").is_some() || (s.get("command").is_some() && !codex_server_skips_the_pin(text))
    })
}

/// `.codex/config.toml`, created holding the server; a file with text of its own is not edited.
fn wrap_codex_mcp(text: &str) -> Planned {
    if text.trim().is_empty() {
        return Ok((codex_mcp_scaffold(), vec!["yidam".to_string()]));
    }
    let table = codex_mcp_scaffold();
    Err(if let Err(e) = toml::from_str::<toml::Table>(text) {
        format!(
            "{CODEX_MCP} is not TOML this can read ({}) — fix it, then run this again",
            e.message()
        )
    } else if codex_server_skips_the_pin(text) {
        format!(
            "{CODEX_MCP} runs a bare `yidam`, which skips the pin in `.yidam/bin`, and this does \
             not edit it — replace its `[mcp_servers.yidam]` table, and any table under it, \
             with:\n{table}"
        )
    } else if codex_server(text).is_some() {
        format!(
            "{CODEX_MCP} has a `yidam` server with no `command` or `url`, and this does not \
             edit it — replace it with:\n{table}"
        )
    } else {
        format!("{CODEX_MCP} has no `yidam` server, and this does not edit it — add:\n{table}")
    })
}

/// `text` as it stands inside a JSON string.
fn quoted(text: &str) -> String {
    text.replace('"', "\\\"")
}

/// The text of `.codex/hooks.json`: [`settings_scaffold`], reaching the root Codex's way.
pub(crate) fn codex_scaffold() -> String {
    settings_scaffold().replace(&quoted(CLAUDE_ROOT), &quoted(CODEX_ROOT))
}

/// `.codex/hooks.json`, created holding the hooks; a file with text of its own is not edited.
fn wrap_codex(text: &str) -> Planned {
    if text.trim().is_empty() {
        let events = HOOK_EVENTS.iter().map(|(e, _)| e.to_string()).collect();
        return Ok((codex_scaffold(), events));
    }
    Err(format!(
        "{CODEX_HOOKS} does not run `yidam hook` at both SessionStart and Stop, and this does \
         not edit it — add what is missing under `hooks` by hand, from:\n{}",
        codex_scaffold()
    ))
}

/// The `timeout` the scaffold gives each hook, in seconds. The literals in [`HOOKS`] and in
/// `sadhana/root/claude-settings.json` repeat it, and a test holds all three equal.
pub(crate) const HOOK_TIMEOUT_SECS: u64 = 30;

/// The two hooks, as the value of `hooks` one level into the settings object. The scaffold's
/// `sadhana/root/claude-settings.json` holds exactly this, and a test holds the two equal.
///
/// The command names no absolute path, so the file is the same in every checkout (#1065): it
/// runs from the project root, prefers the binary `.yidam/bin` pins, and ends `exit 0` so a
/// missing or older binary is silence rather than a failed hook.
pub(crate) const HOOKS: &str = r#"{
    "SessionStart": [
      {
        "matcher": "startup|resume|clear|compact",
        "hooks": [
          {
            "type": "command",
            "command": "cd \"$CLAUDE_PROJECT_DIR\" && PATH=\".yidam/bin:$PATH\" yidam hook session-start 2>/dev/null; exit 0",
            "timeout": 30
          }
        ]
      }
    ],
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "cd \"$CLAUDE_PROJECT_DIR\" && PATH=\".yidam/bin:$PATH\" yidam hook stop 2>/dev/null; exit 0",
            "timeout": 30
          }
        ]
      }
    ]
  }"#;

/// The hook events, and the `yidam hook` argument each runs.
const HOOK_EVENTS: [(&str, &str); 2] = [("SessionStart", "session-start"), ("Stop", "stop")];

/// The settings file the scaffold ships: the hooks and nothing else.
pub(crate) fn settings_scaffold() -> String {
    format!("{{\n  \"hooks\": {HOOKS}\n}}\n")
}

/// Whether settings text runs `yidam hook <event>` under each event. Read from the parsed
/// JSON, so a command string elsewhere in the file — an allowed permission, say — is not one.
pub(crate) fn settings_has_hooks(text: &str) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    HOOK_EVENTS.iter().all(|(event, arg)| {
        let want = format!("yidam hook {arg}");
        v.pointer(&format!("/hooks/{event}"))
            .and_then(serde_json::Value::as_array)
            .is_some_and(|groups| {
                groups.iter().any(|g| {
                    g.get("hooks")
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(|hs| {
                            hs.iter().any(|h| {
                                h.get("command")
                                    .and_then(serde_json::Value::as_str)
                                    .is_some_and(|c| c.contains(&want))
                            })
                        })
                })
            })
    })
}

/// One file this reads, and what it does there.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ScaffoldFile {
    /// Repository-relative.
    pub file: String,
    /// The file already holds what the entry adds, so there is nothing to do.
    pub already: bool,
    /// What this adds: a server, a hook event, or the check a hook runs.
    pub wrapped: Vec<String>,
    /// Which hooks around a tool call this is about, for the text report.
    #[serde(skip)]
    pub(crate) tool_hooks: Option<Set>,
}

impl ScaffoldFile {
    /// Whether the migration writes this file.
    pub(crate) fn to_write(&self) -> bool {
        !self.already
    }
}

/// What was found in each file.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Scaffold {
    pub files: Vec<ScaffoldFile>,
}

impl Scaffold {
    /// Whether nothing would be written.
    pub(crate) fn nothing_to_do(&self) -> bool {
        self.files.iter().all(|f| !f.to_write())
    }
}

/// What the migration would write to one file, or why it cannot.
type Planned = Result<(String, Vec<String>), String>;

/// How one entry's file is read: whether it holds what the entry adds, and how to add it. An absent
/// file is empty text.
struct Kind {
    rel: &'static str,
    has: fn(&str) -> bool,
    wrap: fn(&str) -> Planned,
    /// Which hooks around a tool call this adds, where that is what it does.
    tool_hooks: Option<Set>,
}

/// The files, by the entry that asks for each.
const KINDS: [(Entry, Kind); 12] = [
    (
        Entry::CodexMcp,
        Kind {
            rel: CODEX_MCP,
            has: codex_has_server,
            wrap: wrap_codex_mcp,
            tool_hooks: None,
        },
    ),
    (
        Entry::Gemini,
        Kind {
            rel: GEMINI,
            has: gemini_imports_agents,
            wrap: wrap_gemini,
            tool_hooks: None,
        },
    ),
    (
        Entry::VscodeMcp,
        Kind {
            rel: VSCODE_MCP,
            has: vscode_has_server,
            wrap: wrap_vscode_mcp,
            tool_hooks: None,
        },
    ),
    (
        Entry::AntigravityHooks,
        Kind {
            rel: ANTIGRAVITY_HOOKS,
            has: antigravity_has_hook,
            wrap: wrap_antigravity,
            tool_hooks: None,
        },
    ),
    (
        Entry::CodexHooks,
        Kind {
            rel: CODEX_HOOKS,
            has: settings_has_hooks,
            wrap: wrap_codex,
            tool_hooks: None,
        },
    ),
    // After the entries that create the same three files, so a run asking for both finds them.
    (
        Entry::ClaudeGuardHooks,
        Kind {
            rel: SETTINGS,
            has: |t| Set::Guards.runs_in(t),
            wrap: |t| {
                Ok((
                    Set::Guards.add(SETTINGS, t, CLAUDE_ROOT)?,
                    Set::Guards.runs(),
                ))
            },
            tool_hooks: Some(Set::Guards),
        },
    ),
    (
        Entry::ClaudeLintHook,
        Kind {
            rel: SETTINGS,
            has: |t| Set::Lint.runs_in(t),
            wrap: |t| Ok((Set::Lint.add(SETTINGS, t, CLAUDE_ROOT)?, Set::Lint.runs())),
            tool_hooks: Some(Set::Lint),
        },
    ),
    (
        Entry::CodexGuardHooks,
        Kind {
            rel: CODEX_HOOKS,
            has: |t| Set::Guards.runs_in(t),
            wrap: |t| {
                Ok((
                    Set::Guards.add(CODEX_HOOKS, t, CODEX_ROOT)?,
                    Set::Guards.runs(),
                ))
            },
            tool_hooks: Some(Set::Guards),
        },
    ),
    (
        Entry::CodexLintHook,
        Kind {
            rel: CODEX_HOOKS,
            has: |t| Set::Lint.runs_in(t),
            wrap: |t| Ok((Set::Lint.add(CODEX_HOOKS, t, CODEX_ROOT)?, Set::Lint.runs())),
            tool_hooks: Some(Set::Lint),
        },
    ),
    (
        Entry::AntigravityGuardHooks,
        Kind {
            rel: ANTIGRAVITY_HOOKS,
            has: |t| Set::Guards.runs_in(t),
            wrap: |t| {
                Ok((
                    Set::Guards.add_antigravity(ANTIGRAVITY_HOOKS, t)?,
                    Set::Guards.runs(),
                ))
            },
            tool_hooks: Some(Set::Guards),
        },
    ),
    (
        Entry::AntigravityLintHook,
        Kind {
            rel: ANTIGRAVITY_HOOKS,
            has: |t| Set::Lint.runs_in(t),
            wrap: |t| {
                Ok((
                    Set::Lint.add_antigravity(ANTIGRAVITY_HOOKS, t)?,
                    Set::Lint.runs(),
                ))
            },
            tool_hooks: Some(Set::Lint),
        },
    ),
    (
        Entry::NativeSkills,
        Kind {
            rel: native_skills::README,
            has: native_skills::enabled,
            wrap: wrap_native_skills,
            tool_hooks: None,
        },
    ),
];

/// Every kind this run reads: the entries asked for.
fn kinds(entries: &[Entry]) -> impl Iterator<Item = &'static Kind> + '_ {
    KINDS
        .iter()
        .filter(move |(e, _)| entries.contains(e))
        .map(|(_, k)| k)
}

/// Read one file and plan what it gains. `None` for a file there is nothing to write to.
fn plan_file(root: &Path, kind: &Kind) -> (ScaffoldFile, Option<Planned>) {
    let Kind {
        rel,
        has,
        wrap,
        tool_hooks,
    } = kind;
    let mut f = ScaffoldFile {
        file: rel.to_string(),
        already: false,
        wrapped: vec![],
        tool_hooks: *tool_hooks,
    };
    let text = std::fs::read_to_string(root.join(rel)).unwrap_or_default();
    if has(&text) {
        f.already = true;
        return (f, None);
    }
    let result = wrap(&text);
    if let Ok((_, wrapped)) = &result {
        f.wrapped.clone_from(wrapped);
    }
    (f, Some(result))
}

/// Plan it. Every refusal goes in `blocked`.
pub(crate) fn plan(root: &Path, entries: &[Entry], report: &mut MigrateReport) {
    let mut files = vec![];
    for kind in kinds(entries) {
        let (f, result) = plan_file(root, kind);
        if let Some(Err(why)) = result {
            report.blocked.push(why);
        }
        files.push(f);
    }
    report.scaffold = Some(Scaffold { files });
}

/// Write it. Re-plans each file, because the plan and the apply are two reads of it.
pub(crate) fn apply(
    root: &Path,
    entries: &[Entry],
    report: &MigrateReport,
) -> anyhow::Result<Vec<String>> {
    let mut written = vec![];
    // One planned file per kind, in the order `kinds` gives: a file two entries write is there
    // twice, and its second write reads what the first left.
    let planned = report.scaffold.iter().flat_map(|s| &s.files);
    for (kind, file) in kinds(entries).zip(planned) {
        let Kind { rel, has, wrap, .. } = kind;
        if !file.to_write() {
            continue;
        }
        let path = root.join(rel);
        let text = match std::fs::read_to_string(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            read => read?,
        };
        let (out, _) = wrap(&text).map_err(anyhow::Error::msg)?;
        // If a second run would not find it there, leave the file.
        if !has(&out) {
            anyhow::bail!("what would be written into {rel} does not read back as added");
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, out)?;
        if !written.iter().any(|w| w == rel) {
            written.push(rel.to_string());
        }
    }
    Ok(written)
}

/// One line, for the report once planned: the files, each named once.
pub(crate) fn summary(entries: &[Entry]) -> String {
    let mut named = vec![];
    for rel in entries.iter().map(|e| e.rel()) {
        if !named.contains(&rel) {
            named.push(rel);
        }
    }
    named.join(", and ")
}

/// `migrate scaffold`: each entry point asked for.
pub(crate) struct Op<'a> {
    pub(crate) entries: &'a [Entry],
}

impl<'a> Migration<'a> for Op<'a> {
    fn kind(&self) -> migrate_op::Kind {
        migrate_op::Kind::Scaffold
    }
    fn summary(&self) -> String {
        // Not the files asked for: it is what the record's file is named by.
        "harness entry points".to_string()
    }
    fn changes_a_class(&self) -> bool {
        false
    }
    fn lifts(&self) -> &'static [&'static super::migrate_lifts::Lift] {
        &[]
    }
    fn restructures(&self) -> bool {
        false
    }
    fn plan(&self, at: Site<'_>, report: &mut MigrateReport) {
        plan(at.root, self.entries, report);
        report.summary = summary(self.entries);
    }
    fn goal_changes(&self, _: Site<'_>, _: &MigrateReport) -> Vec<Change<'a>> {
        vec![]
    }
    fn renames_class(&self) -> Option<(&'a str, &'a str)> {
        None
    }
    fn counted(&self, report: &MigrateReport) -> Counted {
        // It makes no edits: its unit is a file written.
        match &report.scaffold {
            Some(scaffold) => {
                let n = scaffold.files.iter().filter(|f| f.to_write()).count();
                Counted {
                    count: n,
                    unit: "file",
                    files: n,
                }
            }
            None => Counted::edits(report),
        }
    }
    // It creates a file or adds to one, which a one-for-one line edit cannot express.
    fn apply(&self, at: Site<'_>, report: &mut MigrateReport) -> anyhow::Result<()> {
        if report.scaffold.as_ref().is_none_or(|s| s.nothing_to_do()) {
            return Ok(());
        }
        let written = apply(at.root, self.entries, report)?;
        write_record(at.root, self.kind(), report, written)
    }
    // Not behind the shared refusal: its own says that nothing was written.
    fn render(report: &MigrateReport) -> String {
        render(report)
    }
}

/// The line for a file the hooks around a tool call go in, or `None` for any other.
fn tool_hooks_line(f: &ScaffoldFile) -> Option<String> {
    let set = f.tool_hooks?;
    let (file, called) = (&f.file, set.called());
    if f.already {
        return Some(format!("  {file}  already runs the {called}\n"));
    }
    let mut out = format!("  {file}  adds the {called}: {}\n", f.wrapped.join(", "));
    if f.file == CODEX_HOOKS {
        out.push_str("    Codex skips them until you review them in `/hooks`\n");
    }
    Some(out)
}

/// Each file, and what it gains.
fn render(r: &MigrateReport) -> String {
    let mut out = String::new();
    if !r.blocked.is_empty() {
        let _ = writeln!(out, "Cannot migrate — {}:", r.summary);
        for b in &r.blocked {
            let _ = writeln!(out, "  {b}");
        }
        let _ = write!(out, "\nNothing was written.");
        return out;
    }
    let Some(scaffold) = &r.scaffold else {
        return out;
    };
    if scaffold.nothing_to_do() {
        let _ = writeln!(out, "Nothing to migrate:");
    } else {
        let verb = if r.applied {
            "Migrated"
        } else {
            "Would migrate"
        };
        let _ = writeln!(out, "{verb} {}:", r.summary);
    }
    for f in &scaffold.files {
        if let Some(line) = tool_hooks_line(f) {
            out.push_str(&line);
            continue;
        }
        if f.already {
            let _ = writeln!(out, "  {}  already in place", f.file);
            continue;
        }
        let _ = writeln!(out, "  {}  creates it: {}", f.file, f.wrapped.join(", "));
        let then = match f.file.as_str() {
            CODEX_HOOKS => "Codex runs them once you trust the project and, in `/hooks`, the hooks",
            CODEX_MCP => "Codex loads it once you trust the project",
            native_skills::README => "`yidam regen native-skills` then lists the skills",
            _ => continue,
        };
        let _ = writeln!(out, "    {then}");
    }
    if scaffold.nothing_to_do() {
        return out.trim_end().to_string();
    }
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&super::to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scaffold(rel: &str) -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(rel),
        )
        .unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    /// The scaffold's settings file is the hooks this installs, byte for byte, and they run
    /// the two events `yidam hook` answers.
    #[test]
    fn the_scaffold_settings_are_the_hooks_this_installs() {
        let text = scaffold("sadhana/root/claude-settings.json");
        assert_eq!(text, settings_scaffold());
        assert!(settings_has_hooks(&text));
        // The constant `doctor`'s `hook-stop` reads is the timeout both copies write (#2217).
        let want = format!("\"timeout\": {HOOK_TIMEOUT_SECS}");
        assert_eq!(HOOKS.matches(&want).count(), HOOK_EVENTS.len());
        assert_eq!(text.matches(&want).count(), HOOK_EVENTS.len());
        for (_, arg) in HOOK_EVENTS {
            use clap::ValueEnum as _;
            assert!(
                crate::cmd::hook::HookEvent::from_str(arg, false).is_ok(),
                "`yidam hook {arg}` is not an event the binary takes"
            );
        }
    }

    /// A command naming the hook somewhere other than under its event is not the hook.
    #[test]
    fn a_hook_is_read_from_its_event() {
        let elsewhere = r#"{"permissions": {"allow": ["Bash(yidam hook session-start)", "Bash(yidam hook stop)"]}}"#;
        assert!(!settings_has_hooks(elsewhere));
        let swapped = settings_scaffold()
            .replace("hook session-start", "hook X")
            .replace("hook stop", "hook session-start")
            .replace("hook X", "hook stop");
        assert!(!settings_has_hooks(&swapped));
        // Half installed is not installed: a session briefed and never recorded, or the reverse.
        let start_only = settings_scaffold().replace("hook stop", "hook other");
        assert!(!settings_has_hooks(&start_only));
    }

    /// The two optional entry points are the scaffold's files, byte for byte, and each is
    /// recognised as installed.
    #[test]
    fn the_entry_points_are_the_scaffolds_files() {
        assert!(gemini_imports_agents(GEMINI_SCAFFOLD));
        assert!(vscode_has_server(VSCODE_MCP_SCAFFOLD));
        assert!(!gemini_imports_agents("# mine\n"));
        assert!(!vscode_has_server("{\"servers\": {}}"));
    }

    /// An entry point is created from nothing and never merged into an owner's file.
    #[test]
    fn an_entry_point_is_created_and_an_owners_file_is_refused() {
        assert_eq!(wrap_gemini("").unwrap().0, GEMINI_SCAFFOLD);
        assert_eq!(wrap_vscode_mcp("\n").unwrap().0, VSCODE_MCP_SCAFFOLD);
        assert!(wrap_gemini("# mine\n").unwrap_err().contains("by hand"));
        assert!(wrap_vscode_mcp("{}").unwrap_err().contains("by hand"));
    }

    /// VS Code's file is JSON with comments and trailing commas (#2574).
    #[test]
    fn vscode_s_mcp_file_is_read_with_comments_and_trailing_commas() {
        for has in [
            "{\n  // our servers\n  \"servers\": {\n    \"yidam\": { \"args\": [\"serve\",], },\n  }\n}\n",
            "\u{feff}{ /* a ** b */ \"servers\": { \"yidam\": {}, /* last */ } }",
            "{\"servers\": {\"yidam\": {\"url\": \"http://h/*,}\", \"q\": \"\\\"//\"}}} // end",
        ] {
            assert!(vscode_has_server(has), "{has}");
        }
        // A commented-out server is not one, and the refusal says it is missing.
        for without in [
            "{ \"servers\": {\n // \"yidam\": {}\n } }",
            "{ \"servers\": { /* \"yidam\": {} */ } }",
        ] {
            assert!(!vscode_has_server(without), "{without}");
            let why = wrap_vscode_mcp(without).unwrap_err();
            assert!(why.contains("without a `yidam` server"), "{why}");
        }
        // What VS Code would not read either is said to be unreadable.
        for broken in [
            "{ \"servers\": { \"yidam\": {} }",
            "{ \"servers\": { \"yidam\": {} } } /* open",
            "{ \"servers\": {,} }",
            "{ \"servers\": [1,,] }",
        ] {
            assert!(!vscode_has_server(broken), "{broken}");
            let why = wrap_vscode_mcp(broken).unwrap_err();
            assert!(why.contains("is not JSON this can read"), "{why}");
        }
    }

    /// What both harnesses' session-start commands run: the binary `.yidam/bin` pins.
    const PINNED_SESSION_START: &str = r#"PATH=".yidam/bin:$PATH" yidam hook session-start"#;

    /// The Antigravity file is one named hook holding a flat handler list, running the binary
    /// Claude Code's does, with the same timeout, and naming its harness.
    #[test]
    fn the_antigravity_hook_runs_what_the_claude_code_one_does() {
        let text = antigravity_scaffold();
        assert!(antigravity_has_hook(&text), "{text}");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let handler = &v["yidam"]["SessionStart"][0];
        let command = handler["command"].as_str().unwrap();
        assert!(command.contains(PINNED_SESSION_START), "{command}");
        assert!(command.contains("--harness antigravity"), "{command}");
        assert_eq!(handler["timeout"], HOOK_TIMEOUT_SECS);
        assert!(v["yidam"].get("Stop").is_none(), "{text}");
        let claude: serde_json::Value = serde_json::from_str(&settings_scaffold()).unwrap();
        let theirs = claude["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert!(theirs.contains(PINNED_SESSION_START), "{theirs}");
    }

    /// Created from nothing; an owner's file is refused with the member to add, and one that
    /// already runs the hook is installed, whatever it is named.
    #[test]
    fn antigravity_hooks_are_created_or_refused() {
        assert_eq!(wrap_antigravity("").unwrap().0, antigravity_scaffold());
        for owner in [
            "{}",
            "{\"mine\": {\"Stop\": []}}",
            "{\"yidam\": {}}",
            "{ no",
        ] {
            let why = wrap_antigravity(owner).unwrap_err();
            assert!(why.contains(ANTIGRAVITY_HOOK), "{why}");
            assert!(!antigravity_has_hook(owner), "{owner}");
        }
        let renamed = antigravity_scaffold().replace("\"yidam\": {", "\"ours\": {");
        assert!(antigravity_has_hook(&renamed));
        let stop_only = antigravity_scaffold().replace("\"SessionStart\"", "\"Stop\"");
        assert!(!antigravity_has_hook(&stop_only));
    }

    /// Codex's file is Claude Code's with another way to the root, so events, matcher, timeout
    /// and the pinned command have one spelling (#2561).
    #[test]
    fn the_codex_hooks_are_claude_code_s_reaching_the_root_from_git() {
        assert!(settings_scaffold().contains(&quoted(CLAUDE_ROOT)));
        let text = codex_scaffold();
        assert!(settings_has_hooks(&text), "{text}");
        assert!(!text.contains("CLAUDE_PROJECT_DIR"), "{text}");
        assert_eq!(
            text.replace(&quoted(CODEX_ROOT), &quoted(CLAUDE_ROOT)),
            settings_scaffold()
        );
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let command = v["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap();
        assert!(command.contains(PINNED_SESSION_START), "{command}");
    }

    #[test]
    fn codex_hooks_are_created_or_refused() {
        assert_eq!(wrap_codex("").unwrap().0, codex_scaffold());
        for owner in ["{}", "{\"hooks\": {\"Stop\": []}}", "{ no"] {
            let why = wrap_codex(owner).unwrap_err();
            assert!(why.contains(&codex_scaffold()), "{why}");
        }
    }

    #[test]
    fn codex_mcp_is_created_or_refused_with_the_table_to_add() {
        let table = codex_mcp_scaffold();
        assert_eq!(wrap_codex_mcp("").unwrap().0, table);
        assert!(codex_has_server(&table), "{table}");
        assert!(!codex_server_skips_the_pin(&table), "{table}");
        let parsed: toml::Table = toml::from_str(&table).unwrap();
        let args = parsed["mcp_servers"]["yidam"]["args"].as_array().unwrap();
        assert_eq!(args[1].as_str(), Some(CODEX_LAUNCH));

        for (owner, says) in [
            ("model = \"o\"\n", "add:"),
            ("[mcp_servers.other]\ncommand = \"x\"\n", "add:"),
            (
                "[mcp_servers.yidam]\ncommand = \"yidam\"\n",
                "skips the pin",
            ),
            (
                "mcp_servers = { yidam = { command = \"yidam\" } }\n",
                "skips the pin",
            ),
            (
                "[mcp_servers.yidam]\nenabled = false\n",
                "no `command` or `url`",
            ),
            ("[mcp_servers", "not TOML"),
        ] {
            assert!(!codex_has_server(owner), "{owner}");
            let why = wrap_codex_mcp(owner).unwrap_err();
            assert!(why.contains(says), "{owner}: {why}");
            assert!(says == "not TOML" || why.contains(&table), "{why}");
        }
        // The owner's own choice of server is left as it is.
        for owner in [
            "[mcp_servers.yidam]\nurl = \"http://127.0.0.1:8000/mcp\"\n",
            "[mcp_servers.yidam]\ncommand = \"/opt/yidam\"\n",
        ] {
            assert!(codex_has_server(owner), "{owner}");
        }
    }

    /// Only what is asked for is planned, and then written.
    #[test]
    fn an_entry_writes_its_own_file_and_no_other() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut report = MigrateReport::new(
            tmp.path(),
            tmp.path(),
            &crate::cmd::migrate::Operation::Scaffold { entries: vec![] },
        );
        plan(tmp.path(), &[Entry::Gemini, Entry::VscodeMcp], &mut report);
        let sc = report.scaffold.as_ref().unwrap();
        assert!(sc.files.iter().all(ScaffoldFile::to_write));
        let written = apply(tmp.path(), &[Entry::Gemini, Entry::VscodeMcp], &report).unwrap();
        assert_eq!(written, [GEMINI, VSCODE_MCP]);
        assert!(!tmp.path().join(SETTINGS).exists());
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(GEMINI)).unwrap(),
            GEMINI_SCAFFOLD
        );
        assert!(tmp.path().join(VSCODE_MCP).is_file());
    }
}
