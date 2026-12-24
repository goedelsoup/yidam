//! The optional hooks around a tool call that `yidam migrate scaffold --entry …` writes (#2555).
//!
//! What each hook decides is `yidam hook`'s ([`super::hook`]). This holds the lines that run
//! them, for the three harnesses, and adds those lines to a hooks file that may already hold the
//! session's hooks or an owner's own.
//!
//! **Added as text, not re-serialized**, as the session's hooks are: new members go in right
//! after an opening brace, the result is parsed back, and it must equal the original plus those
//! members, or nothing is written. An event the file already declares is refused, saying what to
//! add, because joining an owner's list is a judgment this does not make.
//!
//! **A hook that cannot run says so and lets the call through.** The line ends in an `echo` of
//! the harness's own JSON, so a missing `yidam`, or one too old for the event, is not mistaken
//! for a check that passed. It cannot be left to the exit code: an older `yidam` exits 2 on an
//! event it does not know, which Claude Code and Codex read as a refusal.

use super::hook::Harness;

/// How a hook's shell line reaches the repository root, for each harness.
pub(crate) const CLAUDE_ROOT: &str = r#"cd "$CLAUDE_PROJECT_DIR""#;
pub(crate) const CODEX_ROOT: &str = r#"cd "$(git rev-parse --show-toplevel 2>/dev/null || pwd)""#;
const ANTIGRAVITY_ROOT: &str = "cd ..";

/// One hook: its harness event, its tools for Claude Code and Codex and for Antigravity, the
/// `yidam hook` event it runs, what is lost when it does not run, and its timeout in seconds.
struct Hook {
    event: &'static str,
    tools: &'static str,
    antigravity_tools: &'static str,
    runs: &'static str,
    unchecked: &'static str,
    timeout: u32,
}

/// Codex matches `apply_patch` under its own name, and runs these for a patch a shell command
/// applies too. Antigravity's two are the names its hooks page documents for its file tools.
const EDITS: &str = "Edit|Write|MultiEdit|NotebookEdit|apply_patch";
const ANTIGRAVITY_EDITS: &str = "write_file|edit_file";

const GUARDS: &[Hook] = &[
    Hook {
        event: "PreToolUse",
        tools: EDITS,
        antigravity_tools: ANTIGRAVITY_EDITS,
        runs: "vendor-guard",
        unchecked: "this edit was not checked against .yidam/.vendor/",
        timeout: 10,
    },
    Hook {
        event: "PreToolUse",
        tools: "Bash",
        antigravity_tools: "run_command",
        runs: "commit-subject",
        unchecked: "a commit subject in this command was not checked",
        timeout: 10,
    },
];

const LINT: &[Hook] = &[Hook {
    event: "PostToolUse",
    tools: EDITS,
    antigravity_tools: ANTIGRAVITY_EDITS,
    runs: "lint-edit",
    unchecked: "this edit was not linted",
    timeout: 60,
}];

/// Which of the two sets an entry writes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Set {
    /// The two that can refuse a call.
    Guards,
    /// The one that reports after an edit.
    Lint,
}

impl Set {
    fn hooks(self) -> &'static [Hook] {
        match self {
            Self::Guards => GUARDS,
            Self::Lint => LINT,
        }
    }

    /// The member an Antigravity file holds this set under.
    fn member(self) -> &'static str {
        match self {
            Self::Guards => "yidam-guards",
            Self::Lint => "yidam-lint",
        }
    }

    /// The harness event every hook in the set answers.
    fn event(self) -> &'static str {
        self.hooks()[0].event
    }

    /// The `yidam hook` events the set runs, for the report.
    pub(crate) fn runs(self) -> Vec<String> {
        self.hooks().iter().map(|h| h.runs.to_string()).collect()
    }

    /// Whether `text` runs any hook of the set. Any, so an owner who removed one is not given
    /// it back.
    pub(crate) fn runs_in(self, text: &str) -> bool {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
            return false;
        };
        let mut commands = vec![];
        commands_in(&value, &mut commands);
        self.hooks().iter().any(|h| {
            let want = format!("yidam hook {}", h.runs);
            commands.iter().any(|c| c.contains(&want))
        })
    }

    /// What the report calls the set.
    pub(crate) fn called(self) -> &'static str {
        match self {
            Self::Guards => "guard hooks",
            Self::Lint => "lint hook",
        }
    }

    /// The member to add for a harness whose lines reach the root by `root`.
    fn member_text(self, harness: Harness, root: &str) -> String {
        let groups: Vec<String> = self
            .hooks()
            .iter()
            .map(|h| h.group(harness, root))
            .collect();
        let list = format!("\"{}\": [\n{}\n]", self.event(), groups.join(",\n"));
        match harness {
            Harness::ClaudeCode => list,
            Harness::Antigravity => {
                format!("\"{}\": {{\n{}\n}}", self.member(), indent(&list, 2))
            }
        }
    }

    /// `text` with the set added for Claude Code or Codex, or why not.
    pub(crate) fn add(self, rel: &str, text: &str, root: &str) -> Result<String, String> {
        let member = self.member_text(Harness::ClaudeCode, root);
        if text.trim().is_empty() {
            return Ok(format!(
                "{{\n  \"hooks\": {{\n{}\n  }}\n}}\n",
                indent(&member, 4)
            ));
        }
        let refuse = || {
            format!(
                "{rel} already declares `{}` hooks, or is not a hooks file this can read, and \
                 this does not edit it — add this under `hooks` by hand:\n{member}",
                self.event()
            )
        };
        let before: serde_json::Value = serde_json::from_str(text).map_err(|_| refuse())?;
        let Some(object) = before.as_object() else {
            return Err(refuse());
        };
        if !object.contains_key("hooks") {
            let whole = format!("\"hooks\": {{\n{}\n}}", indent(&member, 2));
            return insert(text, 0, &whole, 2, &before, &["hooks"]).ok_or_else(refuse);
        }
        // The word may also be a value, or a key further in. The right one is the one that,
        // added to, reads back as the original plus this event.
        text.match_indices("\"hooks\"")
            .find_map(|(at, _)| insert(text, at, &member, 4, &before, &["hooks", self.event()]))
            .ok_or_else(refuse)
    }

    /// `text` with the set added for Antigravity, or why not.
    pub(crate) fn add_antigravity(self, rel: &str, text: &str) -> Result<String, String> {
        let member = self.member_text(Harness::Antigravity, ANTIGRAVITY_ROOT);
        if text.trim().is_empty() {
            return Ok(format!("{{\n{}\n}}\n", indent(&member, 2)));
        }
        serde_json::from_str(text)
            .ok()
            .and_then(|before| insert(text, 0, &member, 2, &before, &[self.member()]))
            .ok_or_else(|| {
                format!(
                    "{rel} already has a `{}` member, or is not a hooks file this can read, and \
                     this does not edit it — add this to its top-level object by hand:\n{member}",
                    self.member()
                )
            })
    }
}

impl Hook {
    /// The shell line. It ends 0 whatever happens, with an answer the harness can read.
    fn command(&self, harness: Harness, root: &str) -> String {
        let note = format!(
            "yidam hook {} did not run, so {}. Is yidam on PATH, and up to date?",
            self.runs, self.unchecked
        );
        let (flag, otherwise) = match harness {
            Harness::ClaudeCode => ("", harness.allow_noting(&note)),
            // After a call Antigravity takes nothing but a new result, so there is no note.
            Harness::Antigravity if self.event == "PostToolUse" => {
                (" --harness antigravity", "{}".to_string())
            }
            Harness::Antigravity => (" --harness antigravity", harness.allow_noting(&note)),
        };
        format!(
            "{root} && PATH=\".yidam/bin:$PATH\" yidam hook {}{flag} 2>/dev/null || echo \
             '{otherwise}'; exit 0",
            self.runs
        )
    }

    /// The matcher and the handler, as they stand in the event's list.
    fn group(&self, harness: Harness, root: &str) -> String {
        let tools = match harness {
            Harness::ClaudeCode => self.tools,
            Harness::Antigravity => self.antigravity_tools,
        };
        let command = serde_json::Value::from(self.command(harness, root));
        format!(
            "  {{\n    \"matcher\": \"{tools}\",\n    \"hooks\": [\n      {{\n        \
             \"type\": \"command\",\n        \"command\": {command},\n        \
             \"timeout\": {}\n      }}\n    ]\n  }}",
            self.timeout
        )
    }
}

/// Every `command` string anywhere in `value`.
fn commands_in(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(members) => {
            for (key, value) in members {
                match value.as_str() {
                    Some(command) if key == "command" => out.push(command.to_string()),
                    _ => commands_in(value, out),
                }
            }
        }
        serde_json::Value::Array(items) => items.iter().for_each(|v| commands_in(v, out)),
        _ => {}
    }
}

fn indent(text: &str, by: usize) -> String {
    let pad = " ".repeat(by);
    text.lines()
        .map(|l| format!("{pad}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `text` with `member` put in after the first `{` at or past `from`. `None` unless the result
/// reads back as `before` with the member at `path` added, and nothing was there.
fn insert(
    text: &str,
    from: usize,
    member: &str,
    by: usize,
    before: &serde_json::Value,
    path: &[&str],
) -> Option<String> {
    let brace = from + text[from..].find('{')?;
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let member = indent(member, by).replace('\n', eol);
    let rest = &text[brace + 1..];
    let closes = rest.trim_start().starts_with('}');
    let comma = if closes { "" } else { "," };
    // An object written `{}` has no line to close on.
    let tail = if closes && !rest.starts_with(['\r', '\n']) {
        format!("{eol}{}", " ".repeat(by.saturating_sub(2)))
    } else {
        String::new()
    };
    let out = format!("{}{eol}{member}{comma}{tail}{rest}", &text[..=brace]);
    let mut after: serde_json::Value = serde_json::from_str(&out).ok()?;
    let (last, parents) = path.split_last()?;
    let mut holder = &mut after;
    for key in parents {
        holder = holder.get_mut(*key)?;
    }
    // A member the file already had is taken out here too, so the comparison refuses it.
    holder.as_object_mut()?.remove(*last)?;
    (after == *before).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn json(text: &str) -> Value {
        serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
    }

    /// Every other byte stays, whatever the file held and however it was laid out.
    #[test]
    fn a_file_keeps_everything_it_had() {
        for text in [
            "{}",
            "{\n}\n",
            "{\"hooks\": {}}",
            "{ \"a\": \"\\\"hooks\\\": {\", \"hooks\": { \"Stop\": [ { \"hooks\": [] } ] } }\n",
            "{\r\n  \"permissions\": { \"allow\": [\"hooks\"] },\r\n  \"hooks\": {\r\n    \"Stop\": []\r\n  }\r\n}\r\n",
        ] {
            let once = Set::Guards.add("f", text, CLAUDE_ROOT).unwrap();
            let both = Set::Lint.add("f", &once, CLAUDE_ROOT).unwrap();
            assert!(Set::Guards.runs_in(&both) && Set::Lint.runs_in(&both), "{both}");
            let mut value = json(&both);
            let hooks = value["hooks"].as_object_mut().unwrap();
            assert_eq!(hooks.remove("PreToolUse").unwrap().as_array().unwrap().len(), 2);
            assert_eq!(hooks.remove("PostToolUse").unwrap().as_array().unwrap().len(), 1);
            if json(text).get("hooks").is_none() {
                value.as_object_mut().unwrap().remove("hooks");
            }
            assert_eq!(value, json(text), "{both}");
            assert!(!text.contains("\r\n") || !both.replace("\r\n", "").contains('\n'));
        }
    }

    #[test]
    fn an_owners_own_list_is_refused_with_what_to_add() {
        for text in [
            "{\"hooks\": {\"PreToolUse\": []}}",
            "[]",
            "not json",
            "{\"hooks\": 1}",
        ] {
            let why = Set::Guards.add("f", text, CLAUDE_ROOT).unwrap_err();
            assert!(why.contains("yidam hook vendor-guard"), "{text}: {why}");
        }
        let taken = "{\"yidam-guards\": {}}";
        assert!(Set::Guards.add_antigravity("f", taken).is_err());
        assert!(Set::Lint.add_antigravity("f", taken).is_ok());
    }

    /// One removed on purpose is not put back.
    #[test]
    fn a_set_an_owner_cut_down_still_counts_as_there() {
        let mut value = json(&Set::Guards.add("f", "", CLAUDE_ROOT).unwrap());
        value["hooks"]["PreToolUse"]
            .as_array_mut()
            .unwrap()
            .remove(0);
        assert!(Set::Guards.runs_in(&value.to_string()));
        assert!(!Set::Lint.runs_in(&value.to_string()));
        let allowed = "{\"permissions\": [\"yidam hook vendor-guard\"]}";
        assert!(!Set::Guards.runs_in(allowed));
    }
}
