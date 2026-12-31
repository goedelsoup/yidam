//! `yidam-vendor-update` edits `.yidam.toml` in place (#3118).
//!
//! The task used to read `[build] features` with a one-line `sed`, overwrite the file, and write
//! back what it had read. Whatever the `sed` could not read was gone, with an exit of 0. Each test
//! here runs the whole shipped task against a small origin and compares the file byte for byte:
//! the keys the update owns move, and nothing else does.

use crate::common::{self, git, Run};

use std::path::{Path, PathBuf};

use yidam::provenance::Provenance;

/// The binary the stub on `PATH` says it is, as `cli` records it.
const CLI: &str = "9.9.9 (abc1234)";

/// An origin with two releases, and a `yidam` that answers `--version` and nothing else.
struct Upstream {
    dir: tempfile::TempDir,
    url: String,
    old: String,
    new: String,
    committed: String,
}

impl Upstream {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin");
        std::fs::create_dir_all(origin.join("yidam/prelude")).unwrap();
        std::fs::create_dir_all(origin.join("yidam/cli")).unwrap();
        std::fs::create_dir_all(origin.join("sadhana")).unwrap();
        std::fs::write(origin.join("sadhana/README.md"), "the scaffold\n").unwrap();
        std::fs::write(
            origin.join("yidam/cli/Cargo.toml"),
            "[features]\ndefault = [\"index\"]\n",
        )
        .unwrap();
        git::out(&origin, &["init", "--quiet", "--initial-branch=main"]);
        for (key, value) in [
            ("user.name", "t"),
            ("user.email", "t@example.com"),
            ("commit.gpgSign", "false"),
            ("tag.gpgSign", "false"),
        ] {
            git::out(&origin, &["config", key, value]);
        }
        let release = |tag: &str| {
            std::fs::write(origin.join("yidam/prelude/GRAPH.md"), tag).unwrap();
            std::fs::write(origin.join("mise.yidam.toml"), format!("# {tag}\n")).unwrap();
            git::out(&origin, &["add", "."]);
            git::out(&origin, &["commit", "--quiet", "-m", tag]);
            git::out(&origin, &["tag", tag]);
            git::out(&origin, &["rev-parse", "HEAD"])
        };
        let old = release("cli/v0.9.0");
        let new = release("cli/v0.10.0");
        let committed = git::out(&origin, &["log", "-1", "--format=%as"]);
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        std::fs::write(
            bin.join("yidam"),
            format!("#!/bin/sh\n[ \"$1\" = --version ] && echo 'yidam {CLI}'\nexit 0\n"),
        )
        .unwrap();
        let chmod = common::cleared("chmod")
            .arg("+x")
            .arg(bin.join("yidam"))
            .status();
        assert!(chmod.expect("chmod").success());
        let url = origin.display().to_string().replace('\\', "/");
        Self {
            dir,
            url,
            old,
            new,
            committed,
        }
    }

    /// The pin a file starts at, as both writers spell it.
    fn before(&self) -> Provenance {
        Provenance {
            origin: self.url.clone(),
            commit: self.old.clone(),
            committed: "2020-01-02".to_string(),
            release: "cli/v0.9.0".to_string(),
            cli: "0.9.0 (0000000)".to_string(),
        }
    }

    /// The pin after a re-vendor.
    fn after(&self) -> Provenance {
        Provenance {
            origin: self.url.clone(),
            commit: self.new.clone(),
            committed: self.committed.clone(),
            release: "cli/v0.10.0".to_string(),
            cli: CLI.to_string(),
        }
    }

    /// `text` with each value the update owns moved from the old pin to the new one, and every
    /// other byte as it was.
    fn moved(&self, text: &str) -> String {
        let (from, to) = (self.before(), self.after());
        text.replace(&from.commit, &to.commit)
            .replace(&from.committed, &to.committed)
            .replace(&from.release, &to.release)
            .replace(&from.cli, &to.cli)
    }

    /// The task over a repository whose `.yidam.toml` is `text`, and where that repository is.
    fn re_vendor(&self, text: Option<&str>) -> (Run, PathBuf) {
        self.re_vendor_with(text, None)
    }

    /// [`Self::re_vendor`], with `config` as the machine's git configuration.
    fn re_vendor_with(&self, text: Option<&str>, config: Option<&Path>) -> (Run, PathBuf) {
        let repo = self.dir.path().join("repo");
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir(&repo).unwrap();
        std::fs::write(
            repo.join("mise.toml"),
            "[tools]\n# <!-- YIDAM:TOOLS -->\n# <!-- /YIDAM:TOOLS -->\n",
        )
        .unwrap();
        if let Some(text) = text {
            std::fs::write(repo.join(".yidam.toml"), text).unwrap();
        }
        let layer = std::fs::read_to_string(common::repo_root().join("mise.yidam.toml")).unwrap();
        let layer: toml::Table = toml::from_str(&layer).expect("the task layer parses");
        let task = layer["yidam-vendor-update"]["run"].as_str().expect("run");
        let path = std::env::var_os("PATH").expect("PATH");
        let bin = std::iter::once(self.dir.path().join("bin"));
        let path = std::env::join_paths(bin.chain(std::env::split_paths(&path))).expect("PATH");
        let mut cmd = common::cleared("sh");
        cmd.args(["-c", task]).current_dir(&repo).env("PATH", path);
        // An address on GitHub that no test sent to a directory is refused, and never asked.
        cmd.env("GIT_ALLOW_PROTOCOL", "file");
        if let Some(config) = config {
            cmd.env("GIT_CONFIG_GLOBAL", config);
        }
        (Run::of(&mut cmd), repo)
    }

    /// `text` survives a re-vendor but for the values the update owns. What the task said.
    fn survives(&self, what: &str, text: &str) -> (Run, PathBuf) {
        toml::from_str::<toml::Table>(text).unwrap_or_else(|e| panic!("{what}: a bad case: {e}"));
        let (run, repo) = self.re_vendor(Some(text));
        run.ok();
        assert_eq!(pin(&repo), self.moved(text), "{what}");
        (run, repo)
    }
}

fn pin(repo: &Path) -> String {
    std::fs::read_to_string(repo.join(".yidam.toml")).unwrap()
}

/// The four cases #3118 names. Each lost its `[build]` table, or its spelling, with an exit of 0.
#[test]
fn a_re_vendor_keeps_an_array_over_several_lines() {
    let up = Upstream::new();
    let text = format!(
        "{}\n[build]\nfeatures = [\n  \"export-graph\", # for the site\n  \"index\",\n]\n",
        up.before().render()
    );
    up.survives("an array over several lines", &text);
}

#[test]
fn a_re_vendor_keeps_an_inline_build_table() {
    let up = Upstream::new();
    let text = format!(
        "build = {{ features = [\"a\"] }}\n\n{}",
        up.before().render()
    );
    up.survives("an inline table", &text);
}

#[test]
fn a_re_vendor_keeps_literal_strings_as_they_are_spelled() {
    let up = Upstream::new();
    let text = format!("{}\n[build]\nfeatures = ['a']\n", up.before().render());
    up.survives("literal strings", &text);
}

#[test]
fn a_re_vendor_keeps_a_table_it_does_not_know() {
    let up = Upstream::new();
    let p = up.before().render();
    let text = format!("{p}\n[mine]\nowner = \"the data team\"\n");
    up.survives("another table", &text);
}

/// The old `sed` took a key of any table for the pin's.
#[test]
fn a_re_vendor_does_not_take_another_tables_keys_for_the_pin() {
    let up = Upstream::new();
    let p = up.before().render();
    let text = format!("[mine]\ncommit = \"b2\"\norigin = \"elsewhere\"\n\n{p}");
    up.survives("the pin's names in another table", &text);
}

/// Comments, tables on both sides, strings that look like the pin, and spellings of the pin
/// itself, under both line endings and with no last newline.
#[test]
fn a_re_vendor_moves_the_values_it_owns_and_no_other_byte() {
    let up = Upstream::new();
    let p = up.before();
    let text = format!(
        "# ours: do not lose this\n\
         title = \"\"\"\n[yidam]\ncommit = \"not the pin\"\n\"\"\"\n\
         \n\
         [ yidam ]   # the pin\n\
         release=\"{}\"   # \"quoted\" [note]\n\
         \tcommit\t=\t'{}'\n\
         note = \"a # in a string\"\n\
         origin = \"{}\" # our mirror\n\
         \"cli\" = \"{}\"\n\
         committed = \"{}\"\n\
         # a last word\n\
         \n\
         [yidam.mine]\n\
         commit = \"b2\"\n\
         [[build.also]]\n\
         path = 'C:\\new'\n\
         [build]\n\
         features = [ \"index\",'b' ] # \"c\"",
        p.release, p.commit, p.origin, p.cli, p.committed
    );
    for (what, text) in [
        ("LF", text.clone()),
        ("LF and a last newline", format!("{text}\n")),
        ("CRLF", text.replace('\n', "\r\n")),
        (
            "CRLF and a last newline",
            format!("{text}\n").replace('\n', "\r\n"),
        ),
    ] {
        up.survives(what, &text);
    }
}

/// Both writers of the file agree: a pin as `yidam clone` writes it is, after a re-vendor, the
/// pin `yidam clone` would write at the new release. So is one the task writes from nothing.
#[test]
fn a_generated_pin_is_re_vendored_to_the_one_clone_would_write() {
    let up = Upstream::new();
    let (run, repo) = up.re_vendor(Some(&up.before().render()));
    run.ok();
    assert_eq!(pin(&repo), up.after().render());

    // With no file there is no origin to read, so the one named here is the default.
    let elsewhere = format!("url.{}.insteadOf", up.url);
    let config = up.dir.path().join("gitconfig");
    let set = ["config", "--file", config.to_str().unwrap(), &elsewhere];
    git::out(up.dir.path(), &[&set[..], &[DEFAULT_ORIGIN]].concat());
    let (run, repo) = up.re_vendor_with(None, Some(&config));
    run.ok();
    let mut fresh = up.after();
    fresh.origin = DEFAULT_ORIGIN.to_string();
    assert_eq!(pin(&repo), fresh.render());
}

/// Over a file it does replace, `yidam overlay` leaves what a re-vendor would (#3131). Over any
/// other it refuses, where the re-vendor edits in place.
#[test]
fn an_overlay_over_a_generated_pin_leaves_what_a_re_vendor_does() {
    let up = Upstream::new();
    let (run, repo) = up.re_vendor(Some(&up.before().render()));
    run.ok();
    let re_vendored = pin(&repo);

    // A template checkout whose `origin` and commit are the re-vendor's.
    let template = up.dir.path().join("template");
    let at = template.to_str().unwrap();
    git::out(up.dir.path(), &["clone", "--quiet", &up.url, at]);
    git::out(&template, &["checkout", "--quiet", &up.new]);
    let target = up.dir.path().join("target");
    let overlay = |text: &str| {
        let _ = std::fs::remove_dir_all(&target);
        std::fs::create_dir(&target).unwrap();
        git::out(&target, &["init", "--quiet"]);
        std::fs::write(target.join(".yidam.toml"), text).unwrap();
        common::run(&template, &["overlay", target.to_str().unwrap()])
    };

    overlay(&up.before().render()).ok();
    // `cli` names the binary that wrote the file: the stub there, this build here.
    let overlaid = pin(&target).replace(&yidam::provenance::cli(), CLI);
    assert_eq!(overlaid, re_vendored);

    let added = format!("{}[build]\nfeatures = [\"a\"]\n", up.before().render());
    let refused = overlay(&added);
    refused.failed();
    assert_eq!(pin(&target), added, "{}", refused.said());
    assert!(!target.join("yidam").exists(), "something was copied");
}

/// Where a pin that records no `origin` is taken from.
const DEFAULT_ORIGIN: &str = "git@github.com:rigpai/yidam.git";
/// The same repository under the name it had (#3248).
const FORMER_ORIGIN: &str = "git@github.com:goedelsoup/yidam.git";

/// A re-vendor of a pin at `origin`, on a machine where each address in `answering` is the
/// directory beside it and no other address on GitHub answers. What it said, and its new pin.
fn re_vendor_at(up: &Upstream, origin: &str, answering: &[(&str, &str)]) -> (Run, String) {
    let config = up.dir.path().join("gitconfig");
    let _ = std::fs::remove_file(&config);
    for (address, dir) in answering {
        let key = format!("url.{dir}.insteadOf");
        let add = ["config", "--add", "--file", config.to_str().unwrap()];
        git::out(up.dir.path(), &[&add[..], &[&key, address]].concat());
    }
    let mut before = up.before();
    before.origin = origin.to_string();
    let (run, repo) = up.re_vendor_with(Some(&before.render()), Some(&config));
    run.ok();
    let after = pin(&repo);
    (run, after)
}

/// The pin [`Upstream::after`] gives, at `origin`.
fn after_at(up: &Upstream, origin: &str) -> String {
    let mut after = up.after();
    after.origin = origin.to_string();
    after.render()
}

/// An `origin` at the template's former name moves to its current one, and stays ssh or https
/// (#3274).
#[test]
fn a_re_vendor_moves_a_former_origin_to_the_templates_new_address() {
    let up = Upstream::new();
    for (was, now) in [
        (FORMER_ORIGIN, DEFAULT_ORIGIN),
        (
            "ssh://git@github.com/goedelsoup/yidam.git",
            "ssh://git@github.com/rigpai/yidam.git",
        ),
        (
            "https://github.com/goedelsoup/yidam.git",
            "https://github.com/rigpai/yidam.git",
        ),
        (
            "https://github.com/GoedelSoup/Yidam/",
            "https://github.com/rigpai/yidam/",
        ),
    ] {
        let (run, pin) = re_vendor_at(&up, was, &[(was, &up.url), (now, &up.url)]);
        assert_eq!(pin, after_at(&up, now), "{was}");
        let says = format!("yidam has moved: origin is now {now} (it was {was})\n");
        assert!(run.stdout.contains(&says), "{was}: {}", run.stdout);
    }
}

/// Where nothing answers at the new name, or nothing has been released from it, the old address
/// may still answer, so the re-vendor goes ahead from there.
#[test]
fn a_former_origin_stays_until_the_new_address_has_a_release() {
    let up = Upstream::new();
    let bare = up.dir.path().join("unreleased");
    std::fs::create_dir(&bare).unwrap();
    git::out(&bare, &["init", "--quiet", "--bare"]);
    let unreleased = bare.display().to_string().replace('\\', "/");
    let now = DEFAULT_ORIGIN;
    for (what, answering) in [
        ("no repository", vec![(FORMER_ORIGIN, up.url.as_str())]),
        (
            "no release",
            vec![(FORMER_ORIGIN, up.url.as_str()), (now, &unreleased)],
        ),
    ] {
        let (run, pin) = re_vendor_at(&up, FORMER_ORIGIN, &answering);
        assert_eq!(pin, after_at(&up, FORMER_ORIGIN), "{what}");
        assert!(!run.stdout.contains("has moved"), "{what}: {}", run.stdout);
    }
}

/// A fork, a mirror on another host, and a name that only holds the template's are somebody
/// else's, even while the new address answers.
#[test]
fn a_re_vendor_leaves_a_forks_origin_alone() {
    let up = Upstream::new();
    for origin in [
        "git@github.com:someone/yidam.git",
        "https://github.com/goedelsoup/yidam-fork.git",
        "https://github.com/notgoedelsoup/yidam.git",
        "https://git.example.com/goedelsoup/yidam.git",
        "https://notgithub.com/goedelsoup/yidam.git",
        "https://git.example.com/github.com/goedelsoup/yidam/copy",
    ] {
        // The address a careless rewrite would give answers too, so that only the match on the
        // name keeps it from being taken.
        let careless = origin.replace("goedelsoup/yidam", "rigpai/yidam");
        let answering = [
            (origin, up.url.as_str()),
            (careless.as_str(), &up.url),
            (DEFAULT_ORIGIN, &up.url),
        ];
        let (run, pin) = re_vendor_at(&up, origin, &answering);
        assert_eq!(pin, after_at(&up, origin));
        assert!(
            !run.stdout.contains("has moved"),
            "{origin}: {}",
            run.stdout
        );
    }
}

/// The task and the binary each name the template's two addresses, and have to agree.
#[test]
fn the_task_and_the_binary_hold_the_same_two_names() {
    let layer = std::fs::read_to_string(common::repo_root().join("mise.yidam.toml")).unwrap();
    let [former, current] = yidam::upstream::TEMPLATE_SLUGS;
    for line in [
        format!("\nformer=\"{former}\"\n"),
        format!("\ncurrent=\"{current}\"\n"),
    ] {
        assert_eq!(layer.matches(&line).count(), 1, "{line}");
    }
}

/// A pin older than a field gains it, beside the others and with the file's own line ending. The
/// `template` field of a pin from before `cli/v0.37.0` goes, as it did when the file was rewritten.
#[test]
fn a_re_vendor_adds_the_field_an_older_pin_lacks() {
    let up = Upstream::new();
    let (p, q) = (up.before(), up.after());
    let old = format!(
        "[yidam]\norigin = \"{}\"\ntemplate = \"v0.8.0\"\ncommit = \"{}\"\n\n[mine]\na = 1\n",
        p.origin, p.commit
    );
    let new = format!(
        "[yidam]\norigin = \"{}\"\ncommit = \"{}\"\ncommitted = \"{}\"\nrelease   = \"{}\"\n\
         cli       = \"{}\"\n\n[mine]\na = 1\n",
        q.origin, q.commit, q.committed, q.release, q.cli
    );
    let last = |s: &str| s.split("\n\n").next().unwrap().to_string();
    for (what, old, new) in [
        ("LF", old.clone(), new.clone()),
        ("CRLF", old.replace('\n', "\r\n"), new.replace('\n', "\r\n")),
        ("no last newline", last(&old), last(&new)),
        (
            "CRLF and no last newline",
            last(&old).replace('\n', "\r\n"),
            last(&new).replace('\n', "\r\n"),
        ),
    ] {
        let (run, repo) = up.re_vendor(Some(&old));
        run.ok();
        assert_eq!(pin(&repo), new, "{what}");
    }
}

/// A file the task cannot edit is refused before anything in the repository moves, and the
/// refusal names the line.
#[test]
fn a_pin_that_cannot_be_edited_is_refused_before_anything_changes() {
    let up = Upstream::new();
    let origin = format!("origin = \"{}\"\n", up.url);
    let commit = format!("commit = \"{}\"\n", up.old);
    let table = format!("[yidam]\n{origin}{commit}");
    for (what, text, says) in [
        ("empty", String::new(), "has no [yidam] table"),
        (
            "no pin",
            "[build]\nfeatures = [\"a\"]\n".to_string(),
            "has no [yidam] table",
        ),
        (
            "an inline pin",
            format!("yidam = {{ {}, {} }}\n", origin.trim(), commit.trim()),
            "line 1 ",
        ),
        (
            "a dotted pin",
            format!("yidam.{origin}yidam.{commit}"),
            "line 1 ",
        ),
        (
            "a multi-line string",
            format!("[yidam]\n{origin}commit = \"\"\"{}\"\"\"\n", up.old),
            "line 3 ",
        ),
        (
            "a number",
            format!("[yidam]\n{origin}commit = 12\n"),
            "line 3 ",
        ),
        (
            "an escape",
            format!("[yidam]\n{origin}commit = \"\\u0061\"\n"),
            "line 3 ",
        ),
        (
            "an escaped name",
            format!("[yidam]\n{origin}\"\\u0063ommit\" = \"a1\"\n"),
            "line 3 ",
        ),
        ("a key twice", format!("{table}{commit}"), "line 4 "),
        ("the table twice", format!("{table}{table}"), "line 4 "),
        ("an open string", format!("{table}a = \"b\n"), "line 4 "),
        (
            "an open array",
            format!("{table}[build]\nfeatures = [\n\"a\"\n"),
            "line 5 ",
        ),
        (
            "an open multi-line string",
            format!("{table}a = \"\"\"\nb\n"),
            "line 4 ",
        ),
        ("a conflict", format!("{table}<<<<<<< ours\n"), "line 4 "),
        (
            "a list of features it cannot read",
            format!("{table}[build]\nfeatures = [\"\\u0061\"]\n"),
            "line 5 ",
        ),
    ] {
        let (run, repo) = up.re_vendor(Some(&text));
        let said = run.failed().stderr.clone();
        assert!(
            said.contains(&format!("ERROR: .yidam.toml: {says}")),
            "{what}: {said}"
        );
        assert!(
            said.contains("Nothing in this repository has changed."),
            "{what}: {said}"
        );
        assert_eq!(pin(&repo), text, "{what}");
        let mut left: Vec<_> = std::fs::read_dir(&repo)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [".yidam.toml", "mise.toml"],
            "{what}: something was vendored"
        );
    }
}

/// The update reads the declaration in every spelling it keeps, so the `[tools]` entry is still
/// withheld where the release lacks a feature.
#[test]
fn a_re_vendor_withholds_a_release_that_lacks_a_feature_however_it_is_spelled() {
    let up = Upstream::new();
    let p = up.before().render();
    for (what, text) in [
        (
            "one line",
            format!("{p}[build]\nfeatures = [\"index\", \"a\"]\n"),
        ),
        (
            "lines",
            format!("{p}[build]\nfeatures = [\n  \"index\",\n  \"a\",\n]\n"),
        ),
        (
            "literal",
            format!("{p}[build]\nfeatures = ['index', 'a']\n"),
        ),
        (
            "inline",
            format!("build = {{ x = [1], features = [\"index\", \"a\"] }}\n{p}"),
        ),
        (
            "dotted",
            format!("build.features = [\"index\", \"a\"]\n{p}"),
        ),
    ] {
        let (run, repo) = up.survives(what, &text);
        let tools = std::fs::read_to_string(repo.join("mise.toml")).unwrap();
        assert!(
            run.stdout.contains("is built without: a\n"),
            "{what}: {}",
            run.stdout
        );
        assert!(!tools.contains("github:rigpai"), "{what}: {tools}");
        // The build tasks read what this does, so there is nothing to warn about (#3132).
        assert!(!run.stderr.contains("WARNING"), "{what}: {}", run.stderr);
    }
    // Another table's `features` is not this repository's declaration.
    let other = format!("{p}[mine]\nfeatures = [\"a\"]\n");
    let (run, repo) = up.survives("another table", &other);
    let tools = std::fs::read_to_string(repo.join("mise.toml")).unwrap();
    assert!(
        tools.contains("version = \"0.10.0\""),
        "{}\n{tools}",
        run.said()
    );
}
