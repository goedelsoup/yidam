// The same executable-model examples run in the Python and TypeScript suites.
use serde_json::{json, Value};
use yidam_core::{git, markers};

fn cases(group: &str) -> Vec<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../parity/dafny.json");
    let mut data: std::collections::HashMap<String, Vec<Value>> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rows = data.remove(group).unwrap();
    assert!(!rows.is_empty());
    rows
}

#[test]
fn dafny_commits() {
    for case in cases("commits") {
        let verb = case["verb"].as_str().unwrap();
        let message = format!("{verb}: example");
        let event = git::classify_commit("abc", &message);
        assert_eq!(event.verb, verb, "{message}");
        assert_eq!(event.kind.as_str(), case["kind"], "{message}");
        assert_eq!(
            git::is_recognized_verb(verb),
            case["recognized"],
            "{message}"
        );
    }
}

#[test]
fn dafny_scans() {
    for case in cases("scans") {
        let source = case["source"].as_str().unwrap();
        let scan = markers::scan_markers(source);
        assert_eq!(markers::parse_markers(source), scan.markers, "{source:?}");
        let parsed: Vec<_> = scan
            .markers
            .iter()
            .map(|m| match m {
                markers::Marker::Template { instruction } => {
                    json!({"kind":"Template", "instruction":instruction})
                }
                markers::Marker::Regen { command, content } => {
                    json!({"kind":"Regen", "command":command, "content":content})
                }
            })
            .collect();
        let faults: Vec<_> = scan
            .malformed
            .iter()
            .map(|f| {
                json!({
                    "command":f.command, "line":f.line, "fault":f.fault.as_str()
                })
            })
            .collect();
        // Byte offsets must fall on scalar boundaries before conversion.
        let points = |i: usize| source[..i].chars().count();
        let spans: Vec<_> = scan
            .regen
            .iter()
            .map(|b| {
                json!({
                    "command":b.command, "inline":b.inline, "open":points(b.open),
                    "body":points(b.body), "close":points(b.close)
                })
            })
            .collect();
        assert_eq!(json!(parsed), case["markers"], "{source:?}");
        assert_eq!(json!(faults), case["malformed"], "{source:?}");
        assert_eq!(json!(spans), case["regen"], "{source:?}");
    }
}

#[test]
fn dafny_updates() {
    for case in cases("updates") {
        let result = markers::update_regen(
            case["source"].as_str().unwrap(),
            case["command"].as_str().unwrap(),
            case["replacement"].as_str().unwrap(),
        );
        assert_eq!(result, case["result"], "{case}");
    }
}
