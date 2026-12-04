//! `yidam covers` — the CLI twin of the MCP tool `covers` (#1906).
//!
//! The command dispatches to the tool's own handler, so what is held here is the part the
//! handler does not own: the rendering, the exit status (0 whether or not the question is
//! covered, because the answer is advisory), and that the JSON is the tool's answer.

use std::io::{BufRead, BufReader, Write};
use std::process::Stdio;

use serde_json::{json, Value};

use crate::common::{self, Example};

fn payload(out: &str) -> Value {
    serde_json::from_str(out).unwrap_or_else(|e| panic!("not JSON: {e}\n{out}"))
}

#[test]
fn a_question_in_the_corpuss_own_words_is_covered() {
    let e = Example::materialize("streamflow");
    let (stdout, stderr, code) = e.run(&["covers", "hydropeaking"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("matched    hydropeaking"), "{stdout}");
    assert!(
        stdout.contains("1 of 1 words matched (100%) — covered"),
        "{stdout}"
    );
    assert!(
        stdout.contains("A pass does not mean the question is answerable."),
        "the advisory sentence is on every answer:\n{stdout}"
    );
}

#[test]
fn an_unknown_word_is_named_and_the_exit_status_is_still_zero() {
    let e = Example::materialize("streamflow");
    let (stdout, stderr, code) = e.run(&["covers", "hydropeaking xylophone"]);
    assert_eq!(
        code, 0,
        "advisory: not covered is an answer, not a failure: {stderr}"
    );
    assert!(stdout.contains("unmatched  xylophone"), "{stdout}");
    assert!(stdout.contains("matched    hydropeaking"), "{stdout}");
    assert!(
        stdout.contains("1 of 2 words matched (50%) — not covered"),
        "{stdout}"
    );
}

#[test]
fn a_question_of_only_stopwords_says_there_was_nothing_to_compare() {
    let e = Example::materialize("streamflow");
    let (stdout, stderr, code) = e.run(&["covers", "what is the"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("nothing: query-no-terms"), "{stdout}");
    assert!(
        !stdout.contains("words matched"),
        "no share of no words:\n{stdout}"
    );
}

/// The CLI's JSON carries the tool's own fields, equal in value to what `serve --mcp` answers
/// for the same question against the same corpus.
#[test]
fn the_cli_and_the_mcp_tool_answer_the_same_question() {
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

    for (n, question) in [
        "hydropeaking",
        "hydropeaking xylophone",
        "what is the",
        "How does low-flow change downstream?",
    ]
    .into_iter()
    .enumerate()
    {
        let result = ask(
            10 + n as u64,
            "tools/call",
            json!({"name": "covers", "arguments": {"question": question}}),
        );
        let served: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        let (out, stderr, code) = e.run(&["covers", question, "--format", "json"]);
        assert_eq!(code, 0, "{stderr}");
        let cli = payload(&out);
        for field in [
            "words",
            "matched",
            "unmatched",
            "share",
            "covered",
            "advisory",
            "rejected",
            "absence",
        ] {
            assert_eq!(
                served[field], cli[field],
                "`{question}`: the MCP tool and the CLI disagree about `{field}`"
            );
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}
