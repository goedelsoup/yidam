//! `.yidam/asks/` end to end (#1467): what `open-questions` emits for an ask, held against
//! the committed report schema.
//!
//! The shared reports fixture holds no dependency, and giving it one would move `doctor`,
//! `lint` and `status` for three SDK runners and the extension that grade against it. So
//! `asks` is exempted from the golden matrix's reachability roster, and this is the one place
//! its declaration is held against a real document. `report_goldens.rs`'s `UNREACHED` names
//! this file.

use crate::common::yidam;
use std::path::Path;

use crate::common;

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// A repository depending on one corpus, with one ask about a node and one about the whole.
fn stage() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        ".yidam/corpus/concept/datum.yml",
        "class: concept\nlabel: Datum\n",
    );
    write(
        root,
        ".yidam/tonpa.toml",
        "[dependencies.up]\npath = \"../up\"\nrev = \"8d354410\"\n",
    );
    write(
        root,
        ".yidam/asks/up/base-flow.md",
        "---\npin: 8d354410\nnode: concept/base-flow\nstatus: open\n---\n# Does base flow include bank storage?\n",
    );
    write(
        root,
        ".yidam/asks/up/the-pack.md",
        "---\npin: 8d354410\nstatus: open\n---\nA question to the corpus as a whole.\n",
    );
    let git = |args: &[&str]| common::git::git_at(root, args, common::git::FIXTURE_DATE);
    common::git::init(root, "fixture@yidam.test", "Fixture");
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "genesis: asks fixture"]);
    tmp
}

fn json(root: &Path, args: &[&str]) -> serde_json::Value {
    let out = yidam()
        .current_dir(root)
        .args(args)
        .args(["--format", "json"])
        .output()
        .unwrap();
    serde_json::from_str(&String::from_utf8_lossy(&out.stdout))
        .unwrap_or_else(|e| panic!("`yidam {}` did not emit JSON: {e}", args.join(" ")))
}

#[test]
fn every_field_open_questions_emits_for_an_ask_is_declared_in_the_schema() {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let tmp = stage();
    let doc = json(tmp.path(), &["open-questions"]);

    let asks = doc["asks"].as_array().expect("an `asks` array");
    assert_eq!(asks.len(), 2, "{doc}");
    assert!(
        doc["open_questions"].as_array().unwrap().is_empty(),
        "an ask is listed beside the corpus's questions, never among them: {doc}"
    );

    let mut emitted = std::collections::BTreeSet::new();
    common::paths_of(&doc, "", &mut emitted);
    for path in &emitted {
        assert!(
            common::declares(&schema, path),
            "`open-questions` emits `{path}`, which report.schema.json does not declare"
        );
    }
    for required in schema["properties"]["asks"]["items"]["required"]
        .as_array()
        .unwrap()
    {
        let key = required.as_str().unwrap();
        assert!(asks.iter().all(|a| a.get(key).is_some()), "{key}: {doc}");
    }
    // The walk descended into the items, and the optional field was reached by the ask that
    // names a node. Without this the loop above is satisfied by an empty array.
    for witness in [
        "asks[].ask",
        "asks[].package",
        "asks[].node",
        "asks[].pin",
        "asks[].title",
    ] {
        assert!(
            emitted.contains(witness),
            "never emitted `{witness}`: {emitted:?}"
        );
    }
    assert!(
        !common::declares(&schema, "asks[].nonesuch"),
        "`declares` said yes to a field the schema does not carry, so the check above holds nothing"
    );
}

/// `examples/incidents` asks `cloud-inventory`, a corpus it depends on, where its services run
/// (#2141). Without it, the asks above would be shown only in a fixture written for this file.
///
/// Read through the three commands that read an ask: `open-questions` lists each, `lint` finds
/// it addressed to a declared dependency, and `due`'s asks clock counts it. Every ask is checked
/// against the files the example ships, not against a count, so adding a third ask needs no edit
/// here.
#[test]
fn the_incidents_example_asks_the_inventory_it_depends_on() {
    let e = common::Example::materialize("incidents");
    let shipped: std::collections::BTreeSet<String> =
        std::fs::read_dir(e.path().join(".yidam/asks/cloud-inventory"))
            .expect("incidents ships its asks under .yidam/asks/cloud-inventory/")
            .map(|f| {
                let name = f.unwrap().file_name().to_string_lossy().to_string();
                format!(".yidam/asks/cloud-inventory/{name}")
            })
            .collect();
    assert!(!shipped.is_empty(), "incidents ships no ask");

    let doc = json(&e.path(), &["open-questions"]);
    let listed: std::collections::BTreeSet<String> = doc["asks"]
        .as_array()
        .expect("an `asks` array")
        .iter()
        .map(|a| {
            assert_eq!(a["package"], "cloud-inventory", "{a}");
            assert!(a["pin"].is_string(), "an ask with no pin: {a}");
            a["ask"].as_str().unwrap().to_string()
        })
        .collect();
    assert_eq!(listed, shipped, "open-questions lists other asks: {doc}");
    assert!(
        doc["asks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["node"].is_string()),
        "no ask names a node in the inventory, so `asks[].node` is not shown here: {doc}"
    );

    let lint = json(&e.path(), &["lint"]);
    for id in ["ask-unresolved", "ask-malformed"] {
        let check = lint["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("lint ran no `{id}`: {lint}"));
        assert_eq!(check["violations"], serde_json::json!([]), "{id}: {check}");
    }

    let due = json(&e.path(), &["due"]);
    let asks = due["clocks"]
        .as_array()
        .expect("due's clocks")
        .iter()
        .find(|c| c["id"] == "asks")
        .unwrap_or_else(|| panic!("no asks clock: {due}"));
    assert_eq!(asks["state"], "ok", "{asks}");
    let detail = asks["detail"].as_str().unwrap();
    assert!(
        detail.contains(&format!("{} open ask(s)", shipped.len()))
            && detail.contains("to a dependency with no pin"),
        "the asks clock did not count the asks to an unpinned path dependency: {detail}"
    );
}
