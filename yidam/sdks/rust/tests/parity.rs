use yidam_core::{alias, corpus, embed, findings, git, graph, markers, ontology, step, uri};

fn fixture_dir(function: &str) -> std::path::PathBuf {
    // CARGO_MANIFEST_DIR = yidam/sdks/rust/
    // ../parity/fixtures/<function>  →  yidam/sdks/parity/fixtures/<function>
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../parity/fixtures")
        .join(function)
}

fn load_fixtures(function: &str) -> Vec<toml::Value> {
    let dir = fixture_dir(function);
    if !dir.exists() {
        return vec![];
    }
    let mut out = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
        .collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let raw = std::fs::read_to_string(entry.path()).unwrap();
        out.push(toml::from_str::<toml::Value>(&raw).unwrap());
    }
    out
}

// ── parse_instance ────────────────────────────────────────────────────────────

/// The instance is compared as **parsed JSON**, for `compile_class_schema`'s reason.
///
/// Key order is not part of the contract and three languages will not agree on it. What is
/// part of the contract is every string value, the key sets of `properties` and `extra`, and
/// the difference between a key that is absent (`null`) and one that is present and empty.
///
/// **Non-string scalar resolution is out of contract, and the fixtures avoid it.** Given
/// `010`, `serde_yaml` answers the string `"010"`, the `yaml` package answers the number
/// `10`, and PyYAML answers `8`; `no` is a string in the first two and `false` in the third.
/// That is YAML 1.1 against 1.2 plus one library's own reading, and no amount of fixture
/// writing makes three implementations of two specifications agree. The ontology is what
/// types these values, and every consumer reads them as text. The one such divergence that a
/// corpus actually hits — the timestamp, on 41% of nodes — is *in* contract and is pinned by
/// `unquoted-dates-stay-text.toml`.
#[test]
fn parity_parse_instance() {
    let fixtures = load_fixtures("parse_instance");
    assert!(!fixtures.is_empty(), "no parse_instance fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let content = fx["input"]["content"].as_str().unwrap();
        let got = corpus::parse_instance(content).to_json();

        let want: serde_json::Value =
            serde_json::from_str(fx["expected"]["instance"].as_str().unwrap())
                .unwrap_or_else(|e| panic!("{description}: fixture instance is not JSON: {e}"));

        assert_eq!(got, want, "{description}");
    }
}

// ── classify_commit ───────────────────────────────────────────────────────────

#[test]
fn parity_classify_commit() {
    let fixtures = load_fixtures("classify_commit");
    assert!(!fixtures.is_empty(), "no classify_commit fixtures found");

    for fx in &fixtures {
        let input = &fx["input"];
        let expected = &fx["expected"];

        let event = git::classify_commit(
            input["hash"].as_str().unwrap(),
            input["message"].as_str().unwrap(),
        );

        assert_eq!(
            event.kind.as_str(),
            expected["kind"].as_str().unwrap(),
            "kind"
        );
        assert_eq!(event.verb, expected["verb"].as_str().unwrap(), "verb");
        assert_eq!(
            event.subject,
            expected["subject"].as_str().unwrap(),
            "subject"
        );
    }
}

// ── is_recognized_verb ────────────────────────────────────────────────────────

#[test]
fn parity_is_recognized_verb() {
    let fixtures = load_fixtures("is_recognized_verb");
    assert!(!fixtures.is_empty(), "no is_recognized_verb fixtures found");

    for fx in &fixtures {
        let verb = fx["input"]["verb"].as_str().unwrap();
        let expected = fx["expected"]["recognized"].as_bool().unwrap();
        assert_eq!(
            git::is_recognized_verb(verb),
            expected,
            "is_recognized_verb({verb:?})"
        );
    }
}

// ── parse_markers ─────────────────────────────────────────────────────────────

#[test]
fn parity_parse_markers() {
    let fixtures = load_fixtures("parse_markers");
    assert!(!fixtures.is_empty(), "no parse_markers fixtures found");

    for fx in &fixtures {
        let text = fx["input"]["content"].as_str().unwrap();
        let scan = markers::scan_markers(text);
        let parsed = &scan.markers;

        let expected = fx["expected"].as_array().unwrap();
        assert_eq!(parsed.len(), expected.len(), "marker count");

        for (marker, exp) in parsed.iter().zip(expected.iter()) {
            let exp_kind = exp["kind"].as_str().unwrap();
            assert_eq!(marker.kind_str(), exp_kind, "marker.kind");
            match marker {
                markers::Marker::Template { instruction } => {
                    assert_eq!(
                        instruction,
                        exp["instruction"].as_str().unwrap(),
                        "template.instruction"
                    );
                }
                markers::Marker::Regen { command, content } => {
                    assert_eq!(command, exp["command"].as_str().unwrap(), "regen.command");
                    assert_eq!(content, exp["content"].as_str().unwrap(), "regen.content");
                }
            }
        }

        // Absent means none, not "not checked". A fixture written before this field existed
        // is asserting that its input has no malformed block — which is what makes adding
        // the field to three runners safe, and what would catch a scan that started
        // reporting one on well-formed input.
        let empty: Vec<toml::Value> = Vec::new();
        let bad = fx
            .get("expected_malformed")
            .and_then(|v| v.as_array())
            .unwrap_or(&empty);
        assert_eq!(
            scan.malformed.len(),
            bad.len(),
            "malformed block count in {:?}: {:?}",
            fx["description"].as_str().unwrap_or(""),
            scan.malformed
        );
        for (got, exp) in scan.malformed.iter().zip(bad.iter()) {
            assert_eq!(
                got.command,
                exp["command"].as_str().unwrap(),
                "malformed.command"
            );
            assert_eq!(
                got.line as i64,
                exp["line"].as_integer().unwrap(),
                "malformed.line"
            );
            assert_eq!(
                got.fault.as_str(),
                exp["fault"].as_str().unwrap(),
                "malformed.fault"
            );
            assert_eq!(
                got.swallowed_lines as i64,
                exp["swallowed_lines"].as_integer().unwrap(),
                "malformed.swallowed_lines"
            );
            assert_eq!(
                got.swallowed_markers as i64,
                exp["swallowed_markers"].as_integer().unwrap(),
                "malformed.swallowed_markers"
            );
        }
    }
}

// ── find_reachable ────────────────────────────────────────────────────────────

#[test]
fn parity_find_reachable() {
    let fixtures = load_fixtures("find_reachable");
    assert!(!fixtures.is_empty(), "no find_reachable fixtures found");

    for fx in &fixtures {
        let input = &fx["input"];
        let node_path = input["node_path"].as_str().unwrap();
        let edges: Vec<graph::GraphEdge> = input["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| graph::GraphEdge {
                from: e["from"].as_str().unwrap().to_string(),
                to: e["to"].as_str().unwrap().to_string(),
            })
            .collect();

        let reachable = graph::find_reachable(&edges, node_path);

        let expected: Vec<&str> = fx["expected"]["reachable"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(reachable, expected, "find_reachable({node_path})");
    }
}

// ── find_citations ────────────────────────────────────────────────────────────

#[test]
fn parity_find_citations() {
    let fixtures = load_fixtures("find_citations");
    assert!(!fixtures.is_empty(), "no find_citations fixtures found");

    for fx in &fixtures {
        let input = &fx["input"];
        let node_path = input["node_path"].as_str().unwrap();
        let edges: Vec<graph::GraphEdge> = input["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| graph::GraphEdge {
                from: e["from"].as_str().unwrap().to_string(),
                to: e["to"].as_str().unwrap().to_string(),
            })
            .collect();

        let citations = graph::find_citations(&edges, node_path);

        let expected: Vec<&str> = fx["expected"]["citations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(citations, expected, "find_citations({node_path})");
    }
}

// ── update_regen ──────────────────────────────────────────────────────────────

#[test]
fn parity_update_regen() {
    let fixtures = load_fixtures("update_regen");
    assert!(!fixtures.is_empty(), "no update_regen fixtures found");

    for fx in &fixtures {
        let input = &fx["input"];
        let result = markers::update_regen(
            input["content"].as_str().unwrap(),
            input["command"].as_str().unwrap(),
            input["new_content"].as_str().unwrap(),
        );
        assert_eq!(result, fx["expected"]["content"].as_str().unwrap());
    }
}

// ── mask_findings ─────────────────────────────────────────────────────────────

#[test]
fn parity_mask_findings() {
    let fixtures = load_fixtures("mask_findings");
    assert!(!fixtures.is_empty(), "no mask_findings fixtures found");

    for fx in &fixtures {
        let result = findings::mask_findings(fx["input"]["content"].as_str().unwrap());
        assert_eq!(
            result,
            fx["expected"]["content"].as_str().unwrap(),
            "{}",
            fx["description"]
        );
    }
}

// ── update_node_regen ─────────────────────────────────────────────────────────

#[test]
fn parity_update_node_regen() {
    let fixtures = load_fixtures("update_node_regen");
    assert!(!fixtures.is_empty(), "no update_node_regen fixtures found");

    for fx in &fixtures {
        let input = &fx["input"];
        let result = markers::update_node_regen(
            input["content"].as_str().unwrap(),
            input["command"].as_str().unwrap(),
            input["new_content"].as_str().unwrap(),
        );
        assert_eq!(
            result,
            fx["expected"]["content"].as_str().unwrap(),
            "{}",
            fx["description"]
        );
    }
}

// ── compile_class_schema ──────────────────────────────────────────────────────

/// The compiled schema is compared as **parsed JSON**, not as text.
///
/// Key order and whitespace are not part of the contract — three languages will not agree
/// on either, and a fixture that demanded they did would be pinning serializer behaviour
/// while claiming to pin a schema.
#[test]
fn parity_compile_class_schema() {
    let fixtures = load_fixtures("compile_class_schema");
    assert!(
        !fixtures.is_empty(),
        "no compile_class_schema fixtures found"
    );

    for fx in &fixtures {
        let input = &fx["input"];
        let name = input["name"].as_str().unwrap();
        let parsed = ontology::parse_class(name, input["content"].as_str().unwrap());
        // A fixture either refuses the document or compiles it; one that says neither is
        // ungraded, so it fails here rather than passing on whatever the parser did.
        if fx["expected"].get("refused").is_some() {
            assert_eq!(
                fx["expected"]["refused"].as_bool(),
                Some(true),
                "{name}: `refused` is only ever true"
            );
            assert!(
                parsed.is_err(),
                "{name}: {}",
                fx["description"].as_str().unwrap_or("")
            );
            continue;
        }
        let class = parsed.unwrap_or_else(|e| panic!("{name}: refused: {e}"));
        let got = ontology::compile_class_schema(&class);

        let want: serde_json::Value =
            serde_json::from_str(fx["expected"]["schema"].as_str().unwrap())
                .unwrap_or_else(|e| panic!("{name}: fixture schema is not JSON: {e}"));

        assert_eq!(
            got,
            want,
            "{name}: {}",
            fx["description"].as_str().unwrap_or("")
        );
    }
}

// ── the reference grammar (RFC-0032) ──────────────────────────────────────────

/// An optional string field: absent in TOML means `None`.
///
/// The fixture format has no null, so absence carries the meaning — and the reason that is safe
/// here is that `parses`, `text` and `conforms` are all **required**, so a fixture cannot be
/// silently ungraded on the thing it is about. That is the hazard `expected_malformed` records
/// from the other side.
fn opt(v: &toml::Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(std::string::ToString::to_string)
}

fn reference_of(v: &toml::Value) -> uri::Reference {
    let kind_word = v["kind"].as_str().expect("a fixture with no `kind`");
    uri::Reference {
        corpus: opt(v, "corpus"),
        kind: uri::Kind::from_word(kind_word)
            .unwrap_or_else(|| panic!("fixture names no kind: {kind_word}")),
        path: v["path"].as_str().expect("a fixture with no `path`").into(),
        rev: opt(v, "rev"),
        fragment: opt(v, "fragment"),
    }
}

#[test]
fn parity_parse_reference() {
    let fixtures = load_fixtures("parse_reference");
    assert!(!fixtures.is_empty(), "no parse_reference fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let text = fx["input"]["text"].as_str().unwrap();
        let expected = &fx["expected"];
        let got = uri::parse_reference(text);

        // Required, not defaulted. A fixture that omitted this would be asserting nothing about
        // the one thing `parse_reference` answers.
        let parses = expected["parses"]
            .as_bool()
            .unwrap_or_else(|| panic!("{description}: fixture has no `parses`"));

        if !parses {
            assert!(got.is_none(), "{description}: parsed {text:?} as {got:?}");
            continue;
        }
        let got = got.unwrap_or_else(|| panic!("{description}: refused {text:?}"));
        assert_eq!(got, reference_of(expected), "{description}");
    }
}

#[test]
fn parity_render_reference() {
    let fixtures = load_fixtures("render_reference");
    assert!(!fixtures.is_empty(), "no render_reference fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let reference = reference_of(&fx["input"]);
        assert_eq!(
            uri::render_reference(&reference),
            fx["expected"]["text"].as_str().unwrap(),
            "{description}"
        );
    }
}

#[test]
fn parity_reference_conforms() {
    let fixtures = load_fixtures("reference_conforms");
    assert!(!fixtures.is_empty(), "no reference_conforms fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let reference = reference_of(&fx["input"]);
        assert_eq!(
            uri::reference_conforms(&reference),
            fx["expected"]["conforms"].as_bool().unwrap(),
            "{description}"
        );
    }
}

/// Every `render_reference` fixture's output parses back to the reference it was rendered from.
///
/// Not a fixture directory of its own: the property is over the cases that already exist, and a
/// third copy of them would be two lists to keep in step. It is what the shadowed-class
/// rendering was chosen for — `skill/foo` as a node renders `node/skill/foo` precisely so this
/// holds, and without that rule it fails on the corpora that name a class after a kind.
#[test]
fn every_rendered_reference_parses_back_to_itself() {
    let fixtures = load_fixtures("render_reference");
    assert!(!fixtures.is_empty(), "no render_reference fixtures found");

    for fx in &fixtures {
        let want = reference_of(&fx["input"]);
        let rendered = uri::render_reference(&want);
        let got = uri::parse_reference(&rendered)
            .unwrap_or_else(|| panic!("{rendered:?} did not parse back"));
        assert_eq!(got, want, "round trip via {rendered:?}");
    }
}

// ── compose_embed_text ────────────────────────────────────────────────────────
//
// All four field lists are required of every fixture, and that is deliberate.
// `EmbedFields` exists as a struct rather than positional slices so a caller cannot ask
// for one axis and silently miss another — the mistake this repository's own embedder made
// until #746 and again until #717 — and a fixture format where an absent list meant "empty"
// would let the same omission back in one layer out.

#[test]
fn parity_compose_embed_text() {
    let fixtures = load_fixtures("compose_embed_text");
    assert!(!fixtures.is_empty(), "no compose_embed_text fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let input = &fx["input"];

        let list = |key: &str| -> Vec<String> {
            input[key]
                .as_array()
                .unwrap_or_else(|| panic!("{description}: [input] declares no `{key}`"))
                .iter()
                .map(|v| {
                    v.as_str()
                        .expect("a field name that is not a string")
                        .to_string()
                })
                .collect()
        };

        let inst = corpus::parse_instance(input["content"].as_str().unwrap());
        let fields = embed::EmbedFields {
            prose_keys: list("prose_keys"),
            prose_properties: list("prose_properties"),
            retrievable_properties: list("retrievable_properties"),
            alias_properties: list("alias_properties"),
        };

        assert_eq!(
            embed::compose_embed_text(&inst, &fields),
            fx["expected"]["text"].as_str().unwrap(),
            "{description}"
        );
    }
}

// ── split_passages ────────────────────────────────────────────────────────────

#[test]
fn parity_split_passages() {
    let fixtures = load_fixtures("split_passages");
    assert!(!fixtures.is_empty(), "no split_passages fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let input = &fx["input"];
        let max_chars = input["max_chars"]
            .as_integer()
            .unwrap_or_else(|| panic!("{description}: [input] declares no `max_chars`"))
            as usize;
        let expected: Vec<String> = fx["expected"]["passages"]
            .as_array()
            .unwrap_or_else(|| panic!("{description}: [expected] declares no `passages`"))
            .iter()
            .map(|v| {
                v.as_str()
                    .expect("a passage that is not a string")
                    .to_string()
            })
            .collect();

        assert_eq!(
            embed::split_passages(
                input["label"].as_str().unwrap(),
                input["text"].as_str().unwrap(),
                max_chars
            ),
            expected,
            "{description}"
        );
    }
}

// ── read_aliases ──────────────────────────────────────────────────────────────

/// The aliases are compared as parsed JSON, for `parse_instance`'s reason. Each name is kept as
/// written: how two names compare is the CLI's. Fixtures write no `yes`, `no`, `on` or `off`
/// alias: PyYAML reads those as booleans, which is `parse_instance`'s out-of-contract scalar.
#[test]
fn parity_read_aliases() {
    let fixtures = load_fixtures("read_aliases");
    assert!(!fixtures.is_empty(), "no read_aliases fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let input = &fx["input"];
        let names: Vec<String> = input["alias_properties"]
            .as_array()
            .unwrap_or_else(|| panic!("{description}: [input] declares no `alias_properties`"))
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let instance = corpus::parse_instance(input["content"].as_str().unwrap());
        let got: Vec<serde_json::Value> = alias::read_aliases(&instance, &names)
            .iter()
            .map(alias::Alias::to_json)
            .collect();

        let want: serde_json::Value =
            serde_json::from_str(fx["expected"]["aliases"].as_str().unwrap())
                .unwrap_or_else(|e| panic!("{description}: fixture aliases are not JSON: {e}"));

        assert_eq!(serde_json::Value::Array(got), want, "{description}");
    }
}

// ── read_step_contract ────────────────────────────────────────────────────────

/// The environment is a table in the fixture, and the lookup reads it, so no test touches the
/// process environment. A fixture expects either the contract as JSON or the refusal's words.
#[test]
fn parity_read_step_contract() {
    let fixtures = load_fixtures("read_step_contract");
    assert!(!fixtures.is_empty(), "no read_step_contract fixtures found");

    for fx in &fixtures {
        let description = fx["description"].as_str().unwrap_or("");
        let env = fx["input"]["env"]
            .as_table()
            .unwrap_or_else(|| panic!("{description}: [input.env] is not a table"));
        let got = step::read_step_contract(|name| {
            env.get(name).and_then(|v| v.as_str()).map(String::from)
        });
        let expected = &fx["expected"];
        let field = |key: &str| expected.get(key).and_then(|v| v.as_str());
        match (got, field("contract"), field("error")) {
            (Ok(contract), Some(want), None) => {
                let want: serde_json::Value = serde_json::from_str(want)
                    .unwrap_or_else(|e| panic!("{description}: fixture contract is not JSON: {e}"));
                assert_eq!(contract.to_json(), want, "{description}");
            }
            (Err(refused), None, Some(want)) => {
                assert_eq!(refused.to_string(), want, "{description}")
            }
            (got, _, _) => panic!("{description}: got {got:?}, and the fixture expects {expected}"),
        }
    }
}
