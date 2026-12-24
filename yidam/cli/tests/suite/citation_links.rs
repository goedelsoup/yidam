//! A citation's `url` opens the node it names (#2566).
//!
//! The `openai` profile's wire cases hold the string a `url` is. Nothing held that the string
//! leads anywhere, and for as long as the profile has existed it did not. So nothing here reads
//! a parity case. A corpus is exported as a site, the same corpus is served under that site's
//! address, and each `url` the server answers with is followed the way a static host and a
//! browser would: to the file at that path, through the script in it, to what the page shows.
//!
//! **What this does not hold:** that ChatGPT follows the link, or that a given host serves
//! `index.html` for a directory. Nothing here leaves the machine.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::mcp_serve::{stage_corpus, McpClient};
use super::web_export_page::{node, show};
use crate::common::{self, git, repo_root};

/// A site published below the root of its host, as the example pages are.
const BASE: &str = "https://corpus.example.org/published/streamflow";

pub(super) struct Site {
    base: &'static str,
    pub(super) repo: tempfile::TempDir,
    scratch: tempfile::TempDir,
}

impl Site {
    fn of(repo: tempfile::TempDir) -> Self {
        Self::at(BASE, repo)
    }

    /// The site of the corpus in `repo`, published at `base`.
    pub(super) fn at(base: &'static str, repo: tempfile::TempDir) -> Self {
        let site = Self {
            base,
            repo,
            scratch: tempfile::tempdir().unwrap(),
        };
        site.export();
        site
    }

    fn streamflow() -> Self {
        let source = repo_root().join("examples/streamflow");
        Self::of(common::stage(&source, "genesis: streamflow"))
    }

    fn out(&self) -> PathBuf {
        self.scratch.path().join("site")
    }

    pub(super) fn export(&self) {
        let out = self.out();
        common::run(
            self.repo.path(),
            &["export", "--format", "web", "--out", out.to_str().unwrap()],
        )
        .ok();
    }

    pub(super) fn serve(&self) -> McpClient {
        let mut client = McpClient::spawn_with(
            self.repo.path(),
            &["--profile", "openai", "--public-base", self.base],
        );
        client.initialize();
        client
    }

    /// The file a static host answers `url` with, or `None` where it answers 404 or where the
    /// address is another host's.
    pub(super) fn file_at(&self, url: &str) -> Option<PathBuf> {
        let path = url.strip_prefix(self.base)?;
        let file = self
            .out()
            .join(path.trim_start_matches('/'))
            .join("index.html");
        file.is_file().then_some(file)
    }

    /// Where the page at `file` sends a browser that asked for `url`.
    pub(super) fn follow(&self, file: &Path, url: &str) -> String {
        let work = self.scratch.path();
        std::fs::write(work.join("follow.mjs"), FOLLOW).unwrap();
        let asked = json!({ "file": file, "url": url });
        std::fs::write(work.join("follow.json"), asked.to_string()).unwrap();
        node(work, "follow.mjs").as_str().unwrap().to_string()
    }

    /// What the corpus page shows on arriving at `fragment`.
    pub(super) fn arrive(&self, fragment: &str) -> Value {
        let mut shown = show(
            self.scratch.path(),
            &self.out(),
            json!({ "hash": fragment }),
        );
        shown["opening"]["panel"].take()
    }

    pub(super) fn head(&self) -> String {
        let out = git::out(self.repo.path(), &["rev-parse", "--short", "HEAD"]);
        out.trim().to_string()
    }

    fn write(&self, rel: &str, text: &str) {
        std::fs::write(self.repo.path().join(rel), text).unwrap();
    }
}

/// Runs the one script a node's address holds, against the location a browser would give it.
const FOLLOW: &str = r#"
import { readFileSync } from 'node:fs';
const { file, url } = JSON.parse(readFileSync(new URL('./follow.json', import.meta.url)));
const html = readFileSync(file, 'utf8');
const data = /id="node">([\s\S]*?)<\/script/i.exec(html)[1];
const script = /<script>([\s\S]*?)<\/script/i.exec(html)[1];
let went = null;
const { pathname, protocol } = new URL(url);
new Function('document', 'location', script)(
  { getElementById: (id) => (id === 'node' ? { textContent: data } : null) },
  { pathname, protocol, replace: (to) => { went = new URL(to, url).href; } });
console.log(JSON.stringify(went));
"#;

/// The whole of it: `search` hands out a `url`, `fetch` hands out the same one, and it opens a
/// page with that node, its claims' standing, its provenance and the revision.
#[test]
fn a_cited_url_opens_the_node_it_names() {
    let site = Site::streamflow();
    let mut client = site.serve();
    let found = client.tool_json("search", json!({ "query": "canyon outlet gage" }));
    let mut opened = 0;
    for hit in found["results"].as_array().unwrap() {
        let id = hit["id"].as_str().unwrap();
        let url = hit["url"].as_str().unwrap();
        if id.starts_with("yidam:notice/") {
            assert_eq!(url, BASE, "a notice leads to the corpus, not to a node");
            continue;
        }
        let read = client.tool_json("fetch", json!({ "id": id }));
        assert_eq!(
            read["url"], url,
            "{id}: `search` and `fetch` cite two addresses"
        );

        let file = site
            .file_at(url)
            .unwrap_or_else(|| panic!("{url} is not published"));
        // A host redirects a directory to its closing slash, or serves it where it was asked.
        for asked in [
            url.to_string(),
            format!("{url}/"),
            format!("{url}/index.html"),
        ] {
            assert_eq!(
                site.follow(&file, &asked),
                format!("{BASE}/#{id}"),
                "{asked}"
            );
        }
        // From a disk no host turns a directory into its index.
        assert_eq!(
            site.follow(&file, &format!("file:///tmp/site/node/{id}/index.html")),
            format!("file:///tmp/site/index.html#{id}")
        );
        opened += 1;
    }
    assert!(opened > 1, "the search found {opened} node(s): {found}");

    let panel = site.arrive("#gage/canyon-outlet");
    assert_eq!(panel["open"], true);
    let text = panel["text"].as_str().unwrap();
    let read = client.tool_json("fetch", json!({ "id": "gage/canyon-outlet" }));
    for part in [
        read["title"].as_str().unwrap(),
        "[verified]",
        "[inference]",
        &format!("revision {}", site.head()),
    ] {
        assert!(text.contains(part), "`{part}` is not in {text}");
    }
    assert!(!text.contains("uncommitted"), "{text}");
    assert!(
        panel["links"].to_string().contains("#catalog/usgs-nwis.md"),
        "the page does not lead to the source the node cites: {panel}"
    );
}

/// Every node of a corpus has its address, whatever its class is called, and nothing else does.
#[test]
fn every_node_and_only_a_node_has_an_address() {
    // `mcp/corpus` has a dependency installed.
    let repo = stage_corpus("corpus");
    let class = repo.path().join(".yidam/corpus/skill");
    std::fs::create_dir_all(&class).unwrap();
    std::fs::write(
        class.join("weir.yml"),
        "class: skill\nlabel: 'A <b>weir</b> & a gate'\ndescription: One.\nlinks: []\n",
    )
    .unwrap();
    let site = Site::of(repo);

    let html = std::fs::read_to_string(site.out().join("index.html")).unwrap();
    let (_, rest) = html.split_once("id=\"corpus-data\">").unwrap();
    let data: Value = serde_json::from_str(rest.split_once("</script").unwrap().0).unwrap();
    let mut expected: Vec<String> = data["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| format!("{}/index.html", n["id"].as_str().unwrap()))
        .collect();
    expected.sort();
    let mut written: Vec<String> = walkdir::WalkDir::new(site.out().join("node"))
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = e.path().strip_prefix(site.out().join("node")).unwrap();
            rel.to_str().unwrap().replace('\\', "/")
        })
        .collect();
    written.sort();
    assert!(expected.len() > 2);
    assert_eq!(written, expected);

    // A class named for a kind of reference still holds nodes.
    let url = format!("{BASE}/node/skill/weir");
    let mut client = site.serve();
    let found = client.tool_json("search", json!({ "query": "weir gate" }));
    let hit = &found["results"][0];
    assert_eq!(
        (&hit["id"], &hit["url"]),
        (&json!("skill/weir"), &json!(url))
    );
    let file = site.file_at(&url).unwrap();
    assert_eq!(site.follow(&file, &url), format!("{BASE}/#skill/weir"));
    let stub = std::fs::read_to_string(file).unwrap();
    assert!(
        stub.contains("<title>A &lt;b>weir&lt;/b> &amp; a gate</title>"),
        "{stub}"
    );

    // A node of a dependency with no base is cited by nothing, because this page does not hold it.
    let foreign = client.tool_json("fetch", json!({ "id": "upstream::concept/telemetry" }));
    assert_eq!(foreign["url"], Value::Null, "{foreign}");
}

/// A server may be ahead of the site, and a site may outlive a node. Neither opens a page that
/// looks like an answer, and the site says nothing about what it was not given.
#[test]
fn an_address_the_site_does_not_hold_says_so() {
    let site = Site::streamflow();
    let unpublished = ".yidam/corpus/concept/unpublished-thing.yml";
    site.write(
        unpublished,
        "class: concept\nlabel: Unpublished thing\ndescription: Later.\nlinks: []\n",
    );
    let mut client = site.serve();
    let read = client.tool_json("fetch", json!({ "id": "concept/unpublished-thing" }));
    let url = read["url"].as_str().unwrap();
    assert_eq!(
        site.file_at(url),
        None,
        "the site answers for a node it does not hold"
    );
    let page = std::fs::read_to_string(site.out().join("index.html")).unwrap();
    assert!(!page.contains("npublished"), "the site names the node");

    // Exported now, the page is of files no commit holds, and says that.
    site.export();
    let file = site.file_at(url).unwrap();
    let panel = site.arrive("#concept/unpublished-thing");
    let text = panel["text"].as_str().unwrap();
    let revision = format!("revision {} with uncommitted changes", site.head());
    assert!(text.contains(&revision), "{text}");

    // Then removed and exported over the same directory, which keeps the old address.
    std::fs::remove_file(site.repo.path().join(unpublished)).unwrap();
    site.export();
    let to = site.follow(&file, url);
    let panel = site.arrive(to.strip_prefix(&format!("{BASE}/")).unwrap());
    let text = panel["text"].as_str().unwrap();
    assert!(text.contains("Not in this corpus"), "{text}");
    assert!(
        text.contains(&format!("revision {}", site.head())),
        "{text}"
    );
}
