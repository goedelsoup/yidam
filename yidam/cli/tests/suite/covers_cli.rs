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

/// A plain run prints exactly what it printed before `--across` existed (#2800): these are
/// the bytes of a binary built before the flag, for the same question.
#[test]
fn a_plain_run_prints_exactly_what_it_did_before_across() {
    let e = Example::materialize("journalism");
    let (stdout, stderr, code) = e.run(&["covers", "which parcel did the council budget for"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        stdout,
        "covers \"which parcel did the council budget for\"\n  matched    parcel (as parcel; \
         class)\n  unmatched  council\n  unmatched  budget\n1 of 3 words matched (33%) — not \
         covered\nA pass does not mean the question is answerable.\n"
    );
    let (json, stderr, code) = e.run(&["covers", "parcel council", "--format", "json"]);
    assert_eq!(code, 0, "{stderr}");
    let plain = payload(&json);
    assert!(plain.get("across").is_none(), "{json}");
    assert!(plain["words"][0].get("corpora").is_none(), "{json}");
}

/// `journalism` declares `property` as a live path dependency. `parcel` is a class there and
/// a name of nothing in `journalism`; `document` is a class here. Each line says where.
#[test]
fn across_names_the_dependency_a_word_is_in() {
    let e = Example::materialize("journalism");
    let (stdout, stderr, code) = e.run(&["covers", "--across", "parcel document xylophone"]);
    assert_eq!(code, 0, "advisory, so 0 under `--across` too: {stderr}");
    assert!(
        stdout.contains("across 2 corpora: ., property (unpinned)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("matched    parcel (as parcel; class, property) in property (unpinned)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("matched    document (as document; class, property) in .\n"),
        "{stdout}"
    );
    assert!(stdout.contains("unmatched  xylophone"), "{stdout}");
    assert!(
        stdout.contains("\nspans: ., property (unpinned)\n"),
        "{stdout}"
    );

    let (json, stderr, code) = e.run(&[
        "covers",
        "--across",
        "parcel document xylophone",
        "--format",
        "json",
    ]);
    assert_eq!(code, 0, "{stderr}");
    let a = payload(&json);
    assert_eq!(a["words"][0]["corpora"][0]["corpus"], "property", "{json}");
    assert_eq!(a["words"][0]["corpora"][0]["unpinned"], true, "{json}");
    assert_eq!(a["words"][1]["corpora"][0]["corpus"], ".", "{json}");
    assert_eq!(a["words"][2]["corpora"], json!([]), "{json}");
    assert_eq!(a["across"]["spans"], json!([".", "property"]), "{json}");
    assert_eq!((&a["matched"], &a["unmatched"]), (&json!(2), &json!(1)));
}

/// An example with nothing installed answers for itself and says no dependency was read.
#[test]
fn across_with_no_dependency_installed_answers_for_this_corpus() {
    let e = Example::materialize("streamflow");
    let (stdout, stderr, code) = e.run(&["covers", "--across", "hydropeaking xylophone"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains("across 1 corpus: . (no dependency is installed"),
        "{stdout}"
    );
    assert!(
        stdout.contains("matched    hydropeaking") && stdout.contains(" in .\n"),
        "{stdout}"
    );
    assert!(stdout.contains("\nspans: .\n"), "{stdout}");
}

/// The CLI's JSON carries the tool's own fields, equal in value to what `serve --mcp` answers
/// for the same question against the same corpus.
#[test]
fn the_cli_and_the_mcp_tool_answer_the_same_question() {
    served_and_cli_agree("streamflow", false);
}

/// The same under `across`, on a corpus with a dependency: the tool's `across` and the
/// command's `--across` are one answer.
#[test]
fn the_cli_and_the_mcp_tool_answer_the_same_question_across() {
    served_and_cli_agree("journalism", true);
}

fn served_and_cli_agree(example: &str, across: bool) {
    let e = Example::materialize(example);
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
        "which parcel is in a document",
    ]
    .into_iter()
    .enumerate()
    {
        let mut arguments = json!({"question": question});
        let mut args = vec!["covers", question, "--format", "json"];
        if across {
            arguments["across"] = json!(true);
            args.push("--across");
        }
        let result = ask(
            10 + n as u64,
            "tools/call",
            json!({"name": "covers", "arguments": arguments}),
        );
        let served: Value =
            serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
        let (out, stderr, code) = e.run(&args);
        assert_eq!(code, 0, "{stderr}");
        let cli = payload(&out);
        assert_eq!(served.get("across").is_some(), across, "{served}");
        for field in [
            "across",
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
