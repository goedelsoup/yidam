//! The `openai` profile's conformance run (RFC-0027 §7).
//!
//! A profile is a projection of the frozen list, so everything here is read from
//! `tools.json`: the profile's tool names from its `profiles.openai.tools`, the canonical
//! tools it must refuse from `tools`, the call each profile tool projects from its `projects`
//! and `call`. A list written here would be the second freeze RFC-0005 caught in
//! `mcp_serve.rs`.
//!
//! Cases live under `yidam/sdks/parity/mcp/profiles/openai/cases/` in the canonical cases'
//! format, run against the same fixture corpora, plus one assertion of their own: `projects`,
//! which runs the projected canonical call on a server started without the profile and
//! requires the profile's `yidam.retrieve` to equal it.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;

use super::mcp_serve::{
    check_case, contract, contract_dir, declared_capabilities, stage_corpus, McpClient, ASSERTIONS,
};

/// The base every case's `url` is rendered under. Loopback, which §5 accepts.
const BASE: &str = "http://localhost:8787";

fn profile_entry() -> Value {
    contract()["profiles"]["openai"].clone()
}

fn profile_dir() -> PathBuf {
    contract_dir().join("profiles/openai")
}

fn profile_cases() -> Vec<Value> {
    let mut cases = Vec::new();
    for entry in walkdir::WalkDir::new(profile_dir().join("cases"))
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
    {
        cases.push(
            serde_json::from_str(&std::fs::read_to_string(entry.path()).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", entry.path().display())),
        );
    }
    assert!(
        !cases.is_empty(),
        "no profile cases found — the scan is broken"
    );
    cases
}

fn spawn_profile(repo: &std::path::Path) -> McpClient {
    McpClient::spawn_with(repo, &["--profile", "openai", "--public-base", BASE])
}

/// The profile's tool names, in the order `tools/list` serves them.
fn profile_tool_names() -> Vec<String> {
    profile_entry()["tools"]
        .as_object()
        .expect("profiles.openai.tools is an object")
        .keys()
        .cloned()
        .collect()
}

#[test]
fn every_profile_case_answers_its_own_contract() {
    let mut by_corpus: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for case in profile_cases() {
        let corpus = case["corpus"].as_str().unwrap_or("corpus").to_string();
        by_corpus.entry(corpus).or_default().push(case);
    }
    // Case 8 needs the corpus where both refusals apply, whether or not a file names it.
    by_corpus.entry("corpus-unschematised".into()).or_default();

    for (corpus, cases) in &by_corpus {
        let repo = stage_corpus(corpus);
        let mut client = spawn_profile(repo.path());
        let capabilities = client.initialize();

        // Case 2: the handshake says which vocabulary is live. Everything else the block
        // declares is still the corpus's truth, `act` aside: the profile withholds it.
        assert_eq!(
            capabilities["profile"], "openai",
            "{corpus}: {capabilities}"
        );
        for (name, expected) in declared_capabilities(corpus) {
            if name == "act" {
                continue;
            }
            assert_eq!(
                capabilities[&name], expected,
                "{corpus}: under the profile a server declares `{name}` other than \
                 corpora.json says — the profile is orthogonal to what a corpus can back"
            );
        }
        assert_eq!(
            capabilities["act"], false,
            "{corpus}: the profile is read-only"
        );

        // Case 1: `tools/list` is exactly the profile's tools, read from `tools.json`.
        let listed = client.request("tools/list", json!({}));
        let tools = listed["tools"].as_array().unwrap();
        let names: Vec<String> = tools
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(names, profile_tool_names(), "{corpus}");

        // Case 9, the half a harness can check without restating the generator: each served
        // schema compiles, carries the projected tool's own schema where it embeds one, and
        // is the schema every case response below is validated against.
        let mut validators = BTreeMap::new();
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let entry = &profile_entry()["tools"][name];
            assert_eq!(tool["description"], entry["description"], "{name}");
            assert_eq!(tool["inputSchema"], entry["inputSchema"], "{name}");
            // A profile renders a tool and adds no behaviour to it, so it carries the
            // projected tool's hints and is read-only (contract 0.53.0, #2447).
            let projected = contract()["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == entry["projects"])
                .unwrap()["annotations"]
                .clone();
            assert_eq!(tool["annotations"], projected, "{name}");
            assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
            let schema = &tool["outputSchema"];
            assert_eq!(schema["type"], "object", "{name}: {schema}");
            if entry["projects"] == "retrieve" {
                let canonical = contract()["tools"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|t| t["name"] == "retrieve")
                    .unwrap()["outputSchema"]
                    .clone();
                assert_eq!(
                    schema["properties"]["yidam"]["properties"]["retrieve"], canonical,
                    "`search` must declare the canonical `retrieve` schema under \
                     `yidam.retrieve`, not a copy of it"
                );
            }
            let validator = jsonschema::validator_for(schema)
                .unwrap_or_else(|e| panic!("`{name}`'s served outputSchema does not compile: {e}"));
            validators.insert(name.to_string(), validator);
        }

        // Cases 3 and 8: every canonical tool refuses with `not-in-profile`, backed or not.
        // Over `corpus-unschematised/` `query` is also unbacked, so a server checking the
        // capability first answers `capability-not-supported` here and fails.
        for tool in contract()["tools"].as_array().unwrap() {
            let name = tool["name"].as_str().unwrap();
            let text = client.tool_refusal(name, json!({}));
            assert!(
                text.starts_with("not-in-profile"),
                "{corpus}: `{name}` under the profile refused with something other than \
                 `not-in-profile`\n{text}"
            );
            assert!(
                text.contains("openai") && text.contains(name),
                "{corpus}: the refusal names neither the profile nor the tool\n{text}"
            );
        }
        let unknown = client.tool_refusal("no_such_tool", json!({}));
        assert!(unknown.starts_with("unknown-tool:"), "{unknown}");

        let mut canonical: Option<McpClient> = None;
        for case in cases {
            let tool = case["tool"].as_str().unwrap();
            if let Some(refused) = case["expect"]["refused"].as_str() {
                let text = client.tool_refusal(tool, case["call"].clone());
                assert!(
                    text.contains(refused),
                    "{corpus}: `{tool}` refused {} without `{refused}`: {text}\n{}",
                    case["call"],
                    case["why"]
                );
                continue;
            }
            let response = client.tool_json(tool, case["call"].clone());

            // Case 4: the projection is invertible.
            if case["expect"]["projects"] == true {
                let entry = &profile_entry()["tools"][tool];
                let projected = entry["projects"].as_str().unwrap();
                let mut call = entry["call"].as_object().cloned().unwrap_or_default();
                for (k, v) in case["call"].as_object().unwrap() {
                    call.insert(k.clone(), v.clone());
                }
                let server = canonical.get_or_insert_with(|| {
                    let mut c = McpClient::spawn(repo.path());
                    c.initialize();
                    c
                });
                let answer = server.tool_json(projected, Value::Object(call));
                assert_eq!(
                    response["yidam"][projected], answer,
                    "{corpus}: `{tool}` {} carries a `yidam.{projected}` that is not what \
                     `{projected}` answers — the profile is a second contract, not a projection",
                    case["call"]
                );
            }

            let mut plain = case.clone();
            if let Some(expect) = plain["expect"].as_object_mut() {
                expect.remove("projects");
            }
            check_case(&plain, &response);

            let errors: Vec<String> = validators[tool]
                .iter_errors(&response)
                .map(|e| format!("{} at {}", e, e.instance_path()))
                .collect();
            assert!(
                errors.is_empty(),
                "{corpus}: `{tool}` answered {} outside its served outputSchema:\n{}",
                case["call"],
                errors.join("\n")
            );
        }
    }
}

/// Every profile case asserts only what the runner reads.
#[test]
fn every_profile_case_expects_only_what_the_runner_asserts() {
    for case in profile_cases() {
        let expect = case["expect"]
            .as_object()
            .unwrap_or_else(|| panic!("`{}` has no `expect` object", case["tool"]));
        for key in expect.keys() {
            assert!(
                ASSERTIONS.contains(&key.as_str()) || key == "projects",
                "`{}` expects `{key}`, which the profile runner does not read\n{}",
                case["tool"],
                case["why"]
            );
        }
        assert!(
            profile_tool_names()
                .iter()
                .any(|n| case["tool"] == n.as_str()),
            "`{}` is not a tool of the profile",
            case["tool"]
        );
    }
}

/// §5: the profile refuses to start without a base, naming both places one is declared.
#[test]
fn the_profile_refuses_to_start_without_a_public_base() {
    let repo = stage_corpus("corpus");
    let out = crate::common::yidam()
        .args(["serve", "--mcp", "--profile", "openai"])
        .current_dir(repo.path())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success(), "the profile started with no base");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--public-base") && stderr.contains("public_base"),
        "the refusal does not name both the flag and the key:\n{stderr}"
    );
}

/// §5: a base in the corpus's own config is enough, and `--public-base` overrides it.
#[test]
fn a_configured_public_base_is_read_and_the_flag_overrides_it() {
    let repo = stage_corpus("corpus");
    let config = repo.path().join(".yidam/config.toml");
    let existing = std::fs::read_to_string(&config).unwrap_or_default();
    std::fs::write(
        &config,
        format!("public_base = \"https://corpus.example.org/\"\n{existing}"),
    )
    .unwrap();

    let mut configured = McpClient::spawn_with(repo.path(), &["--profile", "openai"]);
    configured.initialize();
    let hit = configured.tool_json("fetch", json!({"id": "concept/knowledge-graph"}));
    assert_eq!(
        hit["url"],
        "https://corpus.example.org/node/concept/knowledge-graph"
    );

    let mut flagged = spawn_profile(repo.path());
    flagged.initialize();
    let hit = flagged.tool_json("fetch", json!({"id": "concept/knowledge-graph"}));
    assert_eq!(hit["url"], format!("{BASE}/node/concept/knowledge-graph"));
}

/// A server started without `--profile` or `--tools` is the canonical one: it declares
/// `profile: null` and `tools: null`.
#[test]
fn the_canonical_server_declares_no_profile() {
    let repo = stage_corpus("corpus");
    let mut client = McpClient::spawn(repo.path());
    let capabilities = client.initialize();
    assert_eq!(capabilities["profile"], Value::Null, "{capabilities}");
    assert_eq!(capabilities["tools"], Value::Null, "{capabilities}");
}

/// The names `tools/list` serves, in order.
fn listed_names(client: &mut McpClient) -> Vec<String> {
    client.request("tools/list", json!({}))["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

/// `--tools` serves a subset of the canonical tools, and the handshake says which (#2442).
///
/// Named out of the contract's order, so the test also holds the server to that order. Every
/// other canonical tool refuses with `not-in-profile`, before its tier is consulted, and a
/// name that is no tool at all is still `unknown-tool`.
#[test]
fn tools_serves_only_the_named_canonical_tools() {
    let repo = stage_corpus("corpus");
    let mut client = McpClient::spawn_with(
        repo.path(),
        &["--tools", "open_questions,retrieve,get_node"],
    );
    let init = client.request("initialize", json!({"protocolVersion": "2024-11-05"}));
    let served = ["retrieve", "get_node", "open_questions"];
    assert_eq!(
        init["capabilities"]["yidam"]["tools"],
        json!(served),
        "{init}"
    );
    assert_eq!(init["capabilities"]["yidam"]["profile"], Value::Null);
    let instructions = init["instructions"].as_str().unwrap();
    assert!(
        instructions.starts_with(contract()["instructions"].as_str().unwrap()),
        "the contract's own string is no longer the start of the handshake's"
    );
    assert!(
        instructions.ends_with(
            "This server was started to serve only `retrieve`, `get_node` and \
             `open_questions`, which `capabilities.yidam.tools` lists: every other tool named \
             here is refused with `not-in-profile`."
        ),
        "{instructions}"
    );

    assert_eq!(listed_names(&mut client), served);
    client.tool_json("retrieve", json!({"query": "knowledge graph"}));

    let refused = client.tool_refusal("claims", json!({}));
    assert!(
        refused.starts_with("not-in-profile: `claims` is a canonical tool")
            && refused.contains("`retrieve`, `get_node` and `open_questions`"),
        "{refused}"
    );
    let unknown = client.tool_refusal("no_such_tool", json!({}));
    assert!(unknown.starts_with("unknown-tool:"), "{unknown}");
}

/// `[serve] tools` is read from the corpus's config, and `--tools` overrides it for one run.
#[test]
fn a_configured_tool_list_is_read_and_the_flag_overrides_it() {
    let repo = stage_corpus("corpus");
    let config = repo.path().join(".yidam/config.toml");
    let existing = std::fs::read_to_string(&config).unwrap_or_default();
    let with_key = match existing.contains("[serve]") {
        true => existing.replacen("[serve]", "[serve]\ntools = [\"get_node\"]", 1),
        false => format!("{existing}\n[serve]\ntools = [\"get_node\"]\n"),
    };
    std::fs::write(&config, with_key).unwrap();

    let mut configured = McpClient::spawn(repo.path());
    assert_eq!(configured.initialize()["tools"], json!(["get_node"]));
    assert_eq!(listed_names(&mut configured), ["get_node"]);

    let mut flagged = McpClient::spawn_with(repo.path(), &["--tools", "retrieve"]);
    assert_eq!(flagged.initialize()["tools"], json!(["retrieve"]));
    assert_eq!(listed_names(&mut flagged), ["retrieve"]);
}

/// A name that is not a canonical tool refuses the server at the command, naming the name, and
/// `--tools` beside `--profile` is refused, because a profile's tools replace the canonical ones.
#[test]
fn tools_refuses_an_unknown_name_and_a_profile() {
    let repo = stage_corpus("corpus");
    let run = |args: &[&str]| {
        let out = crate::common::yidam()
            .args(["serve", "--mcp"])
            .args(args)
            .current_dir(repo.path())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(!out.status.success(), "{args:?} started");
        String::from_utf8_lossy(&out.stderr).to_string()
    };
    let unknown = run(&["--tools", "retrieve,search"]);
    assert!(
        unknown.contains("`search`, which is not a canonical tool"),
        "{unknown}"
    );
    let empty = run(&["--tools", ","]);
    assert!(empty.contains("names no tool"), "{empty}");
    let both = run(&[
        "--tools",
        "retrieve",
        "--profile",
        "openai",
        "--public-base",
        BASE,
    ]);
    assert!(both.contains("cannot be used with"), "{both}");
}
