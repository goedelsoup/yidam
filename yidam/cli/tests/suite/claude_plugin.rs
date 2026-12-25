//! The Claude Code plugin is two halves in one install, and nothing else holds them together.
//!
//! `/plugin install yidam@yidam` is meant to leave a person holding the MCP server *and* the
//! practice it enforces. That is a claim about three files nobody compiles — a marketplace
//! manifest, a plugin manifest, and a `.mcp.json` naming a shell script — plus a directory of
//! skills whose whole content is *which tool to call*. Every one of them can rot without a build
//! ever going red.
//!
//! The failure this file is built around is the specific one: **a skill that tells an agent to
//! call a tool the contract no longer has.** RFC-0005 froze the tool names; the skills spend
//! those names in prose; and prose is not linked against anything. So the central assertion
//! runs the other way round from a name list — it derives the vocabulary from
//! `mcp-contract.json` and requires the skills to stay inside it.
//!
//! **Nothing here is a list of skills, tools or plugins.** The marketplace names its plugins,
//! the plugin directory names its skills, and the contract names its tools. A new skill is
//! covered the day it is written, and a new tool fails this file until some skill says when to
//! reach for it — which is the conversation that should happen. The one place a number is
//! written down is the prose about the plugin, and the last two tests hold it to these same
//! sources rather than to somebody's memory.
//!
//! What is *not* checked here: that `/plugin marketplace add` succeeds. That needs Claude
//! Code, and `claude plugin validate --strict` is the tool for it. What is checked is every
//! precondition of it that lives in this repository.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::common;
use crate::common::canonical_repo_root;

fn read(rel: &str) -> String {
    let p = canonical_repo_root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} is unreadable ({e})", p.display()))
}

fn json(rel: &str) -> serde_json::Value {
    serde_json::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel} is not valid JSON ({e})"))
}

/// The marketplace manifest at the repository root — the file `/plugin marketplace add
/// goedelsoup/yidam` reads.
const MARKETPLACE: &str = ".claude-plugin/marketplace.json";

/// The page that carries the `/plugin marketplace add` instruction, and so the one a reader
/// meets the plugin on. Named once because three tests below read it.
const PLUGIN_DOC: &str = "docs/mcp-server.md";

/// Every `<dir>/SKILL.md` under a plugin's `skills/`, as (directory name, text).
///
/// Discovered rather than listed, for the reason in the module doc. Depth is fixed at one
/// because that is where Claude Code looks: a `SKILL.md` nested deeper is not loaded, and
/// finding one here would be a finding rather than a skill.
fn skills(plugin: &Path) -> Vec<(String, String)> {
    let dir = plugin.join("skills");
    let mut found: Vec<(String, String)> = common::repo_walk(&dir)
        .filter(|e| e.depth() == 1)
        .filter(|e| e.file_type().is_dir())
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = e.path().join("SKILL.md");
            let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
                panic!(
                    "{} is a skill directory with no SKILL.md — Claude Code will not load it",
                    e.path().display()
                )
            });
            (name, text)
        })
        .collect();
    found.sort();
    assert!(
        !found.is_empty(),
        "{} holds no skills; the plugin is half of what it claims to be",
        dir.display()
    );
    found
}

/// The `key: value` pairs of a leading `---` YAML block. Flat by construction — a SKILL.md
/// frontmatter has no nesting, and reaching for a YAML parser here would accept documents
/// Claude Code does not.
fn frontmatter(text: &str) -> Vec<(String, String)> {
    let Some(rest) = text.strip_prefix("---\n") else {
        return Vec::new();
    };
    let Some(end) = rest.find("\n---") else {
        return Vec::new();
    };
    rest[..end]
        .lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

fn field<'a>(fm: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fm.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Every backticked run in `text` that is a bare lowercase identifier.
///
/// The filter is what keeps this from being a general prose scan: `` `--select body` ``,
/// `` `class-unpopulated` `` and `` `.yidam/tonpa.toml` `` are not identifiers and are not
/// claims about the contract's vocabulary. What is left — `retrieve`, `absence`,
/// `declares_edges` — is exactly the set of names a skill is asserting the server uses.
fn code_identifiers(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut parts = text.split('`');
    // Odd-indexed parts are inside backticks; even-indexed are outside.
    let _ = parts.next();
    while let Some(inside) = parts.next() {
        if !inside.contains('\n')
            && !inside.is_empty()
            && inside.starts_with(|c: char| c.is_ascii_lowercase())
            && inside
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            out.insert(inside.to_string());
        }
        let _ = parts.next();
    }
    out
}

/// Every name RFC-0005's frozen contract defines: capabilities, tool names, the arguments
/// each takes, the fields each answers with, and the names its own prose writes in code font.
///
/// The last of those is deliberate rather than lax. `origin` and `target` are contract
/// concepts that appear only in the notes — `every result attributed by `origin`` — and a
/// vocabulary that admitted the schema keys but not the notes would fail a skill for using
/// the contract's own word for the thing.
fn contract_vocabulary() -> BTreeSet<String> {
    let contract = json("yidam/cli/mcp-contract.json");
    let mut names = BTreeSet::new();

    let obj = contract.as_object().expect("the contract is an object");
    for c in obj["capabilities"]
        .as_object()
        .expect("capabilities is an object")
        .keys()
    {
        names.insert(c.clone());
    }
    if let Some(d) = obj.get("description").and_then(|d| d.as_str()) {
        names.extend(code_identifiers(d));
    }

    for tool in obj["tools"].as_array().expect("tools is an array") {
        names.insert(
            tool["name"]
                .as_str()
                .expect("a tool has a name")
                .to_string(),
        );
        if let Some(d) = tool.get("description").and_then(|d| d.as_str()) {
            names.extend(code_identifiers(d));
        }
        if let Some(props) = tool
            .pointer("/inputSchema/properties")
            .and_then(|p| p.as_object())
        {
            for (key, prop) in props {
                names.insert(key.clone());
                if let Some(d) = prop.get("description").and_then(|d| d.as_str()) {
                    names.extend(code_identifiers(d));
                }
            }
        }
        // The keys a result carries. They are `outputSchema.required` since contract 0.39.0
        // (#1677); before that the same list was `response.required`.
        if let Some(req) = tool
            .pointer("/outputSchema/required")
            .and_then(|r| r.as_array())
        {
            names.extend(req.iter().filter_map(|r| r.as_str()).map(str::to_string));
        }
        if let Some(notes) = tool.pointer("/response/notes").and_then(|n| n.as_str()) {
            names.extend(code_identifiers(notes));
        }
    }
    names
}

/// Every plugin the marketplace offers, as (entry name, plugin directory).
fn marketplace_plugins() -> Vec<(String, PathBuf)> {
    let manifest = json(MARKETPLACE);
    let entries = manifest["plugins"]
        .as_array()
        .expect("the marketplace lists plugins");
    assert!(
        !entries.is_empty(),
        "{MARKETPLACE} lists no plugins, so `/plugin install` from it can install nothing"
    );
    entries
        .iter()
        .map(|e| {
            let name = e["name"].as_str().expect("an entry has a name").to_string();
            // A `git-subdir` source of this repository (#2602). `plugin_release_ref.rs` holds
            // its other fields.
            let source = e["source"]["path"]
                .as_str()
                .unwrap_or_else(|| panic!("{name}'s source names no path in this repository"));
            (name, canonical_repo_root().join(source))
        })
        .collect()
}

/// A marketplace entry that points at nothing installs nothing, and says so only to whoever
/// runs `/plugin install`.
#[test]
fn every_marketplace_entry_resolves_to_a_plugin() {
    for (name, dir) in marketplace_plugins() {
        let manifest = dir.join(".claude-plugin/plugin.json");
        assert!(
            manifest.is_file(),
            "the marketplace offers `{name}` from {}, which has no .claude-plugin/plugin.json",
            dir.display()
        );
        let text = std::fs::read_to_string(&manifest).expect("plugin manifest is readable");
        let plugin: serde_json::Value =
            serde_json::from_str(&text).expect("the plugin manifest is valid JSON");
        assert_eq!(
            plugin["name"].as_str(),
            Some(name.as_str()),
            "the marketplace calls it `{name}` and {} calls itself `{}` — `/plugin install` \
             resolves by the marketplace's name and the runtime loads by the manifest's",
            manifest.display(),
            plugin["name"]
        );
    }
}

/// A skill whose frontmatter `name` is not its directory name is loaded under one name and
/// referred to by the other.
#[test]
fn every_skill_declares_the_name_of_its_own_directory() {
    for (_, dir) in marketplace_plugins() {
        for (name, text) in skills(&dir) {
            let fm = frontmatter(&text);
            assert!(
                !fm.is_empty(),
                "skills/{name}/SKILL.md has no YAML frontmatter; Claude Code will not load it"
            );
            assert_eq!(
                field(&fm, "name"),
                Some(name.as_str()),
                "skills/{name}/SKILL.md declares name `{}`",
                field(&fm, "name").unwrap_or("<missing>")
            );
            let description = field(&fm, "description").unwrap_or_default();
            assert!(
                description.len() > 40,
                "skills/{name}/SKILL.md has no usable `description`. The description is the \
                 whole trigger — a skill nothing fires is a skill nobody installed."
            );
        }
    }
}

/// Every skill's frontmatter is YAML that a YAML parser reads, beside the splitter above and
/// not in place of it (#2146).
///
/// The splitter takes everything after a line's first colon, so a plain scalar holding `: `
/// passes it. A YAML parser refuses that line as a second mapping value, and a loader that
/// parses frontmatter strictly would drop the skill. `storing-an-artifact` shipped that way
/// from #1679 until this test.
#[test]
fn every_skill_frontmatter_parses_as_yaml() {
    for (_, dir) in marketplace_plugins() {
        for (name, text) in skills(&dir) {
            let block = text
                .strip_prefix("---\n")
                .and_then(|rest| rest.find("\n---").map(|end| &rest[..end]))
                .unwrap_or_else(|| panic!("skills/{name}/SKILL.md has no `---` frontmatter block"));
            let doc: yidam_core::yaml::Value =
                yidam_core::yaml::from_str(block).unwrap_or_else(|e| {
                    panic!(
                        "skills/{name}/SKILL.md frontmatter is not YAML ({e}). A plain scalar \
                         holding `: ` is the usual cause; reword it or quote the value."
                    )
                });
            for key in ["name", "description"] {
                assert!(
                    doc.get(key)
                        .and_then(yidam_core::yaml::Value::as_str)
                        .is_some(),
                    "skills/{name}/SKILL.md frontmatter parses, but `{key}` is not a string in it"
                );
            }
        }
    }
}

/// The plugin's skills are authored, not copied out of the prelude.
///
/// `yidam/prelude/skills/` holds `bootstrap.md`, an agent prompt for an **empty** repository
/// that is actively wrong to load into a corpus that already exists — `.claude/CLAUDE.md`
/// routes to it on an empty `git log` for exactly that reason. Shipping the prelude's skills
/// directory into a plugin that installs into working repositories would ship that.
///
/// The assertion is disjointness rather than a ban on one filename, so a second prelude skill
/// cannot be swept in by having a name nobody thought to forbid. If one should travel, it is
/// a decision to write down, and this is where it gets made.
#[test]
fn no_plugin_skill_shares_a_name_with_a_prelude_skill() {
    let prelude: BTreeSet<String> =
        common::repo_walk(&canonical_repo_root().join("yidam/prelude/skills"))
            .filter(|e| e.depth() == 1)
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| {
                e.path()
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .collect();
    assert!(
        prelude.contains("bootstrap"),
        "the prelude skills directory no longer holds `bootstrap` — this test is looking in \
         the wrong place and asserting nothing"
    );

    for (_, dir) in marketplace_plugins() {
        for (name, _) in skills(&dir) {
            assert!(
                !prelude.contains(&name),
                "the plugin ships a skill named `{name}`, which is also a prelude skill. The \
                 prelude's are written for a repository being bootstrapped; the plugin installs \
                 into one that already exists."
            );
        }
    }
}

/// The assertion this file exists for: a skill may not name a thing the server does not have.
///
/// These skills are deliberately thin — they carry *when to ask*, and the tools carry the
/// answer — which means almost every identifier in them is a claim about the frozen contract.
/// A tool renamed in RFC-0005 leaves the old name sitting in prose that still reads perfectly,
/// and an agent following it gets `unknown tool` at the moment it was trying to comply.
#[test]
fn every_name_a_skill_writes_in_code_font_is_one_the_contract_defines() {
    let vocabulary = contract_vocabulary();
    assert!(
        vocabulary.contains("check_subject"),
        "the contract vocabulary came back without the tools in it — the parse is wrong and \
         every assertion below is vacuous"
    );

    let mut unknown = Vec::new();
    for (_, dir) in marketplace_plugins() {
        for (name, text) in skills(&dir) {
            for ident in code_identifiers(&text) {
                if !vocabulary.contains(&ident) {
                    unknown.push(format!("  skills/{name}/SKILL.md — `{ident}`"));
                }
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "a skill writes a name the MCP contract does not define:\n{}\n\
         Either the contract moved and the skill did not, or the name is a typo. Check it \
         against yidam/cli/mcp-contract.json.",
        unknown.join("\n")
    );
}

/// A skill describes how a tool ranks only in words the contract uses for it.
///
/// `retrieve` fuses a vector ranking with a keyword ranking and degrades to keyword search
/// alone, so a skill that calls it "semantic search" tells an agent the wrong thing to read
/// `degraded` for (#1977). The word is gated against the contract rather than banned outright:
/// no tool description says "semantic" today, so no skill may; the day one does, a skill may
/// follow it.
#[test]
fn no_skill_calls_retrieval_semantic_unless_the_contract_does() {
    let contract = json("yidam/cli/mcp-contract.json");
    let tools = contract["tools"].as_array().expect("tools is an array");
    assert!(
        !tools.is_empty(),
        "the contract parse found no tools, so the check below is vacuous"
    );
    let contract_says = tools.iter().any(|t| {
        t["description"]
            .as_str()
            .is_some_and(|d| d.to_lowercase().contains("semantic"))
    });

    let mut read = 0;
    let mut offenders = Vec::new();
    for (_, dir) in marketplace_plugins() {
        for (name, text) in skills(&dir) {
            read += 1;
            if !contract_says && text.to_lowercase().contains("semantic") {
                offenders.push(format!("  skills/{name}/SKILL.md"));
            }
        }
    }
    assert!(read > 0, "no skill was read, so the check above is vacuous");
    assert!(
        offenders.is_empty(),
        "a skill says \"semantic\" and no tool description in the MCP contract does:\n{}\n\
         `retrieve` fuses vector and keyword rankings and degrades to keyword search alone. \
         Check the wording against the `retrieve` description in yidam/cli/mcp-contract.json.",
        offenders.join("\n")
    );
}

/// The other direction: a tool nothing tells an agent when to reach for.
///
/// The plugin's premise is that the practice is callable *at the point the decision is made*,
/// and a tool no skill mentions is one an agent reaches by having remembered — which is the
/// state #422 was filed about. This is why a new tool fails here: adding one to RFC-0005
/// without deciding where in the loop it belongs is the omission, not the test.
#[test]
fn every_contract_tool_is_named_by_some_skill() {
    let contract = json("yidam/cli/mcp-contract.json");
    let tools: Vec<String> = contract["tools"]
        .as_array()
        .expect("tools is an array")
        .iter()
        .map(|t| t["name"].as_str().expect("a tool has a name").to_string())
        .collect();
    assert!(
        tools.len() > 5,
        "the contract parse found {} tools",
        tools.len()
    );

    let mut mentioned = BTreeSet::new();
    for (_, dir) in marketplace_plugins() {
        for (_, text) in skills(&dir) {
            mentioned.extend(code_identifiers(&text));
        }
    }

    let missing: Vec<&String> = tools.iter().filter(|t| !mentioned.contains(*t)).collect();
    assert!(
        missing.is_empty(),
        "no skill says when to reach for: {missing:?}\n\
         The plugin exists to put the tools at the point of decision. A tool no skill names \
         is one an agent has to remember."
    );
}

/// `.mcp.json` names a launcher, and a launcher that is not there is a server that never
/// starts — reported to the user as a failed MCP server and nothing more.
#[test]
fn the_mcp_manifest_names_an_executable_launcher() {
    for (name, dir) in marketplace_plugins() {
        let manifest = dir.join(".mcp.json");
        assert!(
            manifest.is_file(),
            "`{name}` declares an MCP server nowhere; the plugin installs skills and no server"
        );
        let text = std::fs::read_to_string(&manifest).expect(".mcp.json is readable");
        let value: serde_json::Value =
            serde_json::from_str(&text).expect(".mcp.json is valid JSON");
        // Both shapes are in the wild — a bare map of servers, and one under `mcpServers`.
        let servers = value
            .get("mcpServers")
            .unwrap_or(&value)
            .as_object()
            .expect(".mcp.json holds an object of servers");
        assert!(
            !servers.is_empty(),
            "`{name}`'s .mcp.json declares no server"
        );

        for (server, config) in servers {
            let command = config["command"]
                .as_str()
                .unwrap_or_else(|| panic!("server `{server}` has no command"));
            let Some(rel) = command.strip_prefix("${CLAUDE_PLUGIN_ROOT}/") else {
                // A server naming a bare command is depending on a PATH this repository
                // cannot check, which is the choice #422 decided against.
                panic!(
                    "server `{server}` runs `{command}`, which is not inside the plugin. A \
                     command resolved from PATH fails silently when it is absent."
                );
            };
            let launcher = dir.join(rel);
            assert!(
                launcher.is_file(),
                "server `{server}` runs {}, which does not exist",
                launcher.display()
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = launcher
                    .metadata()
                    .expect("launcher metadata")
                    .permissions()
                    .mode();
                assert!(
                    mode & 0o111 != 0,
                    "{} is not executable ({mode:o}); the client cannot spawn it",
                    launcher.display()
                );
            }
        }
    }
}

/// Every subcommand a script prescribes, read out of the script rather than listed here.
///
/// The form is a backticked `` `yidam <name>` ``, optionally backslash-escaped because the
/// launcher's message is inside a shell double-quoted string. Backticks are the
/// discriminator: a script writes an instruction as `` `yidam init` `` and writes prose as
/// *"is not a yidam corpus"* or *"disable the yidam plugin"*, so quoting separates the two
/// without an exception list of English words that happen to follow the binary's name.
fn prescribed_subcommands(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (i, part) in text.split('`').enumerate() {
        // Odd-indexed parts are inside backticks. A `\` immediately before the closing
        // backtick is the shell escape and not part of the command.
        if i % 2 == 0 {
            continue;
        }
        let Some(rest) = part.trim_end_matches('\\').trim().strip_prefix("yidam ") else {
            continue;
        };
        let name = rest.split_whitespace().next().unwrap_or("");
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            found.insert(name.to_string());
        }
    }
    found
}

/// The floor under [`the_launcher_prescribes_commands_that_exist`]: a parser that recognised
/// nothing would leave its loop iterating an empty set and passing over everything.
///
/// Asserted against a literal rather than against the scripts, so that both halves are
/// pinned — the two forms it must recognise, *and* the prose it must not mistake for a
/// command. A scanner that simply matched `yidam <word>` would read "a yidam corpus" as a
/// prescription of a `corpus` subcommand, fail, and be widened with an exception list of
/// English words instead of being fixed.
#[test]
fn the_prescription_parser_reads_commands_and_not_prose() {
    let sample = "\
# It used to name `yidam clone` and `yidam overlay`.
    \"yidam: $root is not a yidam corpus (no .yidam/ directory).\" \\
    \"  Run \\`yidam init\\` here, then edit what it wrote.\" \\
    \"  If this project is not a corpus, disable the yidam plugin for it.\" \\
exec \"$bin\" serve --mcp   # `yidam serve --mcp`
";
    let found = prescribed_subcommands(sample);
    assert_eq!(
        found,
        ["clone", "init", "overlay", "serve"]
            .iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<_>>(),
        "the parser read the wrong set — `corpus` and `plugin` are prose, and the escaped \
         `init` is the form the refusal actually uses"
    );
}

/// And the floor under the floor: the shipped launcher really is prescribing something, so
/// that the test above cannot be satisfied by a script that stopped saying anything.
///
/// Since #2230 the launcher no longer refuses on a project that is not a corpus; the server
/// does, and `the_server_decides_which_corpus_it_serves` holds that refusal. What the scripts
/// still name is the command they hand over to.
#[test]
fn the_shipped_launcher_prescribes_the_command_it_hands_over_to() {
    for (plugin, dir) in marketplace_plugins() {
        let mut across = BTreeSet::new();
        for entry in common::repo_walk(&dir.join("scripts")).filter(|e| e.file_type().is_file()) {
            let text = std::fs::read_to_string(entry.path()).expect("a script is readable");
            across.extend(prescribed_subcommands(&text));
        }
        assert!(
            across.contains("serve"),
            "`{plugin}`'s scripts prescribe {across:?} and not `yidam serve`, the command \
             the launcher `exec`s once it has found the binary."
        );
    }
}

/// The launcher's whole value is what it says when it refuses, so what it says has to be true.
///
/// It names an install line and the subcommands that repair the state it refused on. An
/// install line that has moved on is worse than no message — the person follows it and it
/// fails — and a subcommand that was renamed sends them to a `yidam --help-all` that does not
/// list it.
///
/// `--help-all` is the whole surface; `--help` has been the short listing since #921, and
/// `overlay` — one of the names the scripts still mention — is not on it.
#[test]
fn the_launcher_prescribes_commands_that_exist() {
    let installation = read("docs/installation.md");
    // A row of the listing, not a substring of it: `help.contains("init")` would be satisfied
    // by the word appearing anywhere in any description, which is most of what a help text is.
    let commands = common::commands_from_help();

    for (name, dir) in marketplace_plugins() {
        for entry in common::repo_walk(&dir.join("scripts")).filter(|e| e.file_type().is_file()) {
            let text = std::fs::read_to_string(entry.path()).expect("a script is readable");
            for line in text.lines().map(str::trim) {
                if let Some(install) = line.strip_prefix("\"    ") {
                    let install = install.trim_end_matches("\" \\").trim_end_matches('"');
                    if install.starts_with("curl ") || install.starts_with("brew ") {
                        assert!(
                            installation.contains(install),
                            "`{name}`'s launcher tells a reader to run\n    {install}\n\
                             which does not appear in docs/installation.md"
                        );
                    }
                }
            }
            // Discovered, not listed. A hardcoded roster of three stopped covering the
            // fourth the day `yidam init` was added to the refusal (#1035), and would have
            // gone on passing while the launcher prescribed a command that did not exist —
            // which is the one thing this test is for. The discriminator is the backtick:
            // the scripts write a command as `yidam init` and write prose as "a yidam
            // corpus", so quoting is what separates an instruction from a noun.
            for sub in prescribed_subcommands(&text) {
                assert!(
                    commands.contains(&sub),
                    "`{name}`'s launcher names `yidam {sub}`, which the binary does not list"
                );
            }
        }
    }
}

// ── which state each skill is for ─────────────────────────────────────────────
//
// #950: the six skills that shipped first all opened their `description` with *"a repository
// with a `.yidam/` directory"*, and the launcher refused every project without one. Between
// them the plugin could serve a corpus and could not cause one to exist, and the refusal it
// left a reader holding named `yidam clone` and `yidam overlay` — both of which copy the
// template out of the checkout the shell is standing in, so neither does anything in the
// project the message was printed for.
//
// Two tests, because the fix has two halves and each rots on its own.
//
// | mutation | caught by |
// |---|---|
// | `yidam overlay .` put back in the refusal | `the_no_corpus_refusal_names_a_repair_that_works_from_any_directory` |
// | the skill's name dropped from the refusal | the same |
// | `starting-a-corpus` given the sixth skill's opening | `every_skill_says_which_of_the_two_states_it_is_for` |
// | any skill's description stops naming a state | the same |

/// What a skill's `description` says about the directory it is for.
///
/// Claude Code decides whether to load a skill from this sentence and nothing else, so a skill
/// that does not say which of the two states it applies to is one that fires in both or
/// neither. The forms are the ones the skills use; a third phrasing is a decision to make
/// here rather than a sentence to slip past.
const WITH_CORPUS: &str = "with a .yidam/ directory";
const WITHOUT_CORPUS: &str = "no .yidam/ directory";

/// Every skill declares which of the two states it fires in, and both states are covered.
///
/// The `and both` half is the assertion #950 is about. A seventh skill written by copying a
/// sixth inherits *"a repository with a `.yidam/` directory"*, and then the one case the
/// plugin had no answer for still has none — with the skill sitting in the directory looking
/// like it does. Nothing else in this file would notice: the count is right, the name is in
/// both documents, and every identifier is in the contract.
#[test]
fn every_skill_says_which_of_the_two_states_it_is_for() {
    for (plugin, dir) in marketplace_plugins() {
        let mut with = Vec::new();
        let mut without = Vec::new();
        let mut silent = Vec::new();
        for (name, text) in skills(&dir) {
            let fm = frontmatter(&text);
            let description = field(&fm, "description").unwrap_or("");
            let says = match (
                description.contains(WITH_CORPUS),
                description.contains(WITHOUT_CORPUS),
            ) {
                (true, false) => State::Corpus,
                (false, true) => State::NoCorpus,
                (true, true) => panic!(
                    "`{plugin}`'s `{name}` description claims both states at once. Claude Code \
                     loads a skill from that sentence; one that says both says nothing."
                ),
                (false, false) => {
                    silent.push(name);
                    continue;
                }
            };
            // RFC-0075 §3 check 2. The sentence stays, because Claude Code matches on the
            // description and never reads the declaration; the two must say the same state.
            let declared = declaration(&dir, &name).state;
            assert_eq!(
                says, declared,
                "`{plugin}`'s `{name}` description is for {says:?} and its skill.toml declares \
                 {declared:?}. One of them is wrong, and Claude Code acts on the description."
            );
            match says {
                State::Corpus => with.push(name),
                State::NoCorpus => without.push(name),
            }
        }
        assert!(
            silent.is_empty(),
            "`{plugin}` ships {silent:?}, whose description says neither `{WITH_CORPUS}` nor \
             `{WITHOUT_CORPUS}`. A skill that does not name the state it is for is one the \
             client guesses about."
        );
        assert!(
            !with.is_empty(),
            "`{plugin}` has no skill for a repository that already is a corpus, which is what \
             the server is served over"
        );
        assert!(
            !without.is_empty(),
            "`{plugin}` has no skill for a project that is not a corpus yet. That is #950: \
             installed once and started in every project, the plugin meets far more \
             directories without a corpus than with one, and a skill for none of them leaves \
             the launcher's refusal as the whole answer."
        );
    }
}

/// The launcher's no-corpus refusal names a repair that works from where it is printed.
///
/// This is the other half, and the more specific one. The message is the only thing most
/// readers of this plugin will ever see it say, and it is printed *in the project that is not
/// a corpus* — which is exactly where `clone` and `overlay` do not help. So the rule is both
/// directions: the block must name a skill the plugin ships, and must not name a subcommand
/// that derives from a template checkout.
///
/// Scoped to the refusal rather than the file. The comment at the top of the launcher explains
/// why those two commands are not named, and it has to be able to name them to do that.
#[test]
fn the_no_corpus_refusal_names_a_repair_that_works_from_any_directory() {
    for (plugin, dir) in marketplace_plugins() {
        let shipped: Vec<String> = skills(&dir).into_iter().map(|(name, _)| name).collect();
        assert!(
            !shipped.is_empty(),
            "`{plugin}` ships no skills and the assertion below is meaningless"
        );

        for entry in common::repo_walk(&dir.join("scripts")).filter(|e| e.file_type().is_file()) {
            let text = std::fs::read_to_string(entry.path()).expect("a script is readable");
            let script = entry.path().display().to_string();

            // The block is `... || die \` and every continuation line ending in a backslash.
            let Some(start) = text.lines().position(|l| {
                let l = l.trim();
                l.starts_with("[ -d .yidam ]") && l.contains("die")
            }) else {
                continue;
            };
            let refusal: String = text
                .lines()
                .skip(start + 1)
                .take_while(|l| l.trim_end().ends_with('\\') || l.trim_end().ends_with('"'))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                refusal.contains(".yidam/"),
                "{script}: the no-corpus refusal did not parse — the block found was:\n{refusal}"
            );

            let named: Vec<&String> = shipped
                .iter()
                .filter(|skill| refusal.contains(skill.as_str()))
                .collect();
            assert!(
                !named.is_empty(),
                "{script}: the no-corpus refusal names none of {shipped:?}. The reader is in a \
                 project that is not a corpus, and the plugin's answer for that is a skill."
            );

            for derive in ["yidam clone", "yidam overlay"] {
                assert!(
                    !refusal.contains(derive),
                    "{script}: the no-corpus refusal tells a reader to run `{derive}`, which \
                     copies the template out of the checkout the shell is standing in. In the \
                     project this message is printed for, there is no such checkout — which is \
                     the whole of #950."
                );
            }
        }
    }
}

/// A distribution channel nothing documents is one nobody finds.
///
/// This is `install_channels.rs`'s thesis one channel later. That file cannot cover this one —
/// its channels all fetch a binary and are probed by running them in a clean container, and
/// `/plugin marketplace add` needs Claude Code — so the part of it that *is* checkable here is
/// that the instruction exists and names the marketplace this repository actually publishes.
#[test]
fn the_plugin_is_reachable_from_the_documentation() {
    let marketplace = json(MARKETPLACE);
    let name = marketplace["name"]
        .as_str()
        .expect("the marketplace is named");

    let docs = read(PLUGIN_DOC);
    assert!(
        docs.contains("/plugin marketplace add"),
        "docs/mcp-server.md is the document about connecting an agent and does not mention \
         the plugin. Installing it is then something a reader has to already know about."
    );
    for (plugin, _) in marketplace_plugins() {
        assert!(
            docs.contains(&format!("{plugin}@{name}")),
            "docs/mcp-server.md never writes `{plugin}@{name}`, which is the id \
             `/plugin install` takes"
        );
    }
}

/// The `/plugin` lines a file writes as lines of their own, in the order it writes them.
fn plugin_lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("/plugin "))
        .collect()
}

/// The root README installs the plugin in the plugin README's own two lines (#2278).
///
/// The root README is where a reader starts, and until #2278 it listed four install channels
/// and never said the plugin exists. It now carries the lines under `Getting started`, beside
/// the binary's. They are a second copy of an instruction, and a copy that drifts is an
/// install line that fails in front of a newcomer, so the two files are held to each other in
/// both directions: every line the plugin README gives is in the section, and the README
/// writes no `/plugin` line the plugin README does not.
#[test]
fn the_root_readme_installs_the_plugin_in_the_plugin_readmes_own_lines() {
    let readme = read("README.md");
    let section: Vec<&str> = readme
        .lines()
        .skip_while(|l| l.trim() != "## Getting started")
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .collect();
    assert!(
        !section.is_empty(),
        "README.md has no `## Getting started` section, which is where #2278 puts the plugin"
    );
    let started = section.join("\n");

    let mut theirs: Vec<String> = Vec::new();
    for (name, dir) in marketplace_plugins() {
        let path = dir.join("README.md");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{name}'s README.md is unreadable ({e})"));
        theirs.extend(plugin_lines(&text).into_iter().map(String::from));
    }
    // One line adds the marketplace and one installs from it. Fewer than two means the plugin
    // README stopped writing them as lines, and everything below would hold of nothing.
    assert!(
        theirs.len() >= 2,
        "the plugin READMEs give {theirs:?} as their `/plugin` lines; the install is two"
    );

    let ours = plugin_lines(&started);
    for line in &theirs {
        assert!(
            ours.contains(&line.as_str()),
            "README.md's Getting started does not carry `{line}`, which is how the plugin's \
             own README installs it. It carries {ours:?}."
        );
    }
    for line in plugin_lines(&readme) {
        assert!(
            theirs.iter().any(|t| t == line),
            "README.md writes `{line}`, which is not a line of the plugin's own README \
             ({theirs:?}). One of the two has been edited without the other."
        );
    }
}

// ── what the prose counts ─────────────────────────────────────────────────────
//
// Everything above derives its vocabulary from the contract and the skills directory, which
// is what lets a sixth skill be covered on the day it is written. The prose that *describes*
// the plugin was not derived from anything, and #943 is what that cost: the two manifest
// descriptions read "thirteen MCP tools over the corpus, and five skills", the skills
// directory held six, and `starting-a-session` — the one it shipped without counting — was
// also the one the README table omitted. A marketplace description is the only thing a
// reader sees before installing, and it was the last thing anybody checked.
//
// The two tests below are the same trick as the rest of the file applied to sentences: the
// numbers are computed, and the prose is held to them.

/// The English numerals this repository's prose reaches for.
///
/// Digits are deliberately absent. Nothing here writes "13 skills", and a scanner that took
/// both would be reading version numbers, node counts and issue numbers as claims about what
/// the plugin ships.
const NUMERALS: &[(&str, usize)] = &[
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("thirteen", 13),
    ("fourteen", 14),
    ("fifteen", 15),
    ("sixteen", 16),
    ("seventeen", 17),
    ("eighteen", 18),
    ("nineteen", 19),
    ("twenty", 20),
];

/// What the repository can actually produce a count of.
struct Shipped {
    skills: usize,
    /// Every name RFC-0005 froze, act tier included.
    tools: usize,
    /// The tools a server serves without being told it may write — what an install gets.
    read: usize,
    /// How many tools sit at each tier, keyed by the tier's own name.
    ///
    /// Prose about this server counts by tier as often as it counts the whole surface — *"the
    /// four tools at that tier"* — so a rule that knew only the total and the read set would
    /// be wrong about sentences that are right.
    tiers: BTreeMap<String, usize>,
}

fn shipped() -> Shipped {
    let contract = json("yidam/cli/mcp-contract.json");
    let tools = contract["tools"].as_array().expect("tools is an array");
    let mut tiers: BTreeMap<String, usize> = BTreeMap::new();
    for tool in tools {
        let tier = tool["tier"].as_str().expect("a tool declares a tier");
        *tiers.entry(tier.to_string()).or_default() += 1;
    }
    let act = tiers.get("act").copied().unwrap_or(0);
    let skills = marketplace_plugins()
        .iter()
        .map(|(_, dir)| skills(dir).len())
        .sum();
    Shipped {
        skills,
        tools: tools.len(),
        read: tools.len() - act,
        tiers,
    }
}

/// Every `<numeral> skills` and `<numeral> [qualifier] tools` phrase in `text`, as
/// (phrase, the number written, the thing counted).
///
/// `qualifiers` is the set of words allowed between the numeral and the noun — `read`, `mcp`,
/// and every tier name the contract declares. It is passed in rather than written here so
/// that a tier added to RFC-0005 becomes a qualifier this scanner reads, rather than a
/// sentence it stops seeing.
///
/// The lookahead stops at one qualifier on purpose. *"Four of the thirteen read tools"* is one
/// claim — that there are thirteen read tools — and not a second one about four of anything.
/// A singular noun is not matched at all: *"one field, on one tool"* counts nothing.
fn counted_claims(text: &str, qualifiers: &BTreeSet<String>) -> Vec<(String, usize, String)> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_ascii_lowercase())
        .collect();

    let mut out = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let Some(&(_, written)) = NUMERALS.iter().find(|(n, _)| n == word) else {
            continue;
        };
        let next = words.get(i + 1).map(String::as_str);
        let after = words.get(i + 2).map(String::as_str);
        let (modifier, noun) = match (next, after) {
            (Some(n @ ("tools" | "skills")), _) => ("", n),
            (Some(m), Some(n @ ("tools" | "skills"))) if qualifiers.contains(m) => (m, n),
            _ => continue,
        };
        let counted = format!("{modifier} {noun}").trim().to_string();
        let phrase = format!("{word} {counted}");
        out.push((phrase, written, counted));
    }
    out
}

/// The words `counted_claims` will read as a qualifier.
fn qualifiers(s: &Shipped) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = s.tiers.keys().cloned().collect();
    out.insert("read".into());
    out.insert("mcp".into());
    out
}

/// The numbers a phrase is allowed to be, or `None` if this file has no opinion about it.
///
/// A bare *"tools"* admits every count the contract can produce — the frozen total, the set an
/// install serves, and each tier — because all of them are things prose about this server
/// legitimately means, and a sentence naming a tier two clauses earlier reads perfectly
/// without repeating it. That is looser than pinning one number, and it is still not nothing:
/// the day a tool is added to RFC-0005, the stale count falls out of the set that admitted it.
/// A qualified phrase is pinned, because the qualifier says which set is meant.
fn permitted(counted: &str, s: &Shipped) -> Option<Vec<usize>> {
    if let Some(tier) = counted.strip_suffix(" tools") {
        // `MCP tools` is the manifests' phrase, and a manifest describes an install. An
        // install serves the read tools; `act` is a key the *corpus* writes in its own
        // config, so a description promising that tier promises what the plugin cannot give.
        if tier == "read" || tier == "mcp" {
            return Some(vec![s.read]);
        }
        return s.tiers.get(tier).map(|n| vec![*n]);
    }
    Some(match counted {
        "skills" => vec![s.skills],
        "tools" => [s.tools, s.read]
            .into_iter()
            .chain(s.tiers.values().copied())
            .collect(),
        // A qualifier on `skills` — there is one set of skills and no tiers over it — is a
        // sentence this file has nothing to say about.
        _ => return None,
    })
}

/// The prose that describes the plugin may only count to numbers this repository produces.
///
/// The scanned surface is the plugin as a reader meets it: the marketplace entry, the plugin
/// manifest, the plugin's own README, the page the marketplace instruction lives on, and the
/// root README, which says what the two install lines install (#2278). The first three are
/// discovered from the marketplace rather than listed. The last two are named:
/// [`the_plugin_is_reachable_from_the_documentation`] pins the page, and
/// [`the_root_readme_installs_the_plugin_in_the_plugin_readmes_own_lines`] the README.
#[test]
fn every_count_the_plugin_prose_writes_is_one_the_repository_produces() {
    let s = shipped();
    assert!(
        s.skills > 1 && s.read > 1 && s.tiers.len() > 1,
        "the counts came back as skills={}, read={}, tiers={:?} — the derivation is wrong and \
         every assertion below is meaningless",
        s.skills,
        s.read,
        s.tiers
    );
    let qualifiers = qualifiers(&s);
    // The scanner, not the prose, is what goes vacuous silently: prose that stops counting is
    // a decision somebody made and can be read in a diff, and a parse that stops matching is
    // nothing at all.
    let probe = counted_claims(
        "four of the thirteen read tools, six skills, and two act tools",
        &qualifiers,
    );
    assert_eq!(
        probe.len(),
        3,
        "counted_claims no longer reads the phrases it was written for: {probe:?}"
    );

    let marketplace = json(MARKETPLACE);
    let mut prose: Vec<(String, String)> = Vec::new();
    for entry in marketplace["plugins"]
        .as_array()
        .expect("plugins is an array")
    {
        let name = entry["name"].as_str().unwrap_or("<unnamed>");
        if let Some(d) = entry.get("description").and_then(|d| d.as_str()) {
            prose.push((format!("{MARKETPLACE} ({name})"), d.to_string()));
        }
    }
    for (name, dir) in marketplace_plugins() {
        let manifest = dir.join(".claude-plugin/plugin.json");
        let plugin: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&manifest).expect("manifest readable"))
                .expect("the plugin manifest is valid JSON");
        if let Some(d) = plugin.get("description").and_then(|d| d.as_str()) {
            prose.push((format!("{name}'s plugin.json"), d.to_string()));
        }
        // Codex's manifest describes the same folder, and counts the same things (#2559).
        let codex = dir.join(".codex-plugin/plugin.json");
        if let Ok(text) = std::fs::read_to_string(&codex) {
            prose.push((format!("{name}'s Codex manifest"), text));
        }
        let readme = dir.join("README.md");
        if let Ok(text) = std::fs::read_to_string(&readme) {
            prose.push((format!("{name}'s README.md"), text));
        }
    }
    prose.push((PLUGIN_DOC.into(), read(PLUGIN_DOC)));
    prose.push(("README.md".into(), read("README.md")));

    let mut wrong = Vec::new();
    for (where_, text) in &prose {
        for (phrase, written, counted) in counted_claims(text, &qualifiers) {
            let Some(allowed) = permitted(&counted, &s) else {
                continue;
            };
            if !allowed.contains(&written) {
                let numeral = NUMERALS
                    .iter()
                    .find(|(_, n)| Some(n) == allowed.first())
                    .map(|(w, _)| *w)
                    .unwrap_or("<out of range>");
                wrong.push(format!(
                    "  {where_} — `{phrase}`, and there are {allowed:?} ({numeral})"
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "the plugin's prose counts something that is no longer true:\n{}\n\
         The skills directory and yidam/cli/mcp-contract.json are what these numbers are \
         read from. Correct the sentence, or drop the number from it — a description that \
         counts nothing is not checked here.",
        wrong.join("\n")
    );
}

/// A skill that neither document mentions is one only its own directory knows about.
///
/// This is #943's other half, and the more expensive one. The counts were wrong *because*
/// `starting-a-session` was written, shipped and never written down: it was absent from the
/// README's table of what the plugin installs *and* from the page that tells a reader to
/// install it, so the only way to learn the plugin had it was to list the directory. A skill
/// nobody documents is a skill nobody reviews.
///
/// Both documents, because they answer to different readers and neither substitutes for the
/// other: [`PLUGIN_DOC`] is where somebody decides whether to install this at all, and the
/// README is what they find afterwards. #943 left `docs/mcp-server.md` counting *"six
/// skills"* and then enumerating them by position — *"the fifth fires… the sixth fires…"* —
/// which the count gate cannot read. A seventh skill would have left that sentence wrong
/// with every test green. Naming the skills is what makes the claim checkable at all.
///
/// These are documents, not manifests, so this asks only that the name appear. Where it
/// appears — a table row, a sentence, a heading — is an editorial choice, and one a test has
/// no business making.
#[test]
fn every_skill_the_plugin_ships_is_named_where_the_plugin_is_documented() {
    let doc = read(PLUGIN_DOC);
    for (name, dir) in marketplace_plugins() {
        let readme = dir.join("README.md");
        let text = std::fs::read_to_string(&readme).unwrap_or_else(|e| {
            panic!(
                "`{name}` ships skills and {} is unreadable ({e})",
                readme.display()
            )
        });
        for (where_, prose) in [
            (readme.display().to_string(), &text),
            (PLUGIN_DOC.into(), &doc),
        ] {
            let missing: Vec<String> = skills(&dir)
                .into_iter()
                .map(|(skill, _)| skill)
                .filter(|skill| !prose.contains(skill.as_str()))
                .collect();
            assert!(
                missing.is_empty(),
                "`{name}` installs {missing:?}, which {where_} never names. A skill a document \
                 omits is one a reader finds by listing the directory.",
            );
        }
    }
}

/// The launcher finds a binary and starts `serve --mcp` with the environment it was given.
///
/// #2230: it used to decide which corpus to serve and refuse a directory with no `.yidam/`, so
/// only the Claude Code plugin got either. Those decisions are the server's now
/// ([`the_server_decides_which_corpus_it_serves`]). What is left is what has to happen before a
/// binary exists, and one translation: `YIDAM_SERVE_TOOLS` becomes `--tools`. A binary
/// older than cli/v0.34.0 does not read the variable, and this script can be newer than the binary
/// it finds, so a launcher that only passed it on served that binary every tool, silently. These cases
/// hold the launcher to the binary's lookup order, the install line, that translation, and that
/// nothing else is done to the working directory, the arguments or the environment.
///
/// `YIDAM_BIN` names a stub that prints where it was started and what it was handed.
#[test]
fn the_launcher_only_finds_the_binary() {
    let launcher = canonical_repo_root().join("yidam/plugin/scripts/serve.sh");
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = tmp.path().canonicalize().expect("canonical tempdir");

    let stub_at = |path: &Path, says: &str| {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
        std::fs::write(
            path,
            format!(
                "#!/bin/sh\nprintf '{says} cwd=%s root=%s tools=%s args=%s\\n' \"$(pwd -P)\" \
                 \"${{YIDAM_ROOT:-}}\" \"${{YIDAM_SERVE_TOOLS:-}}\" \"$*\"\n"
            ),
        )
        .expect("write the stub");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod the stub");
        }
    };
    let project = base.join("project");
    std::fs::create_dir_all(project.join("src")).expect("a project");
    common::git::git(&project, &["init", "-q"]);
    let stub = base.join("named/stub");
    stub_at(&stub, "named");

    let run = |cwd: &Path, env: &[(&str, &str)], path: &str| {
        let mut cmd = std::process::Command::new(&launcher);
        cmd.current_dir(cwd)
            .env_remove("YIDAM_BIN")
            .env_remove("YIDAM_ROOT")
            .env_remove("YIDAM_SERVE_TOOLS")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env("PATH", path)
            .stdin(std::process::Stdio::null());
        for (key, value) in env {
            cmd.env(key, value);
        }
        let out = cmd.output().expect("run the launcher");
        (
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
            out.status.code(),
        )
    };
    let bare = "/usr/bin:/bin";
    let bin = stub.display().to_string();

    // Started where it was started, with `serve --mcp`, and the variables untouched: the server
    // reads `YIDAM_ROOT` itself. A non-empty `YIDAM_SERVE_TOOLS` is also handed over as `--tools`.
    let (out, err, code) = run(
        &project.join("src"),
        &[
            ("YIDAM_BIN", &bin),
            ("YIDAM_ROOT", "shared"),
            ("YIDAM_SERVE_TOOLS", "retrieve,get_node"),
        ],
        bare,
    );
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(
        out,
        format!(
            "named cwd={} root=shared tools=retrieve,get_node \
             args=serve --mcp --tools retrieve,get_node\n",
            project.join("src").display()
        )
    );

    // Unset or empty is every tool: no `--tools`, which the server would refuse empty.
    for env in [vec![], vec![("YIDAM_SERVE_TOOLS", "")]] {
        let mut env = env;
        env.push(("YIDAM_BIN", &bin));
        let (out, err, code) = run(&project, &env, bare);
        assert_eq!(code, Some(0), "{err}");
        assert!(out.ends_with("args=serve --mcp\n"), "{out}");
    }

    // A directory that is not a corpus is not the launcher's to refuse.
    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).expect("a plain directory");
    let (out, err, code) = run(&plain, &[("YIDAM_BIN", &bin)], bare);
    assert_eq!(code, Some(0), "the launcher refused a non-corpus: {err}");
    assert!(out.starts_with("named cwd="), "{out}");

    // `YIDAM_BIN` that is not executable: refused, naming the variable.
    let (out, err, code) = run(&plain, &[("YIDAM_BIN", "/nonexistent/yidam")], bare);
    assert_eq!(code, Some(1), "{out}");
    assert!(
        out.is_empty() && err.contains("YIDAM_BIN") && err.contains("not an executable"),
        "{err}"
    );

    // Else `yidam` on `PATH`, before the project's local build.
    let on_path = base.join("onpath");
    stub_at(&on_path.join("yidam"), "path");
    stub_at(&project.join(".local/bin/yidam"), "local");
    let with_path = format!("{}:{bare}", on_path.display());
    let (out, _, code) = run(&project.join("src"), &[], &with_path);
    assert_eq!(code, Some(0));
    assert!(out.starts_with("path cwd="), "{out}");

    // Else the project's `.local/bin/`, found from the git toplevel, not the working directory
    // and not a corpus `YIDAM_ROOT` names.
    let (out, _, code) = run(
        &project.join("src"),
        &[("YIDAM_ROOT", &plain.display().to_string())],
        bare,
    );
    assert_eq!(code, Some(0));
    assert!(out.starts_with("local cwd="), "{out}");

    // Else the install line, and no server.
    let (out, err, code) = run(&plain, &[], bare);
    assert_eq!(code, Some(1), "{out}");
    assert!(
        out.is_empty() && err.contains("install.sh") && err.contains("YIDAM_BIN"),
        "the missing-binary refusal does not give the install line: {err}"
    );
}

/// `yidam serve --mcp` decides which corpus it serves, and says so, for every client (#2230).
///
/// This is the half the launcher used to do: `YIDAM_ROOT` first, the nearest `.yidam/` at or above
/// it, else the git toplevel; a refusal that names the variable when it was the cause; and
/// `YIDAM_SERVE_TOOLS` as `--tools`. stdin is closed, so a server that loads exits at once and
/// the banner names the corpus it would have served.
#[test]
fn the_server_decides_which_corpus_it_serves() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let base = tmp.path().canonicalize().expect("canonical tempdir");
    let corpus = base.join("shared");
    std::fs::create_dir_all(corpus.join(".yidam")).expect("a corpus");
    std::fs::create_dir_all(corpus.join("notes/deep")).expect("a corpus subdirectory");
    let project = base.join("project");
    std::fs::create_dir_all(project.join("src")).expect("a project");
    common::git::git(&project, &["init", "-q"]);
    let plain = base.join("plain");
    std::fs::create_dir_all(&plain).expect("a plain directory");

    let serve = |cwd: &Path, root: Option<&str>, extra: &[(&str, &str)]| {
        let mut cmd = common::yidam();
        cmd.current_dir(cwd)
            .args(["serve", "--mcp"])
            .stdin(std::process::Stdio::null());
        if let Some(root) = root {
            cmd.env("YIDAM_ROOT", root);
        }
        for (k, v) in extra {
            cmd.env(k, v);
        }
        let out = cmd.output().expect("run serve");
        (
            String::from_utf8_lossy(&out.stdout).to_string(),
            String::from_utf8_lossy(&out.stderr).to_string(),
            out.status.code(),
        )
    };
    let names = |err: &str, root: &Path| {
        err.contains(&format!(
            "serving MCP over stdio — corpus {}",
            root.display()
        ))
    };

    // Named, from a project that is not a corpus; relative to where the server starts.
    let (_, err, code) = serve(&base, Some("shared"), &[]);
    assert_eq!(code, Some(0), "{err}");
    assert!(names(&err, &corpus), "{err}");
    let (_, err, code) = serve(
        &project.join("src"),
        Some(&corpus.display().to_string()),
        &[],
    );
    assert_eq!(code, Some(0), "{err}");
    assert!(names(&err, &corpus), "{err}");

    // Named inside a corpus: the nearest `.yidam/` above it.
    let deep = corpus.join("notes/deep").display().to_string();
    let (_, err, code) = serve(&project, Some(&deep), &[]);
    assert_eq!(code, Some(0), "{err}");
    assert!(names(&err, &corpus), "{err}");

    // A name that starts with `-` is a directory.
    let dashed = base.join("-dashed");
    std::fs::create_dir_all(dashed.join(".yidam")).expect("a dash-named corpus");
    let (_, err, code) = serve(&base, Some("-dashed"), &[]);
    assert_eq!(code, Some(0), "{err}");
    assert!(names(&err, &dashed), "{err}");

    // Named and not a corpus, or not there: refused, naming the variable, serving nothing.
    for named in [
        plain.display().to_string(),
        base.join("absent").display().to_string(),
    ] {
        let (out, err, code) = serve(&project, Some(&named), &[]);
        assert_ne!(code, Some(0), "YIDAM_ROOT={named} was served: {err}");
        assert!(out.is_empty() && !err.contains("serving MCP"), "{err}");
        assert!(
            err.contains("YIDAM_ROOT named this directory"),
            "the refusal does not name the variable for {named}: {err}"
        );
        assert!(err.contains("stop starting the yidam server"), "{err}");
    }

    // Unset or empty: the git toplevel; with no corpus there, refused without naming a variable.
    for root in [None, Some("")] {
        let (out, err, code) = serve(&project.join("src"), root, &[]);
        assert_ne!(code, Some(0), "a project with no .yidam/ was served");
        assert!(out.is_empty(), "the refusal wrote to stdout: {out}");
        assert!(err.contains("no .yidam/ directory"), "{err}");
        assert!(!err.contains("YIDAM_ROOT named"), "{err}");
        // The ordinary refusal, in a project that is not a corpus, owes the hint too (#2230).
        assert!(err.contains("stop starting the yidam server"), "{err}");
    }
    std::fs::create_dir_all(project.join(".yidam")).expect("make the project a corpus");
    for root in [None, Some("")] {
        let (_, err, code) = serve(&project.join("src"), root, &[]);
        assert_eq!(code, Some(0), "{err}");
        assert!(names(&err, &project), "{err}");
    }

    // `YIDAM_SERVE_TOOLS` narrows what is served, as `--tools` does.
    let (_, err, code) = serve(
        &project,
        None,
        &[("YIDAM_SERVE_TOOLS", "retrieve, get_node")],
    );
    assert_eq!(code, Some(0), "{err}");
    assert!(
        err.contains("tools: `retrieve` and `get_node` only"),
        "{err}"
    );
    // Empty is unset.
    let (_, err, code) = serve(&project, None, &[("YIDAM_SERVE_TOOLS", "")]);
    assert_eq!(code, Some(0), "{err}");
    assert!(!err.contains("tools: "), "{err}");
}

// ── what each skill declares ──────────────────────────────────────────────────
//
// #1913, RFC-0075: a skill said where it stops only in prose. An edit that dropped "Stop when
// the first `next` item is a `person` act" left a skill that loaded and passed every test
// above, and an agent that stopped somewhere else or nowhere. Each skill now has a
// `skill.toml` beside its SKILL.md, and these tests hold the prose, the README's `Calls`
// column and the contract to it. Nothing reads the file at runtime: Claude Code loads only
// SKILL.md, and no skill links the declaration.
//
// | mutation | caught by |
// |---|---|
// | a skill directory without a skill.toml | `every_skill_declares_where_it_stops` |
// | a misspelt key, a third state, `ends = "done"` | `a_declaration_refuses_what_it_does_not_define` |
// | a stop sentence edited out of SKILL.md | `every_declared_stop_is_a_sentence_the_skill_says` |
// | a declared call SKILL.md never names, or no contract tool | `every_declared_call_is_a_contract_tool_the_skill_names` |
// | a README `Calls` cell naming a tool the skill does not declare | `the_readme_calls_column_names_only_declared_calls` |
// | the last stop removed from a skill that calls `cycle` or `propose` | `every_skill_that_calls_an_act_tool_declares_a_stop` |
// | the description and the declaration disagree on the state | `every_skill_says_which_of_the_two_states_it_is_for` |

/// The corpus state a skill is for: the fact its description's sentence states in words.
#[derive(serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum State {
    Corpus,
    NoCorpus,
}

/// Where a run ends short of done (RFC-0075 §2). The set is closed. A run that meets no
/// declared stop ends `done`, and `done` is not a variant: a stop is a place a run ends
/// *short* of it.
#[derive(serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum Ends {
    HandedBack,
    Asked,
    Refused,
    Undone,
}

#[derive(serde::Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Stop {
    /// A sentence quoted from SKILL.md.
    when: String,
    ends: Ends,
}

/// A skill's `skill.toml`. `calls` is required, and a skill that calls nothing writes `[]`.
#[derive(serde::Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Declaration {
    state: State,
    calls: Vec<String>,
    #[serde(default)]
    stop: Vec<Stop>,
}

fn declaration(plugin: &Path, skill: &str) -> Declaration {
    let path = plugin.join("skills").join(skill).join("skill.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "{} is missing. Every skill declares the state it is for, the tools it calls and \
             where a run of it stops (RFC-0075); start from a sibling skill's and edit it.",
            path.display()
        )
    });
    toml::from_str(&text)
        .unwrap_or_else(|e| panic!("{} is not a skill declaration: {e}", path.display()))
}

/// The contract's tools by name, with the tier each is served in.
fn contract_tools() -> BTreeMap<String, String> {
    json("yidam/cli/mcp-contract.json")["tools"]
        .as_array()
        .expect("tools is an array")
        .iter()
        .map(|t| {
            (
                t["name"].as_str().expect("a tool has a name").to_string(),
                t["tier"].as_str().expect("a tool has a tier").to_string(),
            )
        })
        .collect()
}

/// Runs of whitespace collapsed to one space, so a quoted sentence still matches where the
/// prose wraps it across a line break.
fn collapsed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The `Calls` cell of each three-column table row whose first cell is a backticked name, as
/// (name, cell). Rows of other tables come back too, and the caller asks only for skills.
fn readme_calls(readme: &str) -> BTreeMap<String, String> {
    readme
        .lines()
        .filter_map(|line| {
            let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
            let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
            let [skill, _, calls] = cells.as_slice() else {
                return None;
            };
            let skill = skill.strip_prefix('`')?.strip_suffix('`')?;
            Some((skill.to_string(), (*calls).to_string()))
        })
        .collect()
}

/// RFC-0075 §3 check 1: every skill directory holds a `skill.toml`, and it parses.
///
/// A missing file panics in `declaration` with the directory named, the way a missing
/// SKILL.md panics in `skills`. A call listed twice or a stop declared twice is a copy that
/// went wrong. A `when` shorter than three words is a fragment that matches almost any body,
/// so check 6 would pass it without holding anything.
#[test]
fn every_skill_declares_where_it_stops() {
    let mut read = 0;
    for (_, dir) in marketplace_plugins() {
        for (name, _) in skills(&dir) {
            let d = declaration(&dir, &name);
            read += 1;
            let calls: BTreeSet<&String> = d.calls.iter().collect();
            assert_eq!(
                calls.len(),
                d.calls.len(),
                "skills/{name}/skill.toml lists a call twice: {:?}",
                d.calls
            );
            let whens: BTreeSet<String> = d.stop.iter().map(|s| collapsed(&s.when)).collect();
            assert_eq!(
                whens.len(),
                d.stop.len(),
                "skills/{name}/skill.toml declares the same stop twice"
            );
            for w in &whens {
                assert!(
                    w.split(' ').count() >= 3,
                    "skills/{name}/skill.toml declares a stop at \"{w}\", which is too short to \
                     be a sentence the body says rather than a fragment any body contains"
                );
            }
        }
    }
    assert!(read > 0, "no skill was read, so the check above is vacuous");
}

/// RFC-0075 §1 and §3 check 7: the declaration admits what it defines and nothing else.
///
/// Every real declaration parses, so without these cases nothing shows that a misspelt key,
/// a third state or a stop that ends `done` would fail.
#[test]
fn a_declaration_refuses_what_it_does_not_define() {
    let parse = |s: &str| toml::from_str::<Declaration>(s);
    assert!(
        parse("state = \"no-corpus\"\ncalls = []\n").is_ok(),
        "the smallest declaration did not parse, so every refusal below is vacuous"
    );
    for (text, what) in [
        (
            "state = \"corpus\"\ncalls = []\n[[stop]]\nwhen = \"a b c\"\nends = \"done\"\n",
            "a stop that ends `done`",
        ),
        (
            "state = \"corpus\"\ncalls = []\n[[stop]]\nwhen = \"a b c\"\nends = \"stopped\"\n",
            "a status outside the four",
        ),
        (
            "state = \"corpus\"\ncalls = []\nstops = []\n",
            "a misspelt key",
        ),
        (
            "state = \"corpus\"\ncalls = []\n[[stop]]\nwhen = \"a b c\"\nends = \"asked\"\n\
             why = \"x\"\n",
            "an unknown key in a stop",
        ),
        ("state = \"corpus\"\n", "no `calls`"),
        ("state = \"maybe\"\ncalls = []\n", "a third state"),
    ] {
        assert!(parse(text).is_err(), "a declaration with {what} parsed");
    }
}

/// RFC-0075 §3 check 6, the one #1913 asks for: every declared stop is a sentence the skill
/// says.
///
/// Compared with whitespace collapsed, because the prose wraps and a quoted sentence can cross
/// a line break. Removing a stop sentence from SKILL.md fails here until the declaration loses
/// the same stop, and that edit shows in review as a deleted promise.
#[test]
fn every_declared_stop_is_a_sentence_the_skill_says() {
    let mut stops = 0;
    let mut missing = Vec::new();
    for (_, dir) in marketplace_plugins() {
        for (name, text) in skills(&dir) {
            let body = collapsed(&text);
            for stop in declaration(&dir, &name).stop {
                stops += 1;
                if !body.contains(&collapsed(&stop.when)) {
                    missing.push(format!(
                        "  skills/{name}, ending {:?}: \"{}\"",
                        stop.ends, stop.when
                    ));
                }
            }
        }
    }
    assert!(
        stops > 0,
        "no skill declares a stop, so the check above is vacuous"
    );
    assert!(
        missing.is_empty(),
        "a skill.toml declares a stop its SKILL.md no longer says:\n{}\n\
         An agent follows the prose, so a stop missing from it is a place the run no longer \
         ends. Put the sentence back, or remove the stop from skill.toml in the same change.",
        missing.join("\n")
    );
}

/// RFC-0075 §3 checks 3 and 4: every declared call is a contract tool, and one the skill's
/// prose names in code font.
///
/// A declared call SKILL.md never mentions is a call no agent was told to make. The converse
/// is not asserted: a body may name a tool to contrast it, as `citing-a-dependency` does with
/// `retrieve`, and that mention is not a call.
#[test]
fn every_declared_call_is_a_contract_tool_the_skill_names() {
    let tools = contract_tools();
    assert!(
        tools.contains_key("cycle"),
        "the contract parse came back without `cycle`, so every check below is vacuous"
    );
    let mut declared = 0;
    let mut wrong = Vec::new();
    for (_, dir) in marketplace_plugins() {
        for (name, text) in skills(&dir) {
            let named = code_identifiers(&text);
            for call in declaration(&dir, &name).calls {
                declared += 1;
                if !tools.contains_key(&call) {
                    wrong.push(format!(
                        "  skills/{name}: `{call}` is not a tool in mcp-contract.json"
                    ));
                } else if !named.contains(&call) {
                    wrong.push(format!(
                        "  skills/{name}: `{call}` is declared and SKILL.md never names it"
                    ));
                }
            }
        }
    }
    assert!(
        declared > 0,
        "no skill declares a call, so the check above is vacuous"
    );
    assert!(
        wrong.is_empty(),
        "a skill.toml declares a call that does not hold:\n{}",
        wrong.join("\n")
    );
}

/// RFC-0075 §3 check 5: the plugin README's `Calls` cell names only tools the skill declares.
///
/// The cell may name fewer, since `reading-a-corpus`'s ends in `…`. It may not name one the
/// declaration lacks: that table was a second hand-kept copy of what each skill calls, and
/// five of its rows disagreed with their bodies before the declaration existed.
#[test]
fn the_readme_calls_column_names_only_declared_calls() {
    let tools = contract_tools();
    for (plugin, dir) in marketplace_plugins() {
        let readme = dir.join("README.md");
        let rows = readme_calls(
            &std::fs::read_to_string(&readme)
                .unwrap_or_else(|e| panic!("{} is unreadable ({e})", readme.display())),
        );
        for (name, _) in skills(&dir) {
            let cell = rows.get(&name).unwrap_or_else(|| {
                panic!(
                    "`{plugin}`'s {} has no `| `{name}` | … | Calls |` row, so nothing says \
                     what the skill calls",
                    readme.display()
                )
            });
            let declared: BTreeSet<String> = declaration(&dir, &name).calls.into_iter().collect();
            let undeclared: Vec<String> = code_identifiers(cell)
                .into_iter()
                .filter(|w| tools.contains_key(w) && !declared.contains(w))
                .collect();
            assert!(
                undeclared.is_empty(),
                "{}'s `Calls` cell for `{name}` names {undeclared:?}, which \
                 skills/{name}/skill.toml does not declare. Add the call to the declaration, or \
                 take it out of the cell.",
                readme.display()
            );
        }
    }
}

/// RFC-0075 §3 check 8: a skill that calls an `act`-tier tool declares at least one stop.
///
/// Those are the skills whose next sentence writes, so a stop that silently goes missing costs
/// the most there. The tier is read from the contract, so a tool moved into `act` brings every
/// skill that calls it under this check.
#[test]
fn every_skill_that_calls_an_act_tool_declares_a_stop() {
    let act: BTreeSet<String> = contract_tools()
        .into_iter()
        .filter(|(_, tier)| tier == "act")
        .map(|(tool, _)| tool)
        .collect();
    assert!(
        !act.is_empty(),
        "the contract has no `act`-tier tool, so the check below is vacuous"
    );
    let mut callers = 0;
    for (_, dir) in marketplace_plugins() {
        for (name, _) in skills(&dir) {
            let d = declaration(&dir, &name);
            let writes: Vec<&String> = d.calls.iter().filter(|c| act.contains(*c)).collect();
            if writes.is_empty() {
                continue;
            }
            callers += 1;
            assert!(
                !d.stop.is_empty(),
                "skills/{name} calls {writes:?}, which are `act`-tier, and declares no stop. A \
                 skill that can write says where it stops writing."
            );
        }
    }
    assert!(
        callers > 0,
        "no skill declares an `act`-tier call, so the check above is vacuous"
    );
}

// ── the hooks module ──────────────────────────────────────────────────────────────────────────
//
// `yidam/plugin/hooks/` changes Claude Code itself: a review pane, a tool, a row above the
// prompt. It is TypeScript nobody compiles here, and what it can run is one table,
// `COMMANDS` in `hooks/yidam.ts`. `gates/plugin_mod.rs` holds that table to the files it names;
// the three tests below hold it to the binary, which a gate may not start.

/// The flag that stops each writing command the module runs from writing.
///
/// **A roster, and meant to be.** Which flag makes a writer read is a fact about that one
/// command, and `--help-all` does not carry it. So a writer the table gains fails here until a
/// person names its flag, and an entry that has stopped being true fails too.
const READ_ONLY_FLAG: &[(&str, &str)] = &[("regen", "--check")];

/// The module's reports all arrive through `--format json`, so a command it names has to exist
/// and has to offer the flag — on the binary this tree builds, not the one the table was
/// written against.
#[test]
fn every_command_the_module_runs_exists_and_answers_in_json() {
    let offered = common::commands_from_help();
    for row in common::plugin_commands() {
        let command = row.argv[0].as_str();
        assert!(
            offered.contains(command),
            "{}'s `{}` row runs `yidam {command}`, which `yidam --help-all` does not list",
            common::PLUGIN_COMMAND_TABLE,
            row.id
        );
        assert!(
            common::advertises_format(&[command]),
            "{}'s `{}` row runs `yidam {command} --format json`, and `yidam {command} --help` \
             offers no `--format`",
            common::PLUGIN_COMMAND_TABLE,
            row.id
        );
    }
}

/// The module reviews; it must never write. `--help-all` marks every command that does, so a
/// marked command in the table has to carry the flag that stops it.
#[test]
fn a_command_that_writes_is_run_with_the_flag_that_stops_it() {
    let writers = common::writers_from_help();
    let rows = common::plugin_commands();

    for row in &rows {
        let command = row.argv[0].as_str();
        if !writers.get(command).copied().unwrap_or(false) {
            continue;
        }
        let Some((_, flag)) = READ_ONLY_FLAG.iter().find(|(c, _)| *c == command) else {
            panic!(
                "{}'s `{}` row runs `yidam {command}`, which `--help-all` marks as writing, \
                 and READ_ONLY_FLAG names no flag that stops it. The plugin's module is \
                 read-only: name the flag here and put it in the row, or take the row out.",
                common::PLUGIN_COMMAND_TABLE,
                row.id
            )
        };
        assert!(
            row.argv.iter().any(|arg| arg == flag),
            "{}'s `{}` row runs `yidam {}` without `{flag}`, so it writes",
            common::PLUGIN_COMMAND_TABLE,
            row.id,
            row.argv.join(" ")
        );
    }

    for (command, flag) in READ_ONLY_FLAG {
        assert_eq!(
            writers.get(*command),
            Some(&true),
            "READ_ONLY_FLAG excuses `{command}`, which `--help-all` no longer marks as writing"
        );
        assert!(
            rows.iter().any(|row| row.argv[0] == *command),
            "READ_ONLY_FLAG excuses `{command}`, which the table no longer runs"
        );
        let help = common::yidam()
            .args([*command, "--help"])
            .output()
            .expect("running --help");
        assert!(
            String::from_utf8_lossy(&help.stdout).contains(flag),
            "READ_ONLY_FLAG says `{flag}` stops `yidam {command}`, and its `--help` names no \
             such flag"
        );
    }
}

/// `report.schema.json` leaves the rows of `diff` undeclared on purpose — its golden is empty,
/// and the schema invents nothing — so the gate cannot hold what the module reads from them.
/// This does, by making a change and asking for the report.
#[test]
fn the_diff_fields_the_module_reads_are_ones_the_binary_writes() {
    let fixture = canonical_repo_root().join("yidam/sdks/parity/fixtures/reports/basic/repo");
    let corpus = common::stage(&fixture, "establish: fixture");
    let dir = corpus.path();

    // One node with one link: a row under `nodes[]` and a row under `edges[]`.
    let node = dir.join(".yidam/corpus/concept/backwater.yml");
    std::fs::write(
        &node,
        "class: concept\n\
         label: Backwater\n\
         description: A reach the tailwater holds up.\n\
         properties:\n  datum: navd88\n\
         links:\n  - target: ../concept/tailwater.yml\n    relationship: depends-on\n",
    )
    .unwrap();
    common::git::git_at(dir, &["add", "-A"], common::git::FIXTURE_DATE);
    common::git::git_at(
        dir,
        &["commit", "-q", "-m", "establish: backwater"],
        common::git::FIXTURE_DATE,
    );

    let report = common::run(dir, &["diff", "HEAD~1..HEAD", "--format", "json"])
        .ok()
        .json();
    let mut written = BTreeSet::new();
    common::paths_of(&report, "", &mut written);

    let rows = common::plugin_commands();
    let row = rows
        .iter()
        .find(|row| row.argv[0] == "diff")
        .expect("the module's table has a `diff` row");
    assert!(
        row.reads.iter().any(|path| path.starts_with("nodes[]."))
            && row.reads.iter().any(|path| path.starts_with("edges[]."))
    );
    for path in &row.reads {
        assert!(
            written.contains(path),
            "the module reads `{path}` from `yidam diff --format json`, and a range that adds \
             a node and an edge writes no such field. It wrote: {written:?}"
        );
    }
}
