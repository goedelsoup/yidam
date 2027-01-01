//! The last released CLI and this one, each reading every record the other commits (#3284).
//!
//! Contributors, CI and editors run different releases over one corpus. `receipt_compat` runs
//! two binaries against each other for receipts alone, and `kept_corpus` reads what a release
//! left behind and runs no old binary. Here one binary writes a corpus that holds every format
//! `surface/formats.toml` calls `committed`, and the other reads it. Then the two change places.
//!
//! ## What is asked of each record
//!
//! [`RECORDS`] has a line for each. [`meet`] takes it through three questions:
//!
//! 1. **Does the question depend on the record?** The binary that wrote it is asked with the
//!    record there, and again with it gone. The two answers have to differ. Otherwise a reader
//!    that ignored the file would pass.
//! 2. **Does the other binary read it?** It has to give the writer's answer.
//! 3. **Does it keep what it writes over?** The other binary is made to write the record again.
//!    Every key that was there has to be there after, as many times as before.
//!
//! A binary may instead refuse the record, and say so. Then the record has to be as it was: the
//! bytes in the working tree, the objects it is committed as, and every ref.
//!
//! ## What is expected
//!
//! Every record is read, both ways, unless [`EXPECTED`] says otherwise. That list is exact. A
//! refusal that is not on it fails, because a contributor on the last release can no longer work
//! in a corpus this tree has written, and somebody has to have decided that. A line on it that
//! stopped being true fails too.
//!
//! ## Which release
//!
//! `mise run record-compat` pins it, downloads it and hands it here as `YIDAM_PREVIOUS_BIN`. It
//! is the last final release, and `gates/last_release.rs` holds the pin to that. Right after a
//! release the two binaries have one version and nearly one source, and the comparison passes
//! with little to say. It says more with every change after that.
//!
//! The two tests are `#[ignore]`, so that `cargo test` does not reach the network, and they fail
//! rather than skip where the binary is missing. The third runs everywhere, and holds
//! [`RECORDS`] to the table.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde_json::{json, Value};

use crate::common::{self, copy_tree, git, released_cli, Run};
use crate::intersect::{self, write};

// ── the two binaries ──────────────────────────────────────────────────────────

/// One of the two, and what a failure calls it.
struct Cli {
    name: String,
    program: PathBuf,
}

impl Cli {
    fn this_tree() -> Self {
        Self {
            name: "this tree".into(),
            program: common::yidam().get_program().into(),
        }
    }

    fn last_release() -> Self {
        let (program, version) = released_cli("record-compat");
        Self {
            name: format!("the last release ({version})"),
            program,
        }
    }

    /// Nothing of the machine's reaches it: [`common::cleared`] says what does. The cache is the
    /// world's own, and so is each date git records.
    fn command(&self, world: &World, dir: &Path, args: &[&str]) -> std::process::Command {
        let mut command = common::cleared(&self.program);
        command
            .current_dir(dir)
            .args(args)
            .env("YIDAM_CACHE_DIR", world.at("cache"))
            .env("GIT_AUTHOR_DATE", git::FIXTURE_DATE)
            .env("GIT_COMMITTER_DATE", git::FIXTURE_DATE);
        command
    }

    fn run_in(&self, world: &World, dir: &Path, args: &[&str]) -> Run {
        Run::of(&mut self.command(world, dir, args))
    }

    fn run(&self, world: &World, args: &[&str]) -> Run {
        self.run_in(world, &world.corpus(), args)
    }

    /// The run, which has to succeed.
    #[track_caller]
    fn ok(&self, world: &World, args: &[&str]) -> Run {
        let run = self.run(world, args);
        assert_eq!(
            run.code,
            0,
            "{}: `yidam {}` exited {}:\n{}",
            self.name,
            args.join(" "),
            run.code,
            run.said()
        );
        run
    }

    /// One MCP session over stdio, which ends where its requests do.
    fn serve(&self, world: &World, queries: &[&str]) {
        let call = |id: usize, method: &str, params: Value| {
            format!(
                "{}\n",
                json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
            )
        };
        let mut asked = call(0, "initialize", json!({"protocolVersion": "2024-11-05"}));
        asked.push_str("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n");
        for (n, query) in queries.iter().enumerate() {
            let params = json!({"name": "query", "arguments": {"query": query}});
            asked.push_str(&call(n + 1, "tools/call", params));
        }
        let file = world.at("asked.jsonl");
        std::fs::write(&file, asked).unwrap();
        let run = Run::of(
            self.command(world, &world.corpus(), &["serve", "--mcp"])
                .stdin(Stdio::from(std::fs::File::open(&file).unwrap())),
        );
        assert_eq!(run.code, 0, "{}: serve: {}", self.name, run.said());
    }
}

// ── the world ─────────────────────────────────────────────────────────────────

/// A directory with the corpus in `host`, the corpus it depends on in `rules`, a template to take
/// a pin from in `template`, and in `pinned` the repository that took it.
struct World {
    dir: tempfile::TempDir,
}

const CORPUS: &str = "host";
const PINNED: &str = "pinned";
const DONE: &str = "phase/done";
const OPEN: &str = "phase/open";

const CONFIG: &str = r#"[corpus]
mode = "authored"

[[derive.records]]
paths = [".yidam/runs/intersect/**"]
records = ["/rows/*"]
package = "0/rests_on"

[serve]
record = true

[vault.default]
url = "file:store"
audience = "Whoever has this corpus: the store is a directory of it."
holds = ["embeddings"]
"#;

/// Two steps any release can run: plain argv, and no typed arm. `tally` reads the corpus and
/// `roll` does not, so one of them can be made stale and the other left alone.
const CAPABILITIES: &str = r#"[capability.tally]
kind = "calculator"
run = ["sh", ".yidam/capabilities/tally.sh"]
reads = [".yidam/corpus/**", ".yidam/capabilities/tally.sh"]
writes = [".yidam/computed/tally.yml"]
verb = "compute"

[capability.roll]
kind = "calculator"
run = ["sh", ".yidam/capabilities/roll.sh"]
reads = [".yidam/decisions/**", ".yidam/capabilities/roll.sh"]
writes = [".yidam/computed/roll.yml"]
verb = "compute"
"#;

/// A row per node, with how many links it has. A comment in a node changes no row.
const TALLY: &str = r#"set -eu
mkdir -p "$YIDAM_OUT/.yidam/computed"
{
  echo "format_version: 1"
  echo "signals:"
  for node in .yidam/corpus/*/*.yml; do
    id="${node#.yidam/corpus/}"
    echo "  - node: ${id%.yml}"
    echo "    linked: $(grep -c 'relationship:' "$node" || true)"
  done
} > "$YIDAM_OUT/.yidam/computed/tally.yml"
"#;

const ROLL: &str = r#"set -eu
mkdir -p "$YIDAM_OUT/.yidam/computed"
{
  echo "decisions:"
  for record in .yidam/decisions/*.yml; do echo "  - $record"; done
} > "$YIDAM_OUT/.yidam/computed/roll.yml"
"#;

const GOALS: &str = r#"version: 1
corpus: host
goals:
  - id: what-a-filing-cites
    question: What does a filing cite?
    kind: traversal
    hops: 1
    anchored: 'filing -cites-> exhibit'
    flat: exhibit cited by a filing
    expect:
      - exhibit/deed.yml
    why: One edge, and one node at the end of it.
"#;

const QUESTIONS: &str = r#"version: 1
corpus: host
questions:
  - id: what-the-motion-rests-on
    question: What does the motion rest on?
    kind: multi-hop
    cites:
      - filing/motion
      - exhibit/deed
    why: One link joins the two.
"#;

/// The argument a baseline's `expire_after` needs, and the same number.
const EXPIRY: &str = "id: baseline-expiry\nsummary: A baselined finding may stand for 40 \
                      commits.\nrationale: |\n  Long enough to repair one, and short enough to \
                      have to.\nexpire_after: 40\n";

impl World {
    /// `name` under the world's own directory.
    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn corpus(&self) -> PathBuf {
        self.at(CORPUS)
    }

    fn write(&self, rel: &str, text: &str) {
        write(&self.corpus(), rel, text);
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.corpus().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    /// `rel` with `from`, which it has to hold, replaced.
    fn edit(&self, rel: &str, from: &str, to: &str) {
        let text = self.read(rel);
        assert!(text.contains(from), "{rel} holds no `{from}`:\n{text}");
        self.write(rel, &text.replace(from, to));
    }

    fn git(&self, args: &[&str]) -> String {
        git::out_at(&self.corpus(), args, git::FIXTURE_DATE)
    }

    fn commit(&self, subject: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", subject]);
    }

    /// The working tree as HEAD has it. A command that commits leaves the tree behind it.
    fn catch_up(&self) {
        self.git(&["reset", "-q", "--hard"]);
    }

    /// A filing that cites `exhibit`, or nothing.
    fn filing(&self, name: &str, exhibit: Option<&str>) {
        let links = exhibit.map_or(String::new(), |e| {
            format!("links:\n  - target: ../exhibit/{e}.yml\n    relationship: cites\n")
        });
        let text =
            format!("class: filing\nlabel: {name}\ndescription: The filing {name}.\n{links}");
        self.write(&format!(".yidam/corpus/filing/{name}.yml"), &text);
        self.commit(&format!("establish: {name}"));
    }

    fn copy(&self) -> Self {
        let dir = tempfile::tempdir().unwrap();
        copy_tree(self.dir.path(), dir.path());
        Self { dir }
    }

    /// A corpus in which `cli` wrote every record of [`RECORDS`], and left the tree clean.
    fn written_by(cli: &Cli) -> Self {
        let world = Self {
            dir: intersect::world(),
        };
        let rules = intersect::commit_rules(&world.at("rules"));
        git::init(&world.corpus(), "keeper@yidam.test", "Keeper");
        // The fixture declares its dependency by hand. Here `tonpa add` does.
        std::fs::remove_file(world.corpus().join(".yidam/tonpa.toml")).unwrap();
        for (file, text) in [
            (".yidam/config.toml", CONFIG),
            (".yidam/capabilities.toml", CAPABILITIES),
            (".yidam/capabilities/tally.sh", TALLY),
            (".yidam/capabilities/roll.sh", ROLL),
            (".yidam/bench/goals.yml", GOALS),
            (".yidam/bench/questions.yml", QUESTIONS),
            (".yidam/decisions/baseline-expiry.yml", EXPIRY),
            (
                ".gitignore",
                ".yidam/embeddings/\n.yidam/tonpa/*/\n.yidam/record/\n.yidam/loop/\n",
            ),
        ] {
            world.write(file, text);
        }
        world.commit("genesis: a corpus of filings");

        // A person writes both sets of questions. `rename` is what writes over them.
        cli.ok(&world, &["rename", "exhibit/deed", "exhibit/bond"]);
        world.commit("revise: the deed is a bond");
        cli.ok(&world, &["migrate", "class", "memo", "note"]);
        world.commit("migrate: a memo is a note");

        // A person writes three keys of the baseline, and the binary writes the rest around them.
        cli.ok(&world, &["lint", "--bless"]);
        world.edit(
            BASELINE,
            "\nviolations:",
            "\nexpire_after: 40\nexpire_record: baseline-expiry\nviolations:",
        );
        world.edit(
            BASELINE,
            "    detail: no outgoing links\n",
            "    detail: no outgoing links\n    note: known since the corpus began\n",
        );
        cli.ok(&world, &["lint", "--bless"]);
        world.commit("refresh: the lint baseline");
        world.filing("answer", Some("bond"));
        world.filing("reply", Some("bond"));

        // A receipt for each step. Then a comment in a node: `tally` runs again and writes what it
        // wrote before, and its receipt gets a note in place of a commit.
        cli.ok(&world, &["run"]);
        world.catch_up();
        world.remark("the first");
        cli.ok(&world, &["run"]);
        world.catch_up();

        cli.ok(&world, &["tonpa", "add", &format!("../rules@{rules}")]);
        world.commit("scaffold: the rules at a commit");
        cli.ok(&world, &["intersect", "run", "evidence", "--land"]);
        world.catch_up();

        cli.ok(&world, &["embed"]);
        cli.ok(&world, &["vault", "push", "--embeddings", "--commit"]);
        world.commit("scaffold: the store that holds the embeddings");

        cli.serve(&world, &["filing", "hospital"]);
        cli.ok(&world, &["record", "--fold"]);
        world.catch_up();
        settle(cli, &world, "undone");

        // One phase that has run its plan, and one that has not begun it.
        for branch in [DONE, OPEN] {
            let name = branch.strip_prefix("phase/").unwrap();
            cli.ok(&world, &["phase", "start", name, "--type", "survey"]);
        }
        world.git(&["switch", "-q", DONE]);
        cli.ok(&world, &["phase", "run"]);
        world.catch_up();
        world.git(&["switch", "-q", "main"]);

        world.template(cli);
        world
    }

    /// A node with a comment added, which changes what a step reads and not what it writes.
    fn remark(&self, text: &str) {
        let node = ".yidam/corpus/filing/motion.yml";
        self.write(node, &format!("{}# {text}\n", self.read(node)));
        self.commit(&format!("revise: {text} remark"));
    }

    /// A template with one release, and a repository `cli` laid it over.
    fn template(&self, cli: &Cli) {
        let template = self.at("template");
        for file in [
            "yidam/prelude/GRAPH.md",
            "sadhana/README.md",
            "mise.yidam.toml",
        ] {
            write(&template, file, "# a template\n");
        }
        git::init(&template, "keeper@yidam.test", "Keeper");
        git::git(&template, &["remote", "add", "origin", ORIGIN]);
        self.release("cli/v0.9.0");
        let pinned = self.at(PINNED);
        std::fs::create_dir(&pinned).unwrap();
        git::init(&pinned, "keeper@yidam.test", "Keeper");
        let laid = overlay(cli, self);
        assert_eq!(laid.code, 0, "{}: overlay: {}", cli.name, laid.said());
        git::git(&pinned, &["add", "-A"]);
        git::git_at(
            &pinned,
            &["commit", "-q", "-m", "scaffold: the template"],
            git::FIXTURE_DATE,
        );
    }

    /// Another release of the template.
    fn release(&self, tag: &str) {
        let template = self.at("template");
        write(&template, "sadhana/README.md", &format!("# {tag}\n"));
        git::git(&template, &["add", "-A"]);
        git::git_at(&template, &["commit", "-q", "-m", tag], git::FIXTURE_DATE);
        git::git(&template, &["tag", tag]);
    }
}

/// An address nothing answers at. No command here asks one.
const ORIGIN: &str = "https://template.invalid/yidam.git";

const BASELINE: &str = ".yidam/lint-baseline.yml";

fn overlay(cli: &Cli, world: &World) -> Run {
    let args = ["overlay", "../pinned"];
    cli.run_in(world, &world.at("template"), &args)
}

fn settle(cli: &Cli, world: &World, outcome: &str) -> Run {
    let reason = ["--reason", "the finding came back"];
    let mut args = vec!["cycle", "settle", outcome];
    args.extend(reason);
    args.extend(["--", "yidam", "run"]);
    cli.ok(world, &args)
}

// ── the records ───────────────────────────────────────────────────────────────

/// Where a record is kept.
struct Held {
    /// The repository, below the world's directory.
    repo: &'static str,
    at: Place,
}

#[derive(Clone, Copy)]
enum Place {
    /// Under this path, on this branch.
    Tree(&'static str, &'static str),
    /// A ref that holds nothing else.
    Ref(&'static str),
}

const fn on(branch: &'static str, path: &'static str) -> Held {
    Held {
        repo: CORPUS,
        at: Place::Tree(branch, path),
    }
}

const fn on_main(path: &'static str) -> Held {
    on("main", path)
}

/// What a command said of a record: the part that rests on it, and all of it.
struct Answer {
    value: Value,
    said: String,
}

fn answer(run: &Run, value: Value) -> Answer {
    Answer {
        value,
        said: run.said(),
    }
}

/// The report `run` printed, or null. A command that refused has printed none, and that is an
/// answer.
fn report(run: &Run) -> Value {
    serde_json::from_str(&run.stdout).unwrap_or(Value::Null)
}

/// The rows of a report's list for which `keep` holds, each cut to `fields`.
///
/// Cut, because a later release may add a field to a report. This asks what the record held.
fn rows(list: &Value, fields: &[&str], keep: impl Fn(&Value) -> bool) -> Value {
    let list = list.as_array().into_iter().flatten().filter(|r| keep(r));
    let cut = |row: &Value| -> Value {
        let held = fields.iter().map(|f| ((*f).to_string(), row[*f].clone()));
        Value::Object(held.collect())
    };
    list.map(cut).collect()
}

struct Record {
    /// The row of `surface/formats.toml`, by its `path`.
    path: &'static str,
    held: &'static [Held],
    /// Asked in a world of its own, so it may change what it likes there.
    ask: fn(&Cli, &World) -> Answer,
    /// What has to happen before there is something to write again.
    stir: fn(&Cli, &World),
    /// The command that writes the record again.
    again: fn(&Cli, &World) -> Run,
}

const RECORDS: [Record; 14] = [
    Record {
        path: ".yidam/runs/**/*.yml",
        held: &[on_main(":(glob).yidam/runs/**/*.yml")],
        ask: |cli, w| freshness(cli, w, "roll"),
        stir: |_, w| {
            let record = "id: a-second\nsummary: Another record.\nrationale: |\n  So that the \
                          roll has one more.\n";
            w.write(".yidam/decisions/a-second.yml", record);
            w.commit("decide: a second record");
        },
        again: |cli, w| cli.run(w, &["run", "roll"]),
    },
    Record {
        path: ".yidam/phases/*.yml",
        held: &[on(DONE, ".yidam/phases"), on(OPEN, ".yidam/phases")],
        // A branch alone is an active phase too. The type and the plan are in the record.
        ask: |cli, w| {
            let listed = cli.run(w, &["phases", "--format", "json"]);
            let row = |r: &Value| r["ref_name"] == DONE;
            let listed = rows(
                &report(&listed)["phases"],
                &["type", "source", "state"],
                row,
            );
            w.git(&["switch", "-q", DONE]);
            let run = cli.run(w, &["phase", "run", "--dry-run", "--format", "json"]);
            let rest = report(&run);
            let value = json!({
                "listed": listed,
                "plan": rest["plan"],
                "resumed": rest["resumed"],
                "remaining": rest["remaining"],
            });
            answer(&run, value)
        },
        stir: |_, w| {
            w.git(&["switch", "-q", OPEN]);
        },
        again: |cli, w| cli.run(w, &["phase", "run"]),
    },
    Record {
        path: ".yidam/runs/intersect/**/*.json",
        held: &[on_main(".yidam/runs/intersect")],
        ask: |cli, w| {
            let run = cli.run(w, &["derive", "check", "--format", "json"]);
            let said = report(&run);
            let held = said["derivations"].as_array().map_or(0, Vec::len);
            let value = json!({"records": said["records"], "held": held, "code": run.code});
            answer(&run, value)
        },
        stir: |_, w| w.filing("sur-reply", Some("bond")),
        again: |cli, w| cli.run(w, &["intersect", "run", "evidence", "--land"]),
    },
    Record {
        path: ".yidam/index.lock",
        held: &[on_main(".yidam/index.lock")],
        // By the digest in the lock, out of the store it names, into a cache that holds nothing.
        ask: |cli, w| {
            for dir in [w.corpus().join(".yidam/embeddings"), w.at("cache")] {
                std::fs::remove_dir_all(dir).unwrap();
            }
            let run = cli.run(w, &["vault", "pull", "--embeddings"]);
            let node = ".yidam/embeddings/exhibit/bond.json";
            let value = json!({"code": run.code, "pulled": w.corpus().join(node).is_file()});
            answer(&run, value)
        },
        stir: |cli, w| {
            w.filing("sur-reply", Some("bond"));
            cli.ok(w, &["embed"]);
        },
        again: |cli, w| cli.run(w, &["vault", "push", "--embeddings", "--commit"]),
    },
    Record {
        path: ".yidam/tonpa/tonpa.lock",
        held: &[on_main(".yidam/tonpa/tonpa.lock")],
        // `list` prints the count and the date, which only the lock has. `verify` holds the copy
        // to its digest.
        ask: |cli, w| {
            let run = cli.run(w, &["tonpa", "list"]);
            let line = run.stdout.lines().find(|l| l.starts_with("rules"));
            let cells: Vec<&str> = line.unwrap_or("").split_whitespace().collect();
            let verified = cli.run(w, &["tonpa", "verify"]);
            let value = json!({
                "nodes": cells.get(1),
                "genesis": cells.last(),
                "verified": verified.code,
            });
            answer(&run, value)
        },
        stir: |_, w| {
            let rules = w.at("rules");
            intersect::norm(&rules, "another", "source");
            git::git(&rules, &["add", "-A"]);
            git::git_at(
                &rules,
                &["commit", "-q", "-m", "establish: another norm"],
                git::FIXTURE_DATE,
            );
        },
        again: |cli, w| cli.run(w, &["tonpa", "update"]),
    },
    Record {
        path: BASELINE,
        held: &[on_main(BASELINE)],
        // What it forgives, and then, with the clock run down to one commit, which entries have
        // stood too long. The second is `since` and `expire_after` together.
        ask: |cli, w| {
            let gate = |run: &Run| report(run)["gate"].clone();
            let now = cli.run(w, &["lint", "--format", "json"]);
            for file in [BASELINE, ".yidam/decisions/baseline-expiry.yml"] {
                let text = std::fs::read_to_string(w.corpus().join(file)).unwrap_or_default();
                w.write(file, &text.replace("expire_after: 40", "expire_after: 1"));
            }
            let later = cli.run(w, &["lint", "--format", "json"]);
            let expired = &gate(&later)["expired_baseline_entries"];
            let value = json!({
                "forgiven": gate(&now)["baselined_violations"],
                "expired": rows(expired, &["check", "node"], |_| true),
            });
            answer(&now, value)
        },
        stir: |_, w| w.filing("stray", None),
        again: |cli, w| cli.run(w, &["lint", "--bless"]),
    },
    Record {
        path: ".yidam/consumption.json",
        held: &[on_main(".yidam/consumption.json")],
        // As another clone has it: the lines it was folded from are in no commit.
        ask: |cli, w| {
            std::fs::remove_dir_all(w.corpus().join(".yidam/record")).unwrap();
            let run = cli.run(w, &["record", "--format", "json"]);
            let held = &report(&run)["consumption"];
            let value = json!({
                "calls": held["calls"],
                "folded": held["folded"],
                "tools": rows(&held["tools"], &["tool", "calls", "errors"], |_| true),
            });
            answer(&run, value)
        },
        stir: |cli, w| {
            std::fs::remove_dir_all(w.corpus().join(".yidam/record")).unwrap();
            cli.serve(w, &["exhibit"]);
        },
        again: |cli, w| cli.run(w, &["record", "--fold"]),
    },
    Record {
        path: ".yidam/migrations/*.yml",
        held: &[on_main(".yidam/migrations")],
        // One key of a record is read back: the mark of a migration that stopped partway. So the
        // record is given it, and a reader that passes it over goes on to plan another.
        ask: |cli, w| {
            let file = ".yidam/migrations/class-rename-class-memo-note.yml";
            if w.corpus().join(file).is_file() {
                w.edit(file, "\noperation:", "\nunfinished: true\noperation:");
            }
            let args = ["migrate", "--dry-run", "--format", "json"];
            let args = [&args[..], &["class", "note", "remark"]].concat();
            let run = cli.run(w, &args);
            let blocked = report(&run)["blocked"][0].clone();
            let blocked = blocked.as_str().is_some_and(|b| b.contains(file));
            answer(&run, json!({"blocked": blocked}))
        },
        stir: |_, _| {},
        again: |cli, w| cli.run(w, &["migrate", "class", "note", "remark"]),
    },
    Record {
        path: ".yidam.toml",
        held: &[Held {
            repo: PINNED,
            at: Place::Tree("main", ".yidam.toml"),
        }],
        // In the corpus, where a command reads it. A release later than either binary, because an
        // earlier one and none at all are answered alike.
        ask: |cli, w| {
            if let Ok(pin) = std::fs::read_to_string(w.at(PINNED).join(".yidam.toml")) {
                w.write(".yidam.toml", &pin.replace("cli/v0.9.0", "cli/v999.0.0"));
            }
            let run = cli.run(w, &["doctor", "--format", "json"]);
            let named = |r: &Value| r["id"] == "release" || r["id"] == "provenance";
            let value = rows(&report(&run)["checks"], &["id", "verdict"], named);
            answer(&run, value)
        },
        stir: |_, w| w.release("cli/v0.10.0"),
        again: overlay,
    },
    Record {
        path: ".yidam/computed/*.yml",
        held: &[on_main(".yidam/computed")],
        ask: |cli, w| {
            let run = cli.run(w, &["signal", "filing/motion", "linked"]);
            answer(&run, json!({"code": run.code, "linked": run.stdout.trim()}))
        },
        stir: |_, w| w.filing("sur-reply", Some("bond")),
        again: |cli, w| cli.run(w, &["run", "tally"]),
    },
    Record {
        path: ".yidam/bench/goals.yml",
        held: &[on_main(".yidam/bench/goals.yml")],
        ask: |cli, w| {
            let run = cli.run(w, &["bench", "--keyword", "--format", "json"]);
            let goals = rows(&report(&run)["goals"], &["id", "question", "kind"], |_| {
                true
            });
            answer(&run, goals)
        },
        stir: |_, _| {},
        again: |cli, w| cli.run(w, &RENAME),
    },
    Record {
        path: ".yidam/bench/questions.yml",
        held: &[on_main(".yidam/bench/questions.yml")],
        // No command prints a question. The nodes it cites are what a rename would change.
        ask: |cli, w| {
            let args = [&RENAME[..], &["--dry-run", "--format", "json"]].concat();
            let run = cli.run(w, &args);
            let here = |r: &Value| r["file"] == ".yidam/bench/questions.yml";
            let edits = rows(&report(&run)["edits"], &["line", "from", "to"], here);
            answer(&run, edits)
        },
        stir: |_, _| {},
        again: |cli, w| cli.run(w, &RENAME),
    },
    Record {
        path: "`acts/` on the branch `yidam/acts`",
        held: &[Held {
            repo: CORPUS,
            at: Place::Ref("refs/heads/yidam/acts"),
        }],
        ask: |cli, w| {
            let run = cli.run(w, &["cycle", "acts", "--format", "json"]);
            let fields = [
                "at", "branch", "commit", "argv", "outcome", "reason", "after",
            ];
            let acts = rows(&report(&run)["acts"], &fields, |_| true);
            answer(&run, acts)
        },
        stir: |_, _| {},
        again: |cli, w| settle(cli, w, "kept"),
    },
    Record {
        path: "notes on `refs/notes/yidam-runs`",
        held: &[Held {
            repo: CORPUS,
            at: Place::Ref("refs/notes/yidam-runs"),
        }],
        // The receipt answers for an older state of the corpus. Only the note says the step has
        // been run over this one.
        ask: |cli, w| freshness(cli, w, "tally"),
        stir: |_, w| w.remark("a second"),
        again: |cli, w| cli.run(w, &["run", "tally"]),
    },
];

const RENAME: [&str; 3] = ["rename", "exhibit/bond", "exhibit/charter"];

/// How `step` stands on a dry run, and the reason where it is not fresh.
fn freshness(cli: &Cli, world: &World, step: &str) -> Answer {
    let run = cli.run(world, &["run", "--dry-run", "--format", "json"]);
    let named = |r: &Value| r["step"] == step;
    let row = rows(&report(&run)["steps"], &["freshness", "because"], named);
    answer(&run, row)
}

// ── what a record holds ───────────────────────────────────────────────────────

/// Each file of a record as it is committed, by where it is.
type Docs = BTreeMap<String, String>;

impl Record {
    /// The record as git holds it.
    fn docs(&self, world: &World) -> Docs {
        let mut docs = Docs::new();
        for held in self.held {
            let repo = world.at(held.repo);
            let (rev, path) = match held.at {
                Place::Tree(branch, path) => (branch, path),
                Place::Ref(name) => (name, "."),
            };
            if !git::succeeded(&repo, &["rev-parse", "-q", "--verify", rev]) {
                continue;
            }
            // `ls-tree` takes no glob, so each name is held to the pathspec here.
            let listed = git::out(&repo, &["ls-tree", "-r", "--name-only", rev]);
            for file in listed.lines().filter(|f| covers(path, f)) {
                let text = git::out(&repo, &["show", &format!("{rev}:{file}")]);
                docs.insert(format!("{rev}:{file}"), text);
            }
        }
        docs
    }

    /// Everything a refusal has to leave alone: the files, the objects and every ref.
    fn state(&self, world: &World) -> (Docs, Docs) {
        let mut beside = Docs::new();
        for held in self.held {
            let repo = world.at(held.repo);
            let refs = git::out(&repo, &["for-each-ref"]);
            beside.insert(format!("{} refs", held.repo), refs);
            let head = git::out(&repo, &["rev-parse", "HEAD"]);
            beside.insert(format!("{} HEAD", held.repo), head);
            let Place::Tree(_, path) = held.at else {
                continue;
            };
            for entry in walkdir::WalkDir::new(repo.join(".yidam"))
                .into_iter()
                .flatten()
            {
                let rel = entry.path().strip_prefix(&repo).unwrap().to_string_lossy();
                if entry.file_type().is_file() && covers(path, &rel) {
                    let bytes = std::fs::read(entry.path()).unwrap();
                    beside.insert(format!("{rel}, on disk"), format!("{bytes:?}"));
                }
            }
            if let Ok(bytes) = std::fs::read(repo.join(".yidam.toml")) {
                beside.insert(".yidam.toml, on disk".into(), format!("{bytes:?}"));
            }
        }
        (self.docs(world), beside)
    }

    /// `world` as it would be if the record had never been written.
    fn without(&self, world: &World) -> World {
        let gone = world.copy();
        for held in self.held {
            let repo = gone.at(held.repo);
            let git = |args: &[&str]| git::git_at(&repo, args, git::FIXTURE_DATE);
            match held.at {
                Place::Ref(name) => git(&["update-ref", "-d", name]),
                Place::Tree(branch, path) => {
                    git(&["switch", "-q", branch]);
                    git(&["rm", "-rq", "--", path]);
                    git(&["commit", "-q", "-m", "withdraw: the record"]);
                    git(&["switch", "-q", "main"]);
                }
            }
        }
        gone
    }

    /// Whether what a command said is a refusal of this record, or a reason that names its
    /// format. Whatever else it says, the reader was told.
    fn told(&self, said: &str) -> bool {
        let file = Path::new(self.path).file_name().unwrap().to_string_lossy();
        let named = !file.contains('*') && said.contains(&*file);
        named || names_a_format(said)
    }
}

/// Whether a command said which format it met: `in format 3`, or `is format_version 2`. A
/// `--format` in a usage line and a `"format_version":` in a report are neither.
fn names_a_format(said: &str) -> bool {
    [" format ", " format_version ", "later yidam"]
        .iter()
        .any(|says| said.contains(says))
}

/// Whether the pathspec `path` of a [`Place`] takes in `file`.
fn covers(path: &str, file: &str) -> bool {
    match path.strip_prefix(":(glob)") {
        Some(glob) => {
            let (under, ends) = glob
                .split_once("**/*")
                .expect("a directory and an extension");
            file.starts_with(under) && file.ends_with(ends)
        }
        None => path == "." || file == path || file.starts_with(&format!("{path}/")),
    }
}

/// How often each key is there, by its path. A list's entries share one, so an entry that lost a
/// key is seen where another still has it.
fn keys(docs: &Docs) -> BTreeMap<String, usize> {
    fn walk(value: &Value, at: &str, into: &mut BTreeMap<String, usize>) {
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    let at = format!("{at} > {key}");
                    *into.entry(at.clone()).or_default() += 1;
                    walk(value, &at, into);
                }
            }
            Value::Array(list) => list.iter().for_each(|v| walk(v, &format!("{at}[]"), into)),
            _ => {}
        }
    }
    let mut all = BTreeMap::new();
    for (name, text) in docs {
        let value: Value = match name.rsplit_once('.').map(|(_, ends)| ends) {
            Some("json") => serde_json::from_str(text).unwrap(),
            Some("toml" | "lock") => toml::from_str(text).unwrap(),
            Some("yml") => yidam_core::yaml::from_str(text).unwrap(),
            // A note is lines, and each is a thing it holds.
            _ => text.lines().map(|l| (l.to_string(), Value::Null)).collect(),
        };
        walk(&value, name, &mut all);
    }
    all
}

// ── the meeting ───────────────────────────────────────────────────────────────

/// What came of a binary meeting a record the other wrote.
#[derive(Debug, PartialEq)]
enum Outcome {
    /// It gives the writer's answer, and writes the record again with every key.
    Reads,
    /// It says it cannot, and leaves the record as it was.
    Refuses(String),
    /// Anything else.
    Fails(String),
}

fn meet(record: &Record, world: &World, writer: &Cli, reader: &Cli) -> Outcome {
    let asked = (record.ask)(writer, &world.copy());
    let without = (record.ask)(writer, &record.without(world));
    assert_ne!(
        asked.value, without.value,
        "{} answers alike with the record gone, so this asks nothing that only it holds",
        writer.name
    );

    let here = world.copy();
    let before = record.docs(&here);
    assert!(!before.is_empty(), "{} did not write it", writer.name);
    let got = (record.ask)(reader, &here);
    let read = got.value == asked.value;
    if record.docs(&here) != before {
        return Outcome::Fails("a command that reads it changed it".into());
    }
    if !read && !record.told(&got.said) {
        return Outcome::Fails(format!(
            "it is not read, and nothing says so. {} says {}, and {} says {}:\n{}",
            writer.name, asked.value, reader.name, got.value, got.said
        ));
    }

    let here = world.copy();
    (record.stir)(reader, &here);
    let before = record.state(&here);
    let run = (record.again)(reader, &here);
    if run.code != 0 {
        let after = record.state(&here);
        return if !record.told(&run.said()) {
            Outcome::Fails(format!("it is refused without a reason: {}", run.said()))
        } else if after != before {
            Outcome::Fails(format!(
                "it is refused, and is not as it was: {}",
                run.said()
            ))
        } else {
            Outcome::Refuses(format!("{}\n{}", got.said, run.said()))
        };
    }
    if !read {
        return Outcome::Fails(format!(
            "it is written over by a binary that did not read it:\n{}",
            got.said
        ));
    }
    record.land(&here);
    let after = record.docs(&here);
    assert_ne!(
        after,
        before.0,
        "{} wrote nothing, so this shows nothing that a rewrite keeps:\n{}",
        reader.name,
        run.said()
    );
    let (had, has) = (keys(&before.0), keys(&after));
    let lost: Vec<&str> = had
        .iter()
        .filter(|(key, n)| has.get(*key).is_none_or(|now| now < *n))
        .map(|(key, _)| key.as_str())
        .collect();
    if lost.is_empty() {
        return Outcome::Reads;
    }
    Outcome::Fails(format!("a rewrite loses:\n  {}", lost.join("\n  ")))
}

impl Record {
    /// Commit what the last command left in the working tree, if it did not commit itself.
    fn land(&self, world: &World) {
        for held in self.held {
            let Place::Tree(branch, path) = held.at else {
                continue;
            };
            let repo = world.at(held.repo);
            let here = git::out(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
            // A command that commits leaves the index at the commit before.
            let moved = git::out(&repo, &["diff", "--cached", "--name-only"]);
            if here != branch || !moved.is_empty() {
                continue;
            }
            git::git(&repo, &["add", "-A", "--", path]);
            if !git::succeeded(&repo, &["diff", "--cached", "--quiet"]) {
                git::git_at(
                    &repo,
                    &["commit", "-q", "-m", "refresh: the record"],
                    git::FIXTURE_DATE,
                );
            }
        }
    }
}

// ── what is expected ──────────────────────────────────────────────────────────

/// Which of the two was reading.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)] // each is named where there is something to expect of it
enum Reader {
    ThisTree,
    LastRelease,
}

#[allow(dead_code)] // as above
enum Short {
    /// It refuses the record and leaves it alone: why this tree writes one the release cannot
    /// read. For [`Reader::ThisTree`] the reason it prints has to name the format.
    Refuses(&'static str),
    /// It fails, and this is the issue.
    Fails(&'static str),
}

/// Each record one of the two does not read, by its `path` in `surface/formats.toml`.
///
/// Exact both ways. Moving the pin to a new release is when a line here usually goes.
const EXPECTED: &[(Reader, &str, Short)] = &[];

/// Every record, met by `reader` in a corpus `writer` wrote, and each that did not go as
/// [`EXPECTED`] says.
fn compare(writer: &Cli, reader: &Cli, role: Reader) {
    let world = World::written_by(writer);
    let met: Vec<(&str, Outcome)> = std::thread::scope(|s| {
        let each = RECORDS.each_ref().map(|record| {
            let world = &world;
            (
                record.path,
                s.spawn(move || meet(record, world, writer, reader)),
            )
        });
        each.into_iter()
            .map(|(path, met)| {
                let outcome = met.join().unwrap_or_else(|e| {
                    let why = e.downcast_ref::<String>().cloned();
                    Outcome::Fails(why.unwrap_or_else(|| "it panicked".into()))
                });
                (path, outcome)
            })
            .collect()
    });
    let mut wrong = Vec::new();
    for (path, outcome) in &met {
        let expected = EXPECTED.iter().find(|(r, p, _)| *r == role && p == path);
        match (expected.map(|(_, _, short)| short), outcome) {
            (None, Outcome::Reads) | (Some(Short::Fails(_)), Outcome::Fails(_)) => {}
            (Some(Short::Refuses(_)), Outcome::Refuses(said))
                if role == Reader::LastRelease || names_a_format(said) => {}
            (Some(_), Outcome::Reads) => wrong.push(format!(
                "{path}: it is read now. Take its line out of `EXPECTED`"
            )),
            (_, Outcome::Refuses(said)) => wrong.push(format!(
                "{path}: {} refuses what {} wrote. If that is meant, give it a line in \
                 `EXPECTED` with the reason:\n{said}",
                reader.name, writer.name
            )),
            (_, Outcome::Fails(why)) => wrong.push(format!("{path}: {why}")),
        }
    }
    println!(
        "{} read {} of {} records that {} wrote",
        reader.name,
        met.iter().filter(|(_, o)| *o == Outcome::Reads).count(),
        met.len(),
        writer.name
    );
    assert!(
        wrong.is_empty(),
        "{} record(s) that {} wrote, met by {}:\n\n{}",
        wrong.len(),
        writer.name,
        reader.name,
        wrong.join("\n\n")
    );
}

#[test]
#[ignore = "runs the last released CLI: `mise run record-compat` downloads it"]
fn this_tree_reads_every_record_the_last_release_wrote() {
    compare(&Cli::last_release(), &Cli::this_tree(), Reader::ThisTree);
}

#[test]
#[ignore = "runs the last released CLI: `mise run record-compat` downloads it"]
fn the_last_release_reads_every_record_this_tree_wrote_or_leaves_it_alone() {
    compare(&Cli::this_tree(), &Cli::last_release(), Reader::LastRelease);
}

// ── the roster ────────────────────────────────────────────────────────────────

/// A committed format the two binaries do not meet over, and why not.
const EXCUSED: &[(&str, &str)] = &[];

/// This one needs no other binary, so it runs with the suite. A format added to the table as
/// `committed` has to be met over, or excused by name.
#[test]
fn every_committed_format_is_met_over_or_excused() {
    let text = include_str!("../../surface/formats.toml");
    let table: toml::Value = toml::from_str(text).expect("surface/formats.toml");
    let mut committed: Vec<&str> = table["format"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["kept"].as_str() == Some("committed"))
        .map(|row| row["path"].as_str().unwrap())
        .collect();
    committed.sort_unstable();
    let met = RECORDS.iter().map(|r| r.path);
    let mut named: Vec<&str> = met.chain(EXCUSED.iter().map(|(path, _)| *path)).collect();
    named.sort_unstable();
    assert_eq!(
        named, committed,
        "left: what `RECORDS` and `EXCUSED` name. Right: the `committed` rows of \
         surface/formats.toml. A new one needs a `Record`, or a line in `EXCUSED` that says why \
         the last release cannot be asked about it"
    );
    for (path, why) in EXCUSED {
        assert!(!why.trim().is_empty(), "{path} is excused with no reason");
    }
    for (_, path, short) in EXPECTED {
        assert!(named.contains(path), "{path} is in no row");
        match short {
            Short::Refuses(why) => assert!(!why.trim().is_empty(), "{path} gives no reason"),
            Short::Fails(issue) => assert!(
                issue.starts_with("https://github.com/rigpai/yidam/issues/"),
                "{path}: `{issue}` is no issue"
            ),
        }
    }
}

/// The count of keys is what a dropped one is seen by, so it is held here where nothing is
/// downloaded.
#[test]
fn a_key_one_entry_lost_is_seen_where_another_has_it() {
    let of = |text: &str| keys(&Docs::from([("a.yml".to_string(), text.to_string())]));
    let two = of("list:\n- {node: a, note: n}\n- {node: b, note: n}\n");
    let one = of("list:\n- {node: a, note: n}\n- {node: b}\n");
    assert_eq!(two["a.yml > list[] > note"], 2);
    assert_eq!(one["a.yml > list[] > note"], 1);
    assert_eq!(two["a.yml > list[] > node"], one["a.yml > list[] > node"]);
}
