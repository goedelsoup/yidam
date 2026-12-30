//! `yidam show` and `yidam claims` — the CLI twins of the MCP tools `get_node` and `claims`
//! (#2443).
//!
//! Both dispatch to the tools' own handlers, so what is held here is the part the handlers do
//! not own: `--select`, the text rendering, the refusals, and that the JSON is the tool's
//! answer.

use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;

use serde_json::{json, Value};

use crate::common::{self, Example};

fn payload(out: &str) -> Value {
    serde_json::from_str(out).unwrap_or_else(|e| panic!("not JSON: {e}\n{out}"))
}

#[test]
fn a_bare_show_prints_the_node_without_its_prose() {
    let e = Example::materialize("streamflow");
    let (stdout, stderr, code) = e.run(&["show", "concept/low-flow"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("label: Low flow\n"), "{stdout}");
    assert!(
        stdout.contains("refines -> concept/base-flow-separation\n"),
        "{stdout}"
    );
    assert!(stdout.contains("--select body"), "{stdout}");
    assert!(
        !stdout.contains("claim_tag"),
        "the instance text is asked for, not printed by default:\n{stdout}"
    );
}

#[test]
fn select_body_is_the_file_text_and_one_property_prints_bare() {
    let e = Example::materialize("streamflow");
    let file =
        std::fs::read_to_string(e.path().join(".yidam/corpus/concept/low-flow.yml")).unwrap();
    let (stdout, stderr, code) = e.run(&["show", "concept/low-flow.yml", "--select", "body"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout.trim_end(), file.trim_end());

    let (stdout, _, code) = e.run(&[
        "show",
        "concept/low-flow",
        "--select",
        "properties.claim_tag",
    ]);
    assert_eq!(code, 0);
    assert_eq!(stdout, "inference\n");
}

#[test]
fn a_projection_in_json_carries_the_id_and_the_selected_fields_only() {
    let e = Example::materialize("streamflow");
    let (out, stderr, code) = e.run(&[
        "show",
        "concept/low-flow",
        "--select",
        "label,links",
        "--format",
        "json",
    ]);
    assert_eq!(code, 0, "{stderr}");
    let p = payload(&out);
    assert_eq!(p["id"], "concept/low-flow");
    assert_eq!(p["label"], "Low flow");
    assert!(p["links"].as_array().is_some_and(|l| !l.is_empty()), "{p}");
    assert!(p.get("content").is_none(), "{p}");
    assert!(p.get("description").is_none(), "{p}");
}

#[test]
fn an_unknown_field_and_an_unknown_node_are_refused_with_the_way_out() {
    let e = Example::materialize("streamflow");
    let (_, stderr, code) = e.run(&["show", "concept/low-flow", "--select", "lable"]);
    assert_ne!(code, 0);
    assert!(stderr.contains("\"lable\""), "{stderr}");
    assert!(stderr.contains("label"), "{stderr}");

    let (_, stderr, code) = e.run(&["show", "concept/low-flwo"]);
    assert_ne!(code, 0);
    assert!(stderr.contains("unknown-node"), "{stderr}");

    // `claims --node` refuses it the same way, rather than reading a typo as a node that
    // asserts nothing.
    let (_, stderr, code) = e.run(&["claims", "--node", "concept/low-flwo"]);
    assert_ne!(code, 0);
    assert!(stderr.contains("unknown-node"), "{stderr}");
}

#[test]
fn claims_print_the_standing_first_and_the_count() {
    let e = Example::materialize("streamflow");
    let (stdout, stderr, code) = e.run(&[
        "claims",
        "--node",
        "concept/low-flow",
        "--standing",
        "inference",
    ]);
    assert_eq!(code, 0, "{stderr}");
    let lines: Vec<&str> = stdout.lines().filter(|l| l.starts_with('[')).collect();
    assert!(!lines.is_empty(), "{stdout}");
    assert!(
        lines.iter().all(|l| l.starts_with("[inference")),
        "{stdout}"
    );
    assert!(stdout.contains("    concept/low-flow"), "{stdout}");
    assert!(stdout.trim_end().ends_with(" claims"), "{stdout}");

    let (_, stderr, code) = e.run(&["claims", "--standing", "certain"]);
    assert_ne!(
        code, 0,
        "a standing outside the vocabulary is refused: {stderr}"
    );
}

/// The CLI's JSON is the tool's answer: `show` with no `--select` equals `get_node`, and
/// `claims` equals `claims`, against the same corpus.
#[test]
fn the_cli_and_the_mcp_tools_give_the_same_answer() {
    let e = Example::materialize("streamflow");
    let corpus = e.path();

    let mut child = common::yidam()
        .args(["serve", "--mcp", "--root"])
        .arg(&corpus)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawning yidam serve --mcp");
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut ask = |id: u64, method: &str, params: Value| -> Value {
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
        )
        .unwrap();
        stdin.flush().unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).expect("response is JSON")["result"].clone()
    };
    ask(1, "initialize", json!({"protocolVersion": "2024-11-05"}));
    let mut tool = |id: u64, name: &str, arguments: Value| -> Value {
        let result = ask(
            id,
            "tools/call",
            json!({"name": name, "arguments": arguments}),
        );
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
    };

    let served = tool(10, "get_node", json!({"id": "reach/tailwater"}));
    let (out, stderr, code) = e.run(&["show", "reach/tailwater", "--format", "json"]);
    assert_eq!(code, 0, "{stderr}");
    let cli = payload(&out);
    for field in [
        "id",
        "origin",
        "class",
        "label",
        "description",
        "content",
        "links",
        "aliases",
    ] {
        assert_eq!(
            served[field], cli[field],
            "show and get_node disagree about `{field}`"
        );
    }

    for (n, (args, cli_args)) in [
        (json!({}), vec![]),
        (json!({"standing": "open"}), vec!["--standing", "open"]),
        (
            json!({"class": "gage", "k": 2}),
            vec!["--class", "gage", "--k", "2"],
        ),
        (
            json!({"node": "concept/low-flow"}),
            vec!["--node", "concept/low-flow"],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let served = tool(20 + n as u64, "claims", args.clone());
        let mut argv = vec!["claims", "--format", "json"];
        argv.extend(cli_args);
        let (out, stderr, code) = e.run(&argv);
        assert_eq!(code, 0, "{stderr}");
        let cli = payload(&out);
        for field in ["claims", "returned", "total", "class_resolved_from"] {
            assert_eq!(
                served[field], cli[field],
                "{args}: the MCP tool and the CLI disagree about `{field}`"
            );
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// `show` answers from the node's own files, and a corpus that records what it is asked still
/// records this (#2685).
#[test]
fn a_recording_corpus_records_a_show() {
    let e = Example::materialize("streamflow");
    let config = e.path().join(".yidam/config.toml");
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    assert!(!text.contains("[serve]"), "fold the key into its table");
    let (plain, _, _) = e.run(&["show", "concept/low-flow", "--format", "json"]);
    std::fs::write(&config, format!("{text}\n[serve]\nrecord = true\n")).unwrap();
    // The record refuses to open where git would offer to commit it.
    std::fs::write(e.path().join(".gitignore"), ".yidam/record/\n").unwrap();
    let (recorded, stderr, code) = e.run(&["show", "concept/low-flow", "--format", "json"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(payload(&plain)["content"], payload(&recorded)["content"]);
    let lines = std::fs::read_to_string(e.path().join(".yidam/record/calls.jsonl")).unwrap();
    assert_eq!(lines.lines().count(), 1, "{lines}");
    assert!(lines.contains("get_node"), "{lines}");
}

/// `show class/name` reads two files, so a dependency that does not load does not stop it
/// (#2685). `claims` loads the corpus, and is here to show that this one does not load.
#[test]
fn a_broken_dependency_does_not_stop_a_show() {
    let e = Example::materialize("streamflow");
    let (whole, _, _) = e.run(&["show", "concept/low-flow", "--format", "json"]);
    let lock = e.path().join(".yidam/tonpa/tonpa.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "packages = [\n").unwrap();
    let (_, stderr, code) = e.run(&["claims", "--node", "concept/low-flow"]);
    assert_ne!(
        code, 0,
        "the dependency set was meant not to load: {stderr}"
    );

    let (shown, stderr, code) = e.run(&["show", "concept/low-flow", "--format", "json"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(shown, whole);
}

/// A class file that cannot be read is not a class that declares nothing: the names it derives
/// for a node would be missing, and the answer would not say so. `show` stops, as loading the
/// corpus does (#2685).
#[cfg(unix)]
#[test]
fn a_class_file_that_cannot_be_read_stops_a_show() {
    use std::os::unix::fs::PermissionsExt;
    let e = Example::materialize("streamflow");
    let class = e.path().join(".yidam/corpus/concept.ont.yml");
    std::fs::set_permissions(&class, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&class).is_ok() {
        return; // Running as root, where no file refuses to be read.
    }
    let (stdout, stderr, code) = e.run(&["show", "concept/low-flow"]);
    assert_eq!(code, 2, "{stdout}{stderr}");
    assert_eq!(stdout, "");
    assert!(stderr.contains("ermission denied"), "{stderr}");

    // The node of another class needs only its own.
    let (_, stderr, code) = e.run(&["show", "reach/tailwater"]);
    assert_eq!(code, 0, "{stderr}");
}

/// `claims` and `status` count one node alike, where its prose uses the word its `claim_tag`
/// holds (#3177). `claims` left out the tagged sentence after that word.
#[test]
fn claims_and_status_count_the_same_open_claims() {
    let e = Example::materialize("streamflow");
    let at = e.path().join(".yidam/corpus/concept/hydropeaking.yml");
    let node = |tag: &str| {
        format!(
            "class: concept\nlabel: Hydropeaking\ndescription: |\n  Left open, then reopened. \
             First. [open]\n\n  Second. [open]\nproperties:\n  claim_tag: {tag}\nlinks:\n  \
             - target: ../concept.ont.yml\n    relationship: instance-of\n"
        )
    };
    let count = |args: &[&str], field: &str| {
        let (out, stderr, code) = e.run(args);
        assert_eq!(code, 0, "{stderr}");
        payload(&out)[field].as_u64().unwrap()
    };
    for tag in ["open", "\"open\"", "\"[open]\""] {
        std::fs::write(&at, node(tag)).unwrap();
        let args = [
            "claims",
            "--node",
            "concept/hydropeaking",
            "--standing",
            "open",
        ];
        let (out, stderr, code) = e.run(&args);
        assert_eq!(code, 0, "{stderr}");
        for said in ["First.", "Second."] {
            assert!(out.contains(said), "{tag}, {said}: {out}");
        }
        let args = [&args[..], &["--format", "json"]].concat();
        assert_eq!(count(&args, "total"), 3, "{tag}");
        // The whole corpus, each way. `claims` lists the edges' tags too.
        let status = ["status", "--format", "json"];
        let edges = count(&status, "edge_claims_open");
        let all = ["claims", "--standing", "open", "--format", "json"];
        let listed = count(&all, "total");
        assert_eq!(listed, count(&status, "claims_open") + edges, "{tag}");
    }
}
