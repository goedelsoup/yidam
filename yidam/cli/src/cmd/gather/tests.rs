//! #476's definition of done, one test per line of it where a line is testable here.

use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::git::fixture;

const GAGE: &str = "class: gage\nproperties:\n  - name: station\n    type: string\n  \
                    - name: peak_cfs\n    type: number\n  - name: state\n    type: string\n";
const QUESTION: &str = "class: question\n";

/// A peer bundle as `tonpa install` leaves it: a manifest with a commit, and a corpus, beside
/// the `bundle.yiz` the lock entry naming it hashes (#1995).
fn peer(
    root: &Path,
    name: &str,
    commit: &str,
    class: &str,
    props: [&str; 2],
    nodes: &[(&str, &str, &str)],
) {
    let mut files = vec![(
        format!("{class}.ont.yml"),
        format!(
            "class: {class}\nproperties:\n  - name: {}\n    type: string\n  - name: {}\n    \
             type: number\n",
            props[0], props[1]
        ),
    )];
    for (file, id, peak) in nodes {
        files.push((
            format!("{class}/{file}.yml"),
            format!(
                "class: {class}\nlabel: {file}\nproperties:\n  {}: \"{id}\"\n  {}: {peak}\n",
                props[0], props[1]
            ),
        ));
    }
    install(root, name, commit, &files);
}

/// A peer bundle as `tonpa install` leaves it, with `files` as its corpus, each path under
/// `corpus/`.
fn install(root: &Path, name: &str, commit: &str, files: &[(String, String)]) {
    let base = format!(".yidam/tonpa/{name}");
    let bundle = format!("{name} at {commit}");
    fixture::write(root, &format!("{base}/bundle.yiz"), &bundle);
    let lock_path = crate::paths::tonpa_lock_path(root);
    let mut lock = crate::deps::load_lock(&lock_path).unwrap();
    // A peer installed again replaces its entry, as `tonpa install` does.
    lock.packages.retain(|p| p.name != name);
    lock.packages.push(crate::deps::LockedPackage {
        name: name.to_string(),
        url: format!("https://peers.invalid/{name}.yiz"),
        sha256: crate::deps::sha256_hex(bundle.as_bytes()),
        commit: Some(commit.to_string()),
        uncommitted: false,
        genesis: None,
        model: None,
        dims: None,
        nodes: None,
        rev: None,
        export: None,
        export_sha256: None,
        roles: Default::default(),
        public_base: None,
    });
    std::fs::write(&lock_path, toml::to_string(&lock).unwrap()).unwrap();
    fixture::write(
        root,
        &format!("{base}/manifest.yml"),
        &format!("commit: \"{commit}\"\n"),
    );
    for (path, body) in files {
        fixture::write(root, &format!("{base}/corpus/{path}"), body);
    }
}

const SPEC: &str = r#"
question = "What peak discharge has each gage recorded?"
query = "gage"
answer = "peak_cfs"
key = "station"
lands_as = "question"

[peers.alpha]
classes = { gage = "station" }
properties = { station = "usgs_id", peak_cfs = "flood_peak" }

[peers.beta]
classes = { gage = "site" }
properties = { station = "id", peak_cfs = "peak" }

[peers.gamma]
classes = { gage = "gauge" }
properties = { station = "gid", peak_cfs = "q_max" }

[peers.delta]
classes = { gage = "gauge" }
properties = { station = "gid", peak_cfs = "q_max" }

[peers.epsilon]
classes = { gage = "gauge" }
properties = { station = "gid" }

[peers.sibling]
classes = { gage = "gage" }
properties = { station = "station", peak_cfs = "peak_cfs" }

[peers.omega]
classes = { gage = "gage" }
properties = { station = "station", peak_cfs = "peak_cfs" }
"#;

/// Three answering peers — two agreeing, one not — plus one of every other outcome.
///
/// Returns the tempdir holding both the repository (`repo/`) and the path dependency's
/// sibling checkout (`sibling/`), which must sit outside it.
fn world() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    fixture::init(&root);
    fixture::write(&root, ".yidam/corpus/gage.ont.yml", GAGE);
    fixture::write(&root, ".yidam/corpus/question.ont.yml", QUESTION);
    fixture::write(
        &root,
        ".yidam/corpus/gage/local.yml",
        "class: gage\nlabel: A local gage\nproperties:\n  station: \"09999999\"\n",
    );
    peer(
        &root,
        "alpha",
        "aaa1111",
        "station",
        ["usgs_id", "flood_peak"],
        &[
            ("little-falls", "01646500", "12000"),
            ("other", "02000000", "800"),
        ],
    );
    peer(
        &root,
        "beta",
        "bbb2222",
        "site",
        ["id", "peak"],
        &[("potomac", "01646500", "12000")],
    );
    peer(
        &root,
        "gamma",
        "ccc3333",
        "gauge",
        ["gid", "q_max"],
        &[("lf", "01646500", "15500")],
    );
    peer(&root, "delta", "ddd4444", "gauge", ["gid", "q_max"], &[]);
    peer(
        &root,
        "epsilon",
        "eee5555",
        "gauge",
        ["gid", "q_max"],
        &[("x", "01646500", "1")],
    );
    peer(
        &root,
        "zeta",
        "fff6666",
        "gauge",
        ["gid", "q_max"],
        &[("z", "01646500", "2")],
    );

    let sibling = dir.path().join("sibling");
    fixture::write(&sibling, ".yidam/corpus/gage.ont.yml", GAGE);
    fixture::write(
        &sibling,
        ".yidam/corpus/gage/s.yml",
        "class: gage\nlabel: s\nproperties:\n  station: \"01646500\"\n  peak_cfs: 99\n",
    );
    fixture::write(
        &root,
        ".yidam/tonpa.toml",
        "[dependencies.sibling]\npath = \"../sibling\"\n",
    );
    fixture::write(&root, ".yidam/gathers/peaks.toml", SPEC);
    fixture::commit(&root, "genesis: seed");
    (dir, root)
}

fn opts(dry_run: bool, force: bool) -> Options {
    Options {
        name: "peaks".into(),
        dry_run,
        force,
        format: crate::report::Format::Text,
    }
}

fn outcomes(r: &GatherReport) -> BTreeMap<String, Outcome> {
    r.peers
        .iter()
        .map(|p| (p.package.clone(), p.outcome))
        .collect()
}

fn show(root: &Path, spec: &str) -> String {
    fixture::git_out(root, &["show", spec])
}

fn landed_node(root: &Path, r: &GatherReport, path: &str) -> crate::parse::CorpusInstance {
    let branch = &r.landed.as_ref().unwrap().branch;
    yidam_core::yaml::from_str::<crate::parse::CorpusInstance>(&show(
        root,
        &format!("{branch}:{path}"),
    ))
    .unwrap()
}

#[test]
fn three_pinned_peers_land_a_question_citing_package_node_commit_and_a_verbatim_span() {
    let (_d, root) = world();
    let r = run(&root, &opts(false, false)).unwrap();
    let landed = r.landed.as_ref().expect("answered peers land a branch");
    assert!(
        landed.branch.starts_with("propose/gather/peaks/"),
        "{}",
        landed.branch
    );

    let node = landed_node(&root, &r, ".yidam/corpus/question/gather-peaks.yml");
    assert!(crate::claims::is_question_node(
        node.label.as_deref().unwrap()
    ));
    let cites = node.cites.unwrap();
    let packages: BTreeSet<_> = cites.iter().filter_map(|c| c.package.clone()).collect();
    assert_eq!(
        packages,
        ["alpha", "beta", "gamma"]
            .map(String::from)
            .into_iter()
            .collect()
    );
    for c in &cites {
        let (package, node, commit, span) = (
            c.package.as_deref().unwrap(),
            c.node.as_deref().unwrap(),
            c.commit.as_deref().unwrap(),
            c.span.as_deref().unwrap(),
        );
        let text =
            std::fs::read_to_string(root.join(format!(".yidam/tonpa/{package}/corpus/{node}.yml")))
                .unwrap();
        assert!(
            text.contains(span),
            "{span:?} is not verbatim in {package}::{node}"
        );
        let pin = crate::deps::read_manifest(&root.join(format!(".yidam/tonpa/{package}")))
            .unwrap()
            .commit
            .unwrap();
        assert_eq!(commit, pin);
    }
    // The gate agrees: every landed citation resolves, is pinned and has not drifted.
    let deps = citations::installed(&root).unwrap();
    for c in &cites {
        assert!(citations::findings(c, &deps).is_empty(), "{c:?}");
    }
}

#[test]
fn a_path_dependency_is_refused_with_the_reason_and_never_read() {
    let (_d, root) = world();
    let r = run(&root, &opts(true, false)).unwrap();
    let sibling = r.peers.iter().find(|p| p.package == "sibling").unwrap();
    assert_eq!(sibling.outcome, Outcome::Refused);
    assert!(sibling
        .reason
        .as_deref()
        .unwrap()
        .contains("path dependency"));
    assert_eq!((sibling.matched, sibling.asked.as_deref()), (0, None));
    assert!(r.cites.iter().all(|c| c.package != "sibling"));
}

/// `name`, installed by [`peer`], made a pinned path as `tonpa add ../<name>@<commit>` leaves
/// one (#1466): declared with `path` and `rev`, locked by the digest of the copy written under
/// `.yidam/tonpa/<name>/`, with no `bundle.yiz` beside it.
fn pin_path(root: &Path, name: &str) {
    let base = root.join(format!(".yidam/tonpa/{name}"));
    std::fs::remove_file(base.join("bundle.yiz")).unwrap();
    let lock_path = crate::paths::tonpa_lock_path(root);
    let mut lock = crate::deps::load_lock(&lock_path).unwrap();
    let entry = lock.packages.iter_mut().find(|p| p.name == name).unwrap();
    let commit = entry.commit.clone().unwrap();
    entry.url = format!("../{name}");
    entry.sha256 = crate::deps::corpus_digest(&base.join("corpus")).unwrap();
    entry.rev = Some(commit.clone());
    std::fs::write(&lock_path, toml::to_string(&lock).unwrap()).unwrap();
    let config = crate::paths::tonpa_config_path(root);
    let mut toml = std::fs::read_to_string(&config).unwrap();
    use std::fmt::Write as _;
    writeln!(
        toml,
        "\n[dependencies.{name}]\npath = \"../{name}\"\nrev = \"{commit}\""
    )
    .unwrap();
    std::fs::write(&config, toml).unwrap();
    fixture::commit(root, "tonpa: pin a path");
}

/// #2153: a pinned path is installed and locked, so it is asked from its copy and cited at
/// the lock's commit, not refused as a working tree.
#[test]
fn a_pinned_path_is_asked_from_its_copy_and_cited_at_its_commit() {
    let (_d, root) = world();
    pin_path(&root, "alpha");
    let r = run(&root, &opts(false, false)).unwrap();
    assert_eq!(outcomes(&r)["alpha"], Outcome::Answered, "{:?}", r.peers);
    let alpha: Vec<_> = r.cites.iter().filter(|c| c.package == "alpha").collect();
    assert!(!alpha.is_empty());
    assert!(alpha.iter().all(|c| c.commit == "aaa1111"), "{alpha:?}");
    // The live path beside it is still refused.
    assert_eq!(outcomes(&r)["sibling"], Outcome::Refused);
}

#[test]
fn a_pinned_path_whose_copy_is_not_the_locked_one_is_refused() {
    let (_d, root) = world();
    pin_path(&root, "alpha");
    fixture::write(
        &root,
        ".yidam/tonpa/alpha/corpus/station/little-falls.yml",
        "class: station\nlabel: edited\nproperties:\n  usgs_id: \"01646500\"\n  flood_peak: 1\n",
    );
    fixture::commit(&root, "tonpa: edit the copy by hand");
    let r = run(&root, &opts(true, false)).unwrap();
    let alpha = r.peers.iter().find(|p| p.package == "alpha").unwrap();
    assert_eq!(alpha.outcome, Outcome::Refused);
    assert!(
        alpha.reason.as_deref().unwrap().contains("tonpa install"),
        "{alpha:?}"
    );
}

/// A cluster asker fetches its peer by the lock's url, and a pinned path's url is a sibling
/// checkout no pod has.
#[test]
fn a_cluster_refuses_a_pinned_path_before_planning_an_ask() {
    let (_d, root) = world();
    pin_path(&root, "alpha");
    let (peers, asks) = plan_at(&root, "peaks").unwrap();
    assert!(asks.iter().all(|a| a.peer != "alpha"));
    let alpha = peers.iter().find(|p| p.package == "alpha").unwrap();
    assert_eq!(alpha.outcome, Outcome::Refused);
    assert!(alpha.reason.as_deref().unwrap().contains("pinned path"));
}

#[test]
fn every_peer_is_reported_including_the_ones_that_said_nothing() {
    let (_d, root) = world();
    let r = run(&root, &opts(false, false)).unwrap();
    let expected: BTreeMap<String, Outcome> = [
        ("alpha", Outcome::Answered),
        ("beta", Outcome::Answered),
        ("delta", Outcome::Empty),
        ("epsilon", Outcome::Unaligned),
        ("gamma", Outcome::Answered),
        ("omega", Outcome::Missing),
        ("sibling", Outcome::Refused),
        ("zeta", Outcome::Undeclared),
    ]
    .into_iter()
    .map(|(n, o)| (n.to_string(), o))
    .collect();
    assert_eq!(outcomes(&r), expected);
    let epsilon = r.peers.iter().find(|p| p.package == "epsilon").unwrap();
    assert!(
        epsilon.reason.as_deref().unwrap().contains("peak_cfs"),
        "{epsilon:?}"
    );

    // And the landed node says so itself, so a reader of the corpus alone sees the absences.
    let node = landed_node(&root, &r, ".yidam/corpus/question/gather-peaks.yml");
    let description = node.description.unwrap();
    for (name, outcome) in &expected {
        assert!(
            description.contains(&format!("{name}: {}", outcome.as_str())),
            "{name} is missing from:\n{description}"
        );
    }
}

#[test]
fn a_class_the_peer_does_not_declare_is_unaligned_not_matched_by_name() {
    let (_d, root) = world();
    let spec = SPEC.replace(
        "[peers.delta]\nclasses = { gage = \"gauge\" }",
        "[peers.delta]\nclasses = { gage = \"gage\" }",
    );
    fixture::write(&root, ".yidam/gathers/peaks.toml", &spec);
    fixture::commit(&root, "configure: delta");
    let r = run(&root, &opts(true, false)).unwrap();
    let delta = r.peers.iter().find(|p| p.package == "delta").unwrap();
    assert_eq!(delta.outcome, Outcome::Unaligned);
    assert!(delta
        .reason
        .as_deref()
        .unwrap()
        .contains("declares no class `gage`"));
}

#[test]
fn peers_that_disagree_land_a_question_and_no_resolution() {
    let (_d, root) = world();
    let r = run(&root, &opts(false, false)).unwrap();
    assert_eq!(r.disagreements.len(), 1, "{:?}", r.disagreements);
    let d = &r.disagreements[0];
    assert_eq!(d.key, "01646500");
    let spans: BTreeSet<_> = d
        .answers
        .iter()
        .map(|c| (c.package.as_str(), c.span.as_str()))
        .collect();
    assert_eq!(
        spans,
        [
            ("alpha", "flood_peak: 12000"),
            ("beta", "peak: 12000"),
            ("gamma", "q_max: 15500"),
        ]
        .into_iter()
        .collect()
    );

    let node = landed_node(
        &root,
        &r,
        ".yidam/corpus/question/gather-peaks-01646500.yml",
    );
    assert!(crate::claims::is_question_node(
        node.label.as_deref().unwrap()
    ));
    // No resolution: nothing tags, picks or records a value of its own.
    assert!(node.properties.is_none());
    assert!(node.cites.unwrap().iter().all(|c| c.tag.is_none()));

    // Agreeing peers alone are not a disagreement.
    let spec = SPEC.replace(
        "[peers.gamma]\nclasses = { gage = \"gauge\" }",
        "[peers.gamma]\nclasses = {}",
    );
    fixture::write(&root, ".yidam/gathers/peaks.toml", &spec);
    fixture::commit(&root, "configure: drop gamma");
    let r = run(&root, &opts(true, false)).unwrap();
    assert!(r.disagreements.is_empty(), "{:?}", r.disagreements);
}

#[test]
fn nothing_is_imported_and_no_link_leaves_the_corpus() {
    let (_d, root) = world();
    let r = run(&root, &opts(false, false)).unwrap();
    let branch = &r.landed.as_ref().unwrap().branch;
    let changed = fixture::git_out(
        &root,
        &["diff", "--name-status", &format!("HEAD..{branch}")],
    );
    let (receipts, lines): (Vec<&str>, Vec<&str>) = changed
        .lines()
        .partition(|l| l.contains("\t.yidam/runs/gather/peaks/"));
    assert_eq!(lines.len(), 2, "{changed}");
    // One receipt per peer that was asked and answered or said nothing — and none for a peer
    // that was never asked, so a receipt is never evidence of a question nobody put.
    let receipts: Vec<&str> = receipts
        .iter()
        .map(|l| l.split_once('\t').unwrap().1)
        .collect();
    assert_eq!(
        receipts,
        [
            ".yidam/runs/gather/peaks/alpha.yml",
            ".yidam/runs/gather/peaks/beta.yml",
            ".yidam/runs/gather/peaks/delta.yml",
            ".yidam/runs/gather/peaks/gamma.yml",
        ],
        "{changed}"
    );
    for line in lines {
        let (status, path) = line.split_once('\t').unwrap();
        assert_eq!(status, "A", "only new question nodes: {line}");
        assert!(
            path.starts_with(".yidam/corpus/question/gather-peaks"),
            "{line}"
        );
        let node = yidam_core::yaml::from_str::<crate::parse::CorpusInstance>(&show(
            &root,
            &format!("{branch}:{path}"),
        ))
        .unwrap();
        assert!(node.links.is_none(), "{path} adds a links: entry");
    }
    // Every commit is an `open:` — the one epistemic verb that asserts nothing but a question.
    let subjects = fixture::git_out(&root, &["log", "--format=%s", &format!("HEAD..{branch}")]);
    assert!(
        subjects.lines().all(|s| s.starts_with("open: ? ")),
        "{subjects}"
    );
    // And the working tree was not touched.
    assert_eq!(fixture::git_out(&root, &["status", "--porcelain"]), "");
}

#[test]
fn a_repeat_gather_over_unchanged_peers_writes_nothing() {
    let (_d, root) = world();
    let first = run(&root, &opts(false, false)).unwrap();
    let branch = first.landed.as_ref().unwrap().branch.clone();
    let tip = fixture::git_out(&root, &["rev-parse", &branch]);

    let again = run(&root, &opts(false, false)).unwrap();
    let landed = again.landed.unwrap();
    assert!(landed.unchanged);
    assert!(landed.commits.is_empty());
    assert_eq!(fixture::git_out(&root, &["rev-parse", &branch]), tip);
}

#[test]
fn a_moved_peer_is_refused_over_an_existing_branch_unless_forced() {
    let (_d, root) = world();
    run(&root, &opts(false, false)).unwrap();
    // Refused on the *same* HEAD: amend the bundle commit away and back is not possible, so
    // move the peer in the working tree of a new commit and point the old branch name at it.
    let (_, short) = write::head(&root).unwrap();
    let old = branch_for("peaks", &short);
    peer(
        &root,
        "gamma",
        "ccc4444",
        "gauge",
        ["gid", "q_max"],
        &[("lf", "01646500", "16000")],
    );
    fixture::commit(&root, "tonpa: gamma moved");
    let (_, now) = write::head(&root).unwrap();
    fixture::git(&root, &["branch", &branch_for("peaks", &now), &old]);

    let err = run(&root, &opts(false, false)).unwrap_err().to_string();
    assert!(err.contains("holds a different answer"), "{err}");
    let r = run(&root, &opts(false, true)).unwrap();
    let node = landed_node(&root, &r, ".yidam/corpus/question/gather-peaks.yml");
    assert!(node
        .cites
        .unwrap()
        .iter()
        .any(|c| c.commit.as_deref() == Some("ccc4444")));
}

#[test]
fn a_bundle_that_is_not_the_locked_one_is_refused() {
    let (_d, root) = world();
    fixture::write(
        &root,
        ".yidam/tonpa/beta/bundle.yiz",
        "not the locked bytes",
    );
    fixture::write(
        &root,
        ".yidam/tonpa/tonpa.lock",
        "[[package]]\nname = \"beta\"\nurl = \"https://example.invalid/beta.yiz\"\nsha256 = \"00\"\n",
    );
    fixture::commit(&root, "tonpa: lock");
    let r = run(&root, &opts(true, false)).unwrap();
    assert_eq!(outcomes(&r)["beta"], Outcome::Refused);
}

/// #3292: on a cluster the plan refuses, so no pod is started to ask a peer, and the gathering
/// pod refuses for itself. A receipt of a peer nobody asks stops nothing.
#[test]
fn a_cluster_stops_on_a_receipt_a_later_yidam_wrote() {
    let (_d, root) = world();
    let (_, asks) = plan_at(&root, "peaks").unwrap();
    let peer = &asks[0].peer;
    let put = |peer: &str, format: u32| {
        let rel = Receipt::path(&receipt_step("peaks", peer));
        fixture::write(&root, &rel, &format!("format_version: {format}\n"));
        fixture::commit(&root, "open: a receipt");
    };
    put("nobody", 4);
    assert!(plan_at(&root, "peaks").is_ok());
    put(peer, 4);
    let input = crate::git::fixture::git_out(&root, &["rev-parse", "HEAD"]);
    for err in [
        plan_at(&root, "peaks").map(|_| ()).unwrap_err(),
        gather_at(&root, "peaks", &input, BTreeMap::new())
            .map(|_| ())
            .unwrap_err(),
    ] {
        let err = format!("{err:#}");
        assert!(err.contains("no peer was asked"), "{err}");
        assert!(err.contains(&format!("{peer}.yml is in format 4")), "{err}");
        assert!(!err.contains("nobody"), "{err}");
    }
}

/// An asker from a later release costs its own peer, and no other (#3283).
#[test]
fn a_later_askers_record_refuses_that_peer_alone() {
    let (_d, root) = world();
    let (peers, asks) = plan_at(&root, "peaks").unwrap();
    let mut records: BTreeMap<String, Asked> = asks
        .iter()
        .map(|ask| (ask.peer.clone(), answer(&root, ask, None)))
        .collect();
    let outcomes = |records: &BTreeMap<String, Asked>| -> BTreeMap<String, PeerReport> {
        settle(peers.clone(), &asks, records.clone())
            .peers
            .into_iter()
            .map(|p| (p.package.clone(), p))
            .collect()
    };
    let before = outcomes(&records);
    let later = "alpha";
    assert_ne!(before[later].outcome, Outcome::Refused);

    records.get_mut(later).unwrap().format_version = ASKED_VERSION + 1;
    for (peer, report) in outcomes(&records) {
        if peer == later {
            assert_eq!(report.outcome, Outcome::Refused);
            let why = report.reason.unwrap();
            assert!(why.contains("is format_version 2"), "{why}");
        } else {
            assert_eq!(report.outcome, before[&peer].outcome, "{peer}");
        }
    }
}

/// A lock that does not parse is refused, not planned as no lock (#1657): on a cluster the
/// roll call is the lock's packages, and locally every peer would read as unlocked.
#[test]
fn a_tonpa_lock_that_does_not_parse_is_refused_in_both_modes() {
    let (_d, root) = world();
    assert!(run(&root, &opts(true, false)).is_ok(), "control");
    assert!(plan_at(&root, "peaks").is_ok(), "control");

    fixture::write(
        &root,
        ".yidam/tonpa/tonpa.lock",
        "[[package\nname = \"beta\"\n",
    );
    fixture::commit(&root, "tonpa: lock");
    for err in [
        run(&root, &opts(true, false)).map(|_| ()).unwrap_err(),
        plan_at(&root, "peaks").map(|_| ()).unwrap_err(),
    ] {
        let err = format!("{err:#}");
        assert!(
            err.contains("tonpa.lock") && err.contains("line 1, column "),
            "{err}"
        );
    }
}

#[test]
fn a_dry_run_asks_everyone_and_writes_no_ref() {
    let (_d, root) = world();
    let r = run(&root, &opts(true, false)).unwrap();
    assert!(r.landed.is_none());
    assert_eq!(r.cites.len(), 4);
    let refs = fixture::git_out(&root, &["for-each-ref", "refs/heads/propose"]);
    assert_eq!(refs, "");
}

#[test]
fn a_spec_the_local_corpus_cannot_ask_is_refused_before_any_peer_is_read() {
    let (_d, root) = world();
    for (from, to, says) in [
        (
            "query = \"gage\"",
            "query = \"gage -rel-> *\"",
            "names a class at every step",
        ),
        (
            "query = \"gage\"",
            "query = 'gage~\"floods\"'",
            "takes no `~\"…\"` anchor",
        ),
        (
            "query = \"gage\"",
            "query = \"widget\"",
            "not a question this corpus can ask",
        ),
        (
            "answer = \"peak_cfs\"",
            "answer = \"flow\"",
            "is not a property",
        ),
        (
            "lands_as = \"question\"",
            "lands_as = \"note\"",
            "not a class this corpus declares",
        ),
    ] {
        fixture::write(&root, ".yidam/gathers/peaks.toml", &SPEC.replace(from, to));
        fixture::commit(&root, "configure: break");
        let err = format!("{:#}", run(&root, &opts(true, false)).unwrap_err());
        assert!(err.contains(says), "{to}: {err}");
    }
}

#[test]
fn an_uncommitted_corpus_is_refused() {
    let (_d, root) = world();
    fixture::write(&root, ".yidam/corpus/gage/new.yml", "class: gage\n");
    assert!(run(&root, &opts(true, false)).is_err());
}

#[test]
fn a_span_is_quoted_only_when_it_is_verbatim() {
    let text = "class: x\nproperties:\n  gid: \"01646500\"\n  q_max: 15500\n";
    assert_eq!(
        quote(text, "q_max", "15500").as_deref(),
        Some("q_max: 15500")
    );
    // The quoted form keeps `gid: 01646500` out of the text; the bare value is still there.
    assert_eq!(quote(text, "gid", "01646500").as_deref(), Some("01646500"));
    assert_eq!(quote(text, "q_max", "16000"), None);
}

/// A local peer asked beside a `tonpa.lock` that does not load refuses, and its refusal is the
/// lock's own error (#1995), not "not installed": read as no dependencies, every peer would
/// answer as though it had never been fetched.
#[test]
fn a_peer_asked_beside_a_lock_that_does_not_load_refuses_with_the_locks_error() {
    let (_d, root) = world();
    let (_, asks) = plan_at(&root, "peaks").unwrap();
    let ask = asks.iter().find(|a| a.peer == "beta").unwrap();
    let control = answer(&root, ask, None);
    assert_eq!(control.report.outcome, Outcome::Answered, "control");

    fixture::write(&root, ".yidam/tonpa/tonpa.lock", "[[package]\nname = \n");
    let asked = answer(&root, ask, None);
    assert_eq!(asked.report.outcome, Outcome::Refused);
    let reason = asked.report.reason.unwrap_or_default();
    assert!(
        reason.contains("tonpa.lock") && reason.contains("line 1, column "),
        "{reason}"
    );
}

/// A value only a finding record holds is not the peer's to be quoted (#2360): the record's
/// `detail` is a sentence about the node, and a span chosen from it would cite the gate.
#[test]
fn a_value_only_a_finding_record_holds_is_not_quoted() {
    let bare = "class: gage\nlabel: Canyon\nproperties:\n  station: Canyon Ferry\n";
    let carried =
        crate::findings::fixture::carrying(bare, "the peak_cfs: 41200 figure is disputed");
    assert_eq!(quote(&carried, "peak_cfs", "41200"), None);
    assert_eq!(
        quote(&carried, "station", "Canyon Ferry").as_deref(),
        Some("station: Canyon Ferry"),
        "and the node's own text still is"
    );
}

/// A peer's maps are read from its table, and a query each cannot put is unaligned with the
/// reason a gather gave before the maps were shared with `intersect` (#2351).
#[test]
fn a_peer_query_is_translated_through_the_shared_maps_and_says_what_is_missing() {
    let spec: Spec = toml::from_str(SPEC).unwrap();
    let ask = |peer: &str, query: &str| {
        let q = lang::parse(query).unwrap();
        translate(&q, &spec.peers[peer].maps(), &spec)
    };

    let asked = ask("alpha", "gage[peak_cfs>10]").unwrap();
    let [(q, asking)] = asked.as_slice() else {
        panic!("one class asks one query: {asked:?}")
    };
    assert_eq!(super::show(q), "station[flood_peak>10]");
    assert_eq!(
        asking,
        &Asking {
            query: "station[flood_peak>10]".into(),
            class: "station".into(),
            answer: "flood_peak".into(),
            key: Some("usgs_id".into()),
        }
    );

    for (peer, query, says) in [
        ("alpha", "basin", "no class corresponds to `basin`"),
        (
            "alpha",
            "gage[state=\"OH\"]",
            "no property corresponds to `state`",
        ),
        (
            "alpha",
            "gage[#feeds>0,state=\"OH\"]",
            "no relationship corresponds to `feeds`, which `#feeds>0` counts",
        ),
        ("epsilon", "gage", "no property corresponds to `peak_cfs`"),
    ] {
        assert_eq!(ask(peer, query).unwrap_err(), says, "{peer}: {query}");
    }
}

// ── a peer's maps as a seat's (RFC-0086 §9, #2352) ────────────────────────────────

const PAPER: &str = "class: paper\nproperties:\n  - name: id\n    type: string\n  - name: \
                     title\n    type: string\nedges:\n  - relationship: reviewed_by\n    \
                     target: reviewer\n    direction: out\n";
const REVIEWER: &str = "class: reviewer\nproperties:\n  - name: name\n    type: string\n";

/// `harbor` writes the link from the paper, `ridgeline` from the referee and keeps two kinds
/// of paper, and `tidewater` keeps no reviewers.
const VENUES: &str = r#"
answer = "title"
key = "id"
lands_as = "question"

[peers.harbor]
classes = { paper = "submission", reviewer = "pc-member" }
properties = { id = "sid", title = "title", name = "name" }
relationships = { reviewed_by = { relationship = "reviewed-by", direction = "same" } }

[peers.ridgeline]
classes = { paper = ["main-track-paper", "position-paper"], reviewer = "referee" }
relationships = { reviewed_by = { relationship = "reviews", direction = "reversed" } }

[peers.ridgeline.properties.paper.main-track-paper]
id = "pid"
title = "name"

[peers.ridgeline.properties.paper.position-paper]
id = "pid"
title = "heading"

[peers.ridgeline.properties.reviewer.referee]
name = "name"

[peers.tidewater]
classes = { paper = "submission" }
properties = { id = "sid", title = "title" }
"#;

fn string_props(class: &str, props: &[&str], edges: &str) -> String {
    let mut out = format!("class: {class}\nproperties:\n");
    for p in props {
        let _ = write!(out, "  - name: {p}\n    type: string\n");
    }
    out + edges
}

fn node(class: &str, props: &[(&str, &str)], links: &[(&str, &str)]) -> String {
    let mut out = format!("class: {class}\nlabel: {class}\nproperties:\n");
    for (k, v) in props {
        let _ = writeln!(out, "  {k}: \"{v}\"");
    }
    if !links.is_empty() {
        out.push_str("links:\n");
        for (rel, target) in links {
            let _ = write!(
                out,
                "  - target: ../{target}.yml\n    relationship: {rel}\n"
            );
        }
    }
    out
}

fn files(list: &[(&str, String)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(p, b)| (p.to_string(), b.clone()))
        .collect()
}

fn venues() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    fixture::init(&root);
    fixture::write(&root, ".yidam/corpus/paper.ont.yml", PAPER);
    fixture::write(&root, ".yidam/corpus/reviewer.ont.yml", REVIEWER);
    fixture::write(&root, ".yidam/corpus/question.ont.yml", QUESTION);
    fixture::write(&root, ".yidam/tonpa.toml", "");

    let by = "edges:\n  - relationship: reviewed-by\n    target: pc-member\n    direction: out\n";
    install(
        &root,
        "harbor",
        "aaa1111",
        &files(&[
            (
                "submission.ont.yml",
                string_props("submission", &["sid", "title"], by),
            ),
            (
                "pc-member.ont.yml",
                string_props("pc-member", &["name"], ""),
            ),
            (
                "pc-member/ann.yml",
                node("pc-member", &[("name", "Ann")], &[]),
            ),
            (
                "pc-member/bo.yml",
                node("pc-member", &[("name", "Bo")], &[]),
            ),
            (
                "pc-member/cy.yml",
                node("pc-member", &[("name", "Cy")], &[]),
            ),
            (
                "submission/tides.yml",
                node(
                    "submission",
                    &[("sid", "H1"), ("title", "Tides")],
                    &[
                        ("reviewed-by", "pc-member/ann"),
                        ("reviewed-by", "pc-member/bo"),
                    ],
                ),
            ),
            (
                "submission/shoals.yml",
                node(
                    "submission",
                    &[("sid", "H2"), ("title", "Shoals")],
                    &[
                        ("reviewed-by", "pc-member/ann"),
                        ("reviewed-by", "pc-member/bo"),
                        ("reviewed-by", "pc-member/cy"),
                    ],
                ),
            ),
        ]),
    );

    let reviews = "edges:\n  - relationship: reviews\n    target: main-track-paper\n    \
                   direction: out\n  - relationship: reviews\n    target: position-paper\n    \
                   direction: out\n";
    let referee = |name: &str, papers: &[&str]| {
        let links: Vec<(&str, &str)> = papers.iter().map(|p| ("reviews", *p)).collect();
        node("referee", &[("name", name)], &links)
    };
    install(
        &root,
        "ridgeline",
        "bbb2222",
        &files(&[
            (
                "main-track-paper.ont.yml",
                string_props("main-track-paper", &["pid", "name"], ""),
            ),
            (
                "position-paper.ont.yml",
                string_props("position-paper", &["pid", "heading"], ""),
            ),
            (
                "referee.ont.yml",
                string_props("referee", &["name"], reviews),
            ),
            (
                "main-track-paper/currents.yml",
                node(
                    "main-track-paper",
                    &[("pid", "R1"), ("name", "Currents")],
                    &[],
                ),
            ),
            (
                "main-track-paper/swells.yml",
                node(
                    "main-track-paper",
                    &[("pid", "R2"), ("name", "Swells")],
                    &[],
                ),
            ),
            (
                "position-paper/eddies.yml",
                node(
                    "position-paper",
                    &[("pid", "R3"), ("heading", "Eddies")],
                    &[],
                ),
            ),
            (
                "referee/di.yml",
                referee(
                    "Di",
                    &[
                        "main-track-paper/currents",
                        "main-track-paper/swells",
                        "position-paper/eddies",
                    ],
                ),
            ),
            (
                "referee/ed.yml",
                referee(
                    "Ed",
                    &["main-track-paper/currents", "main-track-paper/swells"],
                ),
            ),
            (
                "referee/flo.yml",
                referee("Flo", &["main-track-paper/currents"]),
            ),
        ]),
    );

    install(
        &root,
        "tidewater",
        "ccc3333",
        &files(&[
            (
                "submission.ont.yml",
                string_props("submission", &["sid", "title"], ""),
            ),
            (
                "submission/neap.yml",
                node("submission", &[("sid", "T1"), ("title", "Neap")], &[]),
            ),
        ]),
    );

    fixture::write(
        &root,
        ".yidam/gathers/thin.toml",
        &format!(
            "question = \"Which papers have fewer than three reviewers?\"\nquery = \
             \"paper[#reviewed_by<3]\"\n{VENUES}"
        ),
    );
    fixture::write(
        &root,
        ".yidam/gathers/panel.toml",
        &format!(
            "question = \"Who reviewed each paper?\"\nquery = \"paper -reviewed_by-> \
             reviewer\"\n{}",
            VENUES
                .replace("answer = \"title\"", "answer = \"name\"")
                .replace("key = \"id\"\n", "")
        ),
    );
    fixture::commit(&root, "genesis: seed");
    (dir, root)
}

fn gather_dry(root: &Path, name: &str) -> GatherReport {
    let opts = Options {
        name: name.into(),
        dry_run: true,
        force: false,
        format: crate::report::Format::Text,
    };
    run(root, &opts).unwrap()
}

fn peer_report<'a>(r: &'a GatherReport, package: &str) -> &'a PeerReport {
    r.peers.iter().find(|p| p.package == package).unwrap()
}

/// #2352's first line: a count over a relationship two peers spell differently, one of them
/// from the other end, lands one question citing both. `ridgeline`'s two kinds of paper are
/// both asked, each with its own name for the title.
#[test]
fn a_count_over_a_relationship_two_peers_spell_differently_lands_one_question_citing_both() {
    let (_d, root) = venues();
    let opts = Options {
        name: "thin".into(),
        dry_run: false,
        force: false,
        format: crate::report::Format::Text,
    };
    let r = run(&root, &opts).unwrap();

    let harbor = peer_report(&r, "harbor");
    assert_eq!(harbor.outcome, Outcome::Answered, "{harbor:?}");
    assert_eq!(harbor.asked.as_deref(), Some("submission[#reviewed-by<3]"));
    let ridgeline = peer_report(&r, "ridgeline");
    assert_eq!(ridgeline.outcome, Outcome::Answered, "{ridgeline:?}");
    assert_eq!(
        ridgeline.asked.as_deref(),
        Some("main-track-paper[#^reviews<3]; position-paper[#^reviews<3]")
    );
    assert_eq!((ridgeline.matched, ridgeline.cited), (2, 2));
    let tidewater = peer_report(&r, "tidewater");
    assert_eq!(tidewater.outcome, Outcome::Unaligned);
    assert_eq!(
        tidewater.reason.as_deref(),
        Some("no relationship corresponds to `reviewed_by`, which `#reviewed_by<3` counts")
    );

    let spans: Vec<(&str, &str)> = r
        .cites
        .iter()
        .map(|c| (c.package.as_str(), c.span.as_str()))
        .collect();
    assert_eq!(
        spans,
        [
            ("harbor", "Tides"),
            ("ridgeline", "Swells"),
            ("ridgeline", "Eddies"),
        ]
    );
    assert!(r.disagreements.is_empty(), "{:?}", r.disagreements);
    let landed = r.landed.as_ref().unwrap();
    assert_eq!(landed.nodes.len(), 1, "{landed:?}");
    let q = landed_node(&root, &r, &landed.nodes[0]);
    let cited: BTreeSet<String> = q
        .cites
        .unwrap()
        .iter()
        .filter_map(|c| c.package.clone())
        .collect();
    assert_eq!(cited, BTreeSet::from(["harbor".into(), "ridgeline".into()]));
}

/// #2352's second line: a hop is asked of a peer that binds its relationship, the reversed one
/// walked from the other end, and a peer that binds none is unaligned.
#[test]
fn a_hop_is_asked_of_a_peer_that_binds_it_and_a_peer_that_does_not_is_unaligned() {
    let (_d, root) = venues();
    let r = gather_dry(&root, "panel");
    let harbor = peer_report(&r, "harbor");
    assert_eq!(harbor.outcome, Outcome::Answered, "{harbor:?}");
    assert_eq!(
        harbor.asked.as_deref(),
        Some("submission -reviewed-by-> pc-member")
    );
    let ridgeline = peer_report(&r, "ridgeline");
    assert_eq!(ridgeline.outcome, Outcome::Answered, "{ridgeline:?}");
    assert_eq!(
        ridgeline.asked.as_deref(),
        Some("main-track-paper <-reviews- referee; position-paper <-reviews- referee")
    );
    let tidewater = peer_report(&r, "tidewater");
    assert_eq!(tidewater.outcome, Outcome::Unaligned);
    assert_eq!(
        tidewater.reason.as_deref(),
        Some("no class corresponds to `reviewer`")
    );
    let names: BTreeSet<(&str, &str)> = r
        .cites
        .iter()
        .map(|c| (c.package.as_str(), c.span.as_str()))
        .collect();
    assert_eq!(
        names,
        BTreeSet::from([
            ("harbor", "Ann"),
            ("harbor", "Bo"),
            ("harbor", "Cy"),
            ("ridgeline", "Di"),
            ("ridgeline", "Ed"),
            ("ridgeline", "Flo"),
        ])
    );
}

/// A peer whose maps give the class and not the relationship a hop names is unaligned with
/// the relationship's name, the outcome a missing class has.
#[test]
fn a_hop_over_a_relationship_the_maps_do_not_bind_names_it() {
    let (_d, root) = venues();
    let mut spec = std::fs::read_to_string(root.join(".yidam/gathers/panel.toml")).unwrap();
    spec = spec.replace(
        "[peers.tidewater]\nclasses = { paper = \"submission\" }",
        "[peers.tidewater]\nclasses = { paper = \"submission\", reviewer = \"submission\" }",
    );
    fixture::write(&root, ".yidam/gathers/panel.toml", &spec);
    fixture::commit(&root, "configure: tidewater");
    let r = gather_dry(&root, "panel");
    assert_eq!(
        peer_report(&r, "tidewater").reason.as_deref(),
        Some("no relationship corresponds to `reviewed_by`")
    );
}

/// The reason names the filter, and not a relationship that does correspond.
#[test]
fn a_filter_on_a_hop_is_unaligned_by_name() {
    let spec: Spec =
        toml::from_str(&format!("question = \"q\"\nquery = \"paper\"\n{VENUES}")).unwrap();
    let hop = |filter: &str| {
        let q = lang::parse(&format!("paper -reviewed_by{filter}-> reviewer")).unwrap();
        translate(&q, &spec.peers["harbor"].maps(), &spec)
    };
    let err = hop("[round=first]").unwrap_err();
    assert!(
        err.contains("no correspondence carries a link qualifier"),
        "{err}"
    );
    assert!(err.contains("`round=first`"), "{err}");
    let plain = hop("").err().unwrap_or_default();
    assert!(!plain.contains("link qualifier"), "{plain}");
}

/// The answer is read where the query lands, so a class there with no answer bound makes the
/// whole peer unaligned rather than asking it the classes that have one.
#[test]
fn a_class_the_query_lands_on_with_no_answer_bound_makes_the_peer_unaligned() {
    let spec: Spec = toml::from_str(&format!(
        "question = \"q\"\nquery = \"paper\"\n{}",
        VENUES.replace("title = \"heading\"\n", "")
    ))
    .unwrap();
    let q = lang::parse("paper").unwrap();
    let err = translate(&q, &spec.peers["ridgeline"].maps(), &spec).unwrap_err();
    assert_eq!(
        err,
        "no property of `position-paper` corresponds to `title`"
    );
}

/// A peer table is written flat or per pair of classes, and one that says something no pair
/// can hold is refused when the gather is read, naming the peer.
#[test]
fn a_peer_table_that_cannot_be_read_as_maps_is_refused_naming_the_peer() {
    let (_d, root) = venues();
    let thin = std::fs::read_to_string(root.join(".yidam/gathers/thin.toml")).unwrap();
    for (from, to, says) in [
        (
            "classes = { paper = \"submission\" }\n",
            "classes = { paper = [] }\n",
            "`[peers.tidewater]`: `classes.paper` is an empty list",
        ),
        (
            "[peers.ridgeline.properties.reviewer.referee]",
            "[peers.ridgeline.properties.reviewer.critic]",
            "`[peers.ridgeline]`: `properties.reviewer.critic` names a class",
        ),
        (
            "[peers.ridgeline.properties.reviewer.referee]",
            "[peers.ridgeline.properties.venue.referee]",
            "`properties.venue` is per pair of classes, and `classes` gives no `venue`",
        ),
    ] {
        assert!(thin.contains(from), "{from}");
        fixture::write(&root, ".yidam/gathers/thin.toml", &thin.replace(from, to));
        fixture::commit(&root, "configure: break");
        let err = format!(
            "{:#}",
            run(
                &root,
                &Options {
                    name: "thin".into(),
                    dry_run: true,
                    force: false,
                    format: crate::report::Format::Text,
                }
            )
            .unwrap_err()
        );
        assert!(err.contains(says), "{to}: {err}");
    }

    let mixed: Correspondence = toml::from_str(
        "classes = { a = \"b\" }\nproperties = { x = \"y\", a = { b = { p = \"q\" } } }\n",
    )
    .unwrap();
    assert!(mixed.problem().unwrap().contains("write it one way"));
}

/// A peer with one class per local class, written flat, plans the ask it planned before the
/// maps could say more: nothing in `also`, and nothing new in what is serialized.
#[test]
fn a_flat_peer_plans_the_ask_it_planned_before() {
    let (_d, root) = world();
    let (_, asks) = plan_at(&root, "peaks").unwrap();
    for ask in &asks {
        assert!(ask.also.is_empty(), "{ask:?}");
        let json = serde_json::to_value(ask).unwrap();
        assert!(json.get("also").is_none(), "{json}");
    }
}

// ── one file per disagreement (#3315) ─────────────────────────────────────────

/// Two peers that give every one of `keys` a different answer.
fn disagreeing(keys: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir_all(&root).unwrap();
    fixture::init(&root);
    fixture::write(&root, ".yidam/corpus/gage.ont.yml", GAGE);
    fixture::write(&root, ".yidam/corpus/question.ont.yml", QUESTION);
    two_peers(&root, "aaa1111", "1", keys);
    gather_spec(&root, "peaks");
    fixture::commit(&root, "genesis: seed");
    (dir, root)
}

/// `alpha` at `commit`, answering `peak` for each of `keys`, beside a `beta` that answers 2.
fn two_peers(root: &Path, commit: &str, peak: &str, keys: &[&str]) {
    let files: Vec<String> = (0..keys.len()).map(|i| format!("s{i}")).collect();
    for (name, commit, peak) in [("alpha", commit, peak), ("beta", "bbb2222", "2")] {
        let nodes: Vec<_> = files
            .iter()
            .zip(keys)
            .map(|(f, k)| (f.as_str(), *k, peak))
            .collect();
        peer(root, name, commit, "gauge", ["gid", "q_max"], &nodes);
    }
}

fn gather_spec(root: &Path, name: &str) {
    let mut spec = String::from(
        "question = \"What has each gage recorded?\"\nquery = \"gage\"\nanswer = \"peak_cfs\"\n\
         key = \"station\"\nlands_as = \"question\"\n",
    );
    for p in ["alpha", "beta"] {
        let _ = write!(
            spec,
            "\n[peers.{p}]\nclasses = {{ gage = \"gauge\" }}\nproperties = {{ station = \"gid\", \
             peak_cfs = \"q_max\" }}\n"
        );
    }
    fixture::write(root, &format!(".yidam/gathers/{name}.toml"), &spec);
}

fn named(name: &str) -> Options {
    Options {
        name: name.into(),
        ..opts(false, false)
    }
}

/// Run the gather and merge what it proposed, as a person who accepts it does.
fn accept(root: &Path, name: &str) -> GatherReport {
    let r = run(root, &named(name)).unwrap();
    let branch = r.landed.as_ref().unwrap().branch.clone();
    fixture::git(root, &["merge", "-q", "--no-ff", "--no-edit", &branch]);
    r
}

/// The label of every question in `rev`, by file name.
fn questions(root: &Path, rev: &str) -> BTreeMap<String, String> {
    let dir = ".yidam/corpus/question/";
    let list = fixture::git_out(root, &["ls-tree", "-r", "--name-only", rev, "--", dir]);
    list.lines()
        .map(|path| {
            let text = show(root, &format!("{rev}:{path}"));
            let node = yidam_core::yaml::from_str::<crate::parse::CorpusInstance>(&text).unwrap();
            let file = path.strip_prefix(dir).unwrap().to_string();
            (file, node.label.unwrap())
        })
        .collect()
}

fn label_of(key: &str) -> String {
    format!("? alpha, beta disagree on peak_cfs for station = {key}")
}

/// The file that asks about `key`, and that there is just the one.
fn file_of(held: &BTreeMap<String, String>, key: &str) -> String {
    let label = label_of(key);
    let files: Vec<&String> = held
        .iter()
        .filter(|(_, l)| **l == label)
        .map(|(f, _)| f)
        .collect();
    assert_eq!(files.len(), 1, "{key:?} is in {files:?} of {held:?}");
    files[0].clone()
}

#[test]
fn seven_keys_that_slug_alike_land_seven_disagreements() {
    let keys = ["C", "C++", "C#", "HB 1", "HB-1", "日本", "東京"];
    let (_d, root) = disagreeing(&keys);
    let r = run(&root, &named("peaks")).unwrap();
    let landed = r.landed.unwrap();
    let held = questions(&root, &landed.branch);
    assert_eq!(held.len(), 1 + keys.len(), "{held:?}");
    for key in keys {
        file_of(&held, key);
    }
}

/// Keys that differ in case alone, a key that is blank or empty, and a key that is the word an
/// empty name falls back to. No two may differ in case alone, or in what a mark strips.
#[test]
fn every_key_has_its_own_file_and_each_path_is_named_once() {
    let keys = [
        "C", "c", "C++", "HB-1", "hb-1", "Hb-1", "", " ", "  ", "key", "Key", "日本", "a_b", "a-b",
        "a--b", "-a-b", "é", "e",
    ];
    let (_d, root) = disagreeing(&keys);
    let r = run(&root, &named("peaks")).unwrap();
    let landed = r.landed.unwrap();
    let held = questions(&root, &landed.branch);
    assert_eq!(held.len(), 1 + keys.len(), "{held:?}");
    for key in keys {
        file_of(&held, key);
    }
    for file in held.keys() {
        let stem = file.strip_suffix(".yml").unwrap();
        assert!(yidam_core::uri::is_slug(stem), "{stem} is not a node name");
    }

    let once = |paths: &[String]| paths.iter().collect::<BTreeSet<_>>().len() == paths.len();
    assert_eq!(landed.nodes.len(), 1 + keys.len());
    assert!(once(&landed.nodes), "{:?}", landed.nodes);
    for receipt in &landed.receipts {
        let text = show(&root, &format!("{}:{receipt}", landed.branch));
        let outputs: Vec<String> = text
            .lines()
            .filter_map(|l| l.strip_prefix("- path: .yidam/corpus/"))
            .map(str::to_string)
            .collect();
        assert_eq!(outputs.len(), 1 + keys.len(), "{text}");
        assert!(once(&outputs), "{outputs:?}");
    }
}

#[test]
fn a_file_name_does_not_turn_on_which_other_keys_disagree() {
    let landed = |keys: &[&str]| {
        let (d, root) = disagreeing(keys);
        let r = run(&root, &named("peaks")).unwrap();
        (d, questions(&root, &r.landed.unwrap().branch))
    };
    let (_a, alone) = landed(&["C++"]);
    let (_b, among) = landed(&["C#", "c", "C++", "C"]);
    assert_eq!(file_of(&alone, "C++"), file_of(&among, "C++"));
    assert_ne!(file_of(&alone, "C++"), "gather-peaks-c.yml");
    // The key that is its own slug keeps the plain name, whoever else is there.
    assert_eq!(file_of(&among, "c"), "gather-peaks-c.yml");
}

/// Merged and not only committed: a name too long is an error of the checkout.
#[test]
fn long_keys_land_under_names_a_checkout_can_write() {
    let long = "x".repeat(300);
    let spaced = "long key ".repeat(40);
    let keys = [
        format!("{long}a"),
        format!("{long}b"),
        format!("{spaced}a"),
        format!("{spaced}b"),
    ];
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    let (_d, root) = disagreeing(&keys);
    accept(&root, "peaks");
    let held = questions(&root, "HEAD");
    assert_eq!(held.len(), 1 + keys.len());
    for key in keys {
        let file = file_of(&held, key);
        assert!(file.len() <= 160, "{} characters: {file}", file.len());
        assert!(root.join(".yidam/corpus/question").join(&file).is_file());
    }
    assert_eq!(fixture::git_out(&root, &["status", "--porcelain"]), "");
}

/// `peaks` with a key `c`, and `peaks-c`: both would write `gather-peaks-c.yml`.
fn two_gathers() -> (tempfile::TempDir, std::path::PathBuf) {
    let (d, root) = disagreeing(&["c"]);
    gather_spec(&root, "peaks-c");
    fixture::commit(&root, "configure: a second gather");
    (d, root)
}

const SHARED: &str = ".yidam/corpus/question/gather-peaks-c.yml";

fn refused_over(root: &Path, name: &str, other: &str) {
    for force in [false, true] {
        let o = Options {
            force,
            ..named(name)
        };
        let err = run(root, &o).unwrap_err().to_string();
        for wanted in [SHARED, &format!("`{name}`"), &format!("`{other}`")] {
            assert!(err.contains(wanted), "no {wanted} in: {err}");
        }
    }
    let heads = format!("refs/heads/propose/gather/{name}/");
    assert_eq!(fixture::git_out(root, &["for-each-ref", &heads]), "");
}

#[test]
fn a_gather_stops_before_it_replaces_a_file_another_gather_wrote() {
    let (_d, root) = two_gathers();
    accept(&root, "peaks");
    refused_over(&root, "peaks-c", "peaks");

    let (_d, root) = two_gathers();
    accept(&root, "peaks-c");
    refused_over(&root, "peaks", "peaks-c");
}

/// A person who answers a question rewrites its description, and the line that says who asked
/// goes with it. The receipts still say.
#[test]
fn a_file_another_gather_wrote_is_still_its_own_once_a_person_rewrote_it() {
    let (_d, root) = two_gathers();
    accept(&root, "peaks");
    let answered = "class: question\nlabel: Alpha has it\ndescription: Settled by hand.\n";
    fixture::write(&root, SHARED, answered);
    fixture::commit(&root, "resolve: alpha has it");
    refused_over(&root, "peaks-c", "peaks");
    // Its own gather leaves it as the person wrote it (#3375).
    proposes_nothing(&root, &[SHARED]);
}

/// Nobody gathered it, so there is no other gather to name. The proposal shows the change and
/// the checkout keeps the file.
#[test]
fn a_file_a_person_wrote_is_replaced_on_the_proposal_only() {
    let (_d, root) = disagreeing(&["c"]);
    let own = "class: question\nlabel: \"? Mine\"\ndescription: Written by hand.\n";
    fixture::write(&root, SHARED, own);
    fixture::commit(&root, "open: mine");
    let r = run(&root, &named("peaks")).unwrap();
    let branch = r.landed.unwrap().branch;
    let changed = fixture::git_out(
        &root,
        &["diff", "--name-status", &format!("HEAD..{branch}")],
    );
    assert!(changed.contains(&format!("M\t{SHARED}")), "{changed}");
    assert_eq!(std::fs::read_to_string(root.join(SHARED)).unwrap(), own);
}

#[test]
fn a_gather_updates_its_own_files_and_a_repeat_is_unchanged() {
    let keys = ["c", "C++"];
    let (_d, root) = disagreeing(&keys);
    accept(&root, "peaks");
    let before = questions(&root, "HEAD");
    assert!(
        run(&root, &named("peaks"))
            .unwrap()
            .landed
            .unwrap()
            .unchanged
    );

    two_peers(&root, "aaa9999", "9", &keys);
    fixture::commit(&root, "tonpa: alpha moved");
    let r = accept(&root, "peaks");
    assert!(!r.landed.unwrap().unchanged);
    assert_eq!(questions(&root, "HEAD"), before, "the same files");
    assert!(show(&root, &format!("HEAD:{SHARED}")).contains("aaa9999"));
    assert!(
        run(&root, &named("peaks"))
            .unwrap()
            .landed
            .unwrap()
            .unchanged
    );
}

/// What 0.39.0 and earlier wrote for `C++`. It may be answered or linked to by now, so it is
/// left as it is and the new name is proposed beside it.
#[test]
fn a_file_under_the_old_name_is_left_alone() {
    let (_d, root) = disagreeing(&["C++"]);
    let old = format!(
        "class: question\nlabel: \"{}\"\ndescription: Gathered by `yidam gather peaks`.\n",
        label_of("C++")
    );
    fixture::write(&root, SHARED, &old);
    fixture::commit(&root, "open: as 0.39.0 wrote it");
    accept(&root, "peaks");
    assert_eq!(show(&root, &format!("HEAD:{SHARED}")), old.trim());
    let held = questions(&root, "HEAD");
    let asking = held.values().filter(|l| **l == label_of("C++")).count();
    assert_eq!(asking, 2, "{held:?}");
}

/// These name files that corpora hold, so a row that changes is a question asked twice.
#[test]
fn a_question_file_is_named_by_its_key_and_by_a_hash_where_the_name_lost_some_of_it() {
    for (key, file) in [
        ("01646500", "gather-peaks-01646500.yml"),
        ("little-falls", "gather-peaks-little-falls.yml"),
        ("key", "gather-peaks-key.yml"),
        ("C", "gather-peaks-c-HASH.yml"),
        ("C++", "gather-peaks-c-HASH.yml"),
        ("HB 1", "gather-peaks-hb-1-HASH.yml"),
        ("日本", "gather-peaks-key-HASH.yml"),
        ("", "gather-peaks-key-HASH.yml"),
    ] {
        let hash = &crate::deps::sha256_hex(key.as_bytes())[..12];
        assert_eq!(question_file("peaks", key), file.replace("HASH", hash));
    }
    assert_eq!(
        question_file("peaks", "C++"),
        "gather-peaks-c-f1deb75fa21d.yml",
        "the hash itself"
    );
}

/// The two sides of the cut, for a gather's name of any length that leaves room for a hash.
#[test]
fn a_question_file_is_never_longer_than_the_limit() {
    for name in ["p".to_string(), "n".repeat(60), "n".repeat(130)] {
        let room = LONGEST_FILE_NAME - format!("gather-{name}-.yml").len();
        for (len, whole) in [
            (room - 1, true),
            (room, true),
            (room + 1, false),
            (900, false),
        ] {
            let key = "k".repeat(len);
            let file = question_file(&name, &key);
            assert!(file.len() <= LONGEST_FILE_NAME, "{} {file}", file.len());
            assert_eq!(
                file == format!("gather-{name}-{key}.yml"),
                whole,
                "{len} {file}"
            );
            assert!(yidam_core::uri::is_slug(file.strip_suffix(".yml").unwrap()));
        }
    }
}

/// `c-<hash of C>` is a key that is its own slug, so it keeps its name, and that is `C`'s.
#[test]
fn two_disagreements_that_would_share_a_file_stop_the_gather() {
    let hash = &crate::deps::sha256_hex(b"C")[..12];
    let (_d, root) = disagreeing(&["C", &format!("c-{hash}")]);
    let err = run(&root, &named("peaks")).unwrap_err().to_string();
    assert!(err.contains(&format!("gather-peaks-c-{hash}.yml")), "{err}");
    let heads = fixture::git_out(&root, &["for-each-ref", "refs/heads/propose/"]);
    assert_eq!(heads, "");
}

// ── a file a person changed since (#3375) ─────────────────────────────────────

const MAIN: &str = ".yidam/corpus/question/gather-peaks.yml";

/// Put a person's own words in a file the gather wrote, and commit them.
fn rewrite(root: &Path, path: &str) -> String {
    let own = "class: question\nlabel: Alpha has it\ndescription: Settled by hand.\n";
    fixture::write(root, path, own);
    fixture::commit(root, "resolve: alpha has it");
    own.trim().to_string()
}

/// Every proposal branch there is, and where it stands.
fn proposals(root: &Path) -> String {
    fixture::git_out(root, &["for-each-ref", "refs/heads/propose/"])
}

/// Run `peaks`, and hold that it wrote no branch and that it names each of `left`.
fn proposes_nothing(root: &Path, left: &[&str]) {
    let before = proposals(root);
    let r = run(root, &named("peaks")).unwrap();
    let said = render(&r);
    let landed = r.landed.unwrap();
    assert!(landed.unchanged && landed.commits.is_empty(), "{said}");
    assert_eq!(proposals(root), before);
    for path in left {
        assert!(said.contains(path), "no {path} in: {said}");
        assert!(!landed.nodes.iter().any(|n| n == path), "{path} proposed");
    }
}

/// Run `peaks` over peers that moved, and merge it: it names each of `left`, and changes none.
fn proposes_around(root: &Path, left: &[&str]) {
    let at = |path: &&str| show(root, &format!("HEAD:{path}"));
    let before: Vec<String> = left.iter().map(at).collect();
    let r = accept(root, "peaks");
    let said = render(&r);
    assert!(!r.landed.unwrap().unchanged, "{said}");
    for path in left {
        assert!(said.contains(path), "no {path} in: {said}");
    }
    assert_eq!(left.iter().map(at).collect::<Vec<_>>(), before);
}

/// Each `outputs` path of the committed receipt for `peer`.
fn outputs_of(root: &Path, peer: &str) -> Vec<String> {
    let text = show(root, &format!("HEAD:.yidam/runs/gather/peaks/{peer}.yml"));
    let landed = Receipt::landed(&text).unwrap();
    landed.outputs.into_iter().map(|f| f.path).collect()
}

fn move_alpha(root: &Path, commit: &str, peak: &str, keys: &[&str]) {
    two_peers(root, commit, peak, keys);
    fixture::commit(root, "tonpa: alpha moved");
}

/// The main question, a disagreement, and both. The peers stand still for two runs, move, stand
/// still, and move again.
#[test]
fn a_file_a_person_changed_is_left_alone_however_often_the_gather_runs() {
    for left in [&[SHARED][..], &[MAIN], &[MAIN, SHARED]] {
        let keys = ["c", "d"];
        let (_d, root) = disagreeing(&keys);
        accept(&root, "peaks");
        for path in left {
            rewrite(&root, path);
        }
        proposes_nothing(&root, left);
        proposes_nothing(&root, left);
        for (commit, peak) in [("aaa9999", "9"), ("aaa8888", "8")] {
            move_alpha(&root, commit, peak, &keys);
            proposes_around(&root, left);
            let other = show(&root, "HEAD:.yidam/corpus/question/gather-peaks-d.yml");
            assert!(other.contains(commit), "the rest was updated: {other}");
            for peer in ["alpha", "beta"] {
                let outputs = outputs_of(&root, peer);
                assert!(!outputs.is_empty());
                assert!(!outputs.iter().any(|o| left.contains(&o.as_str())));
            }
            proposes_nothing(&root, left);
            proposes_nothing(&root, left);
        }
    }
}

/// With nothing else to propose there is no branch, whether or not the peers moved.
#[test]
fn a_gather_whose_every_file_was_changed_writes_no_branch() {
    let (_d, root) = disagreeing(&["c"]);
    accept(&root, "peaks");
    rewrite(&root, MAIN);
    rewrite(&root, SHARED);
    proposes_nothing(&root, &[MAIN, SHARED]);
    for (commit, peak) in [("aaa9999", "9"), ("aaa8888", "8")] {
        move_alpha(&root, commit, peak, &["c"]);
        proposes_nothing(&root, &[MAIN, SHARED]);
    }
}

/// The bytes decide. The label and the line that says who asked are both still there.
#[test]
fn one_changed_line_is_a_change_and_the_same_bytes_are_not() {
    let (_d, root) = disagreeing(&["c"]);
    accept(&root, "peaks");
    let gathered = std::fs::read_to_string(root.join(SHARED)).unwrap();
    fixture::write(&root, SHARED, &format!("{gathered}note: read by hand\n"));
    fixture::commit(&root, "note: read by hand");
    proposes_nothing(&root, &[SHARED]);

    fixture::write(&root, SHARED, &gathered);
    fixture::commit(&root, "note: as it was");
    move_alpha(&root, "aaa9999", "9", &["c"]);
    let r = accept(&root, "peaks");
    assert!(!render(&r).contains(SHARED), "{}", render(&r));
    assert!(show(&root, &format!("HEAD:{SHARED}")).contains("aaa9999"));
}

/// Git does not give its text, and it is still there.
#[test]
fn a_file_that_is_not_utf8_was_changed_too() {
    let (_d, root) = disagreeing(&["c"]);
    accept(&root, "peaks");
    std::fs::write(root.join(SHARED), b"class: question\nlabel: Pe\xf1a\n").unwrap();
    fixture::commit(&root, "resolve: in latin-1");
    proposes_nothing(&root, &[SHARED]);
}

/// The receipt says which files the run wrote, and apart from them which ones runs before it did.
#[test]
fn a_receipt_does_not_claim_a_file_the_gather_left() {
    let (_d, root) = disagreeing(&["c"]);
    accept(&root, "peaks");
    let digest = receipt::sha256(&std::fs::read(root.join(SHARED)).unwrap());
    rewrite(&root, SHARED);
    move_alpha(&root, "aaa9999", "9", &["c"]);
    proposes_around(&root, &[SHARED]);
    for peer in ["alpha", "beta"] {
        assert_eq!(outputs_of(&root, peer), [MAIN]);
        let text = show(&root, &format!("HEAD:.yidam/runs/gather/peaks/{peer}.yml"));
        let earlier = format!("earlier_outputs:\n- path: {SHARED}\n  sha256: {digest}");
        assert!(text.contains(&earlier), "{text}");
    }
}

/// While the peers agree there is no question to propose, and no file of it in the receipts'
/// `outputs`. The answer is still there when they disagree again.
#[test]
fn an_answer_outlives_a_run_in_which_the_peers_agree() {
    let keys = ["c", "d"];
    let (_d, root) = disagreeing(&keys);
    accept(&root, "peaks");
    let own = rewrite(&root, SHARED);
    move_alpha(&root, "aaa2222", "2", &keys);
    let agreed = accept(&root, "peaks");
    assert!(agreed.disagreements.is_empty());
    move_alpha(&root, "aaa9999", "9", &keys);
    proposes_around(&root, &[SHARED]);
    assert_eq!(show(&root, &format!("HEAD:{SHARED}")), own);
    proposes_nothing(&root, &[SHARED]);
}

/// What the message says to do, done: the question comes back, and is the gather's again.
#[test]
fn removing_the_file_gets_the_question_back() {
    let (_d, root) = disagreeing(&["c"]);
    accept(&root, "peaks");
    rewrite(&root, SHARED);
    for (commit, peak) in [("aaa1111", "1"), ("aaa9999", "9")] {
        two_peers(&root, commit, peak, &["c"]);
        if commit == "aaa9999" {
            rewrite(&root, SHARED);
            proposes_around(&root, &[SHARED]);
        }
        fixture::git(&root, &["rm", "-q", SHARED]);
        fixture::commit(&root, "retract: ask again");
        let r = accept(&root, "peaks");
        assert!(!r.landed.unwrap().unchanged);
        let back = show(&root, &format!("HEAD:{SHARED}"));
        assert!(
            back.contains(&label_of("c")) && back.contains(commit),
            "{back}"
        );
        proposes_nothing(&root, &[]);
        assert!(!render(&run(&root, &named("peaks")).unwrap()).contains(SHARED));
    }
}

/// No receipt lists it, so nothing says what the gather wrote there. It is replaced on the
/// proposal, for review, as a file a person wrote is.
#[test]
fn a_file_no_receipt_lists_is_still_proposed_over() {
    let (_d, root) = disagreeing(&["c"]);
    accept(&root, "peaks");
    let gathered = std::fs::read_to_string(root.join(SHARED)).unwrap();
    fixture::write(&root, SHARED, &format!("{gathered}note: read by hand\n"));
    fixture::git(&root, &["rm", "-qr", ".yidam/runs/gather"]);
    fixture::commit(&root, "retract: the receipts");
    let r = run(&root, &named("peaks")).unwrap();
    let branch = r.landed.unwrap().branch;
    assert_eq!(
        show(&root, &format!("{branch}:{SHARED}")),
        gathered.trim_end()
    );
}

// ── what a gather may be called (#3376) ───────────────────────────────────────

/// The lock does not parse, so a gather that got as far as its peers would say that instead.
#[test]
fn a_name_that_cannot_be_a_node_name_is_refused_before_a_peer_is_asked() {
    let (_d, root) = disagreeing(&["c"]);
    let names = ["a--b", "a-", "-a", "-", "a_b", "Peaks", "a.b", ""];
    for name in names {
        gather_spec(&root, name);
    }
    std::fs::write(crate::paths::tonpa_lock_path(&root), "not a lock").unwrap();
    fixture::commit(&root, "configure: names");
    for name in names {
        for dry_run in [false, true] {
            let o = Options {
                dry_run,
                ..named(name)
            };
            let err = format!("{:#}", run(&root, &o).unwrap_err());
            assert!(
                err.contains(&format!("`{name}` is not a gather name")),
                "{err}"
            );
            assert!(err.contains("single hyphens"), "{err}");
        }
        let err = plan_at(&root, name).map(|_| ()).unwrap_err().to_string();
        assert!(err.contains("is not a gather name"), "{err}");
    }
    assert_eq!(proposals(&root), "");
}

/// `lint`'s own rule over the file the gather writes, so the two cannot part.
#[test]
fn a_gather_name_is_one_whose_file_lint_takes_as_a_node_name() {
    for name in [
        "a", "a-b", "2026", "a1-b2", "a--b", "a-", "-a", "-", "a_b", "A", "a b", "é", "",
    ] {
        let file = question_file(name, "k");
        let stem = file.strip_suffix(".yml").unwrap();
        let taken = crate::cmd::lint::checks::is_slug(stem);
        assert_eq!(valid_name(name), taken, "{name:?}");
    }
}
