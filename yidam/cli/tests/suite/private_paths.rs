//! Every command that publishes refuses a corpus whose `.yidam/private-paths` covers part of
//! what it would publish, and leaves nothing behind (#2541).
//!
//! `src/publish.rs`'s unit tests hold how a declaration is read. These hold that each command
//! asks at all, which is what was missing: the reader existed, and `export` never called it.
//!
//! The export formats come from the binary's own list, so a format added later is a row here
//! without anybody adding one. `--oauth`, a dependency and `--bundle` need a server and are in
//! `serve_http.rs`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::common::{self, git, Run};

const SECRET: &str = ".yidam/corpus/secret";
const CANARY: &str = "embargoed-until-spring";
const ROUTE: &str = "docs/sharing-derivations.md#two-audiences-are-two-repositories";

/// A corpus holding something in every directory an artifact reads, and `dossier/` beside them.
struct Fixture {
    tmp: tempfile::TempDir,
}

impl Fixture {
    fn new(declaration: Option<&[u8]>) -> Self {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("corpus");
        let write = |rel: &str, text: &str| {
            let at = root.join(rel);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        };
        for class in ["note", "secret"] {
            write(
                &format!(".yidam/corpus/{class}.ont.yml"),
                &format!("class: {class}\nlabel: {class}\ndescription: A class.\n"),
            );
        }
        write(
            ".yidam/corpus/note/a.yml",
            "class: note\nlabel: A\ndescription: Open.\n",
        );
        write(
            &format!("{SECRET}/x.yml"),
            &format!("class: secret\nlabel: X\ndescription: {CANARY}\n"),
        );
        write(".yidam/catalog/c.md", "---\ntitle: C\n---\n# C\n");
        write(
            ".yidam/skills/s.md",
            "---\nname: s\ndescription: S.\n---\n# S\n",
        );
        write(".yidam/decisions/d.yml", "id: d\ntitle: D\n");
        write(".yidam/roles/critic/role.toml", "name = \"critic\"\n");
        write(".yidam/warehouse/notes.txt", "a note\n");
        write(".yidam/index/notes.txt", "a note\n");
        write(".yidam/embeddings/notes.txt", "a note\n");
        write("dossier/n.txt", CANARY);
        if let Some(text) = declaration {
            std::fs::write(root.join(".yidam/private-paths"), text).unwrap();
        }
        git::init(&root, "t@example.com", "t");
        git::git(&root, &["add", "-A"]);
        git::git(&root, &["commit", "-qm", "genesis: fixture"]);
        std::fs::create_dir(tmp.path().join("out")).unwrap();
        std::fs::create_dir(tmp.path().join("vault")).unwrap();
        Self { tmp }
    }

    fn declaring(path: &str) -> Self {
        Self::new(Some(format!("# why\n{path}\n").as_bytes()))
    }

    fn root(&self) -> PathBuf {
        self.tmp.path().join("corpus")
    }

    /// Every file under the corpus, the output directory and the vault, with its bytes. git's
    /// own directory is left out.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        walkdir::WalkDir::new(self.tmp.path())
            .into_iter()
            .filter_entry(|e| e.file_name() != ".git")
            .map(Result::unwrap)
            .filter(|e| e.file_type().is_file())
            .map(|e| (e.path().to_path_buf(), std::fs::read(e.path()).unwrap()))
            .collect()
    }

    fn run(&self, args: &[String]) -> Run {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        common::run(&self.root(), &args)
    }
}

/// One way to publish: what it is called in the refusal, and its arguments.
struct Publishing {
    artifact: String,
    args: Vec<String>,
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

/// The formats `yidam export` takes, as the binary lists them when it is given one it does not.
fn formats() -> Vec<String> {
    let run = common::run(Path::new("."), &["export", "--format", "no-such-format"]);
    let list = run
        .stderr
        .split_once("[possible values: ")
        .and_then(|(_, rest)| rest.split_once(']'))
        .unwrap_or_else(|| panic!("no list of formats in: {}", run.stderr))
        .0;
    let formats: Vec<String> = list.split(", ").map(str::to_string).collect();
    assert!(formats.len() >= 8, "{formats:?}");
    formats
}

fn export(f: &Fixture, format: &str) -> Vec<String> {
    let out = f.tmp.path().join("out").join(format);
    strings(&["export", "--format", format, "--out", out.to_str().unwrap()])
}

/// Every command that publishes, over `f`. `serve` is separate, since it does not return.
fn publishing(f: &Fixture) -> Vec<Publishing> {
    let mut all: Vec<Publishing> = formats()
        .iter()
        .map(|format| Publishing {
            artifact: match format.as_str() {
                "bundle" => "bundle".to_string(),
                other => format!("{other} export"),
            },
            args: export(f, format),
        })
        .collect();
    // Where each writes when nobody says: a file in the corpus, or stdout.
    all.push(Publishing {
        artifact: "bundle".into(),
        args: strings(&["bundle"]),
    });
    all.push(Publishing {
        artifact: "llms export".into(),
        args: strings(&["export", "--format", "llms"]),
    });
    if cfg!(all(feature = "vector-read", feature = "s3-vectors")) {
        for dry in [&[][..], &["--dry-run"]] {
            all.push(Publishing {
                artifact: "vector index".into(),
                args: strings(&[&["index", "push"], dry].concat()),
            });
        }
    }
    all.push(Publishing {
        artifact: "git bundle".into(),
        args: pin(f),
    });
    all
}

fn pin(f: &Fixture) -> Vec<String> {
    let branch = git::out(&f.root(), &["branch", "--show-current"]);
    strings(&[
        "cluster",
        "pin",
        "--remote",
        f.root().to_str().unwrap(),
        "--branch",
        branch.trim(),
        "--vault-url",
        &format!("file://{}", f.tmp.path().join("vault").display()),
    ])
}

#[test]
fn every_publishing_command_refuses_and_leaves_no_file() {
    let f = Fixture::declaring(SECRET);
    let before = f.files();
    for p in publishing(&f) {
        let run = f.run(&p.args);
        let said = run.said();
        assert!(!run.success(), "{:?} published:\n{said}", p.args);
        for part in ["refusing to", &p.artifact, SECRET, ROUTE] {
            assert!(
                run.stderr.contains(part),
                "{:?}: no {part:?}\n{said}",
                p.args
            );
        }
        assert!(!said.contains(CANARY), "{:?} printed it:\n{said}", p.args);
        assert_eq!(f.files(), before, "{:?} left something behind", p.args);
    }
}

/// A declaration nobody can read is not a declaration of nothing.
#[test]
fn an_unreadable_or_malformed_declaration_refuses_everywhere() {
    for bad in [&[0xff, 0xfe][..], b"../elsewhere\n"] {
        let f = Fixture::new(Some(bad));
        let before = f.files();
        for p in publishing(&f) {
            let run = f.run(&p.args);
            assert!(!run.success(), "{:?} published over {bad:?}", p.args);
            assert!(
                run.stderr.contains("refusing to") && run.stderr.contains("private-paths"),
                "{:?} over {bad:?}: {}",
                p.args,
                run.said()
            );
            assert_eq!(f.files(), before, "{:?} left something behind", p.args);
        }
    }
}

/// Absent, empty, all comments, or naming what no export reads: every export is written.
#[test]
fn a_declaration_that_covers_nothing_changes_nothing() {
    for declaration in [
        None,
        Some(&b""[..]),
        Some(b"# nothing yet\n\n"),
        Some(b"dossier/\n"),
        Some(b".yidam/embeddings/\n"),
        Some(b".yidam/corpus/not-written-yet/\n"),
    ] {
        let f = Fixture::new(declaration);
        for format in formats() {
            let run = f.run(&export(&f, &format));
            // A format this build was not compiled with, or `sqlite` in one that was: it needs a
            // built index, which this corpus has not. Neither refusal is this one.
            if run.stderr.contains("reinstall with") || run.stderr.contains("no vector index") {
                continue;
            }
            run.ok();
            assert!(
                f.tmp.path().join("out").join(&format).exists(),
                "{format} wrote nothing"
            );
        }
        f.run(&strings(&["bundle"])).ok();
        assert!(f.root().join(".yidam/bundle.yiz").is_file());
        // `dossier/` is in the repository, and a git bundle is the repository.
        let covers = |p: &str| declaration.is_some_and(|d| d.starts_with(p.as_bytes()));
        if !covers("dossier") && !covers(".yidam/embeddings") {
            f.run(&pin(&f)).ok();
        }
    }
}

/// A git bundle carries every tracked file, so a path outside `.yidam/` refuses it.
#[test]
fn a_pin_refuses_for_a_path_no_export_reads() {
    let f = Fixture::declaring("dossier/");
    let run = f.run(&pin(&f));
    assert!(!run.success(), "{}", run.said());
    assert!(run.stderr.contains("`dossier`"), "{}", run.said());
    assert_eq!(
        std::fs::read_dir(f.tmp.path().join("vault"))
            .unwrap()
            .count(),
        0
    );
}

/// What each export is built from, by declaring one directory at a time.
#[test]
fn each_format_refuses_for_what_it_reads_and_nothing_else() {
    const ALL: &[&str] = &[
        "bundle",
        "web",
        "rdf",
        "graphml",
        "sqlite",
        "llms",
        "warehouse",
        "textql",
    ];
    const CARRIES_A_BUNDLE: &[&str] = &["bundle", "web"];
    const CARRIES_AN_INDEX: &[&str] = &["bundle", "web", "sqlite"];
    let rows: &[(&str, &[&str])] = &[
        (".yidam", ALL),
        (".yidam/corpus", ALL),
        // The class files are what `textql` reads, and this is one of them.
        (".yidam/corpus/note.ont.yml", ALL),
        (
            ".yidam/catalog/c.md",
            &["bundle", "web", "sqlite", "warehouse", "textql"],
        ),
        (".yidam/skills", CARRIES_A_BUNDLE),
        (".yidam/decisions", CARRIES_A_BUNDLE),
        (".yidam/roles", CARRIES_A_BUNDLE),
        (".yidam/index", CARRIES_AN_INDEX),
        (".yidam/warehouse", &["warehouse", "textql"]),
    ];
    for (declared, refused) in rows {
        let f = Fixture::declaring(declared);
        for format in formats() {
            let run = f.run(&export(&f, &format));
            assert_eq!(
                run.stderr.contains("refusing to write"),
                refused.contains(&format.as_str()),
                "{format} over a private {declared}:\n{}",
                run.said()
            );
        }
    }
}

/// The web page is published by the docs build (#2099) and names every catalog entry, so
/// `.yidam/catalog` has to stay among what that export is held to. Said on its own: the table
/// above has this as one cell of one row.
#[test]
fn a_private_catalog_entry_refuses_the_web_export() {
    const ENTRY: &str = ".yidam/catalog/c.md";
    let f = Fixture::declaring(ENTRY);
    let before = f.files();
    let run = f.run(&export(&f, "web"));
    assert!(!run.success(), "the web export published:\n{}", run.said());
    for part in ["refusing to", "web export", ENTRY] {
        assert!(run.stderr.contains(part), "no {part:?}\n{}", run.said());
    }
    assert_eq!(
        f.files(),
        before,
        "the refused export left something behind"
    );
}

/// A server on every interface publishes, whatever it asks its callers for. It is refused
/// before it binds.
#[test]
fn serving_off_loopback_refuses() {
    if !cfg!(feature = "serve-http") {
        return;
    }
    let f = Fixture::declaring(SECRET);
    let token = f.tmp.path().join("token");
    std::fs::write(&token, "s3cret\n").unwrap();
    for extra in [&[][..], &["--token-file", token.to_str().unwrap()]] {
        let mut child = common::yidam()
            .current_dir(f.root())
            .args([
                "serve", "--mcp", "--http", "--port", "0", "--bind", "0.0.0.0",
            ])
            .args(extra)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("served a private path off loopback with {extra:?}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let run = Run::from(child.wait_with_output().unwrap());
        assert!(!run.success());
        for part in ["refusing to serve", "0.0.0.0", SECRET, ROUTE] {
            assert!(run.stderr.contains(part), "no {part:?} in {}", run.stderr);
        }
        assert!(!run.stderr.contains("http://0.0.0.0"), "{}", run.stderr);
    }
}

/// Over stdio the reader is whoever holds the checkout, and is answered in full.
#[test]
fn serving_over_stdio_is_not_a_publication() {
    use std::io::Write as _;
    let f = Fixture::declaring(SECRET);
    let mut child = common::yidam()
        .current_dir(f.root())
        .args(["serve", "--mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let ask = r#"{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":"yidam://corpus/secret/x"}}"#;
    writeln!(child.stdin.take().unwrap(), "{ask}").unwrap();
    let run = Run::from(child.wait_with_output().unwrap());
    assert!(run.ok().stdout.contains(CANARY), "{}", run.said());
}
