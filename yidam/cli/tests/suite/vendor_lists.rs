//! How `yidam-vendor-update` reads the two lists in `.yidam/decisions/proposals.yml` (#3317).
//!
//! `prelude_domains` and `prelude_sources` are YAML, and the task reads them with awk, because a
//! derived repository's binary is the thing being moved. Its first reader took a spelling it did not
//! know for an empty list, deleted what was vendored and exited 0.
//!
//! So each case runs the shipped stretch of the task over a repository that has something to lose.
//! What it vendors must be what yidam's own YAML parser reads. Otherwise it must stop, and leave
//! the tree byte for byte as it was.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use yidam_core::yaml::{self, Value};

use super::task_layer::{parse, write_pack};

const DOMAINS: &str = "prelude_domains";
const SOURCES: &str = "prelude_sources";

/// Two names per list, which the template ships. The repository already vendors both packs. It
/// vendors `statistics` and not `trade`, so a `prelude_domains` that goes unseen does not pass.
const LISTS: [(&str, [&str; 2]); 2] = [
    (DOMAINS, ["hydrology", "trade"]),
    (SOURCES, ["courts@^0.1", "socrata@^0.1"]),
];

/// The task from the check on its clone to the end of the domain copy: every line that reads a
/// list or replaces what one names.
fn stretch() -> String {
    let file = parse("mise.yidam.toml");
    let run = file["yidam-vendor-update"]["run"].as_str().unwrap();
    let start = run
        .find("if [ ! -d \"$tmp/yidam/yidam/prelude\" ]; then")
        .expect("the task checks its clone");
    let end = run[start..]
        .find("# VENDOR-DOMAINS END")
        .expect("the domain copy is marked");
    run[start..start + end].to_string()
}

struct Repo {
    dir: tempfile::TempDir,
    script: String,
}

impl Repo {
    /// A repository that vendors two domains and two packs, and the template it re-vendors from.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let template = dir.path().join("tmp/yidam/yidam");
        let vendor = dir.path().join("repo/.yidam/.vendor");
        for (root, was) in [(&template, "new"), (&vendor, "old")] {
            for lib in ["hydrology", "statistics", "trade", "parity"] {
                if lib == "trade" && was == "old" {
                    continue;
                }
                let lib = root.join("domains").join(lib);
                std::fs::create_dir_all(&lib).unwrap();
                std::fs::write(lib.join("README.md"), was).unwrap();
            }
            std::fs::write(root.join("domains/README.md"), was).unwrap();
            for pack in ["courts", "socrata"] {
                write_pack(&root.join("sources").join(pack), pack, "0.1.0");
            }
            std::fs::create_dir_all(root.join("prelude")).unwrap();
            std::fs::write(root.join("prelude/README.md"), was).unwrap();
        }
        std::fs::create_dir_all(dir.path().join("repo/.yidam/decisions")).unwrap();
        let script = format!(
            "set -eu\ntmp='{}'\norigin=https://github.com/rigpai/yidam\n\
             commit=1111111111111111111111111111111111111111\n{}",
            dir.path().join("tmp").display(),
            stretch()
        );
        Self { dir, script }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    /// Run the stretch over `record`, or over no record at all.
    fn update(&self, record: Option<&str>) -> Outcome {
        let path = self.root().join(".yidam/decisions/proposals.yml");
        if let Some(body) = record {
            std::fs::write(&path, body).unwrap();
        }
        let before = tree(&self.root());
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&self.script)
            .current_dir(self.root())
            .output()
            .expect("sh");
        let after = tree(&self.root());
        Outcome {
            ok: out.status.success(),
            err: String::from_utf8_lossy(&out.stderr).to_string(),
            untouched: before == after,
            domains: names(&self.root().join(".yidam/.vendor/domains")),
            sources: names(&self.root().join(".yidam/.vendor/sources")),
        }
    }
}

#[derive(Debug)]
struct Outcome {
    ok: bool,
    err: String,
    untouched: bool,
    domains: Vec<String>,
    sources: Vec<String>,
}

impl Outcome {
    /// Whether it changed nothing, named `key` and a line, and showed how to write both lists.
    fn refused(&self, key: &str) -> bool {
        let first = self.err.lines().next().unwrap_or_default();
        !self.ok
            && self.untouched
            && first.contains("proposals.yml: line ")
            && first.contains(key)
            && self.err.contains("prelude_domains:\n")
            && self.err.contains("prelude_sources:\n")
    }
}

/// Every file under `root`, with its bytes.
fn tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                files.insert(path, bytes);
            }
        }
    }
    files
}

/// What `dir` vendors, less the two entries that come with any domain.
fn names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n != "README.md" && n != "parity")
        .collect();
    names.sort();
    names
}

/// `key` as yidam's YAML parser reads it, each entry cut to the name of what it vendors.
fn by_the_parser(record: &str, key: &str) -> Vec<String> {
    let doc: Value = yaml::from_str(record).unwrap_or_else(|e| panic!("{e}: {record:?}"));
    let mut names: Vec<String> = match doc.get(key) {
        Some(Value::Sequence(items)) => items
            .iter()
            .map(|i| i.as_str().expect("a string").split('@').next().unwrap())
            .map(str::to_string)
            .collect(),
        None | Some(Value::Null) => Vec::new(),
        other => panic!("{key} is {other:?} in {record:?}"),
    };
    names.sort();
    names
}

/// A whole record: `list` between other keys, and the other list in a plain spelling.
fn record(key: &str, list: &str) -> String {
    let (other, [a, b]) = LISTS.into_iter().find(|(k, _)| *k != key).unwrap();
    format!(
        "id: proposals\ncontext: |\n  Not the list:\n  {key}: [other]\n{list}{other}: [{a}, {b}]\nrationale: x\n"
    )
}

/// Every spelling the issue names is read as a YAML parser reads it, for either list.
#[test]
fn a_re_vendor_reads_each_spelling_of_a_list_as_yaml() {
    type Spelling = fn(&str, &str, &str) -> String;
    let spellings: &[(&str, Spelling)] = &[
        ("a flow list", |k, a, b| format!("{k}: [{a}, {b}]\n")),
        ("a block list", |k, a, b| {
            format!("{k}:\n  - {a}\n  - {b}\n")
        }),
        ("a block list with no indent", |k, a, b| {
            format!("{k}:\n- {a}\n- {b}\n")
        }),
        ("a comment in column 0", |k, a, b| {
            format!("{k}:\n# why\n  - {a}\n# and why\n\n  - {b}\n")
        }),
        ("a flow list over lines", |k, a, b| {
            format!("{k}: [\n  {a}, # why\n  {b},\n]\n")
        }),
        ("a flow list over lines, no first break", |k, a, b| {
            format!("{k}: [{a},\n  {b}]\n")
        }),
        ("a flow list on the next line", |k, a, b| {
            format!("{k}:\n  [{a}, {b}]\n")
        }),
        ("a flow list on lines of its own", |k, a, b| {
            format!("{k}:\n  [\n    {a}\n    , {b}\n  ]\n")
        }),
        ("single quotes in a flow list", |k, a, b| {
            format!("{k}: ['{a}', '{b}']\n")
        }),
        ("single quotes in a block list", |k, a, b| {
            format!("{k}:\n  - '{a}'\n  - '{b}' # why\n")
        }),
        ("double quotes in a flow list", |k, a, b| {
            format!("{k}: [\"{a}\",\"{b}\"]\n")
        }),
        ("double quotes in a block list", |k, a, b| {
            format!("{k}:\n  - \"{a}\"\n  - \"{b}\"\n")
        }),
        ("a key in double quotes", |k, a, b| {
            format!("\"{k}\": [{a}, {b}]\n")
        }),
        ("a key in single quotes", |k, a, b| {
            format!("'{k}':\n  - {a}\n  - {b}\n")
        }),
        ("a space before the colon", |k, a, b| {
            format!("{k} : [{a}, {b}]\n")
        }),
        ("a comment after the key", |k, a, b| {
            format!("{k}: # why, [other]\n  - {a}\n  - {b}\n")
        }),
        ("a comment after a flow list", |k, a, b| {
            format!("{k}: [{a}, {b}] # not [other]\n")
        }),
    ];

    let mut wrong = Vec::new();
    for (key, [a, b]) in LISTS {
        for (spelling, write) in spellings {
            let lf = record(key, &write(key, a, b));
            for (ending, body) in [("LF", lf.clone()), ("CRLF", lf.replace('\n', "\r\n"))] {
                let got = Repo::new().update(Some(&body));
                let (domains, sources) =
                    (by_the_parser(&body, DOMAINS), by_the_parser(&body, SOURCES));
                assert_eq!((domains.len(), sources.len()), (2, 2), "{body:?}");
                if !got.ok || got.domains != domains || got.sources != sources {
                    wrong.push(format!("{key}, {spelling}, {ending}: {got:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// An explicit empty list vendors nothing, and an absent key means what it always did.
#[test]
fn a_re_vendor_tells_an_empty_list_from_an_absent_one() {
    let mut wrong = Vec::new();
    for ending in ["\n", "\r\n"] {
        for empty in ["[]", "[ ] # none", "", "# none", "[\n]", "\n  []"] {
            let body = format!("id: x\n{DOMAINS}: {empty}\n{SOURCES}: {empty}\nrationale: y\n")
                .replace('\n', ending);
            assert!(by_the_parser(&body, DOMAINS).is_empty(), "{body:?}");
            let got = Repo::new().update(Some(&body));
            if !got.ok || !got.domains.is_empty() || !got.sources.is_empty() {
                wrong.push(format!("{body:?}: {got:?}"));
            }
        }
        // Absent, though a comment and another key's text give its name and a list.
        let absent = format!(
            "id: x\n# {DOMAINS}: [other]\nsummary: \"one\n  {SOURCES}: [other]\"\ncontext: |\n  {DOMAINS}:\n    - other\n"
        )
        .replace('\n', ending);
        for record in [Some(absent.as_str()), Some(""), None] {
            let got = Repo::new().update(record);
            // Domains nobody declared stay, and packs nobody pinned go.
            if !got.ok || got.domains != ["hydrology", "statistics"] || !got.sources.is_empty() {
                wrong.push(format!("{record:?}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// A list the task cannot read stops it before it changes a byte, and it says what to write.
#[test]
fn a_re_vendor_stops_at_a_list_it_cannot_read() {
    /// Not YAML: the parser refuses the record as well.
    const NOT_YAML: &[&str] = &[
        "K: [A, B\n",
        "K: [A, \"B]\n",
        "K:\n  - A\n - B\n",
        "K:\n  - A\n- B\n",
        "K:\n  - A\n    - B: c\n",
        "K: [A] B\n",
        "K: - A\n",
        "K:\n[A, B]\n",
        "K [A, B]\n",
        "K: [A]\nK: [B]\n",
        "<<<<<<< ours\nK: [A]\n=======\nK: [A, B]\n>>>>>>> theirs\n",
    ];
    /// YAML, and either no list of names or a spelling the task does not claim to read.
    const NOT_READ: &[&str] = &[
        "K: A\n",
        "K: A B\n",
        "K: ~\n",
        "K: |\n  - A\n",
        "K:\n  A: B\n",
        "K: {A: B}\n",
        "K: [[A, B]]\n",
        "K:\n  - - A\n",
        "K:\n  - A: B\n",
        "K:\n  -\n  - B\n",
        "K: [A, '']\n",
        "K: !!seq [A, B]\n",
        "K: &x [A, B]\n",
        "K:\n  - A\n    B\n",
        "K: [A\n  B]\n",
        "K: [\"\\x41\", B]\n",
        "\"\\x70J\": [A, B]\n",
        "? K\n: [A, B]\n",
    ];
    let mut wrong = Vec::new();
    for (key, [a, b]) in LISTS {
        for (yaml, cases) in [(false, NOT_YAML), (true, NOT_READ)] {
            for case in cases {
                // J is the key less its first letter, for one that is spelt with an escape.
                let list = case
                    .replace('K', key)
                    .replace('J', &key[1..])
                    .replace('A', a)
                    .replace('B', b);
                // A line that is no key at all is refused without naming one.
                let named = if case.starts_with("K:") { key } else { "" };
                for body in [record(key, &list), record(key, &list).replace('\n', "\r\n")] {
                    assert_eq!(yaml::from_str::<Value>(&body).is_ok(), yaml, "{body:?}");
                    let got = Repo::new().update(Some(&body));
                    if !got.refused(named) {
                        wrong.push(format!("{list:?}: {got:?}"));
                    }
                }
            }
        }
        // The whole record is indented, or is one flow mapping. The key is there all the same.
        for body in [
            format!("  id: x\n  {key}: [{a}]\n"),
            format!("{{id: x, {key}: [{a}]}}\n"),
            format!("--- {{{key}: [{a}]}}\n"),
        ] {
            assert_eq!(by_the_parser(&body, key).len(), 1);
            let got = Repo::new().update(Some(&body));
            if !got.refused("") {
                wrong.push(format!("{body:?}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// A domain the template does not ship is refused before the prelude is replaced.
#[test]
fn a_re_vendor_refuses_an_unknown_domain_and_changes_nothing() {
    for name in [
        "hydrolgy",
        "../sources",
        ".",
        "'hydrology statistics'",
        "'*'",
    ] {
        let body = format!("{DOMAINS}: [statistics, {name}]\n{SOURCES}: [courts@^0.1]\n");
        let got = Repo::new().update(Some(&body));
        assert!(!got.ok && got.untouched, "{name}: {got:?}");
        let said = format!("{DOMAINS}: '{}'", name.trim_matches('\''));
        assert!(got.err.contains(&said), "{name}: {got:?}");
        assert!(got.err.contains("hydrology statistics trade"), "{got:?}");
    }
}
