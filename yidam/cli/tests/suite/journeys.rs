//! Six journeys: a person's afternoon with the binary, one command after another over one
//! repository, asserted on what each step left behind (#2140, part of #2138).
//!
//! Every other test in the suite is one stage. A defect that lives in the hand-off between two
//! stages — a ref the second does not find, a receipt the third does not read, a file the
//! fourth rewrites — has no test that goes over it. These do, and each asserts on state
//! between steps (a ref, a receipt, a finding, a file) rather than only on exit codes.
//!
//! | journey | tag | over |
//! |---|---|---|
//! | first run, `init` to `export` | smoke | a corpus `init` writes |
//! | the first corpus, as the README prints it | smoke | a corpus `init` writes, untouched |
//! | a real bootstrap, by `clone` and `overlay` | full | the template checkout, and a repository of a person's own |
//! | a shared vault, two clones | full | `examples/journalism`, the one example whose catalog names artifacts |
//! | three rounds of the cycle | full | `examples/streamflow` |
//! | a dependency update | smoke | `examples/property`, read by `examples/journalism` |
//!
//! The tag is the name of the function (`common/journey.rs`), so there is no list of them here
//! to keep in step. The examples are spread because `streamflow` already carries most of the
//! suite; a journey that reads a domain the others do not is a different corpus shape run
//! through the same stages.

use crate::common;
use common::journey::{Journey, Scratch};

use std::path::Path;

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

// ── 0. the first corpus, as the README prints it ─────────────────────────────────────────

/// The four commands `README.md` and `docs/quickstart.md` give a newcomer, and the two lines
/// both say the gate prints (#2268, #2272).
///
/// The journey below this one goes over the same start and then leaves it: it names classes
/// and edits what `init` wrote. A reader of the README has done neither, so what they see is
/// what a bare `init` leaves behind, and both files quote it. This runs exactly that and holds
/// each file to the output, so a change to either summary line fails here and not in front of
/// someone on their first command. `gates/readme.rs` holds where the path sits in each file.
#[test]
fn journey_smoke_the_first_corpus_the_readme_prints_passes_its_gate() {
    let mut j = Journey::over(Scratch::empty(), "a new repository");

    j.git(&["init", "-q"]);
    j.git(&["config", "user.name", "First Corpus"]);
    j.git(&["config", "user.email", "first-corpus@example.invalid"]);
    j.ok(&["init"]);
    let checked = j.ok(&["graph-check"]).stdout;
    let linted = j.ok(&["lint"]).stdout;

    for (command, printed) in [("graph-check", &checked), ("lint", &linted)] {
        let lines: Vec<&str> = printed.lines().filter(|l| !l.trim().is_empty()).collect();
        j.expect(
            lines.len() == 1,
            &format!(
                "`yidam {command}` over a bare `init` prints one line, which is what the \
                 README and the quickstart each show for it"
            ),
        );
        for rel in ["README.md", "docs/quickstart.md"] {
            let text = std::fs::read_to_string(common::repo_root().join(rel)).unwrap();
            // Looked for under the command that prints it and nowhere else: the quickstart
            // shows the same `lint` line again thirty lines on, over another corpus, and a
            // search of the whole page would be answered by that one. The quickstart writes
            // the lines as comments directly below the command. The README writes them eight
            // lines below, after the fence closes and a sentence leads in, so the window is
            // ten.
            let shown = text
                .lines()
                .skip_while(|l| !l.trim().starts_with("yidam graph-check && yidam lint"))
                .skip(1)
                .take(10)
                .any(|l| l.trim().trim_start_matches("# ") == lines[0].trim());
            j.expect(
                shown,
                &format!(
                    "{rel} shows what `yidam {command}` prints over a bare `init`, as a line \
                     of its own under the command: {:?}",
                    lines[0]
                ),
            );
        }
    }

    // The fourth line the README gives: its subject is one the commit vocabulary accepts.
    j.git(&["add", "-A"]);
    j.git(&["commit", "-q", "-m", "genesis: my-domain"]);
    j.ok(&["lint", "--commits"]);
}

// ── 1. first run ─────────────────────────────────────────────────────────────────────────

/// The peer `gather` asks: a station with a peak flow, installed the way the gather suite
/// installs one — a manifest naming its commit, a corpus, and a lock entry for the bundle.
///
/// Hand-written, not installed by `tonpa add ../up@<sha>`. That is the one offline way to
/// install a peer, and `gather` refuses it as if it were a live working tree (#2153), so a
/// journey that asserted on the refusal would hold a defect in place and one that skipped the
/// stage would not go over it.
fn install_peer(root: &Path) {
    write(
        root,
        ".yidam/tonpa/up/manifest.yml",
        "commit: \"aaa1111\"\n",
    );
    write(
        root,
        ".yidam/tonpa/up/corpus/station.ont.yml",
        "class: station\nproperties:\n  - name: usgs_id\n    type: string\n  - name: \
         flood_peak\n    type: number\n",
    );
    write(
        root,
        ".yidam/tonpa/up/corpus/station/lf.yml",
        "class: station\nlabel: lf\nproperties:\n  usgs_id: \"01646500\"\n  flood_peak: 12000\n",
    );
    common::lock_bundle(root, "up", "aaa1111");
}

/// `init` writes a corpus, a draft source lands in the catalog, a gather asks a peer and
/// proposes a question, the merge of that question is refused by `lint` and repaired, and the
/// corpus then regenerates, answers a query and exports.
///
/// Each stage reads what the one before wrote: `source add` commits into the repository
/// `init` started, `gather` refuses a tree `source add` left dirty, `lint` reads the node
/// `gather` proposed, `regen` and `query` read the repair, and `export` reads all of it.
#[test]
fn journey_smoke_a_first_run_goes_from_init_to_export() {
    let mut j = Journey::over(Scratch::empty(), "a new repository");

    j.git(&["init", "-q", "-b", "main"]);
    j.git(&["config", "user.name", "First Run"]);
    j.git(&["config", "user.email", "first-run@example.invalid"]);
    j.ok(&["init", "--class", "gage", "--class", "question"]);
    j.act("say what a gage is, as init's next steps ask", |root| {
        write(
            root,
            ".yidam/corpus/gage.ont.yml",
            "class: gage\nproperties:\n  - name: station\n    type: string\n  - name: \
             peak_cfs\n    type: number\n",
        );
        write(
            root,
            ".yidam/corpus/gage/example.yml",
            "class: gage\nlabel: example\nproperties:\n  station: \"01646500\"\n  peak_cfs: \
             11800\nlinks:\n  - target: ../question/example.yml\n    relationship: relates-to\n",
        );
    });
    j.ok(&["graph-check"]);
    j.ok(&["lint"]);

    j.act(
        "vendor the scholarly pack, install a peer, write the gather",
        |root| {
            let pack = root.join(".yidam/sources/scholarly");
            std::fs::create_dir_all(&pack).unwrap();
            common::copy_tree(&common::repo_root().join("yidam/sources/scholarly"), &pack);
            write(root, ".yidam/decisions/.gitkeep", "");
            install_peer(root);
            write(
                root,
                ".yidam/gathers/peaks.toml",
                "question = \"What peak has each gage recorded?\"\nquery = \"gage\"\nanswer = \
                 \"peak_cfs\"\nkey = \"station\"\nlands_as = \"question\"\n\n[peers.up]\nclasses \
                 = { gage = \"station\" }\nproperties = { station = \"usgs_id\", peak_cfs = \
                 \"flood_peak\" }\n",
            );
        },
    );
    j.git(&["add", "-A"]);
    j.git(&["commit", "-q", "-m", "genesis: gages"]);

    // A draft source: one commit by the catalog, an entry nobody has read yet. What the entry
    // is called depends on the build. Without `source-transforms` nothing reads the pack's
    // recorded answer and the entry is named after the locator; with it the describe names
    // the paper, and the entry takes the title. `source_add.rs` holds the same pair.
    let slug = if cfg!(feature = "source-transforms") {
        "the-effects-of-age-and-central-field-loss-on-head-scanning"
    } else {
        "doi-10-1167-tvst-8-5-14"
    };
    j.ok(&["source", "add", "doi:10.1167/tvst.8.5.14", "--offline"]);
    let subject = j.git(&["log", "-1", "--format=%s"]).stdout;
    j.expect(
        subject.trim() == format!("catalog: {slug} from doi:10.1167/tvst.8.5.14"),
        &format!("source add commits `{slug}` as a `catalog:` commit, not `{subject}`"),
    );
    let entry = j.act("read the entry it wrote", |root| {
        std::fs::read_to_string(root.join(format!(".yidam/catalog/{slug}.md"))).unwrap()
    });
    j.expect(
        entry.contains("obtained: false"),
        "a draft entry says nothing was obtained",
    );

    // A gather proposes on a branch and leaves the checkout where it was.
    j.ok(&["gather", "peaks"]);
    let branch = j
        .git(&[
            "branch",
            "--list",
            "propose/gather/peaks/*",
            "--format=%(refname:short)",
        ])
        .stdout
        .trim()
        .to_string();
    j.expect(
        branch.starts_with("propose/gather/peaks/") && !branch.contains('\n'),
        &format!("gather lands exactly one proposal branch, found `{branch}`"),
    );
    let status = j.git(&["status", "--porcelain"]).stdout;
    j.expect(
        status.trim().is_empty(),
        "gather leaves the working tree clean",
    );
    let head = j.git(&["rev-parse", "--abbrev-ref", "HEAD"]).stdout;
    j.expect(head.trim() == "main", "gather does not move the checkout");
    let landed = j.git(&[
        "show",
        &format!("{branch}:.yidam/corpus/question/gather-peaks.yml"),
    ]);
    j.expect(
        landed.stdout.contains("package: up") && landed.stdout.contains("commit: aaa1111"),
        "the proposed question cites the peer at the commit it was installed at",
    );

    // Merged, the proposal is a node that links nowhere, and the gates say so.
    j.git(&["merge", "-q", "--no-ff", "--no-edit", &branch]);
    let r = j.fails(&["graph-check"]);
    j.expect(
        r.stdout.contains("gather-peaks.yml") && r.stdout.contains("orphan"),
        "graph-check names the gathered node as one that links nowhere",
    );
    let r = j.fails(&["lint"]);
    j.expect(
        r.said().contains("orphan-out") && r.said().contains("gather-peaks.yml"),
        "lint refuses the merge, naming the finding and the file",
    );

    // The repair a reader makes: say what the question is about, and how settled it is.
    j.act("link the question to the gage it asks about", |root| {
        let node = root.join(".yidam/corpus/question/gather-peaks.yml");
        let mut text = std::fs::read_to_string(&node).unwrap();
        text.push_str(
            "properties:\n  claim_tag: open\nlinks:\n  - target: ../gage/example.yml\n    \
             relationship: relates-to\n",
        );
        std::fs::write(node, text).unwrap();
    });
    j.ok(&["graph-check"]);
    j.ok(&["lint"]);
    j.git(&["add", "-A"]);
    j.git(&[
        "commit",
        "-q",
        "-m",
        "repair: the gathered question links its gage",
    ]);

    // The repair is in what the corpus now says about itself.
    let r = j.ok(&["regen"]);
    j.expect(
        r.stdout.contains("? What peak has each gage recorded?"),
        "the regenerated open questions list the gathered one",
    );
    j.ok(&["regen", "--check"]);
    let r = j.ok(&["query", "gage <-relates-to- question"]);
    j.expect(
        r.stdout.contains("question/gather-peaks.yml") && r.stdout.contains("2 result(s)"),
        "the query reaches the gathered question through the link the repair wrote",
    );
    let r = j.ok(&["export", "--format", "llms"]);
    j.expect(
        r.stdout.contains("## question/gather-peaks")
            && r.stdout.contains("Links: [[gage/example]]"),
        "the export carries the gathered node and the edge the repair added",
    );
}

// ── 5. a dependency update ───────────────────────────────────────────────────────────────

/// The `acreage` the dependency's parcel reads as at the pin, which is what a re-query after
/// an update has to see move.
fn acreage_is(j: &mut Journey, want: &str, what: &str) {
    let r = j.ok(&[
        "query",
        "parcel",
        "--dependency",
        "property",
        "--select",
        "node,properties.acreage",
    ]);
    let read = r
        .stdout
        .lines()
        .find_map(|l| l.split("properties.acreage=").nth(1))
        .unwrap_or("")
        .trim()
        .to_string();
    j.expect(
        read == want,
        &format!("{what} (read `{read}`, wanted `{want}`)"),
    );
}

/// An upstream corpus publishes a change, the dependent updates its pin to it, and a re-query
/// reads the change: pin, publish, hold, update, read.
///
/// `journalism` ships a live path dependency on `property`. The journey pins it, which is the
/// state `tonpa update` works from, and then shows that the pin holds while the producer moves
/// (the consumer's read does not change until it asks for the update) and that the update moves
/// the declaration, the lock, the installed copy and the read together.
#[test]
fn journey_smoke_a_dependent_reads_an_upstream_change_after_tonpa_update() {
    let mut j = Journey::over(
        Scratch::of_example(common::Example::materialize("journalism")),
        "examples/journalism, with examples/property beside it",
    );
    let upstream = j.root().parent().unwrap().join("property");

    // The producer is a repository of its own, which a pin names a commit of.
    j.git_in(&upstream, &["init", "-q", "-b", "main"]);
    j.git_in(&upstream, &["config", "user.name", "Upstream"]);
    j.git_in(
        &upstream,
        &["config", "user.email", "upstream@example.invalid"],
    );
    j.git_in(&upstream, &["add", "-A"]);
    j.git_in(&upstream, &["commit", "-q", "-m", "genesis: property"]);
    let first = j
        .git_in(&upstream, &["rev-parse", "HEAD"])
        .stdout
        .trim()
        .to_string();

    // As shipped the dependency is a working tree, and an update has nothing to move.
    let r = j.ok(&["tonpa", "status"]);
    j.expect(
        r.stdout.contains("[linked]") && r.stdout.contains("unpinned"),
        "the shipped dependency is read where it sits, and says it is unpinned",
    );

    // Pinned, it is read at a commit, and the declaration and the lock say which.
    j.act("replace the live declaration with a pin", |root| {
        std::fs::remove_file(root.join(".yidam/tonpa.toml")).unwrap();
    });
    j.ok(&["tonpa", "add", &format!("../property@{first}")]);
    let (declared, locked) = j.act("read the declaration and the lock", |root| {
        (
            std::fs::read_to_string(root.join(".yidam/tonpa.toml")).unwrap(),
            std::fs::read_to_string(root.join(".yidam/tonpa/tonpa.lock")).unwrap(),
        )
    });
    j.expect(
        declared.contains(&format!("rev = \"{first}\"")) && locked.contains(&first),
        "the declaration and the lock both name the commit pinned",
    );
    j.ok(&["tonpa", "verify"]);
    acreage_is(&mut j, "0.31", "the dependency reads as it was pinned");
    j.git(&["add", "-A"]);
    j.git(&["commit", "-q", "-m", "tonpa: property pinned"]);
    j.ok(&["lint"]);

    // The producer publishes a resurvey.
    j.act("the producer revises a parcel's acreage", |_| {
        let node = upstream.join(".yidam/corpus/parcel/lot-14-brightwater.yml");
        let text = std::fs::read_to_string(&node).unwrap();
        assert!(
            text.contains("acreage: \"0.31\""),
            "the example's parcel changed: {text}"
        );
        std::fs::write(
            &node,
            text.replace("acreage: \"0.31\"", "acreage: \"0.33\""),
        )
        .unwrap();
    });
    j.git_in(
        &upstream,
        &[
            "commit",
            "-q",
            "-a",
            "-m",
            "revise: the resurvey puts the lot at 0.33 acres",
        ],
    );
    let second = j
        .git_in(&upstream, &["rev-parse", "HEAD"])
        .stdout
        .trim()
        .to_string();
    j.expect(first != second, "the producer has a new commit");

    // The pin holds: nothing the producer does reaches the dependent until it asks.
    acreage_is(
        &mut j,
        "0.31",
        "a producer that moved does not move a dependent that is pinned",
    );
    j.ok(&["tonpa", "verify"]);

    // The update moves everything the pin is in, and the read follows.
    let r = j.ok(&["tonpa", "update", "property"]);
    j.expect(
        r.stdout.contains(&first[..12]) && r.stdout.contains(&second[..12]),
        "the update says which commit it moved from and to",
    );
    let (declared, locked) = j.act("read the declaration and the lock again", |root| {
        (
            std::fs::read_to_string(root.join(".yidam/tonpa.toml")).unwrap(),
            std::fs::read_to_string(root.join(".yidam/tonpa/tonpa.lock")).unwrap(),
        )
    });
    j.expect(
        declared.contains(&second) && !declared.contains(&first),
        "the declaration names the new commit and no longer the old",
    );
    j.expect(
        locked.contains(&second) && !locked.contains(&first),
        "the lock names the new commit and no longer the old",
    );
    j.ok(&["tonpa", "verify"]);
    acreage_is(&mut j, "0.33", "the re-query reads the producer's change");
    let r = j.ok(&["tonpa", "update", "property"]);
    j.expect(
        r.stdout.contains("already at"),
        "a second update has nothing to move",
    );
    j.ok(&["lint"]);
}

// ── 4. three rounds of the cycle ─────────────────────────────────────────────────────────

/// `old` becomes `new` in `rel`, which must hold `old`: an edit that matched nothing would leave
/// the next round reading an unchanged corpus and passing for the wrong reason.
fn edit(root: &Path, rel: &str, old: &str, new: &str) {
    let path = root.join(rel);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(old), "{rel} holds no `{old}` to edit");
    std::fs::write(path, text.replacen(old, new, 1)).unwrap();
}

/// `cycle --since-last`, as the JSON envelope's `since_last` object.
fn since_last(j: &mut Journey) -> serde_json::Value {
    let r = j.ok(&["cycle", "--since-last", "--format", "json"]);
    let report: serde_json::Value = serde_json::from_str(&r.stdout)
        .unwrap_or_else(|e| j.fail(&format!("cycle --format json is not JSON: {e}")));
    report["since_last"].clone()
}

/// The strings under `since[group][side]`: what `arrived` or `left` in that group.
fn moved(since: &serde_json::Value, group: &str, side: &str) -> Vec<String> {
    since[group][side]
        .as_array()
        .unwrap_or_else(|| panic!("since_last.{group}.{side} is not a list: {since}"))
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect()
}

/// A corpus goes through three rounds of `cycle` → `run` → `propose` → merge → `cycle`, with a
/// real edit before each, and every round's `--since-last` names what that round moved.
///
/// `streamflow` because it is the one example that declares capabilities, and `run` has nothing
/// to do over any other. Its catalog entry is aged past its TTL so there is something for
/// `propose` to open. The rounds:
///
/// 1. nothing has run and a source is expired: `run` writes receipts, `propose` opens a
///    question on the expired source, and the merge lands it;
/// 2. a claim is re-tagged upstream of the calculators: their input state moves, `run` recomputes,
///    and the computed tiers follow the edit; nothing new fails the gate, so `propose` says so;
/// 3. the source is refreshed (and a second claim re-tagged): the finding the question carried is
///    gone, so `propose` drafts its closing, and the merge leaves a corpus `lint` passes.
#[test]
fn journey_full_a_corpus_goes_three_rounds_of_run_propose_and_cycle() {
    let mut j = Journey::over(
        Scratch::of_example(common::Example::materialize_runnable("streamflow")),
        "examples/streamflow, runnable in this build",
    );
    let calculators = ["travel-tier", "disclosure-envelope", "travel-support"];
    let head = |j: &mut Journey| j.git(&["rev-parse", "HEAD"]).stdout.trim().to_string();

    j.act("age the usgs-nwis catalog entry past its TTL", |root| {
        edit(
            root,
            ".yidam/catalog/usgs-nwis.md",
            "is discharge.\n---\n",
            "is discharge.\nretrieved: 2020-01-01\nttl_days: 1\n---\n",
        );
    });
    j.git(&["add", "-A"]);
    j.git(&[
        "commit",
        "-q",
        "-m",
        "edit: the usgs-nwis entry is long past its TTL",
    ]);

    // ── round 1: nothing has run, and a source has expired ───────────────────────────────
    let owed = j.ok(&["cycle", "--record"]);
    for c in calculators {
        j.expect(
            owed.stdout.contains(&format!("step {c}")),
            &format!("cycle owes a run of `{c}` before anything has run"),
        );
    }
    j.expect(
        owed.stdout.contains("catalog") && owed.stdout.contains("1 expired"),
        "cycle owes the expired catalog entry",
    );
    let recorded = j.act("read the recorded round", |root| {
        std::fs::read_to_string(root.join(".yidam/loop/main.json")).unwrap()
    });
    j.expect(
        recorded.contains("travel-tier"),
        "the record names the steps that were stale when it was taken",
    );

    let before = head(&mut j);
    let ran = j.ok(&["run"]);
    for c in calculators {
        j.expect(
            ran.stdout.contains(&format!("ran      {c}")),
            &format!("run ran `{c}`"),
        );
    }
    let after = head(&mut j);
    j.expect(after != before, "run committed what it computed");
    let subject = j.git(&["log", "-1", "--format=%s", "HEAD"]).stdout;
    j.expect(
        subject.starts_with("compute:"),
        &format!(
            "the commit is a `compute:` commit, was `{}`",
            subject.trim()
        ),
    );
    let receipt = j.git(&["show", "HEAD:.yidam/runs/travel-tier.yml"]);
    j.expect(
        !receipt.stdout.trim().is_empty(),
        "travel-tier's receipt is in the commit",
    );
    // `run` leaves the working tree behind HEAD and says how to take the paths.
    j.git(&[
        "restore",
        "--source=HEAD",
        "--worktree",
        "--staged",
        "--",
        ".yidam/",
    ]);

    let proposed = j.ok(&["propose"]);
    j.expect(
        proposed.stdout.contains("1 proposal(s) on propose/"),
        "propose drafts one proposal, for the expired source",
    );
    let tip = head(&mut j);
    j.expect(tip == after, "propose merged nothing");
    let branches = j.git(&["branch", "--list", "propose/*"]).stdout;
    let branch = branches.trim().trim_start_matches("* ").to_string();
    j.expect(
        branches.lines().count() == 1 && branch.starts_with("propose/"),
        &format!("exactly one proposal branch, found `{}`", branches.trim()),
    );
    let drafted = j
        .git(&["log", "--format=%s", &format!("main..{branch}")])
        .stdout;
    j.expect(
        drafted.starts_with("open: usgs-nwis"),
        &format!(
            "the draft opens the expired source, was `{}`",
            drafted.trim()
        ),
    );
    j.git(&[
        "merge",
        "--no-ff",
        "-q",
        "-m",
        "merge: round 1's proposal",
        &branch,
    ]);
    j.git(&["branch", "-d", &branch]);
    let entry = j.act("read the catalog entry", |root| {
        std::fs::read_to_string(root.join(".yidam/catalog/usgs-nwis.md")).unwrap()
    });
    j.expect(
        entry.contains("standing: open"),
        "the merged entry carries the open finding",
    );

    let since = since_last(&mut j);
    let left = moved(&since, "stale_steps", "left");
    for c in calculators {
        j.expect(
            left.iter().any(|s| s == c),
            &format!("round 1 moved `{c}` out of the stale steps, left was {left:?}"),
        );
    }

    // ── round 2: a claim upstream of the calculators is re-tagged ────────────────────────
    j.act(
        "base-flow separation is an inference, not an open claim",
        |root| {
            edit(
                root,
                ".yidam/corpus/concept/base-flow-separation.yml",
                "claim_tag: open",
                "claim_tag: inference",
            );
        },
    );
    j.git(&[
        "commit",
        "-q",
        "-am",
        "edit: base-flow separation is an inference",
    ]);
    let owed = j.ok(&["cycle", "--record"]);
    j.expect(
        owed.stdout.contains("step travel-tier") && owed.stdout.contains("input state moved"),
        "the edit moved travel-tier's input state",
    );
    let ran = j.ok(&["run"]);
    j.expect(
        ran.stdout.contains("ran      travel-tier"),
        "run recomputed travel-tier",
    );
    j.git(&[
        "restore",
        "--source=HEAD",
        "--worktree",
        "--staged",
        "--",
        ".yidam/",
    ]);
    let tiers = j
        .git(&["show", "HEAD:.yidam/computed/travel-tier.yml"])
        .stdout;
    j.expect(
        tiers
            .contains("node: concept/low-flow\n    declared: inference\n    travels_as: inference"),
        "low-flow rests only on base-flow separation, so it now travels as an inference",
    );
    let proposed = j.ok(&["propose"]);
    j.expect(
        proposed.stdout.contains("Nothing to propose"),
        "no new finding fails the gate, so there is nothing to draft",
    );
    let left_over = j.git(&["branch", "--list", "propose/*"]).stdout;
    j.expect(left_over.trim().is_empty(), "and no branch was left");
    let since = since_last(&mut j);
    let left = moved(&since, "stale_steps", "left");
    j.expect(
        left.iter().any(|s| s == "travel-tier"),
        &format!("round 2 moved travel-tier out of the stale steps, left was {left:?}"),
    );

    // ── round 3: the source is refreshed, and the question it carried is closed ──────────
    // Recorded before the edit this time: the round that is measured is the one in which the
    // catalog clock stops being due, so the record has to be taken while it still is.
    j.ok(&["cycle", "--record"]);
    j.act("refresh the entry, and re-tag hydropeaking", |root| {
        edit(
            root,
            ".yidam/catalog/usgs-nwis.md",
            "ttl_days: 1\n",
            "ttl_days: 36500\n",
        );
        edit(
            root,
            ".yidam/corpus/concept/hydropeaking.yml",
            "claim_tag: open",
            "claim_tag: inference",
        );
    });
    j.git(&[
        "commit",
        "-q",
        "-am",
        "edit: usgs-nwis is refreshed, hydropeaking is an inference",
    ]);
    j.ok(&["run"]);
    j.git(&[
        "restore",
        "--source=HEAD",
        "--worktree",
        "--staged",
        "--",
        ".yidam/",
    ]);
    let tiers = j
        .git(&["show", "HEAD:.yidam/computed/travel-tier.yml"])
        .stdout;
    j.expect(
        tiers.contains("node: reach/tailwater\n    declared: inference\n    travels_as: inference"),
        "tailwater no longer rests on an open claim, so it travels as an inference",
    );
    let proposed = j.ok(&["propose"]);
    j.expect(
        proposed.stdout.contains("1 proposal(s) on propose/"),
        "propose drafts the closing of the question the refresh answered",
    );
    let branches = j.git(&["branch", "--list", "propose/*"]).stdout;
    let branch = branches.trim().trim_start_matches("* ").to_string();
    let drafted = j
        .git(&["log", "--format=%s", &format!("main..{branch}")])
        .stdout;
    j.expect(
        drafted.starts_with("close: usgs-nwis"),
        &format!(
            "the draft closes the source's question, was `{}`",
            drafted.trim()
        ),
    );
    j.git(&[
        "merge",
        "--no-ff",
        "-q",
        "-m",
        "merge: round 3's proposal",
        &branch,
    ]);
    j.git(&["branch", "-d", &branch]);
    let entry = j.act("read the catalog entry", |root| {
        std::fs::read_to_string(root.join(".yidam/catalog/usgs-nwis.md")).unwrap()
    });
    j.expect(
        !entry.contains("standing: open") && !entry.contains("findings:"),
        "the merged entry no longer carries the finding",
    );
    let since = since_last(&mut j);
    j.expect(
        moved(&since, "due", "left").iter().any(|s| s == "catalog"),
        &format!("round 3 moved the catalog clock out of what is due: {since}"),
    );
    j.ok(&["lint"]);
    let quiet = j.ok(&["cycle"]);
    j.expect(
        !quiet.stdout.contains("yidam propose"),
        "after three rounds the cycle no longer owes a proposal",
    );
}

// ── 2. a real bootstrap ──────────────────────────────────────────────────────────────────

/// Two ways a repository becomes a derived one, each driven past the command that makes it:
/// `clone` for a new repository and `overlay` for one that already has a history.
///
/// Both run from the template checkout, which is what they copy. Neither writes a corpus: the
/// ontology dialogue that does is an agent's, and what these commands leave is the refusal that
/// says so. The journey takes each as far as a person gets without the agent — `init` for the
/// clone, a curated node over the backfilled decisions for the overlay — and shows that every
/// command that read nothing before now reads what was written.
///
/// Not `common::materialize`, which assembles the derived layout by hand to ask whether a
/// *finished* bootstrap works (`derived_repo_smoke`). This is the front half of it, by the
/// commands a person is told to run.
#[test]
fn journey_full_a_new_repository_and_an_existing_one_are_bootstrapped() {
    let mut j = Journey::over(
        Scratch::empty(),
        "the template checkout, cloned and overlaid",
    );
    let template = common::repo_root();
    let pin = common::git::out(&template, &["rev-parse", "HEAD"])
        .trim()
        .to_string();

    // ── a new repository, by `clone` ─────────────────────────────────────────────────────
    let fresh = j.root().join("fresh");
    let target = fresh.to_str().unwrap().to_string();
    let r = j.yidam_in(&template, &["clone", &target, "--ref", "HEAD"]);
    j.expect(r.code == 0, "clone copies the template");
    j.expect(
        r.said().contains("tracked file(s)"),
        "clone reports what it copied",
    );
    let (pinned, carries) = j.act("read what clone left", |_| {
        (
            std::fs::read_to_string(fresh.join(".yidam.toml")).unwrap(),
            ["BOOTSTRAP.md", "mise.yidam.toml", ".git", "sadhana"]
                .into_iter()
                .filter(|p| !fresh.join(p).exists())
                .collect::<Vec<_>>(),
        )
    });
    j.expect(
        pinned.contains(&format!("commit    = \"{pin}\"")),
        "the pin names the commit the template was at",
    );
    j.expect(
        carries.is_empty(),
        &format!("the clone is missing {carries:?}"),
    );
    j.expect(
        !fresh.join(".yidam").exists(),
        "a clone holds no corpus yet",
    );
    let again = j.yidam_in(&template, &["clone", &target, "--ref", "HEAD"]);
    j.expect(
        again.code != 0 && again.said().contains("already exists"),
        "a second clone into the same place is refused",
    );

    // Until the corpus exists, every command that reads one says why it cannot.
    let r = j.yidam_in(&fresh, &["lint"]);
    j.expect(
        r.code != 0 && r.said().contains("not bootstrapped yet"),
        "lint refuses, naming the step that has not run",
    );
    let r = j.yidam_in(&fresh, &["doctor"]);
    j.expect(
        r.said().contains("not bootstrapped yet"),
        "doctor says the repository is derived and not yet bootstrapped",
    );

    // The mechanical part of what the agent's dialogue ends in.
    j.yidam_in(&fresh, &["init", "--class", "note"]);
    j.expect(
        fresh.join(".yidam").is_dir(),
        "init wrote the corpus skeleton",
    );
    j.yidam_in(&fresh, &["graph-check"]);
    let r = j.yidam_in(&fresh, &["lint"]);
    j.expect(
        r.said().contains("0 finding(s)"),
        "a corpus init just wrote lints with nothing to say",
    );
    j.git_in(&fresh, &["config", "user.name", "Bootstrap"]);
    j.git_in(
        &fresh,
        &["config", "user.email", "bootstrap@example.invalid"],
    );
    j.git_in(&fresh, &["add", "-A"]);
    j.git_in(&fresh, &["commit", "-q", "-m", "genesis: notes"]);
    let r = j.yidam_in(&fresh, &["doctor"]);
    j.expect(
        !r.said().contains("not bootstrapped yet"),
        "doctor no longer says it",
    );

    // ── a repository that already has a history, by `overlay` ────────────────────────────
    let own = j.root().join("existing");
    j.act("a person's repository, with three commits", |_| {
        std::fs::create_dir_all(&own).unwrap();
    });
    j.git_in(&own, &["init", "-q", "-b", "main"]);
    j.git_in(&own, &["config", "user.name", "Existing"]);
    j.git_in(&own, &["config", "user.email", "existing@example.invalid"]);
    for (file, text, subject) in [
        ("README.md", "# notes\n", "initial import"),
        (
            "river.md",
            "peaks in spring\n",
            "claim: the river peaks in spring",
        ),
        (
            "river.md",
            "peaks in spring, 11800 cfs\n",
            "verify: peak confirmed against gage",
        ),
    ] {
        j.act(&format!("write {file}"), |_| {
            std::fs::write(own.join(file), text).unwrap();
        });
        j.git_in(&own, &["add", "-A"]);
        j.git_in(&own, &["commit", "-q", "-m", subject]);
    }

    let target = own.to_str().unwrap().to_string();
    let r = j.yidam_in(
        &template,
        &["overlay", "--backfill", &target, "--ref", "HEAD"],
    );
    j.expect(
        r.said().contains("3 decision record(s) written"),
        "overlay --backfill wrote a record for each of the three commits",
    );
    let status = j.git_in(&own, &["status", "--porcelain"]).stdout;
    j.expect(
        status.lines().all(|l| l.starts_with("??")),
        &format!("overlay only added, and touched nothing tracked:\n{status}"),
    );
    j.expect(
        status.contains(".yidam/") && status.contains("BOOTSTRAP.md"),
        "what it added is the corpus directory and the entry prompt",
    );
    let again = j.yidam_in(
        &template,
        &["overlay", "--backfill", &target, "--ref", "HEAD"],
    );
    j.expect(
        again.code != 0 && again.said().contains("already bootstrapped"),
        "a second overlay is refused, and nothing it would have written is rewritten",
    );

    // The backfilled records are all a repository has, and nothing yet rests on them.
    let r = j.yidam_in(&own, &["lint"]);
    j.expect(
        r.code == 0
            && r.said().contains("decision-uncited")
            && r.said()
                .contains(".yidam/decisions: 3 records that `yidam backfill` wrote"),
        "lint counts the three records nothing cites in one line, as information and not as a \
         failure",
    );
    let records = j.act("list the backfilled records", |_| {
        let mut names: Vec<String> = std::fs::read_dir(own.join(".yidam/decisions"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    });
    let cite = |stem: &str| {
        records
            .iter()
            .find(|n| n.contains(stem))
            .unwrap_or_else(|| panic!("no backfilled record for `{stem}` in {records:?}"))
            .clone()
    };
    let (claimed, verified) = (cite("claim-the-river"), cite("verify-peak"));

    // Curating them into a node is the step the command's own output hands to an agent.
    j.act("curate two of them into a node", |_| {
        write(
            &own,
            ".yidam/corpus/finding.ont.yml",
            "class: finding\nproperties:\n  - name: claim_tag\n    type: claim\n",
        );
        write(
            &own,
            ".yidam/corpus/finding/spring-peak.yml",
            &format!(
                "class: finding\nlabel: The river peaks in spring\nproperties:\n  claim_tag: \
                 verified\nlinks:\n  - target: ../../decisions/{claimed}\n    relationship: \
                 rests-on\n  - target: ../../decisions/{verified}\n    relationship: rests-on\n"
            ),
        );
    });
    j.yidam_in(&own, &["graph-check"]);
    let r = j.yidam_in(&own, &["lint"]);
    j.expect(
        r.said()
            .contains(".yidam/decisions: 1 record that `yidam backfill` wrote"),
        "two records are now cited, and the third is still the only one nothing rests on",
    );
    j.expect(
        !r.said().contains("claim-property-undeclared"),
        "declaring the property a claim is what lets the node's tag count",
    );
    let r = j.yidam_in(&own, &["query", "finding"]);
    j.expect(
        r.said().contains("finding/spring-peak.yml"),
        "the node is the corpus's one result",
    );
    let r = j.yidam_in(&own, &["export", "--format", "llms"]);
    j.expect(
        r.said().contains("## finding/spring-peak")
            && r.said().contains(&format!("[[../../decisions/{claimed}]]")),
        "the export carries the node and the record it rests on",
    );
}

// ── 3. a shared vault ────────────────────────────────────────────────────────────────────

/// Two clones of one corpus on one machine, and a `file://` vault between them.
///
/// A pushes what its catalog licenses and B pulls it, and the whole journey is about what
/// crosses and what does not: the artifact the record licenses arrives byte for byte, and the
/// two the record does not license (`redistributable: false`, or never cached by the pusher)
/// are named, not sent, and not invented on the other side. The two clones run with caches of
/// their own through `yidam_env_in`: on a shared cache B's pull would find A's bytes already
/// there and fetch nothing, and this would pass for the wrong reason.
///
/// `examples/journalism` is the one example whose catalog names artifacts. Its own store is a
/// directory of the corpus, which the two clones would each have a copy of, so the copy's config
/// is replaced with one `file://` vault outside both, and one record's digest is replaced and
/// another is given a record, both for bytes this test holds, so that what crosses is what this test wrote.
#[test]
fn journey_full_two_clones_share_artifacts_through_a_file_vault() {
    let mut j = Journey::example("journalism");
    let a = j.root();
    let holder = tempfile::tempdir().unwrap();
    let vault = holder.path().join("vault");
    let cache_a = holder.path().join("cache-a");
    let cache_b = holder.path().join("cache-b");
    let b = holder.path().join("clone-b");
    let public = holder.path().join("public.txt");
    let memo = holder.path().join("memo.txt");

    let in_store = |store: &Path, digest: &str| {
        store
            .join("sha256")
            .join(&digest[..2])
            .join(digest)
            .is_file()
    };

    // ── clone A caches two documents and records them ────────────────────────────────────
    j.act("write two documents to cache", |_| {
        std::fs::write(&public, "a public filing\n").unwrap();
        std::fs::write(&memo, "a confidential memo\n").unwrap();
    });
    let put_public = j.yidam_env_in(
        &a,
        &[("YIDAM_CACHE_DIR", &cache_a)],
        &["vault", "put", public.to_str().unwrap()],
    );
    let put_memo = j.yidam_env_in(
        &a,
        &[("YIDAM_CACHE_DIR", &cache_a)],
        &["vault", "put", memo.to_str().unwrap()],
    );
    j.expect(
        put_public.code == 0 && put_memo.code == 0,
        "`vault put` caches both",
    );
    let (d_public, d_memo) = (
        put_public.stdout.trim().to_string(),
        put_memo.stdout.trim().to_string(),
    );
    j.expect(
        d_public.len() == 64 && d_memo.len() == 64 && d_public != d_memo,
        "each document has a digest of its own",
    );
    j.expect(
        in_store(&cache_a, &d_public) && !in_store(&cache_b, &d_public),
        "the document is in A's cache and not in B's",
    );

    j.act(
        "point the corpus at a file vault and record the digests",
        |root| {
            write(
                root,
                ".yidam/config.toml",
                &format!(
                    "[vault.default]\nurl = \"{}\"\naudience = \"anyone reading this corpus\"\n",
                    yidam::vault::file_url(&vault)
                ),
            );
            edit(
                root,
                ".yidam/catalog/edgar-filings.md",
                "sha256: b17f29831bbd464250b3ec64d22988bdd5f81461e653f09bb9ab9f6e96981d19\n    bytes: 249",
                &format!("sha256: {d_public}\n    bytes: 16"),
            );
            edit(
                root,
                ".yidam/catalog/confidential-material.md",
                "---\n\n# Material licensed to read",
                &format!(
                    "artifacts:\n  - sha256: {d_memo}\n    bytes: 20\n    redistributable: false\n---\n\n# Material licensed to read"
                ),
            );
            write(root, ".gitignore", ".yidam/vault/\n");
        },
    );
    j.git(&["add", "-A"]);
    j.git(&[
        "commit",
        "-q",
        "-m",
        "claim: the filing is held in a shared vault",
    ]);

    // ── A pushes: what the record licenses, and nothing else ─────────────────────────────
    let dry = j.yidam_env_in(
        &a,
        &[("YIDAM_CACHE_DIR", &cache_a)],
        &["vault", "push", "--dry-run"],
    );
    j.expect(
        dry.code == 0
            && dry.said().contains(&format!("would send {d_public}"))
            && dry.said().contains("1 would be sent"),
        "a dry run says what it would send",
    );
    j.expect(!vault.exists(), "a dry run sends nothing");

    let push = j.yidam_env_in(&a, &[("YIDAM_CACHE_DIR", &cache_a)], &["vault", "push"]);
    j.expect(
        push.code == 0 && push.said().contains(&format!("sent {d_public}")),
        "the licensed document is sent",
    );
    j.expect(
        push.said().contains(&d_memo) && push.said().contains("redistributable: false"),
        "the unlicensed one is refused, by name and by the reason the record gives",
    );
    j.expect(
        in_store(&vault, &d_public) && !in_store(&vault, &d_memo),
        "the vault holds the licensed bytes and not the refused ones",
    );
    let stored = std::fs::read_to_string(vault.join("sha256").join(&d_public[..2]).join(&d_public));
    j.expect(
        stored.as_deref().ok() == Some("a public filing\n"),
        "the vault holds the bytes that were cached, unchanged",
    );

    // ── B clones the corpus and has nothing yet ──────────────────────────────────────────
    j.git_in(
        holder.path(),
        &["clone", "-q", a.to_str().unwrap(), b.to_str().unwrap()],
    );
    j.expect(
        b.join(".yidam/catalog/edgar-filings.md").is_file(),
        "B has the corpus",
    );
    let empty = j.yidam_env_in(&b, &[("YIDAM_CACHE_DIR", &cache_b)], &["vault", "verify"]);
    j.expect(
        empty.code == 0 && empty.said().contains("Nothing cached"),
        "B's cache starts empty",
    );
    let placed = j.yidam_env_in(
        &b,
        &[("YIDAM_CACHE_DIR", &cache_b)],
        &["vault", "materialize"],
    );
    j.expect(
        placed.said().contains("0 materialized") && !b.join(".yidam/vault").exists(),
        "nothing is materialized from a cache that holds nothing",
    );

    // ── B pulls, verifies and materializes ───────────────────────────────────────────────
    let pull = j.yidam_env_in(&b, &[("YIDAM_CACHE_DIR", &cache_b)], &["vault", "pull"]);
    j.expect(
        pull.said().contains(&format!("fetched {d_public}")) && pull.said().contains("1 fetched"),
        "the pushed document is fetched",
    );
    j.expect(
        pull.said()
            .contains(&format!("{d_memo} is not in `default`")),
        "the refused document is reported unavailable, not invented",
    );
    j.expect(
        in_store(&cache_b, &d_public) && !in_store(&cache_b, &d_memo),
        "B's cache holds the one that crossed",
    );
    let verify = j.yidam_env_in(&b, &[("YIDAM_CACHE_DIR", &cache_b)], &["vault", "verify"]);
    j.expect(
        verify.code == 0 && verify.said().contains("All intact"),
        "what B fetched hashes to the name it is filed under",
    );
    let placed = j.yidam_env_in(
        &b,
        &[("YIDAM_CACHE_DIR", &cache_b)],
        &["vault", "materialize"],
    );
    j.expect(
        placed
            .stdout
            .contains(".yidam/vault/edgar-filings/edgar-filings.txt")
            && placed.said().contains("1 materialized"),
        "materialize names the file it placed",
    );
    let text = j.act("read the materialized file", |_| {
        std::fs::read_to_string(b.join(".yidam/vault/edgar-filings/edgar-filings.txt")).unwrap()
    });
    j.expect(
        text == "a public filing\n",
        "B reads the document A cached, byte for byte",
    );

    // ── a damaged cache is caught, and a pull repairs it ─────────────────────────────────
    let cached_b = cache_b.join("sha256").join(&d_public[..2]).join(&d_public);
    j.act("damage B's cached copy", |_| {
        std::fs::write(&cached_b, "tampered\n").unwrap();
    });
    let bad = j.yidam_env_in(&b, &[("YIDAM_CACHE_DIR", &cache_b)], &["vault", "verify"]);
    j.expect(
        bad.code != 0 && bad.said().contains("hashes to") && bad.said().contains(&d_public),
        "verify names the artifact whose bytes no longer match",
    );
    j.act("delete the damaged copy", |_| {
        std::fs::remove_file(&cached_b).unwrap();
    });
    j.yidam_env_in(&b, &[("YIDAM_CACHE_DIR", &cache_b)], &["vault", "pull"]);
    let again = j.yidam_env_in(&b, &[("YIDAM_CACHE_DIR", &cache_b)], &["vault", "verify"]);
    j.expect(
        again.code == 0 && again.said().contains("All intact"),
        "a pull fetches the deleted copy again and it verifies",
    );
}
