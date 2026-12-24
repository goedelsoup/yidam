//! A dependency's node is cited where that dependency's owner publishes it (#2568).
//!
//! `citation_links` follows a corpus's citations of itself. Here there are two corpora, each
//! exported as a site at its own address, and one is installed in the other. A `url` for the
//! dependency's node has to open on the dependency's site and nowhere on this corpus's.
//!
//! The rest is how the address gets there: out of the pinned material, into `tonpa.lock`, once.
//!
//! **What this does not hold:** that ChatGPT follows the link. Nothing here leaves the machine.

use std::path::Path;

use serde_json::{json, Value};

use super::citation_links::Site;
use super::dependency_corpora::serve_bundle;
use super::mcp_serve::stage_corpus;
use crate::common::{self, git, repo_root, run};

const HOST: &str = "https://host.example.org/corpus";
const UPSTREAM: &str = "https://upstream.example.org/published/streamflow";
const LOCK: &str = ".yidam/tonpa/tonpa.lock";

/// `examples/streamflow` as its owner publishes it: at [`UPSTREAM`], and saying so.
fn upstream() -> Site {
    let repo = common::stage(
        &repo_root().join("examples/streamflow"),
        "genesis: streamflow",
    );
    declare_base(repo.path(), Some(UPSTREAM));
    Site::at(UPSTREAM, repo)
}

/// Commit `base` as what the corpus at `root` declares, and nothing where it is `None`.
fn declare_base(root: &Path, base: Option<&str>) {
    let path = root.join(".yidam/config.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let kept: String = text
        .lines()
        .filter(|l| !l.starts_with("public_base"))
        .map(|l| format!("{l}\n"))
        .collect();
    let line = base.map_or(String::new(), |b| format!("public_base = \"{b}\"\n"));
    std::fs::write(&path, line + &kept).unwrap();
    commit(root);
}

fn commit(root: &Path) {
    git::git(root, &["add", "-A"]);
    git::git_at(root, &["commit", "-q", "-m", "next"], git::FIXTURE_DATE);
}

/// The corpus at `root` as a bundle on a loopback port.
fn published(root: &Path) -> String {
    run(root, &["bundle"]).ok();
    serve_bundle(std::fs::read(root.join(".yidam/bundle.yiz")).unwrap())
}

/// Install `up` in `host` as `streamflow`, by `route`. What it said on stderr.
fn add(host: &Path, up: &Path, route: &str) -> String {
    let source = match route {
        "bundle" => published(up),
        "pinned" => format!("{}@HEAD", up.display()),
        "live" => up.display().to_string(),
        other => panic!("no route {other}"),
    };
    let r = run(host, &["tonpa", "add", &source, "--name", "streamflow"]);
    r.ok();
    r.stderr
}

fn lock(host: &Path) -> String {
    std::fs::read_to_string(host.join(LOCK)).unwrap()
}

/// The base `host`'s lock records for `streamflow`.
fn locked_base(host: &Path) -> Option<String> {
    yidam::deps::load_lock(&host.join(LOCK))
        .unwrap()
        .packages
        .into_iter()
        .find(|p| p.name == "streamflow")
        .and_then(|p| p.public_base)
}

const HIT: &str = "streamflow::gage/canyon-outlet";

/// The whole of it, by each route that has a pin. One search answers with this corpus's nodes,
/// a published dependency's, and none of the dependency's that has no base. Each `url` is the
/// one `fetch` gives, and opens its node on the site of the corpus that owns it.
fn every_hit_opens_on_its_own_corpus_site(route: &str) {
    let up = upstream();
    // `mcp/corpus` also has `upstream` installed, which has no base.
    let repo = stage_corpus("corpus");
    add(repo.path(), up.repo.path(), route);
    let host = Site::at(HOST, repo);
    let mut client = host.serve();
    let found = client.tool_json(
        "search",
        json!({ "query": "canyon outlet embedding calibration" }),
    );
    let (mut own, mut theirs) = (0, 0);
    for hit in found["results"].as_array().unwrap() {
        let (id, url) = (hit["id"].as_str().unwrap(), hit["url"].as_str().unwrap());
        if id.starts_with("yidam:notice/") {
            assert_eq!(url, HOST);
            continue;
        }
        let read = client.tool_json("fetch", json!({ "id": id }));
        assert_eq!(read["url"], url, "{id}: `search` and `fetch` disagree");
        let (site, other, base, bare) = match id.strip_prefix("streamflow::") {
            Some(bare) => {
                theirs += 1;
                assert_eq!(read["metadata"]["origin"], "streamflow");
                (&up, &host, UPSTREAM, bare)
            }
            None => {
                own += 1;
                assert!(!id.contains("::"), "{id} is cited and has no base");
                (&host, &up, HOST, id)
            }
        };
        assert_eq!(other.file_at(url), None, "{url} is on the other site too");
        let file = site
            .file_at(url)
            .unwrap_or_else(|| panic!("{route}: {url} is not published"));
        assert_eq!(site.follow(&file, url), format!("{base}/#{bare}"));
    }
    assert!(
        own > 0 && theirs > 0,
        "{route}: {own} own, {theirs} theirs: {found}"
    );
    assert_eq!(
        found["yidam"]["omitted"]["dependency_without_base"], 1,
        "{found}"
    );

    // The page is the dependency's, at the revision `fetch` says its text is.
    let read = client.tool_json("fetch", json!({ "id": HIT }));
    let revision = read["metadata"]["revision"].as_str().unwrap();
    assert!(revision.starts_with(&up.head()), "{read}");
    let text = up.arrive("#gage/canyon-outlet")["text"].take();
    let text = text.as_str().unwrap();
    assert!(text.contains(read["title"].as_str().unwrap()), "{text}");
    assert!(text.contains(&format!("revision {}", up.head())), "{text}");
}

#[test]
fn a_fetched_dependencys_hit_opens_on_its_own_site() {
    every_hit_opens_on_its_own_corpus_site("bundle");
}

#[test]
fn a_pinned_dependencys_hit_opens_on_its_own_site() {
    every_hit_opens_on_its_own_corpus_site("pinned");
}

/// The site moves on and the pin does not. The `url` still names the owner's page, which says
/// what it is of, and `fetch` still says which revision its own text is.
#[test]
fn a_site_past_the_pin_says_so_and_the_pin_is_still_named() {
    let up = upstream();
    let pinned = up.head();
    let repo = stage_corpus("corpus");
    add(repo.path(), up.repo.path(), "pinned");
    let host = Site::at(HOST, repo);
    let node = up.repo.path().join(".yidam/corpus/gage/canyon-outlet.yml");
    std::fs::remove_file(node).unwrap();
    commit(up.repo.path());
    up.export();

    let read = host.serve().tool_json("fetch", json!({ "id": HIT }));
    let url = read["url"].as_str().unwrap();
    let revision = read["metadata"]["revision"].as_str().unwrap();
    assert!(revision.starts_with(&pinned), "{read}");
    // Exported over the old site, the address still answers. The page has no such node.
    up.follow(&up.file_at(url).unwrap(), url);
    let text = up.arrive("#gage/canyon-outlet")["text"].take();
    let text = text.as_str().unwrap();
    assert!(text.contains("Not in this corpus"), "{text}");
    assert_ne!(up.head(), pinned);
    assert!(text.contains(&format!("revision {}", up.head())), "{text}");
}

/// A link is the owner's to give. Each of these dependencies is one whose owner gave none, and
/// nothing about how it was installed, or about this corpus's own base, stands in for it.
#[test]
fn a_dependency_with_no_usable_base_is_omitted_counted_and_read_with_no_url() {
    for (route, base, private) in [
        ("bundle", None, None),
        ("pinned", None, None),
        ("bundle", Some("streamflow.example.org"), None),
        (
            "pinned",
            Some("https://me:secret@upstream.example.org"),
            None,
        ),
        // Declared in a file the owner keeps private. A bundle does not pack that file.
        ("bundle", Some(UPSTREAM), Some(".yidam/config.toml\n")),
        // Declared, and read from a working tree, which no revision goes with.
        ("live", Some(UPSTREAM), None),
        // Declared, and part of the corpus is withheld. `bundle` refuses it before it is here.
        ("pinned", Some(UPSTREAM), Some(".yidam/corpus/gage\n")),
    ] {
        let case = format!("{route} {base:?} {private:?}");
        let up = common::stage(&repo_root().join("examples/streamflow"), "genesis: s");
        if let Some(private) = private {
            std::fs::write(up.path().join(".yidam/private-paths"), private).unwrap();
        }
        declare_base(up.path(), base);
        let host = Site::at(HOST, stage_corpus("corpus"));
        let said = add(host.repo.path(), up.path(), route);
        // The person installing is told why, where the reason is one a pin holds. A bundle's
        // own maker was told, and the bundle does not carry it.
        assert_eq!(
            said.contains("its nodes are not cited"),
            route == "pinned" && base.is_some(),
            "{case}: {said}"
        );
        assert!(!said.contains("secret"), "{case}: {said}");
        let text = lock(host.repo.path());
        assert!(!text.contains("public_base"), "{case}: {text}");

        let mut client = host.serve();
        let found = client.tool_json("search", json!({ "query": "canyon outlet" }));
        let omitted = found["yidam"]["omitted"]["dependency_without_base"].as_u64();
        assert!(omitted.unwrap() > 0, "{case}: {found}");
        assert_eq!(found["results"][0]["id"], "yidam:notice/omitted", "{case}");
        assert_eq!(found["results"][0]["url"], HOST, "{case}");
        let title = found["results"][0]["title"].as_str().unwrap();
        assert!(
            title.contains(&format!("{} omitted", omitted.unwrap())),
            "{title}"
        );
        let read = client.tool_json("fetch", json!({ "id": HIT }));
        assert_eq!(read["id"], HIT, "{case}");
        assert_eq!(read["url"], Value::Null, "{case}: {read}");
        assert_eq!(read["metadata"]["origin"], "streamflow", "{case}");
    }
}

/// A lock from before the key is filled in from what is already installed, once, by either
/// command. Then nothing rewrites it. One naming a base its pin does not declare fails `verify`.
#[test]
fn an_older_lock_gains_the_base_once_and_a_false_one_fails_verify() {
    let up = upstream();
    for route in ["bundle", "pinned"] {
        let host = stage_corpus("corpus");
        let root = host.path();
        add(root, up.repo.path(), route);
        // The fixture's own `upstream` was never installed from anywhere.
        let written: String = {
            let mut held = yidam::deps::load_lock(&root.join(LOCK)).unwrap();
            held.packages.retain(|p| p.name == "streamflow");
            toml::to_string_pretty(&held).unwrap()
        };
        std::fs::write(root.join(LOCK), &written).unwrap();
        assert_eq!(locked_base(root).as_deref(), Some(UPSTREAM), "{route}");
        run(root, &["tonpa", "verify"]).ok();
        let line = format!("public_base = \"{UPSTREAM}\"\n");
        let older = written.replace(&line, "");
        assert_ne!(older, written);

        for command in ["install", "update"] {
            std::fs::write(root.join(LOCK), &older).unwrap();
            run(root, &["tonpa", "verify"]).ok();
            let r = run(root, &["tonpa", command]);
            let said = &r.ok().stdout;
            assert!(
                said.contains(&format!("public_base (none) → {UPSTREAM}")),
                "{route} {command}: {said}"
            );
            assert_eq!(lock(root), written, "{route} {command}");
            let r = run(root, &["tonpa", command]);
            assert!(!r.ok().stdout.contains("public_base"), "{}", r.stdout);
            assert_eq!(lock(root), written, "{route} {command}, again");
        }

        let planted = written.replace(UPSTREAM, "https://elsewhere.example.org");
        std::fs::write(root.join(LOCK), planted).unwrap();
        let r = run(root, &["tonpa", "verify"]);
        assert!(
            r.failed()
                .stdout
                .contains("public_base its pin does not declare"),
            "{}",
            r.stdout
        );
        run(root, &["tonpa", "install"]).ok();
        assert_eq!(lock(root), written, "{route}: `install` puts it back");
    }
}

/// A linked worktree is often made away from the repository's siblings (#2563), and the base is
/// read from the sibling the copy is: filled in there, and a false one refused there.
#[test]
fn a_linked_worktree_reads_the_base_from_the_sibling_beside_the_main_one() {
    let tmp = tempfile::tempdir().unwrap();
    let up = common::stage(&repo_root().join("examples/streamflow"), "genesis: s");
    declare_base(up.path(), Some(UPSTREAM));
    let main = tmp.path().join("work/host");
    for (from, to) in [
        (up.path(), "work/up"),
        (stage_corpus("corpus").path(), "work/host"),
    ] {
        git::git(tmp.path(), &["clone", "-q", from.to_str().unwrap(), to]);
    }
    run(
        &main,
        &["tonpa", "add", "../up@HEAD", "--name", "streamflow"],
    )
    .ok();
    let mut held = yidam::deps::load_lock(&main.join(LOCK)).unwrap();
    held.packages.retain(|p| p.name == "streamflow");
    assert_eq!(held.packages[0].public_base.as_deref(), Some(UPSTREAM));

    let linked = tmp.path().join("elsewhere/deep/host");
    let path = linked.to_str().unwrap();
    git::git(&main, &["worktree", "add", "-q", "--detach", path]);
    std::fs::copy(
        main.join(".yidam/tonpa.toml"),
        linked.join(".yidam/tonpa.toml"),
    )
    .unwrap();
    for wrong in [None, Some("https://elsewhere.example.org".to_string())] {
        held.packages[0].public_base = wrong.clone();
        std::fs::write(linked.join(LOCK), toml::to_string_pretty(&held).unwrap()).unwrap();
        // The copy itself, which git does not bring to a worktree.
        let copy = linked.join(".yidam/tonpa/streamflow");
        if !copy.exists() {
            run(&linked, &["tonpa", "install"]).ok();
            assert_eq!(locked_base(&linked).as_deref(), Some(UPSTREAM));
            std::fs::write(linked.join(LOCK), toml::to_string_pretty(&held).unwrap()).unwrap();
        }
        if wrong.is_some() {
            let r = run(&linked, &["tonpa", "verify"]);
            assert!(r.failed().stdout.contains("public_base"), "{}", r.stdout);
        }
        run(&linked, &["tonpa", "install"]).ok();
        assert_eq!(locked_base(&linked).as_deref(), Some(UPSTREAM), "{wrong:?}");
    }
}

/// The base moves when the pin does and not before, and goes when the owner drops it.
#[test]
fn a_changed_or_dropped_base_arrives_with_the_next_pin() {
    let up = common::stage(&repo_root().join("examples/streamflow"), "genesis: s");
    declare_base(up.path(), Some(UPSTREAM));
    let host = stage_corpus("corpus");
    add(host.path(), up.path(), "pinned");
    for next in [Some("https://moved.example.org"), None] {
        let before = locked_base(host.path());
        declare_base(up.path(), next);
        run(host.path(), &["tonpa", "install"]).ok();
        assert_eq!(locked_base(host.path()), before);
        run(host.path(), &["tonpa", "update", "streamflow"]).ok();
        assert_eq!(locked_base(host.path()).as_deref(), next);
    }
}

/// A corpus that declares no base leaves no trace of the key, so a dependency nobody publishes
/// has the lock entry it always had. And the owner of a base nobody can follow is told.
#[test]
fn a_bundle_says_when_the_base_it_was_given_cannot_be_used() {
    let up = common::stage(&repo_root().join("examples/streamflow"), "genesis: s");
    let r = run(up.path(), &["bundle"]);
    assert!(!r.ok().stderr.contains("public base"), "{}", r.stderr);
    declare_base(up.path(), Some("https://upstream.example.org/?page=1"));
    let out = up.path().join("site");
    for args in [
        vec!["bundle"],
        vec!["export", "--format", "web", "--out", out.to_str().unwrap()],
    ] {
        let r = run(up.path(), &args);
        assert!(
            r.ok().stderr.contains("has a query or a fragment")
                && r.stderr.contains("carries no public base"),
            "{args:?}: {}",
            r.stderr
        );
    }
}
