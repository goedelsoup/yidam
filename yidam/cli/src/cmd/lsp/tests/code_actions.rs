//! `textDocument/codeAction` (#2539): the repairs of `yidam lint --fix`, offered in an editor.
//!
//! Each edit is applied here as a client applies it, counting UTF-16 units, so a column in the
//! wrong unit changes the text and not only a number.

use super::*;
use crate::cmd::lint::lint;

const CLASS: &str = "class: gauge\nlabel: Gauge\ndescription: A gauge.\noutgoing: optional\n\
properties:\n  - name: drainage\n    type: number\n  - name: code\n    type: string\n";
const NODE: &str = ".yidam/corpus/gauge/riffle.yml";
const PASSAGE: &str = "one\n\nthe river keeps its old bed\nthree\n";

fn repo(files: &[(&str, &str)]) -> TempDir {
    let tmp = TempDir::new().unwrap();
    put(tmp.path(), ".yidam/corpus/gauge.ont.yml", CLASS);
    for (rel, text) in files {
        put(tmp.path(), rel, text);
    }
    tmp
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn node(properties: &str) -> String {
    format!("class: gauge\nlabel: Café\ndescription: At the riffle.\nproperties:\n{properties}")
}

/// A server driven one message at a time, so a test can change the disk between two.
struct Editor {
    server: Server,
    out: Vec<Value>,
}

impl Editor {
    fn new(root: &Path) -> Self {
        let mut editor = Self {
            server: Server::new(root.to_path_buf()),
            out: Vec::new(),
        };
        editor.send(initialize());
        editor.out.clear();
        editor
    }

    fn uri(&self, rel: &str) -> String {
        path_to_uri(&self.server.root.join(rel))
    }

    fn send(&mut self, message: Value) {
        let mut raw = Vec::new();
        self.server.handle(&message, &mut raw);
        let mut reader = Cursor::new(raw);
        self.out
            .extend(std::iter::from_fn(|| read_message(&mut reader)));
    }

    fn open(&mut self, rel: &str, text: &str) {
        let uri = self.uri(rel);
        self.send(json!({
            "method": "textDocument/didOpen",
            "params": {"textDocument": {"uri": uri, "text": text}},
        }));
    }

    /// The answer for a range of `rel`, 0-based `(line, character)` at each end.
    fn ask(&mut self, rel: &str, start: (usize, usize), end: (usize, usize), only: Value) -> Value {
        let uri = self.uri(rel);
        self.send(json!({
            "id": 1, "method": "textDocument/codeAction",
            "params": {
                "textDocument": {"uri": uri},
                "range": {
                    "start": {"line": start.0, "character": start.1},
                    "end": {"line": end.0, "character": end.1},
                },
                "context": {"diagnostics": [], "only": only},
            },
        }));
        let reply = self.out.pop().unwrap();
        assert_eq!(reply["id"], 1);
        assert!(reply["result"].is_array(), "{reply}");
        reply["result"].clone()
    }

    /// Every action for one line.
    fn at(&mut self, rel: &str, line: usize) -> Vec<Value> {
        let got = self.ask(rel, (line, 3), (line, 3), Value::Null);
        got.as_array().unwrap().clone()
    }

    /// Every action in the file.
    fn all(&mut self, rel: &str) -> Vec<Value> {
        let got = self.ask(rel, (0, 0), (10_000, 1), Value::Null);
        got.as_array().unwrap().clone()
    }

    /// The last diagnostics published for `rel`.
    fn published(&self, rel: &str) -> Vec<Value> {
        let uri = self.uri(rel);
        self.out
            .iter()
            .rfind(|m| m["params"]["uri"] == uri)
            .map(|m| m["params"]["diagnostics"].as_array().unwrap().clone())
            .unwrap_or_default()
    }
}

/// `text` after one action's edits, which must all be to `uri`.
fn applied(text: &str, action: &Value, uri: &str) -> String {
    let changes = action["edit"]["documentChanges"].as_array().unwrap();
    assert_eq!(changes.len(), 1, "{action}");
    assert_eq!(changes[0]["textDocument"]["uri"], uri);
    let mut edits = changes[0]["edits"].as_array().unwrap().clone();
    edits.sort_by_key(|e| {
        let at = &e["range"]["start"];
        std::cmp::Reverse((at["line"].as_u64(), at["character"].as_u64()))
    });
    let mut lines: Vec<Vec<u16>> = text
        .split_inclusive('\n')
        .map(|l| l.encode_utf16().collect())
        .collect();
    for e in edits {
        let n = |end: &str, field: &str| e["range"][end][field].as_u64().unwrap() as usize;
        assert_eq!(n("start", "line"), n("end", "line"), "{e}");
        let new: Vec<u16> = e["newText"].as_str().unwrap().encode_utf16().collect();
        lines[n("start", "line")].splice(n("start", "character")..n("end", "character"), new);
    }
    lines
        .iter()
        .map(|l| String::from_utf16(l).expect("an edit split a character"))
        .collect()
}

/// One implementation: for each kind of repair, the offered edit and `lint --fix` leave the
/// same bytes. The server itself leaves the file alone.
#[test]
fn a_quick_fix_leaves_what_lint_fix_leaves() {
    let quote = "é𝒜 \"the river keeps its old bed\"";
    let crlf = node("  drainage: \"24\"\n  code: ok\n").replace('\n', "\r\n");
    let cases = [
        (
            "property-type",
            NODE,
            node("  drainage: \"24\"   # été\n"),
            1,
        ),
        ("property-type", NODE, crlf, 1),
        (
            "broken-prose-link",
            ".yidam/notes/a.md",
            "é𝒜 [𝒜](yidam/𝒜.md)\r\nnext\r\n".to_string(),
            1,
        ),
        // The fragment and the label, which are two edits of one repair.
        (
            "slid-line-citation",
            ".yidam/notes/a.md",
            format!("{quote} ([`target.md:1`](target.md#L1))\n"),
            2,
        ),
        (
            "dead-line-citation",
            ".yidam/notes/a.md",
            format!("{quote} ([t](target.md#L2))\n"),
            1,
        ),
        (
            "citation-label-not-cited",
            ".yidam/notes/a.md",
            "𝒜 [`keeps_bed`](code.rs#L1)\n".to_string(),
            1,
        ),
    ];
    for (check, rel, before, edits) in cases {
        let tmp = repo(&[
            ("yidam/𝒜.md", "A tool.\n"),
            (".yidam/notes/target.md", PASSAGE),
            (".yidam/notes/code.rs", "fn other() {}\nfn keeps_bed() {}\n"),
            (rel, &before),
        ]);
        let root = tmp.path();
        let mut editor = Editor::new(root);
        editor.open(rel, &before);
        let actions = editor.all(rel);
        assert_eq!(actions.len(), 1, "{check}: {actions:#?}");
        let action = &actions[0];
        assert_eq!(action["kind"], "quickfix");
        assert!(
            action["title"]
                .as_str()
                .unwrap()
                .starts_with(&format!("Fix {check}: `")),
            "{action}"
        );
        // The diagnostic is the published one, so a client can match them.
        assert_eq!(action["diagnostics"].as_array().unwrap().len(), 1);
        assert_eq!(action["diagnostics"][0]["code"], check);
        assert!(editor.published(rel).contains(&action["diagnostics"][0]));
        let made = &action["edit"]["documentChanges"][0]["edits"];
        assert_eq!(made.as_array().unwrap().len(), edits, "{check}: {action}");
        assert_eq!(read(root, rel), before, "the server wrote {rel}");

        let offered = applied(&before, action, &editor.uri(rel));
        lint(
            Some(root),
            Options {
                fix: true,
                warn_only: true,
                ..Options::default()
            },
        )
        .unwrap();
        assert_ne!(offered, before, "{check}");
        assert_eq!(offered, read(root, rel), "{check}");
    }
}

/// A reference to a renamed node is offered the same edit `lint --fix` makes, at the line that
/// makes it, for each check that can say where the node went (#3254).
#[test]
fn a_reference_to_a_renamed_node_is_offered_its_new_name() {
    let moved = format!("{}moved-from: ../gauge/outlet.yml\n", node("  code: ok\n"));
    let edge = |id: &str| {
        let head = node("  code: \"../gauge/outlet.yml\"\n");
        format!("{head}links:\n  - {{relationship: é𝒜, target: ../gauge/{id}.yml}}\n")
    };
    let goal = |id: &str| {
        format!(
            "version: 1\ncorpus: c\ngoals:\n  - id: g\n    question: Q?\n    \
             anchored: gauge\n    flat: gauges\n    expect:\n      - gauge/{id}\n"
        )
    };
    let question = |id: &str| {
        format!(
            "version: 1\ncorpus: c\nquestions:\n  - {{id: q, question: Q?, kind: lookup, \
             cites: [gauge/{id}]}}\n"
        )
    };
    let cites = |id: &str| format!("{}cites:\n  - node: gauge/{id}\n", node("  code: ok\n"));
    let refers = |id: &str| format!("{}references:\n  - node/gauge/{id}\n", node("  code: ok\n"));
    let link = |id: &str| format!("é𝒜 [o](../corpus/gauge/{id}.yml#label)\n");
    // The line of each finding, counted from 0. A bench finding is on the line of its entry.
    type Text<'a> = &'a dyn Fn(&str) -> String;
    let cases: [(&str, &str, Text, usize); 6] = [
        ("dangling-edge", NODE, &edge, 6),
        ("broken-prose-link", ".yidam/notes/a.md", &link, 0),
        ("local-citation-unresolved", NODE, &cites, 6),
        ("reference-unresolved", NODE, &refers, 6),
        (
            "question-cite-unresolved",
            ".yidam/bench/questions.yml",
            &question,
            3,
        ),
        ("goal-node-missing", ".yidam/bench/goals.yml", &goal, 8),
    ];
    for (check, rel, text, line) in cases {
        let before = text("outlet");
        let tmp = repo(&[(".yidam/corpus/gauge/mouth.yml", &moved), (rel, &before)]);
        let mut editor = Editor::new(tmp.path());
        editor.open(rel, &before);
        let shown = editor.published(rel);
        let shown = shown.iter().find(|d| d["code"] == check).unwrap();
        assert_eq!(shown["range"]["start"]["line"], line, "{check}: {shown}");
        let said = shown["message"].as_str().unwrap();
        assert!(
            said.contains("; the node is now at `.yidam/corpus/gauge/mouth.yml`\n\n"),
            "{said}"
        );
        let actions = editor.at(rel, line);
        assert_eq!(actions.len(), 1, "{check}: {actions:#?}");
        let offered = applied(&before, &actions[0], &editor.uri(rel));
        assert_eq!(offered, text("mouth"), "{check}");
    }
}

/// `catalog-pin-abbreviated` needs a commit to name, so it stands apart from the others.
#[test]
fn an_abbreviated_pin_is_offered_in_full() {
    use crate::git::fixture as git;
    const ENTRY: &str = ".yidam/catalog/read.md";
    let tmp = repo(&[]);
    let root = tmp.path();
    git::repo(root, "genesis: gauges");
    let full = git::git_out(root, &["rev-parse", "HEAD"])
        .trim()
        .to_string();
    let entry = |commit: &str| {
        format!(
            "---\ntype: document\nlocation:\n  - kind: file\n    \
             value: .yidam/corpus/gauge.ont.yml\n    commit: {commit}\n---\n\nRead.\n"
        )
    };
    let text = entry(&full[..9]);
    put(root, ENTRY, &text);
    let mut editor = Editor::new(root);
    editor.open(ENTRY, &text);
    let actions = editor.at(ENTRY, 5);
    assert_eq!(actions.len(), 1, "{actions:#?}");
    assert_eq!(
        applied(&text, &actions[0], &editor.uri(ENTRY)),
        entry(&full)
    );
}

/// The title names every change, the fragment's and the label's.
#[test]
fn a_title_says_what_changes() {
    let text = "\"the river keeps its old bed\" ([`target.md:1`](target.md#L1))\n";
    let tmp = repo(&[
        (".yidam/notes/target.md", PASSAGE),
        (".yidam/notes/a.md", text),
    ]);
    let mut editor = Editor::new(tmp.path());
    editor.open(".yidam/notes/a.md", text);
    let title = editor.all(".yidam/notes/a.md")[0]["title"].clone();
    assert_eq!(title, "Fix slid-line-citation: `L1` → `L3`, `1` → `3`");
}

/// The buffer and the disk differ in the line, in the columns and in the fault itself.
#[test]
fn an_edit_is_computed_over_the_unsaved_buffer() {
    let saved = node("  drainage: 24\n");
    let tmp = repo(&[(NODE, &saved)]);
    let mut editor = Editor::new(tmp.path());
    let typed = format!("# one\n# two\n{}", node("  code: ok\n  drainage: \"31\"\n"));
    editor.open(NODE, &typed);
    let actions = editor.at(NODE, 7);
    assert_eq!(actions.len(), 1, "{actions:#?}");
    assert_eq!(
        applied(&typed, &actions[0], &editor.uri(NODE)),
        typed.replace("\"31\"", "31")
    );
    assert_eq!(read(tmp.path(), NODE), saved);

    // Corrected in the buffer, still wrong nowhere: nothing to offer.
    editor.open(NODE, &saved);
    assert_eq!(editor.all(NODE), Vec::<Value>::new());
}

/// A passage moved in one unsaved buffer moves the citation another file makes of it, by a
/// path that climbs out of its own directory.
#[test]
fn a_citation_follows_its_target_as_the_editor_holds_it() {
    let cites = |n: usize| format!("\"the river keeps its old bed\" ([t](../../src/t.md#L{n}))\n");
    let tmp = repo(&[("src/t.md", PASSAGE), (".yidam/notes/a.md", &cites(3))]);
    let mut editor = Editor::new(tmp.path());
    editor.open(".yidam/notes/a.md", &cites(3));
    assert_eq!(editor.all(".yidam/notes/a.md"), Vec::<Value>::new());

    editor.open("src/t.md", &format!("typed\nabove\n{PASSAGE}"));
    let actions = editor.all(".yidam/notes/a.md");
    assert_eq!(actions.len(), 1, "{actions:#?}");
    assert_eq!(
        applied(&cites(3), &actions[0], &editor.uri(".yidam/notes/a.md")),
        cites(5)
    );
}

/// A file nobody has open is read from disk, and only offered an edit its text still takes.
#[test]
fn an_unopened_file_that_changed_since_the_lint_is_offered_nothing() {
    let text = node("  drainage: \"24\"\n");
    let tmp = repo(&[(NODE, &text), (".yidam/notes/a.md", "Words.\n")]);
    let mut editor = Editor::new(tmp.path());
    editor.open(".yidam/notes/a.md", "Words.\n");
    let actions = editor.all(NODE);
    assert_eq!(
        applied(&text, &actions[0], &editor.uri(NODE)),
        node("  drainage: 24\n")
    );

    put(tmp.path(), NODE, &format!("# above\n{text}"));
    assert_eq!(editor.all(NODE), Vec::<Value>::new());
}

/// A request is answered from the last lint: a fault that reached the disk since is not found
/// until something the editor says runs another.
#[test]
fn a_request_does_not_lint_again() {
    let clean = node("  drainage: 24\n");
    let tmp = repo(&[(NODE, &clean), (".yidam/notes/a.md", "Words.\n")]);
    let mut editor = Editor::new(tmp.path());
    editor.open(".yidam/notes/a.md", "Words.\n");
    put(tmp.path(), NODE, &node("  drainage: \"24\"\n"));
    assert_eq!(editor.all(NODE), Vec::<Value>::new());
    editor.send(json!({"method": "textDocument/didSave", "params": {}}));
    assert_eq!(editor.all(NODE).len(), 1);
}

#[test]
fn only_the_lines_asked_about_are_offered() {
    let text = "[a](yidam/t.md)\nplain\n[b](yidam/t.md)\n";
    let tmp = repo(&[("yidam/t.md", "T.\n"), (".yidam/notes/a.md", text)]);
    let mut editor = Editor::new(tmp.path());
    editor.open(".yidam/notes/a.md", text);
    let mut lines = |start, end| -> Vec<u64> {
        editor
            .ask(".yidam/notes/a.md", start, end, Value::Null)
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                let edit = &a["edit"]["documentChanges"][0]["edits"][0];
                edit["range"]["start"]["line"].as_u64().unwrap()
            })
            .collect()
    };
    assert_eq!(lines((0, 9), (0, 9)), [0]);
    assert_eq!(lines((1, 0), (1, 5)), [] as [u64; 0]);
    // Two whole lines selected, which ends where the third begins.
    assert_eq!(lines((0, 0), (2, 0)), [0]);
    assert_eq!(lines((2, 0), (2, 0)), [2]);
    assert_eq!(lines((0, 0), (2, 1)), [0, 2]);
}

/// A finding with no line is published on the first, and its fix is reachable from there and
/// from the line it edits.
#[test]
fn a_fix_is_offered_at_its_diagnostic_and_at_its_edit() {
    let text = node("  drainage: \"24\"\n");
    let tmp = repo(&[]);
    let mut editor = Editor::new(tmp.path());
    // Never saved, so the report has no text to infer a line from.
    editor.open(NODE, &text);
    let shown = editor
        .published(NODE)
        .iter()
        .find(|d| d["code"] == "property-type")
        .unwrap()["range"]["start"]["line"]
        .clone();
    assert_eq!(shown, 0);
    assert_eq!(editor.at(NODE, 0).len(), 1);
    assert_eq!(editor.at(NODE, 4).len(), 1);
    assert_eq!(editor.at(NODE, 2).len(), 0);
}

#[test]
fn a_client_that_wants_another_kind_gets_nothing() {
    let text = node("  drainage: \"24\"\n");
    let tmp = repo(&[(NODE, &text)]);
    let mut editor = Editor::new(tmp.path());
    editor.open(NODE, &text);
    for (only, n) in [
        (Value::Null, 1),
        (json!([]), 1),
        (json!(["quickfix"]), 1),
        (json!([""]), 1),
        (json!(["refactor", "quickfix"]), 1),
        (json!(["refactor"]), 0),
        (json!(["source.fixAll"]), 0),
        (json!(["quickfix.other"]), 0),
    ] {
        let got = editor.ask(NODE, (0, 0), (9, 0), only.clone());
        assert_eq!(got.as_array().unwrap().len(), n, "{only}");
    }
}

/// An empty list, not an error or a null: a finding with no repair, a clean file, a file
/// outside the repository and a URI that is not a file.
#[test]
fn nothing_fixable_is_an_empty_list() {
    let text = node("  drainage: about 24\n");
    let tmp = repo(&[(NODE, &text)]);
    let mut editor = Editor::new(tmp.path());
    // Before any lint has run.
    assert_eq!(editor.all(NODE), Vec::<Value>::new());
    editor.open(NODE, &text);
    assert!(editor
        .published(NODE)
        .iter()
        .any(|d| d["code"] == "property-type"));
    for rel in [
        NODE,
        ".yidam/corpus/gauge.ont.yml",
        "../elsewhere.md",
        "gone.md",
    ] {
        assert_eq!(editor.all(rel), Vec::<Value>::new(), "{rel}");
    }
    editor.send(json!({
        "id": 2, "method": "textDocument/codeAction",
        "params": {"textDocument": {"uri": "untitled:x"}},
    }));
    assert_eq!(editor.out.pop().unwrap()["result"], json!([]));
}

/// What `--fix` withholds, the editor is not offered. Each finding is still published.
#[test]
fn text_lint_fix_will_not_edit_is_offered_nothing() {
    let link = "[t](yidam/t.md)\n";
    let regen = format!("<!-- REGEN: yidam count nodes -->\n{link}<!-- /REGEN -->\n");
    for (rel, text) in [
        (".yidam/constitution/a.md", link),
        (".yidam/sangha/resolutions/a.md", link),
        (".yidam/sangha/positions/a.md", link),
        (".yidam/notes/a.md", &regen),
    ] {
        let tmp = repo(&[("yidam/t.md", "T.\n"), (rel, text)]);
        let mut editor = Editor::new(tmp.path());
        editor.open(rel, text);
        let found = editor.published(rel);
        assert!(
            found.iter().any(|d| d["code"] == "broken-prose-link"),
            "{rel}: {found:#?}"
        );
        assert_eq!(editor.all(rel), Vec::<Value>::new(), "{rel}");
    }
}

/// A manifest that does not load hides the regions it declares, so `--fix` refuses to run and
/// nothing is offered. The findings are still published.
#[test]
fn an_unreadable_manifest_leaves_nothing_to_offer() {
    let text = node("  drainage: \"24\"\n");
    let tmp = repo(&[(NODE, &text), (".yidam/authorship.yml", "generated: [\n")]);
    let mut editor = Editor::new(tmp.path());
    editor.open(NODE, &text);
    let found = editor.published(NODE);
    assert!(found.iter().any(|d| d["code"] == "property-type"));
    assert_eq!(editor.all(NODE), Vec::<Value>::new());

    put(tmp.path(), ".yidam/authorship.yml", "generated: []\n");
    editor.open(NODE, &text);
    assert_eq!(editor.all(NODE).len(), 1);
}

/// `--fix` repairs a finding the baseline accepts, and refuses to run under a baseline that
/// does not parse.
#[test]
fn the_baseline_is_followed_as_lint_fix_follows_it() {
    let text = node("  drainage: \"24\"\n");
    let tmp = repo(&[(NODE, &text)]);
    let bless = Options {
        bless: true,
        ..Options::default()
    };
    lint(Some(tmp.path()), bless).unwrap();
    let baseline = read(tmp.path(), ".yidam/lint-baseline.yml");
    let mut editor = Editor::new(tmp.path());
    editor.open(NODE, &text);
    let actions = editor.all(NODE);
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["diagnostics"][0]["severity"], HINT);
    assert_eq!(read(tmp.path(), ".yidam/lint-baseline.yml"), baseline);

    put(
        tmp.path(),
        ".yidam/lint-baseline.yml",
        "entries: [unclosed\n",
    );
    editor.open(NODE, &text);
    assert_eq!(editor.all(NODE), Vec::<Value>::new());
}
