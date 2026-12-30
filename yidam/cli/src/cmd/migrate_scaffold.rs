//! `yidam migrate scaffold` — the markers that let a re-vendor reach `ci.yml` and `CLAUDE.md`
//! (#1054).
//!
//! Genesis installs `.github/workflows/ci.yml` and `.claude/CLAUDE.md` from the scaffold, once.
//! `mise run yidam-vendor-update` rewrites the part of each that is yidam's, between a
//! `YIDAM:CI` or `YIDAM:CLAUDE` marker pair, and never reads the rest. A derivation made before
//! the markers existed has none, so a re-vendor reaches neither file, and a gate added upstream
//! never reaches its CI. Nine derived workflows were 225 to 715 lines behind the scaffold, one
//! of them behind the scaffold at its own pin. This installs the markers, once.
//!
//! # What goes inside the markers
//!
//! **Only what can be shown to be the template's.** In `ci.yml` that is the `privacy` and
//! `corpus` jobs, by name: they are the gate, and the jobs a domain adds or rewrites (`crates`,
//! `web`, its own) have other names. The two are moved together if something sits between them,
//! and job order means nothing to GitHub. A workflow with neither gets an **empty** region at
//! the end of `jobs:`, and the next re-vendor fills it — so a repository whose CI runs no gate
//! gets one from the pair of commands, without anybody writing YAML.
//!
//! In `CLAUDE.md` it is the run of sections from `## The short version` through the last of the
//! template's headings, which a re-vendor then replaces with the scaffold's import of
//! `AGENTS.md`. An owner's own section *between* two of the template's refuses, because
//! wrapping it would hand it to the re-vendor. An owner's section after them stays outside.
//! A `CLAUDE.md` with none of the template's headings is the owner's whole, and is left alone:
//! two of seventeen derivations wrote their own, and an empty region there would put a second
//! summary into a file that already carries one.
//!
//! Wrapped content is written as it is. The re-vendor replaces it, and the diff it leaves is
//! where an owner sees a step they had added inside a gate job. The report says so up front.
//!
//! # The loop's hooks
//!
//! A third file is not a region (#1444). `.claude/settings.json` gets the two `yidam hook`
//! entries that hand a session `cycle --brief` and tell the person what each turn moved. JSON
//! has no comments to hang a marker on, and a re-vendor has nothing to update there: the hook
//! is one command line, and what it does is the binary's. So this installs them once, and that
//! is all.
//!
//! **Written as text, not re-serialized.** The entries go in right after the object's opening
//! brace and every other byte stays as the owner wrote it; the result is parsed back and must
//! equal the original plus `hooks`, or nothing is written. A settings file that already
//! declares `hooks` is refused, saying what to add: merging into an owner's own hooks is a
//! judgment this does not make. An absent file is created holding only the hooks.

//!
//! # Other harnesses' entry points (#2232)
//!
//! Codex, Cursor and Copilot read `AGENTS.md` themselves. Gemini CLI reads `GEMINI.md` unless
//! its `context.fileName` is set, and VS Code reads MCP servers from `.vscode/mcp.json`. Each
//! is **asked for** with `--entry`, and nothing here writes one unasked: a repository that
//! never names one sees the same plan it saw before. `GEMINI.md` is one line, `@AGENTS.md`,
//! which Gemini CLI's memory import resolves, so `AGENTS.md` stays the one copy and a re-vendor
//! has nothing to update in it. A file the owner already wrote is refused with what to add, as
//! `hooks` is: this does not edit an owner's own.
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
use super::migrate::{file_eol, settle_ends, MigrateReport};
use super::migrate_op::{self, Counted, Migration, Site};
use super::migrate_tool_hooks::{Set, CLAUDE_ROOT, CODEX_ROOT};
use super::native_skills;
use super::rename::{join_lines, split_lines};
use super::rename_filters::Change;
use std::fmt::Write as _;

/// The workflow, relative to the repository root.
pub(crate) const CI: &str = ".github/workflows/ci.yml";

/// The agent instructions, relative to the repository root.
pub(crate) const CLAUDE: &str = ".claude/CLAUDE.md";

/// The directory whose presence says Claude Code is the harness here.
pub(crate) const HARNESS_DIR: &str = ".claude";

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

/// Add the hooks to settings text, or say why not. Empty text is an absent file.
fn wrap_settings(text: &str) -> Planned {
    let events = || HOOK_EVENTS.iter().map(|(e, _)| e.to_string()).collect();
    if text.trim().is_empty() {
        return Ok((settings_scaffold(), events()));
    }
    let parsed: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| format!("{SETTINGS} is not JSON ({e}), so no hook is added to it"))?;
    let Some(obj) = parsed.as_object() else {
        return Err(format!(
            "{SETTINGS} is not a JSON object, so no hook is added to it"
        ));
    };
    if obj.contains_key("hooks") {
        return Err(format!(
            "{SETTINGS} declares its own `hooks`, and this does not merge into them — add a \
             SessionStart and a Stop hook running `yidam hook session-start` and `yidam hook \
             stop` by hand, as `sadhana/root/claude-settings.json` does"
        ));
    }
    let out = if obj.is_empty() {
        settings_scaffold()
    } else {
        let brace = text.find('{').unwrap_or(0);
        format!(
            "{}{{\n  \"hooks\": {HOOKS},{}",
            &text[..brace],
            &text[brace + 1..]
        )
    };
    // The point is that nothing else moved: parse it back and compare.
    let mut back: serde_json::Value = serde_json::from_str(&out)
        .map_err(|e| format!("{SETTINGS}: adding the hooks would not parse ({e})"))?;
    back.as_object_mut().map(|o| o.remove("hooks"));
    if back != parsed {
        return Err(format!(
            "{SETTINGS}: adding the hooks would change something else, so nothing is written"
        ));
    }
    Ok((out, events()))
}

/// The region tokens, as the scaffold and `yidam-vendor-update` spell them.
const CI_OPEN: &str = "<!-- YIDAM:CI -->";
const CI_CLOSE: &str = "<!-- /YIDAM:CI -->";
const CLAUDE_OPEN: &str = "<!-- YIDAM:CLAUDE -->";
const CLAUDE_CLOSE: &str = "<!-- /YIDAM:CLAUDE -->";

/// The jobs that are yidam's, in the order the scaffold writes them.
pub(crate) const GATE_JOBS: &[&str] = &["privacy", "corpus"];

/// The template's `CLAUDE.md` headings, as every derivation made before the region existed
/// carries them. The first is where the region starts.
///
/// The scaffold no longer writes them: its region is now one import of `AGENTS.md`. They stay
/// because they are what tells a template `CLAUDE.md` from an owner's in a repository that has
/// never been migrated, and those files do not change because the scaffold did.
const TEMPLATE_HEADINGS: &[&str] = &[
    "## The short version",
    "## Before writing",
    "## Before committing",
];

/// One file the migration reads, and what it does there.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ScaffoldFile {
    /// Repository-relative.
    pub file: String,
    /// The file already carries its region, so there is nothing to do.
    pub already: bool,
    /// The file does not exist, so there is nothing to mark.
    pub absent: bool,
    /// The file carries none of the template's content, so none of it is the re-vendor's.
    pub owned: bool,
    /// What goes inside the new region: job names, or headings. Empty for an empty region.
    pub wrapped: Vec<String>,
    /// Which hooks around a tool call this is about, for the text report.
    #[serde(skip)]
    pub(crate) tool_hooks: Option<Set>,
}

impl ScaffoldFile {
    /// Whether the migration writes this file.
    pub(crate) fn to_write(&self) -> bool {
        !(self.already || self.absent || self.owned)
    }
}

/// What the migration found in both files.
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

/// Whether a line is the marker `token`: after indentation and a YAML comment's `#`, it opens
/// with the token. The same rule `yidam-vendor-update`'s splice applies, so the two agree on
/// what a marker is.
fn marks(line: &str, token: &str) -> bool {
    line.trim_start_matches(|c: char| c.is_whitespace() || c == '#')
        .starts_with(token)
}

/// Whether `text` carries an opening and, after it, a closing marker.
fn has_region(text: &str, open: &str, close: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .position(|l| marks(l, open))
        .is_some_and(|i| lines[i + 1..].iter().any(|l| marks(l, close)))
}

/// Whether `ci.yml`'s text carries the region a re-vendor rewrites.
pub(crate) fn ci_has_region(text: &str) -> bool {
    has_region(text, CI_OPEN, CI_CLOSE)
}

/// Whether `CLAUDE.md`'s text carries the region a re-vendor rewrites.
pub(crate) fn claude_has_region(text: &str) -> bool {
    has_region(text, CLAUDE_OPEN, CLAUDE_CLOSE)
}

/// Whether a `CLAUDE.md` carries any of the template's sections. One that does not is the
/// owner's, and neither this migration nor `doctor` asks it for a region.
pub(crate) fn claude_is_template(text: &str) -> bool {
    text.lines()
        .any(|l| TEMPLATE_HEADINGS.contains(&l.trim_end()))
}

/// A job under `jobs:`: its name, and the lines it spans, leading comments included.
#[derive(Debug, PartialEq, Eq)]
struct Job {
    name: String,
    start: usize,
    end: usize,
}

/// The jobs in a workflow, and the line one past the end of `jobs:`.
///
/// A job is a two-space key under a top-level `jobs:`. It owns the comment lines directly above
/// it, since that is where the scaffold explains each one, and runs to the next job's comments
/// or key. Blank lines between jobs belong to the job above.
fn jobs(lines: &[&str]) -> Result<(Vec<Job>, usize), String> {
    let Some(top) = lines.iter().position(|l| l.trim_end() == "jobs:") else {
        return Err(format!("{CI} has no top-level `jobs:`"));
    };
    let mut end = lines.len();
    let mut keys: Vec<(usize, String)> = vec![];
    for (i, line) in lines.iter().enumerate().skip(top + 1) {
        if !line.is_empty() && !line.starts_with(' ') && !line.starts_with('#') {
            end = i;
            break;
        }
        if let Some(rest) = line.strip_prefix("  ") {
            if rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                if let Some((name, _)) = rest.split_once(':') {
                    keys.push((i, name.trim().to_string()));
                }
            }
        }
    }
    // Leave trailing blank lines outside the last job, so an insertion lands after its content.
    while end > top + 1 && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    let mut out = vec![];
    for (k, (at, name)) in keys.iter().enumerate() {
        let mut start = *at;
        while start > top + 1 && lines[start - 1].trim_start().starts_with('#') {
            start -= 1;
        }
        out.push(Job {
            name: name.clone(),
            start,
            end: 0,
        });
        if k > 0 {
            out[k - 1].end = start;
        }
    }
    if let Some(last) = out.last_mut() {
        last.end = end;
    }
    Ok((out, end))
}

/// The workflow with its gate jobs inside the region, and which jobs went in.
fn wrap_ci(text: &str) -> Result<(String, Vec<String>), String> {
    let split = split_lines(text);
    let eol = file_eol(&split);
    let lines: Vec<&str> = split.iter().map(|(l, _)| l.as_str()).collect();
    let (all, end) = jobs(&lines)?;
    let gates: Vec<&Job> = GATE_JOBS
        .iter()
        .filter_map(|g| all.iter().find(|j| j.name == *g))
        .collect();
    // Each line carries the ending it had; the lines this adds take the file's.
    let mut region: Vec<(String, &'static str)> = vec![];
    let open =
        format!("  # {CI_OPEN} placed by `yidam migrate scaffold`; the next re-vendor fills it");
    let close = format!("  # {CI_CLOSE}");
    region.push((open, eol));
    for job in &gates {
        let mut body = &split[job.start..job.end];
        while body.last().is_some_and(|(l, _)| l.trim().is_empty()) {
            body = &body[..body.len() - 1];
        }
        region.extend_from_slice(body);
    }
    region.push((close, eol));

    let at = gates.iter().map(|j| j.start).min().unwrap_or(end);
    let mut out: Vec<(String, &'static str)> = vec![];
    for (i, line) in split.iter().enumerate() {
        if i == at {
            if gates.is_empty() {
                // An empty region at the end of `jobs:`, separated from the job above it.
                out.push((String::new(), eol));
                out.extend_from_slice(&region);
            } else {
                out.extend_from_slice(&region);
                out.push((String::new(), eol));
            }
        }
        if gates.iter().any(|j| (j.start..j.end).contains(&i)) {
            continue;
        }
        out.push(line.clone());
    }
    if at == lines.len() {
        out.push((String::new(), eol));
        out.extend_from_slice(&region);
    }
    settle_ends(&mut out, eol, true);
    Ok((
        join_lines(&out),
        gates.iter().map(|j| j.name.clone()).collect(),
    ))
}

/// `CLAUDE.md` with the template's sections inside the region, and which headings went in.
fn wrap_claude(text: &str) -> Result<(String, Vec<String>), String> {
    let split = split_lines(text);
    let eol = file_eol(&split);
    let lines: Vec<&str> = split.iter().map(|(l, _)| l.as_str()).collect();
    let headings: Vec<(usize, &str)> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("## "))
        .map(|(i, l)| (i, l.trim_end()))
        .collect();
    let Some(first) = headings
        .iter()
        .position(|(_, h)| *h == TEMPLATE_HEADINGS[0])
    else {
        // Some of the template's sections but not the first: the region's start is a guess.
        return Err(format!(
            "{CLAUDE} has none of the template's `{}` heading to start the region at. Put \
             `{CLAUDE_OPEN}` and `{CLAUDE_CLOSE}` on lines of their own around the part that \
             is the template's, and the next re-vendor replaces it",
            TEMPLATE_HEADINGS[0]
        ));
    };
    let last = headings
        .iter()
        .rposition(|(_, h)| TEMPLATE_HEADINGS.contains(h))
        // `first` is one, so the search never comes back empty.
        .unwrap_or(first);
    if let Some((i, h)) = headings[first..=last]
        .iter()
        .find(|(_, h)| !TEMPLATE_HEADINGS.contains(h))
    {
        return Err(format!(
            "{CLAUDE}:{} `{h}` sits between the template's sections, and wrapping it would \
             hand it to the re-vendor. Move it above `{}` or below `{}`, then run this again",
            i + 1,
            TEMPLATE_HEADINGS[0],
            headings[last].1
        ));
    }
    let start = headings[first].0;
    let mut end = headings.get(last + 1).map_or(lines.len(), |(i, _)| *i);
    while end > start && lines[end - 1].trim().is_empty() {
        end -= 1;
    }
    // Each line keeps the ending it had; the lines this adds take the file's.
    let added = |l: &str| (l.to_string(), eol);
    let mut out: Vec<(String, &'static str)> = vec![];
    out.extend_from_slice(&split[..start]);
    out.push(added(CLAUDE_OPEN));
    out.push(added(""));
    out.extend_from_slice(&split[start..end]);
    out.push(added(""));
    out.push(added(CLAUDE_CLOSE));
    if end < lines.len() {
        out.push(added(""));
        let mut rest = &split[end..];
        while rest.first().is_some_and(|(l, _)| l.trim().is_empty()) {
            rest = &rest[1..];
        }
        out.extend_from_slice(rest);
    }
    settle_ends(&mut out, eol, true);
    let s = join_lines(&out);
    let wrapped = headings[first..=last]
        .iter()
        .map(|(_, h)| h.to_string())
        .collect();
    Ok((s, wrapped))
}

/// What the migration would write to one file, or why it cannot.
type Planned = Result<(String, Vec<String>), String>;

/// How one file is read: whether it carries its region, whether any of it is the template's,
/// and how to wrap it.
struct Kind {
    rel: &'static str,
    has: fn(&str) -> bool,
    template: fn(&str) -> bool,
    wrap: fn(&str) -> Planned,
    /// An absent file is planned as empty text, which `wrap` creates, rather than skipped.
    create: bool,
    /// Which hooks around a tool call this adds, where that is what it does.
    tool_hooks: Option<Set>,
}

/// The three files, in the order the report lists them. Every workflow is the template's to
/// mark: one with no gate job is the case an empty region exists for. Every settings file is
/// the template's to add hooks to, and an absent one is created.
const KINDS: [Kind; 3] = [
    Kind {
        rel: CI,
        has: ci_has_region,
        template: |_| true,
        wrap: wrap_ci,
        create: false,
        tool_hooks: None,
    },
    Kind {
        rel: CLAUDE,
        has: claude_has_region,
        template: claude_is_template,
        wrap: wrap_claude,
        create: false,
        tool_hooks: None,
    },
    Kind {
        rel: SETTINGS,
        has: settings_has_hooks,
        template: |_| true,
        wrap: wrap_settings,
        create: true,
        tool_hooks: None,
    },
];

/// The optional files, by the entry that asks for each.
const OPTIONAL: [(Entry, Kind); 12] = [
    (
        Entry::CodexMcp,
        Kind {
            rel: CODEX_MCP,
            has: codex_has_server,
            template: |_| true,
            wrap: wrap_codex_mcp,
            create: true,
            tool_hooks: None,
        },
    ),
    (
        Entry::Gemini,
        Kind {
            rel: GEMINI,
            has: gemini_imports_agents,
            template: |_| true,
            wrap: wrap_gemini,
            create: true,
            tool_hooks: None,
        },
    ),
    (
        Entry::VscodeMcp,
        Kind {
            rel: VSCODE_MCP,
            has: vscode_has_server,
            template: |_| true,
            wrap: wrap_vscode_mcp,
            create: true,
            tool_hooks: None,
        },
    ),
    (
        Entry::AntigravityHooks,
        Kind {
            rel: ANTIGRAVITY_HOOKS,
            has: antigravity_has_hook,
            template: |_| true,
            wrap: wrap_antigravity,
            create: true,
            tool_hooks: None,
        },
    ),
    (
        Entry::CodexHooks,
        Kind {
            rel: CODEX_HOOKS,
            has: settings_has_hooks,
            template: |_| true,
            wrap: wrap_codex,
            create: true,
            tool_hooks: None,
        },
    ),
    // After the entries that create the same three files, so a run asking for both finds them.
    (
        Entry::ClaudeGuardHooks,
        Kind {
            rel: SETTINGS,
            has: |t| Set::Guards.runs_in(t),
            template: |_| true,
            wrap: |t| {
                Ok((
                    Set::Guards.add(SETTINGS, t, CLAUDE_ROOT)?,
                    Set::Guards.runs(),
                ))
            },
            create: true,
            tool_hooks: Some(Set::Guards),
        },
    ),
    (
        Entry::ClaudeLintHook,
        Kind {
            rel: SETTINGS,
            has: |t| Set::Lint.runs_in(t),
            template: |_| true,
            wrap: |t| Ok((Set::Lint.add(SETTINGS, t, CLAUDE_ROOT)?, Set::Lint.runs())),
            create: true,
            tool_hooks: Some(Set::Lint),
        },
    ),
    (
        Entry::CodexGuardHooks,
        Kind {
            rel: CODEX_HOOKS,
            has: |t| Set::Guards.runs_in(t),
            template: |_| true,
            wrap: |t| {
                Ok((
                    Set::Guards.add(CODEX_HOOKS, t, CODEX_ROOT)?,
                    Set::Guards.runs(),
                ))
            },
            create: true,
            tool_hooks: Some(Set::Guards),
        },
    ),
    (
        Entry::CodexLintHook,
        Kind {
            rel: CODEX_HOOKS,
            has: |t| Set::Lint.runs_in(t),
            template: |_| true,
            wrap: |t| Ok((Set::Lint.add(CODEX_HOOKS, t, CODEX_ROOT)?, Set::Lint.runs())),
            create: true,
            tool_hooks: Some(Set::Lint),
        },
    ),
    (
        Entry::AntigravityGuardHooks,
        Kind {
            rel: ANTIGRAVITY_HOOKS,
            has: |t| Set::Guards.runs_in(t),
            template: |_| true,
            wrap: |t| {
                Ok((
                    Set::Guards.add_antigravity(ANTIGRAVITY_HOOKS, t)?,
                    Set::Guards.runs(),
                ))
            },
            create: true,
            tool_hooks: Some(Set::Guards),
        },
    ),
    (
        Entry::AntigravityLintHook,
        Kind {
            rel: ANTIGRAVITY_HOOKS,
            has: |t| Set::Lint.runs_in(t),
            template: |_| true,
            wrap: |t| {
                Ok((
                    Set::Lint.add_antigravity(ANTIGRAVITY_HOOKS, t)?,
                    Set::Lint.runs(),
                ))
            },
            create: true,
            tool_hooks: Some(Set::Lint),
        },
    ),
    (
        Entry::NativeSkills,
        Kind {
            rel: native_skills::README,
            has: native_skills::enabled,
            template: |_| true,
            wrap: wrap_native_skills,
            create: true,
            tool_hooks: None,
        },
    ),
];

/// Every kind this run reads: the three always, and the optional ones asked for.
fn kinds(entries: &[Entry]) -> impl Iterator<Item = &'static Kind> + '_ {
    KINDS.iter().chain(
        OPTIONAL
            .iter()
            .filter(move |(e, _)| entries.contains(e))
            .map(|(_, k)| k),
    )
}

/// Read one file and plan its region. `None` for a file there is nothing to write to.
fn plan_file(root: &Path, kind: &Kind) -> (ScaffoldFile, Option<Planned>) {
    let Kind {
        rel,
        has,
        template,
        wrap,
        create,
        tool_hooks,
    } = kind;
    let mut f = ScaffoldFile {
        file: rel.to_string(),
        already: false,
        absent: false,
        owned: false,
        wrapped: vec![],
        tool_hooks: *tool_hooks,
    };
    let text = match std::fs::read_to_string(root.join(rel)) {
        Ok(t) => t,
        Err(_) if *create => String::new(),
        Err(_) => {
            f.absent = true;
            return (f, None);
        }
    };
    if has(&text) {
        f.already = true;
        return (f, None);
    }
    if !template(&text) {
        f.owned = true;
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

/// Write it. Re-plans each file, for the reason `migrate routes` re-locates its list: the plan
/// and the apply are two reads of the same file.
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
        let Kind {
            rel,
            has,
            wrap,
            create,
            ..
        } = kind;
        if !file.to_write() {
            continue;
        }
        let path = root.join(rel);
        let text = match std::fs::read_to_string(&path) {
            Err(e) if *create && e.kind() == std::io::ErrorKind::NotFound => String::new(),
            read => read?,
        };
        let (out, _) = wrap(&text).map_err(anyhow::Error::msg)?;
        // The point is that the re-vendor finds the region. If it would not, leave the file.
        if !has(&out) {
            anyhow::bail!("the region written into {rel} is not one a re-vendor would find");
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

/// One line, for the report once planned.
pub(crate) fn summary(entries: &[Entry]) -> String {
    let mut out = "ci.yml and CLAUDE.md regions a re-vendor updates, and the loop's hooks in \
                   .claude/settings.json"
        .to_string();
    let mut named = vec![];
    for rel in entries.iter().map(|e| e.rel()) {
        // The settings are in the sentence already.
        if rel != SETTINGS && !named.contains(&rel) {
            named.push(rel);
            out.push_str(", and ");
            out.push_str(rel);
        }
    }
    out
}

/// `migrate scaffold`: the regions a re-vendor rewrites, the loop's hooks, and each entry point
/// asked for.
pub(crate) struct Op<'a> {
    pub(crate) entries: &'a [Entry],
}

impl<'a> Migration<'a> for Op<'a> {
    fn kind(&self) -> migrate_op::Kind {
        migrate_op::Kind::Scaffold
    }
    fn summary(&self) -> String {
        // A stable form that does not begin with the operation's own name, for the reason
        // `migrate references` gives.
        "ci.yml and CLAUDE.md regions a re-vendor updates, and the loop's \
         hooks in .claude/settings.json"
            .to_string()
    }
    fn changes_a_class(&self) -> bool {
        false
    }
    fn lifts(&self) -> &'static [&'static super::migrate_lifts::Lift] {
        &[
            &super::migrate_lifts::SCAFFOLD_REGIONS,
            &super::migrate_lifts::SCAFFOLD_HOOKS,
        ]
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
        // It makes no edits: its unit is a file given a region.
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
    // It wraps a span of lines in markers, and may move one, which a one-for-one line edit
    // cannot express.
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

/// A scaffold migration: each file, and what its region takes in.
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
        // Not a region: an entry point is created once, and a re-vendor never touches it.
        if f.file == GEMINI
            || f.file == VSCODE_MCP
            || f.file == ANTIGRAVITY_HOOKS
            || f.file == CODEX_HOOKS
            || f.file == CODEX_MCP
            || f.file == super::native_skills::README
        {
            if f.already {
                let _ = writeln!(out, "  {}  already in place", f.file);
            } else {
                let _ = writeln!(out, "  {}  creates it: {}", f.file, f.wrapped.join(", "));
                if f.file == CODEX_HOOKS {
                    let _ = writeln!(
                        out,
                        "    Codex runs them once you trust the project and, in `/hooks`, the hooks"
                    );
                }
                if f.file == CODEX_MCP {
                    let _ = writeln!(out, "    Codex loads it once you trust the project");
                }
                if f.file == super::native_skills::README {
                    let _ = writeln!(out, "    `yidam regen native-skills` then lists the skills");
                }
            }
            continue;
        }
        // Not a region: the hooks are installed once and a re-vendor never touches them.
        if f.file == SETTINGS {
            if f.already {
                let _ = writeln!(out, "  {}  already runs the loop's hooks", f.file);
            } else {
                let _ = writeln!(
                    out,
                    "  {}  adds the loop's hooks: {}",
                    f.file,
                    f.wrapped.join(", ")
                );
            }
            continue;
        }
        if f.absent {
            let _ = writeln!(out, "  {}  absent, so there is nothing to mark", f.file);
        } else if f.already {
            let _ = writeln!(out, "  {}  already carries its region", f.file);
        } else if f.owned {
            let _ = writeln!(
                out,
                "  {}  carries none of the template's sections, so none of it is the re-vendor's",
                f.file
            );
        } else if f.wrapped.is_empty() {
            let _ = writeln!(
                out,
                "  {}  an empty region, which the next re-vendor fills with the corpus gate",
                f.file
            );
        } else {
            let _ = writeln!(
                out,
                "  {}  the region takes in: {}",
                f.file,
                f.wrapped.join(", ")
            );
        }
    }
    if scaffold.nothing_to_do() {
        return out.trim_end().to_string();
    }
    let _ = write!(
        out,
        "\nEverything inside a region is replaced by the scaffold's at the next \
         `mise run yidam-vendor-update`, so a step added inside one of those jobs or sections \
         shows up in that diff as removed. Move it to a job or section of its own, outside.\n"
    );
    if !r.record.is_empty() {
        let _ = write!(out, "\nrecord: {}", r.record);
    }
    out.push_str(&super::to_stage::render(&r.to_stage, &r.commit_subject));
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A workflow from before the regions: `detect` between the two gate jobs, an owner's job
    /// at each end.
    const OLD_CI: &str = "\
name: ci
on: [push]

jobs:
  ours:
    runs-on: ubuntu-latest

  # The privacy job's explanation.
  privacy:
    runs-on: ubuntu-latest

  detect:
    runs-on: ubuntu-latest

  corpus:
    steps:
      - run: yidam graph-check

  web:
    needs: detect
";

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

    /// An absent or empty settings file becomes the scaffold's; one with keys of its own keeps
    /// every byte of them.
    #[test]
    fn hooks_are_added_and_nothing_else_moves() {
        for empty in ["", "{}", "{ }\n"] {
            let (out, events) = wrap_settings(empty).unwrap();
            assert_eq!(out, settings_scaffold(), "{empty:?}");
            assert_eq!(events, ["SessionStart", "Stop"]);
        }
        let owner =
            "{\n  \"permissions\": {\n    \"allow\": [\"Bash(ls)\"]\n  },\n  \"zz\": 1\n}\n";
        let (out, _) = wrap_settings(owner).unwrap();
        assert!(settings_has_hooks(&out), "{out}");
        assert!(
            out.ends_with(&owner[1..]),
            "the owner's bytes moved:\n{out}"
        );
        // Idempotent through `has`: the plan does not wrap a file that already has them.
        assert!(!settings_has_hooks(owner));
    }

    /// An owner's own hooks are not merged into, and neither is a file that is not an object.
    #[test]
    fn settings_with_their_own_hooks_or_no_object_are_refused() {
        let why = wrap_settings("{\"hooks\": {\"Stop\": []}}").unwrap_err();
        assert!(why.contains("by hand"), "{why}");
        assert!(wrap_settings("[]").is_err());
        assert!(wrap_settings("{ not json").is_err());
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

    /// Nothing optional is planned, or written, unless asked for: a repository that names no
    /// `--entry` sees the three files it always saw.
    #[test]
    fn no_entry_means_no_entry_point() {
        let tmp = tempfile::TempDir::new().unwrap();
        let mut report = MigrateReport::new(
            tmp.path(),
            tmp.path(),
            &crate::cmd::migrate::Operation::Scaffold { entries: vec![] },
        );
        plan(tmp.path(), &[], &mut report);
        let files: Vec<_> = report
            .scaffold
            .unwrap()
            .files
            .into_iter()
            .map(|f| f.file)
            .collect();
        assert_eq!(files, [CI, CLAUDE, SETTINGS]);

        let mut report = MigrateReport::new(
            tmp.path(),
            tmp.path(),
            &crate::cmd::migrate::Operation::Scaffold { entries: vec![] },
        );
        plan(tmp.path(), &[Entry::Gemini, Entry::VscodeMcp], &mut report);
        let sc = report.scaffold.as_ref().unwrap();
        assert!(sc.files.iter().any(|f| f.file == GEMINI && f.to_write()));
        assert!(sc
            .files
            .iter()
            .any(|f| f.file == VSCODE_MCP && f.to_write()));
        let written = apply(tmp.path(), &[Entry::Gemini, Entry::VscodeMcp], &report).unwrap();
        assert!(written.contains(&GEMINI.to_string()), "{written:?}");
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(GEMINI)).unwrap(),
            GEMINI_SCAFFOLD
        );
        assert!(tmp.path().join(VSCODE_MCP).is_file());
    }

    #[test]
    fn the_scaffold_carries_both_regions_in_the_spelling_this_reads() {
        assert!(ci_has_region(&scaffold("sadhana/github/workflows/ci.yml")));
        assert!(claude_has_region(&scaffold("sadhana/root/CLAUDE.md")));
    }

    /// The region the scaffold carries is exactly the gate jobs, in this module's order. A job
    /// added to it upstream is one a migration would leave outside, as the owner's.
    #[test]
    fn the_scaffold_region_holds_the_gate_jobs_and_no_others() {
        let text = scaffold("sadhana/github/workflows/ci.yml");
        let lines: Vec<&str> = text.lines().collect();
        let (all, _) = jobs(&lines).unwrap();
        let open = lines.iter().position(|l| marks(l, CI_OPEN)).unwrap();
        let close = lines.iter().position(|l| marks(l, CI_CLOSE)).unwrap();
        let inside: Vec<&str> = all
            .iter()
            .filter(|j| {
                let key = j.start
                    + lines[j.start..]
                        .iter()
                        .position(|l| !l.trim_start().starts_with('#'))
                        .unwrap();
                key > open && key < close
            })
            .map(|j| j.name.as_str())
            .collect();
        assert_eq!(inside, GATE_JOBS);
    }

    /// The region a re-vendor writes is the import of `AGENTS.md`, so a derivation keeps one
    /// working contract and `CLAUDE.md` cannot drift from it.
    #[test]
    fn the_scaffold_claude_region_imports_agents_md() {
        let text = scaffold("sadhana/root/CLAUDE.md");
        let open = text.find(CLAUDE_OPEN).unwrap();
        let close = text.find(CLAUDE_CLOSE).unwrap();
        let region = &text[open..close];
        assert!(
            region.lines().any(|l| l.trim() == "@../AGENTS.md"),
            "the scaffold's CLAUDE.md region does not import AGENTS.md:\n{region}"
        );
        assert!(
            !TEMPLATE_HEADINGS.iter().any(|h| region.contains(h)),
            "the scaffold's CLAUDE.md region carries a section of its own again:\n{region}"
        );
    }

    /// The headings name something real: the template `CLAUDE.md` an unmigrated derivation
    /// still has, kept as a fixture because the scaffold stopped writing it. The first opens
    /// the run, which is where [`wrap_claude`] starts the region.
    #[test]
    fn the_template_headings_are_the_pre_region_template_s() {
        let text = scaffold("yidam/cli/tests/fixtures/scaffold/claude-before-regions.md");
        let at: Vec<usize> = TEMPLATE_HEADINGS
            .iter()
            .map(|h| {
                text.find(h)
                    .unwrap_or_else(|| panic!("the pre-region template has no `{h}`"))
            })
            .collect();
        assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");
        assert!(claude_is_template(&text));
        assert!(!claude_has_region(&text));
    }

    /// `yidam-vendor-update` stays quiet about a `CLAUDE.md` with none of these headings, by a
    /// regex of its own. A heading added here and not there sends an owner to a migration
    /// that has nothing to do, or the other way round.
    #[test]
    fn the_re_vendor_reads_the_same_template_headings() {
        let task = scaffold("mise.yidam.toml");
        let line = task
            .lines()
            .find(|l| l.starts_with("splice_region .claude/CLAUDE.md"))
            .expect("the task splices CLAUDE.md");
        let alternation = line
            .split_once("'^## (")
            .and_then(|(_, r)| r.split_once(')'))
            .map(|(a, _)| a)
            .unwrap_or_else(|| panic!("no heading alternation in: {line}"));
        let theirs: Vec<String> = alternation.split('|').map(|h| format!("## {h}")).collect();
        assert_eq!(theirs, TEMPLATE_HEADINGS);
    }

    #[test]
    fn the_gate_jobs_move_together_and_nothing_else_moves() {
        let (out, wrapped) = wrap_ci(OLD_CI).unwrap();
        assert_eq!(wrapped, ["privacy", "corpus"]);
        assert!(ci_has_region(&out));
        let open = out.find(CI_OPEN).unwrap();
        let close = out.find(CI_CLOSE).unwrap();
        let region = &out[open..close];
        assert!(
            region.contains("# The privacy job's explanation.\n  privacy:"),
            "{out}"
        );
        assert!(region.contains("yidam graph-check"), "{out}");
        assert!(!region.contains("detect:"), "{out}");
        assert!(
            out.starts_with("name: ci\non: [push]\n\njobs:\n  ours:\n"),
            "{out}"
        );
        assert!(
            out[close..].contains("detect:") && out[close..].contains("web:"),
            "{out}"
        );
        assert_eq!(out.matches("corpus:").count(), 1, "{out}");
        assert_eq!(out.matches("privacy:").count(), 1, "{out}");
    }

    #[test]
    fn a_workflow_with_no_gate_gets_an_empty_region_at_the_end_of_jobs() {
        let text = "name: ci\njobs:\n  rust:\n    runs-on: x\n\n  deploy:\n    runs-on: y\n";
        let (out, wrapped) = wrap_ci(text).unwrap();
        assert!(wrapped.is_empty());
        assert!(
            out.ends_with("  deploy:\n    runs-on: y\n\n  # <!-- YIDAM:CI --> placed by `yidam migrate scaffold`; the next re-vendor fills it\n  # <!-- /YIDAM:CI -->\n"),
            "{out}"
        );

        // `jobs:` followed by another top-level key: the region goes before that key.
        let text = "jobs:\n  rust:\n    runs-on: x\n\nenv:\n  A: b\n";
        let (out, _) = wrap_ci(text).unwrap();
        let close = out.find(CI_CLOSE).unwrap();
        assert!(
            out.find("runs-on: x").unwrap() < close && close < out.find("env:").unwrap(),
            "{out}"
        );
    }

    #[test]
    fn a_workflow_with_no_jobs_key_is_refused() {
        assert!(wrap_ci("name: ci\n").unwrap_err().contains("jobs:"));
    }

    const OLD_CLAUDE: &str = "\
# Working in this repository

This repository studies rivers.

## The short version

- a

## Before committing

- b

## Ours

Domain notes.
";

    #[test]
    fn the_template_sections_are_wrapped_and_the_owner_s_are_not() {
        let (out, wrapped) = wrap_claude(OLD_CLAUDE).unwrap();
        assert_eq!(wrapped, ["## The short version", "## Before committing"]);
        assert!(claude_has_region(&out));
        assert!(out.starts_with("# Working in this repository\n\nThis repository studies rivers.\n\n<!-- YIDAM:CLAUDE -->\n\n## The short version\n"), "{out}");
        assert!(
            out.contains("- b\n\n<!-- /YIDAM:CLAUDE -->\n\n## Ours\n\nDomain notes.\n"),
            "{out}"
        );
    }

    #[test]
    fn an_owner_section_between_template_sections_is_refused() {
        let text = OLD_CLAUDE.replace(
            "## Before committing",
            "## Ours first\n\nx\n\n## Before committing",
        );
        let why = wrap_claude(&text).unwrap_err();
        assert!(
            why.contains("`## Ours first`") && why.contains("between"),
            "{why}"
        );
    }

    #[test]
    fn a_claude_md_with_no_template_heading_is_the_owner_s() {
        assert!(!claude_is_template("# Hi\n\n## Ours\n"));
        assert!(claude_is_template(OLD_CLAUDE));
        // Some of the template's sections, but not the one the region starts at.
        let text = OLD_CLAUDE.replace("## The short version", "## Ours first");
        assert!(wrap_claude(&text)
            .unwrap_err()
            .contains("The short version"));
    }

    #[test]
    fn a_marker_in_a_yaml_comment_or_on_its_own_line_is_the_same_marker() {
        assert!(marks("  # <!-- YIDAM:CI --> trailing words", CI_OPEN));
        assert!(marks("<!-- /YIDAM:CLAUDE -->", CLAUDE_CLOSE));
        assert!(!marks("  # see <!-- YIDAM:CI --> above", CI_OPEN));
        assert!(!has_region(
            "<!-- /YIDAM:CI -->\n<!-- YIDAM:CI -->\n",
            CI_OPEN,
            CI_CLOSE
        ));
    }

    /// A CRLF file is wrapped to exactly what its LF twin is, with CRLF throughout (#1693).
    /// Both wraps used to join with `"\n"`, so every line of the file was rewritten.
    #[test]
    fn a_crlf_file_is_wrapped_with_its_line_endings() {
        let crlf = |s: &str| s.replace('\n', "\r\n");
        let (out, wrapped) = wrap_ci(&crlf(OLD_CI)).unwrap();
        assert_eq!(out, crlf(&wrap_ci(OLD_CI).unwrap().0));
        assert_eq!(wrapped, ["privacy", "corpus"]);
        let (out, wrapped) = wrap_claude(&crlf(OLD_CLAUDE)).unwrap();
        assert_eq!(out, crlf(&wrap_claude(OLD_CLAUDE).unwrap().0));
        assert_eq!(wrapped.len(), 2);
    }

    /// A line moves with its own ending, and an added one takes the file's (#1693).
    #[test]
    fn a_mixed_file_keeps_each_lines_ending() {
        let mixed = OLD_CLAUDE.replace("- a\n", "- a\r\n");
        let (out, _) = wrap_claude(&mixed).unwrap();
        assert!(out.contains("- a\r\n"), "{out:?}");
        assert!(out.contains("- b\n\n<!-- /YIDAM:CLAUDE -->\n"), "{out:?}");
    }
}
