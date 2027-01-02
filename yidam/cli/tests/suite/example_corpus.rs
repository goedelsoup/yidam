//! Every worked example must pass the gates it is teaching.
//!
//! `examples/` answers "what does a good corpus look like" for someone who has no access to
//! a real one — every live derived repository is private or is the divergence canary, and a
//! canary is by definition the corpus that violates things.
//!
//! A teaching example that has drifted is worse than none: it is read as authoritative and
//! copied. So they are gated here rather than by eye. The standard is `derived_repo_smoke`'s
//! and for the same reason — **`graph-check` clean and `lint` empty at every severity**, not
//! merely `gate.passed`, which ignores warn and info. The finding that motivated that rule
//! was info-severity, and a permanently non-empty report is where a real finding gets lost.
//!
//! # Discovered, not listed
//!
//! Every check below runs over [`examples`], which reads the set from `git ls-files`. This
//! file used to name `examples/streamflow/` in four places, and a second example added
//! beside it would have been **ungated and green** — `graph-check` never running against it,
//! `lint` never running against it, and nothing failing to say so (#448). That is the
//! guard-list shape: a hardcoded name stops covering new cases without ever going red.
//!
//! Discovery has its own failure, one level up: a predicate that matches nothing passes
//! everything. [`every_example_on_disk_is_discovered`] is what closes it, and it is the test
//! to fix first if this suite ever goes quiet.
//!
//! Two tests here are **deliberately still pinned to streamflow**, and say so at their own
//! definitions. Neither is an example check: one is a regression test for #336 that asserts
//! by mutating a corpus whose exact edge shape it knows, and the other runs the quickstart's
//! own instructions, which name that corpus by name.
//!
//! Each corpus is copied to a temp directory and `git init`-ed rather than checked in place.
//! Not for want of a flag any more — `--root <DIR>` reads a corpus where it sits on every
//! reading command since #918, and [`every_example_exports_in_place_through_root`] is the case
//! that asserts it. The copy is for the *history*: an example's commits are replayed from its
//! `history.toml`, and `lint` dates an orphan against them. Read through `--root`, the history
//! git answers with is this repository's, and the baseline ratchet would be measuring yidam's
//! own commits against the example's nodes.

use crate::common;

use crate::common::yidam;
use std::path::{Path, PathBuf};

use common::journey::{Journey, Scratch};
use common::{examples, examples_on_disk, path_dependencies, repo_root, tracked_under, Example};

/// The example this repository ships to teach from, and the one two tests below know the
/// internals of. Named once, so the pinned tests are greppable and the loops are not.
const STREAMFLOW: &str = "streamflow";

/// How many classes an example declares, counted from the corpus rather than asserted.
///
/// A class is a `<name>.ont.yml` directly under `.yidam/corpus/`. This replaces a literal
/// `across 3 classes`: what is worth checking is that the number `graph-check` reports and
/// the number the corpus was authored with are the same, and that claim holds for an example
/// nobody has written yet.
fn declared_classes(example: &str) -> usize {
    let prefix = format!("examples/{example}/.yidam/corpus/");
    tracked_under(&repo_root(), &prefix)
        .iter()
        .filter_map(|p| p.strip_prefix(&prefix))
        .filter(|rest| !rest.contains('/') && rest.ends_with(".ont.yml"))
        .count()
}

/// **Fix this one first if the suite goes quiet.**
///
/// Every other check here iterates [`examples`], so a discovery predicate that matches
/// nothing makes all of them pass while checking nothing — the same silent hole one level up
/// from the hardcoded `examples/streamflow/` they replaced.
///
/// Non-emptiness alone would not catch it: the set could still be missing an example. So the
/// git-derived set is compared against a filesystem listing, which is the *other* way this
/// question can be answered. A disagreement is real either way round — an untracked example
/// directory is one git-based discovery silently skips, and a tracked path with no directory
/// means the working tree is not what the test believes it is.
#[test]
fn every_example_on_disk_is_discovered() {
    let discovered = examples();
    assert!(
        !discovered.is_empty(),
        "no examples discovered under examples/ — every check in this file is now vacuous"
    );
    assert_eq!(
        discovered,
        examples_on_disk(),
        "git and the filesystem disagree about what the examples are. A directory holding a \
         `.yidam/` that git does not track is ungated: nothing here runs against it, and \
         nothing else would have said so"
    );
}

#[test]
fn every_example_passes_graph_check() {
    for name in examples() {
        let ex = Example::materialize(&name);
        let (stdout, stderr, code) = ex.run(&["graph-check"]);
        assert_eq!(code, 0, "graph-check failed for {name}\n{stdout}\n{stderr}");
        assert!(
            stdout.contains("all clean"),
            "graph-check must report a clean graph for {name}, not merely exit 0: {stdout}"
        );
    }
}

/// The artifact cache a reader would have after `yidam vault pull`, for an example that ships
/// the bytes of its own sources.
///
/// An example whose catalog holds a document its corpus quotes (`type: quotation`) is only
/// checked against those bytes when they are in the cache, and a freshly materialised copy has
/// none: every quotation would read as `quotation-unchecked`, an Info finding, and the bar
/// below would be asking whether the example is clean while the check that matters had not
/// run. So an example that declares a `file:` vault pulls it first, into a cache beside the
/// copy that is removed with it. Nothing else changes for an example without one.
fn pulled_cache(ex: &Example) -> Vec<(String, String)> {
    let declares_file_vault = std::fs::read_to_string(ex.path().join(".yidam/config.toml"))
        .map(|c| c.contains("\"file:"))
        .unwrap_or(false);
    if !declares_file_vault {
        return Vec::new();
    }
    let cache = ex.path().parent().unwrap().join("vault-cache");
    let env = vec![("YIDAM_CACHE_DIR".to_string(), cache.display().to_string())];
    let (stdout, stderr, code) = ex.run_with_env(&["vault", "pull"], &env);
    assert_eq!(
        code, 0,
        "vault pull failed for an example that declares a file: vault\n{stdout}\n{stderr}"
    );
    env
}

#[test]
fn every_example_lints_clean_at_every_severity() {
    for name in examples() {
        let ex = Example::materialize(&name);
        let env = pulled_cache(&ex);
        let (stdout, stderr, code) = ex.run_with_env(&["lint"], &env);
        assert_eq!(code, 0, "lint failed for {name}\n{stdout}\n{stderr}");
        // Not `gate.passed`: warn and info do not gate, and an example must carry neither.
        assert!(
            stdout.contains("0 finding(s)"),
            "{name} must have nothing to report at any severity: {stdout}"
        );
    }
}

/// `doctor` must find nothing wrong with a corpus copied out and committed.
///
/// This is the quickstart's third step, verbatim: `cp -R examples/streamflow /tmp` and
/// `git init`. Before #915 it produced `fail  provenance  no .yidam.toml`, remedied by
/// `mise run yidam-vendor-update` — a task defined in `mise.yidam.toml`, which a copied
/// example does not have and which no `mise.toml` in that directory declares. So a
/// newcomer's first ten minutes ended in a red FAIL on a correct setup, offering an
/// instruction that could not be carried out.
///
/// **Asserted per check, not on `failed == 0`.** The count is what the command already
/// decides the exit code from, and a check that stops running stops contributing to it
/// without anything saying so; the loop below names the check that went red. The floor
/// underneath both is that `doctor` answered a plausible number of questions at all — a
/// report with an empty `checks` array satisfies "no check failed" perfectly.
///
/// Warnings are allowed and are the point of the verdict: an example ships no built index,
/// and `journalism` declares a vault it has no credentials for. Neither is a defect in the
/// corpus, and both are things a reader should be told.
#[test]
fn every_example_passes_doctor_where_a_reader_would_run_it() {
    for name in examples() {
        let ex = Example::materialize(&name);
        let (stdout, stderr, code) = ex.run(&["doctor", "--format", "json"]);
        let report: serde_json::Value = serde_json::from_str(&stdout).unwrap_or_else(|e| {
            panic!("doctor --format json for {name} is not JSON: {e}\n{stdout}\n{stderr}")
        });
        let checks = report["checks"]
            .as_array()
            .unwrap_or_else(|| panic!("doctor for {name} reported no `checks` array: {stdout}"));

        assert!(
            checks.len() >= 5,
            "doctor answered {} question(s) for {name}. Below that this test is passing by \
             finding nothing, not by finding nothing wrong: {stdout}",
            checks.len()
        );

        for check in checks {
            let id = check["id"].as_str().unwrap_or("?");
            assert_ne!(
                check["verdict"].as_str(),
                Some("fail"),
                "doctor fails `{id}` on {name}, a corpus copied out exactly as the quickstart \
                 says to copy it: {} (remedy: {})",
                check["detail"].as_str().unwrap_or(""),
                check["remedy"].as_str().unwrap_or("none")
            );
        }

        assert_eq!(
            code, 0,
            "doctor exited {code} for {name}\n{stdout}\n{stderr}"
        );
    }
}

/// A `ma/<elector>@<hash>` an example's sangha writes down is a commit on that branch (#2306).
///
/// A resolution record names the commits it read, a `transport:` message the one it carried
/// from, and a `Baseline:` trailer the one it adopts. Those are typed into the example by hand,
/// and the commits are made later, on a reader's machine. They agree only because the manifest
/// fixes every author and date, so this writes the example as the binary does, under an identity
/// that is not the suite's, and asks git for each one.
///
/// The failure prints every branch's commits, because that is the list the right hash is in.
#[test]
fn every_commit_an_example_names_is_one_its_history_makes() {
    let named = regex::Regex::new(r"\b((?:ma|rigpa)/[a-z0-9-]+)@([0-9a-f]{7,40})\b").unwrap();
    let mut checked = 0;
    for name in examples() {
        if tracked_under(&repo_root(), &format!("examples/{name}/.yidam/sangha/")).is_empty() {
            continue;
        }
        let tmp = tempfile::tempdir().unwrap();
        let here = tmp.path();
        common::git::init(here, "somebody@else.invalid", "Somebody Else");
        common::Run::of(yidam().current_dir(here).args(["init", "--example", &name])).ok();

        let mut text = common::git::out(here, &["log", "--all", "--format=%B"]);
        for rel in tracked_under(here, ".yidam/sangha/") {
            text.push_str(&std::fs::read_to_string(here.join(rel)).unwrap());
        }
        for c in named.captures_iter(&text) {
            let (branch, hash) = (&c[1], &c[2]);
            assert!(
                common::git::succeeded(here, &["merge-base", "--is-ancestor", hash, branch]),
                "{name} names `{branch}@{hash}`, and its history puts no such commit on that \
                 branch. A file or an entry before it changed, and every hash after moved. The \
                 branches hold:\n{}",
                common::git::out(
                    here,
                    &[
                        "log",
                        "--all",
                        "--source",
                        "--abbrev=8",
                        "--format=%S %h %s"
                    ]
                )
            );
            checked += 1;
        }
    }
    assert!(
        checked >= 3,
        "{checked} named commit(s) checked: no example's sangha names what it read, so this \
         proved nothing"
    );
}

/// The example has to be *worth* reading, not only valid — a corpus of four disconnected
/// stubs passes both gates above.
/// `orphan-in` can actually fire here, which it could not before #336.
///
/// The check reads the *whole* ontology to decide which classes are exempt. Reading only a
/// class's own edge list made all three of this corpus's classes derive as source classes —
/// so `orphan-in` was structurally silent across the entire worked example, and the corpus
/// yidam ships to teach people taught nothing about the one check with a residence clock.
///
/// `gage` declares `sources-from → concept, direction: out` and always did. That is a
/// statement that gages point at concepts, so an uncited concept is a finding, and it took
/// reading the far end of the edge to see it.
///
/// Asserted by breaking the corpus rather than by inspecting the derivation: this is about
/// what the gate reports, and a unit test on the rule would have passed throughout the
/// period the gate was silent.
///
/// **Deliberately pinned to streamflow, and not generalised over [`examples`] (#448).** It
/// is not an example check. It is a regression test for #336 that works by cutting a
/// specific edge in a corpus whose exact shape it knows — `gage` declares
/// `sources-from → concept, direction: out`, which is what makes an uncited concept a
/// finding at all. Run against an example with a different ontology it would cut nothing,
/// hit the `cut > 0` assertion, and read as a broken test rather than as what it is: a
/// question that corpus cannot answer.
#[test]
fn an_uncited_concept_is_reported_here_at_all() {
    let ex = Example::materialize(STREAMFLOW);
    let target = "low-flow.yml";

    // Cut every inbound link to one concept, leaving the ontology untouched.
    let mut cut = 0;
    for entry in walkdir(&ex.path().join(".yidam/corpus")) {
        let text = std::fs::read_to_string(&entry).unwrap_or_default();
        if !text.contains(target) || entry.ends_with(target) {
            continue;
        }
        let kept: Vec<&str> = {
            let lines: Vec<&str> = text.split('\n').collect();
            let mut out = Vec::new();
            let mut i = 0;
            while i < lines.len() {
                if lines[i].contains(target) && lines[i].trim_start().starts_with("- target:") {
                    i += 1;
                    while i < lines.len()
                        && lines[i].starts_with("    ")
                        && !lines[i].trim_start().starts_with("- ")
                    {
                        i += 1;
                    }
                    cut += 1;
                    continue;
                }
                out.push(lines[i]);
                i += 1;
            }
            out
        };
        std::fs::write(&entry, kept.join("\n")).unwrap();
    }
    assert!(
        cut > 0,
        "no inbound link to {target} to cut — has the example changed?"
    );

    let (stdout, _, _) = ex.run(&["lint", "--warn"]);
    assert!(
        stdout.contains("orphan-in") && stdout.contains(target),
        "an uncited concept is not reported — every class is deriving as a source class \
         again (#336):\n{stdout}"
    );
}

/// Every `.yml` under `dir`, recursively.
fn walkdir(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "yml") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// An example has to be *worth* reading, not only valid — a corpus of four disconnected
/// stubs passes both gates above.
#[test]
fn every_example_is_substantial_enough_to_teach_from() {
    let root = repo_root();
    for name in examples() {
        let ex = Example::materialize(&name);
        let (stdout, _, code) = ex.run(&["graph-check"]);
        assert_eq!(code, 0, "graph-check failed for {name}");

        let count =
            |dir: &str| tracked_under(&root, &format!("examples/{name}/.yidam/{dir}")).len();

        assert!(
            count("catalog") >= 1,
            "{name} has no catalog entry, so it cannot teach provenance"
        );
        assert!(
            count("decisions") >= 2,
            "{name} has fewer than two decision records, and decision records are where \
             the ontology's reasoning lives"
        );
        assert!(
            count("skills") >= 1,
            "{name} has no skill, so it does not show what a skill is for"
        );

        // Read from the corpus, not written down here. The literal this replaces was
        // `across 3 classes`, which is a fact about streamflow rather than about examples,
        // and which a second example would have had to satisfy by coincidence.
        let declared = declared_classes(&name);
        assert!(
            declared >= 2,
            "{name} declares {declared} class(es); a single-class corpus has no edges \
             between classes and cannot show what the ontology is for"
        );
        assert!(
            stdout.contains(&format!("across {declared} classes")),
            "{name} ships {declared} `*.ont.yml` files and graph-check reports something \
             else — a class is declared and unread, or read and undeclared: {stdout}"
        );
    }
}

/// A declared path dependency is installed, `--across` spans it, and the boundary holds.
///
/// `docs/sharing-derivations.md` documents all three and, until #456, nothing exercised any of
/// them. The three assertions are separate on purpose, because each can fail without the
/// others:
///
/// - **the dependency resolves** — `tonpa status` reports it `[linked]`, so a path that stops
///   resolving is a failure rather than an empty result;
/// - **`--across` reaches it** — foreign rows come back carrying the dependency's name, which
///   is the attribution the flag promises;
/// - **a local query does not** — the same query without the flag returns no foreign row. A
///   boundary that leaks is worse than one that does not exist, because the reader believes it.
///
/// And `graph-check` still counts the local corpus alone. A report that silently counted a
/// dependency's nodes would make every corpus metric in every derived repository meaningless,
/// which `sharing-derivations.md` calls a correctness property rather than a limitation.
#[test]
fn a_path_dependency_is_installed_and_the_boundary_holds() {
    let root = repo_root();
    let mut checked = 0;
    for name in examples() {
        let deps = path_dependencies(&root.join(format!("examples/{name}")));
        if deps.is_empty() {
            continue;
        }
        let ex = Example::materialize(&name);

        let (status, stderr, code) = ex.run(&["tonpa", "status"]);
        assert_eq!(code, 0, "tonpa status failed for {name}\n{stderr}");
        for dep in &deps {
            assert!(
                status.contains(dep) && status.contains("[linked]"),
                "{name} declares a path dependency on `{dep}` and tonpa does not report it \
                 linked:\n{status}"
            );
        }

        let (across, _, _) = ex.run(&["query", "--across", "*", "--select", "label"]);
        let (local, _, _) = ex.run(&["query", "*", "--select", "label"]);
        for dep in &deps {
            let tag = format!("[{dep}]");
            assert!(
                across.contains(&tag),
                "`--across` returned no row from `{dep}` for {name}; the dependency is \
                 declared and the query does not reach it:\n{across}"
            );
            assert!(
                !local.contains(&tag),
                "a query without `--across` returned a row from `{dep}` — the corpus \
                 boundary leaked:\n{local}"
            );
        }

        // Reports stay local. The count graph-check gives is the local corpus's own.
        let local_instances = tracked_under(&root, &format!("examples/{name}/.yidam/corpus/"))
            .iter()
            .filter(|p| p.ends_with(".yml") && !p.ends_with(".ont.yml"))
            .count();
        let (graph, _, _) = ex.run(&["graph-check"]);
        assert!(
            graph.contains(&format!("Checked {local_instances} instances")),
            "{name} has {local_instances} local instances and graph-check reports something \
             else — a report is counting the dependency:\n{graph}"
        );

        checked += 1;
    }
    assert!(
        checked >= 1,
        "no example declares a path dependency, so this test proved nothing about the \
         cross-corpus boundary"
    );
}

/// `[open]` is the tag the rest of the apparatus is built around, and an example whose
/// every claim is settled teaches the wrong lesson about what a corpus is for.
///
/// The bar is *any*, where streamflow's was three. Three was a fact about how much of
/// streamflow happens to be unsettled, and holding an example nobody has written yet to it
/// would be the constant this file is removing, one level down. What is worth requiring is
/// that the habit is demonstrated at all.
#[test]
fn every_example_has_live_open_questions() {
    for name in examples() {
        let ex = Example::materialize(&name);
        let (stdout, stderr, code) = ex.run(&["open-questions"]);
        assert_eq!(code, 0, "open-questions failed for {name}\n{stderr}");
        let listed = stdout.lines().filter(|l| l.starts_with("- [")).count();
        assert!(
            listed >= 1,
            "{name} has no open questions; a corpus where every claim is settled teaches \
             the wrong lesson about what one is for: {stdout}"
        );
    }
}

/// The quickstart's steps 2 and 3, run end to end as the page writes them. If this breaks, the
/// document is lying.
///
/// Renaming a node by hand severs every edge into it — the failure `information-architecture`
/// warns about in one line and which nobody believes until they have seen the gate go red.
/// `yidam rename` is the repair, and it is the reason the warning is survivable.
///
/// **Over the corpus `yidam init --example streamflow` writes**, from nothing but the binary,
/// because that is the command the page gives (#2271). It used to start from a clone of the
/// template; `walkthrough_transcripts.rs` holds the written corpus equal to the materialised
/// one, so this reads the same nodes either way. Each line the page quotes as output is
/// asserted here, and the page is held to carry the command.
///
/// **Deliberately pinned to streamflow, and not generalised over [`examples`] (#448).** This
/// checks a *document*, not an example: `docs/quickstart.md` names `concept/low-flow` and
/// tells the reader to rename it. Running the same steps against another corpus would assert
/// nothing about the page, and the page is the thing that can be wrong.
///
/// A smoke journey (#2139): it ran on every pull request before it was one, and it still does.
#[test]
fn journey_smoke_the_quickstart_break_and_fix_loop_behaves_as_documented() {
    let mut j = Journey::over(
        Scratch::empty(),
        "an empty repository, as quickstart step 2 makes",
    );

    let page = std::fs::read_to_string(common::repo_root().join("docs/quickstart.md")).unwrap();
    j.expect(
        page.lines()
            .any(|l| l.trim() == "yidam init --example streamflow"),
        "docs/quickstart.md writes the example with `yidam init --example streamflow`",
    );

    j.git(&["init", "-q", "-b", "main"]);
    j.git(&["config", "user.name", "Quickstart"]);
    j.git(&["config", "user.email", "quickstart@example.invalid"]);
    j.ok(&["init", "--example", "streamflow"]);
    let subject = j.git(&["log", "-1", "--format=%s"]).stdout;
    j.expect(
        subject.trim() == "genesis: the streamflow example",
        "the example is committed under a genesis subject naming it",
    );
    let status = j.git(&["status", "--porcelain"]).stdout;
    j.expect(status.trim().is_empty(), "nothing is left uncommitted");

    // Step 2: read it.
    let r = j.ok(&["graph-check"]);
    j.expect(
        r.stdout
            .contains("Checked 8 instances across 3 classes — all clean."),
        "graph-check over the example prints the line the quickstart shows",
    );
    let r = j.ok(&["lint"]);
    j.expect(
        r.stdout.contains("lint: 0 finding(s), no errors"),
        "lint over the example prints the line the quickstart shows",
    );
    let r = j.ok(&["open-questions"]);
    j.expect(
        r.stdout.lines().filter(|l| l.starts_with("- [")).count() == 4
            && r.stdout
                .contains("(.yidam/corpus/concept/base-flow-separation.yml)"),
        "open-questions lists the four the quickstart shows",
    );
    j.ok(&["lint", "--commits"]);

    // Step 3: rename a node the obvious way, and the gate stops it.
    j.act("rename low-flow.yml by hand", |root| {
        let dir = root.join(".yidam/corpus/concept");
        std::fs::rename(
            dir.join("low-flow.yml"),
            dir.join("low-flow-statistics.yml"),
        )
        .unwrap();
    });
    let r = j.fails(&["graph-check"]);
    j.expect(
        r.stdout.contains("5 clean, 3 with issues")
            && r.stdout.contains("broken link: ./low-flow.yml"),
        "graph-check names the three edges the hand rename broke",
    );
    let r = j.fails(&["lint"]);
    j.expect(
        r.said().contains("not in the baseline") && r.said().contains("[dangling-edge]"),
        "lint says the dangling edges are new",
    );

    // And the supported repair.
    j.act("put the file back", |root| {
        let dir = root.join(".yidam/corpus/concept");
        std::fs::rename(
            dir.join("low-flow-statistics.yml"),
            dir.join("low-flow.yml"),
        )
        .unwrap();
    });
    let r = j.ok(&["rename", "concept/low-flow", "concept/low-flow-statistics"]);
    j.expect(
        r.stdout.contains(
            "3 inbound link(s), 2 question citation(s) and 2 expected answer(s) rewritten across \
             5 file(s)",
        ),
        "rename rewrites the three inbound links, the two questions citing the node, and the two \
         goals expecting it",
    );
    let r = j.ok(&["graph-check"]);
    j.expect(
        r.stdout
            .contains("Checked 8 instances across 3 classes — all clean."),
        "the gate passes again after the rename",
    );
}

/// A catalog rename repairs the `target:` edges that name the entry (#1692).
///
/// `journalism` writes four of them, each at a path from the node that holds it. The rename
/// used to list them as prose it could not rewrite and leave all four dangling, so the gate
/// the module header promises to keep passing failed on the shipped example.
#[test]
fn a_catalog_rename_repairs_the_target_edges_into_the_entry() {
    let ex = Example::materialize("journalism");

    let (stdout, _, code) = ex.run(&["lint"]);
    assert_eq!(code, 0, "the example must start clean: {stdout}");

    let (stdout, stderr, code) = ex.run(&["rename", "catalog/edgar-filings", "sec-filings"]);
    assert_eq!(code, 0, "rename failed\n{stdout}\n{stderr}");
    // The README's picture of the tree names the file, and is no link.
    assert!(
        stdout.contains("\n1 prose reference(s) NOT rewritten")
            && stdout.contains("\n  README.md:45  catalog/edgar-filings.md\n"),
        "an edge is not prose to be checked by hand: {stdout}"
    );
    let moved =
        std::fs::read_to_string(ex.path().join(".yidam/corpus/entity/lorne-vasquez.yml")).unwrap();
    assert!(
        moved.contains("target: ../../catalog/sec-filings.md"),
        "{moved}"
    );
    assert!(!moved.contains("edgar-filings"), "{moved}");

    let (stdout, _, code) = ex.run(&["lint"]);
    assert_eq!(code, 0, "the gate must pass after the rename: {stdout}");
}

/// A catalog rename rewrites a titled link and an angle-bracket link in place (#1691).
///
/// Both were planned and counted, and neither could be found on its line: the rename was
/// either refused or, before that, reported them rewritten and left them pointing at the
/// moved file. The title and the brackets are kept, byte for byte.
#[test]
fn a_catalog_rename_rewrites_titled_and_angle_bracket_links() {
    let ex = Example::materialize("journalism");
    let citing = ex.path().join(".yidam/catalog/transport-board-records.md");
    let mut text = std::fs::read_to_string(&citing).unwrap();
    text.push_str(
        "\nSee [EDGAR](edgar-filings.md \"the filings\") and [again](<edgar-filings.md#top>).\n\
         Also [plain](edgar-filings.md) and [other](confidential-material.md 'kept').\n",
    );
    std::fs::write(&citing, &text).unwrap();

    let (stdout, stderr, code) = ex.run(&["rename", "catalog/edgar-filings", "sec-filings"]);
    assert_eq!(code, 0, "rename failed\n{stdout}\n{stderr}");

    let after = std::fs::read_to_string(&citing).unwrap();
    assert!(
        after.ends_with(
            "\nSee [EDGAR](sec-filings.md \"the filings\") and [again](<sec-filings.md#top>).\n\
             Also [plain](sec-filings.md) and [other](confidential-material.md 'kept').\n"
        ),
        "{after}"
    );
}

/// The example must not be inherited.
///
/// `yidam clone` copies the template wholesale, excluding only what the caller names. The
/// example is a whole corpus — its own `.yidam/corpus`, catalog, decisions and skills — so
/// without an exclusion a brand-new repository is born holding another domain's nodes,
/// before it has an ontology of its own. Its `graph-check` would then pass on eight
/// instances nobody in that repository wrote.
///
/// End to end through the real command, because the bug this guards against is a one-word
/// edit to an argument list and a test on the list itself would restate it rather than
/// check it.
#[test]
fn clone_does_not_copy_the_example_into_a_derived_repository() {
    let src = repo_root();
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("derived");

    let out = yidam()
        .current_dir(&src)
        .args(["clone", target.to_str().unwrap(), "--ref", "HEAD"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "clone failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(
        !target.join("examples").exists(),
        "examples/ was copied into the derived repository"
    );
    // The paired assertion: `docs` stays out and `sadhana/docs` ships. Naming both here
    // means an exclusion widened to match at every depth — the exact regression the
    // `EXCLUDE_DIRS` comment in copy.rs records — fails this test rather than silently
    // stripping the scaffold the bootstrap skill reads in step 3.
    assert!(
        !target.join("docs").exists(),
        "yidam's own docs/ was copied"
    );
    assert!(
        target.join("sadhana/docs").is_dir(),
        "sadhana/docs/ must ship: the bootstrap skill reads it"
    );
}

/// An example exports **in place**, named rather than copied (#236, #428).
///
/// Every case above copies its corpus to a temp directory and `git init`s it, because
/// `git rev-parse --show-toplevel` from `examples/<name>/` answers with *this* repository,
/// which has no `.yidam/`. That was a constraint on the tests and it was also a constraint on
/// anybody wanting to do anything with an example — #428 needs `examples/streamflow` served,
/// #236 needs it exported, and both named the same missing flag. #918 finished the job for
/// every reading command; `root_flag.rs` holds the whole roster, and this case holds the one
/// command whose output is a file rather than a report envelope.
///
/// So this one deliberately does **not** materialize. It runs against the checked-in
/// directory, from a working directory that is neither the example nor this repository, and
/// the copy-and-init recipe is what it is asserting to be unnecessary.
///
/// The failure it pins is silent, which is why it counts nodes rather than exit status:
/// before `--root`, this command succeeded, printed `0 node(s)`, and wrote a valid export of
/// the wrong repository.
#[test]
fn every_example_exports_in_place_through_root() {
    for name in examples() {
        let dir = repo_root().join("examples").join(&name);
        assert!(
            dir.is_dir(),
            "{name} is discovered but not on disk at {}",
            dir.display()
        );

        let out = tempfile::TempDir::new().unwrap();
        let elsewhere = tempfile::TempDir::new().unwrap();
        let dest = out.path().join("llms.md");

        let result = yidam()
            .arg("export")
            .arg("--root")
            .arg(&dir)
            .args(["--format", "llms", "--out"])
            .arg(&dest)
            .current_dir(elsewhere.path())
            .output()
            .expect("running yidam export");
        let stdout = String::from_utf8_lossy(&result.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
        assert!(
            result.status.success(),
            "export --root failed for {name}\n{stdout}\n{stderr}"
        );

        let text = std::fs::read_to_string(&dest)
            .unwrap_or_else(|e| panic!("no export written for {name}: {e}"));
        let nodes: usize = text
            .lines()
            .find_map(|l| l.split("Nodes: ").nth(1))
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or_else(|| panic!("no `Nodes:` count in the export for {name}:\n{text}"));
        assert!(
            nodes > 0,
            "export --root {} wrote {nodes} nodes. An empty export is what resolving the \
             *enclosing* repository looks like — it succeeds, and the emptiness is the only \
             tell.\n{stdout}",
            dir.display()
        );
        assert!(
            text.starts_with(&format!("# {name}\n")),
            "the export for {name} names a different domain in its header, so --root \
             resolved to some other corpus:\n{}",
            text.lines().next().unwrap_or("")
        );
    }
}

// ── the genesis commit the documentation teaches (#917) ───────────────────────
//
// Four pages tell a reader to copy an example out and give it a repository, and all four
// spelled the commit `git commit -qm genesis`. `load_domain_model` reads the domain out of
// the genesis subject, so `export` and `bundle` answered that instruction with
// `[warn] genesis commit "genesis" names no domain` — the document's own steps producing a
// warning the document never mentions, on a page whose whole job is the reader's first
// twenty minutes.
//
// Discovered rather than listed: the messages come from walking the markdown, and the
// verdict from running the binary over a repository built with each one. Neither side is a
// rule restated here — a check that re-implemented `domain_from_genesis` would be a second
// copy of the parser, free to agree with a page the binary disagrees with.

/// Every `git commit` message the documentation pairs with a `git init`, and the page it is on.
///
/// The pairing is what makes it a *genesis* instruction rather than any commit in any
/// transcript: a fence that initialises a repository and commits into it is telling the
/// reader how their corpus is born.
fn documented_genesis_messages() -> Vec<(String, String)> {
    let root = repo_root().canonicalize().expect("repo root is readable");
    let mut found = Vec::new();
    for entry in
        common::repo_walk_keeping(&root, |e| !e.file_name().to_string_lossy().starts_with('.'))
            .filter(|e| e.file_type().is_file())
    {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".md") && !name.ends_with(".mdx") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let rel = entry
            .path()
            .strip_prefix(&root)
            .unwrap()
            .display()
            .to_string();
        for block in fenced_blocks(&text) {
            if !block.contains("git init") {
                continue;
            }
            for message in commit_messages(&block) {
                found.push((rel.clone(), message));
            }
        }
    }
    found
}

/// The contents of each ``` fence in `text`.
fn fenced_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            match current.take() {
                Some(body) => blocks.push(body),
                None => current = Some(String::new()),
            }
            continue;
        }
        if let Some(body) = current.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    blocks
}

/// `s` split into shell words, respecting `'…'` and `"…"`.
fn shell_words(s: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c.is_whitespace() => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            None => word.push(c),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// Every `git commit … -m <message>` in `block`, as the message alone.
///
/// The flag is matched as "a short cluster ending in `m`" rather than as `-m`, because every
/// instruction in this repository writes `-qm`: a rule that only knew `-m` would have read
/// none of the four lines it exists for.
///
/// The program and its subcommand are found as the one substring `COMMIT` rather than as two
/// words compared separately, which is `git_spawns`'s rule (#929): the bare literal is
/// forbidden anywhere in this crate's code, and the alternative — an entry in `NOT_A_SPAWN`
/// for a file that really does build repositories — would stop this file being watched for
/// the thing the rule is about.
fn commit_messages(block: &str) -> Vec<String> {
    const COMMIT: &str = "git commit";
    let mut found = Vec::new();
    for statement in block.split(['\n', ';']).flat_map(|l| l.split("&&")) {
        let Some(at) = statement.find(COMMIT) else {
            continue;
        };
        let words = shell_words(&statement[at + COMMIT.len()..]);
        let mut rest = words.iter();
        while let Some(w) = rest.next() {
            let short_m = w.starts_with('-')
                && !w.starts_with("--")
                && w.ends_with('m')
                && w.len() >= 2
                && w[1..].chars().all(|c| c.is_ascii_alphabetic());
            if short_m || w == "--message" {
                if let Some(msg) = rest.next() {
                    found.push(msg.clone());
                }
                break;
            }
        }
    }
    found
}

/// A repository committed with `message`, and whatever `yidam bundle` said on stderr.
///
/// The corpus is a bare `.yidam/corpus/` rather than a copy of an example. What is under
/// test is the *subject line*, and the smallest tree that makes the binary load a domain
/// model is the one that cannot make the answer depend on anything else.
fn stderr_of_bundle_after(message: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path();
    std::fs::create_dir_all(here.join(".yidam/corpus")).unwrap();
    std::fs::write(here.join(".yidam/corpus/.gitkeep"), "").unwrap();
    for args in [
        vec!["init", "-q"],
        vec!["config", "user.email", "example@yidam.test"],
        vec!["config", "user.name", "Example"],
        vec!["add", "-A"],
        vec!["commit", "-q", "-m", message],
    ] {
        common::git::git(here, &args);
    }
    let out = yidam().current_dir(here).arg("bundle").output().unwrap();
    String::from_utf8_lossy(&out.stderr).to_string()
}

/// The phrase `model.rs` prints when a genesis subject names no domain.
const NO_DOMAIN: &str = "names no domain";

/// The fixture can tell the two messages apart.
///
/// Without this, a `bundle` that stopped loading a domain model — or a tempdir the binary
/// declined to read at all — would make the check below pass on every message it is given,
/// which is exactly the failure it was written to catch in the documentation.
#[test]
fn the_genesis_fixture_sees_a_subject_that_names_no_domain() {
    assert!(
        stderr_of_bundle_after("genesis").contains(NO_DOMAIN),
        "`genesis` alone names no domain and the fixture did not notice; every assertion \
         below is passing on nothing"
    );
    assert!(
        !stderr_of_bundle_after("genesis: streamflow").contains(NO_DOMAIN),
        "`genesis: streamflow` does name one and the fixture reported otherwise"
    );
}

/// **A corpus with no git has no genesis commit to blame (#1269).**
///
/// `serve --bundle` unpacks a `.yiz` into scratch, which has no repository, and every pod log
/// opened with a warning telling the operator to fix a commit they do not have. The fixture
/// above proves the binary does warn when a commit exists, so silence here is not the
/// binary declining to load the model.
#[test]
fn a_corpus_with_no_git_gets_no_genesis_warning() {
    let dir = tempfile::tempdir().unwrap();
    let here = dir.path();
    std::fs::create_dir_all(here.join(".yidam/corpus")).unwrap();
    std::fs::write(here.join(".yidam/corpus/.gitkeep"), "").unwrap();
    let out = yidam().current_dir(here).arg("bundle").output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "bundle failed: {stderr}");
    assert!(
        !stderr.contains(NO_DOMAIN),
        "a directory with no git warned about its genesis commit:\n{stderr}"
    );
}

/// **A documented `git init` + commit teaches a genesis subject the binary accepts.**
///
/// Held to the binary, not to a spelling: the message is committed and `bundle` is asked.
#[test]
fn every_documented_genesis_commit_names_a_domain() {
    let documented = documented_genesis_messages();
    assert!(
        documented.len() >= 4,
        "{} documented `git init` + commit instruction(s) found; the scan is not reaching \
         them: {documented:?}",
        documented.len()
    );

    let mut offenders = Vec::new();
    for (rel, message) in &documented {
        if stderr_of_bundle_after(message).contains(NO_DOMAIN) {
            offenders.push(format!("  {rel} — commits {message:?}"));
        }
    }
    assert!(
        offenders.is_empty(),
        "{} documented instruction(s) create a repository whose genesis names no domain:\n{}\
         \n\nA reader following the page gets `[warn] … {NO_DOMAIN}` from `export` and \
         `bundle` afterwards, and the page never mentions it. Write `genesis: <domain>`.",
        offenders.len(),
        offenders.join("\n")
    );
}
