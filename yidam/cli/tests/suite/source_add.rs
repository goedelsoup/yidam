//! `yidam source list`, `search` and `add`, end to end (RFC-0048 §4, #1316).
//!
//! Every run here is `--offline` or is refused before it asks, so the suite makes no request.
//! The environment a pack's transport reads is cleared on every run and set only where a test
//! means it: a developer with `YIDAM_CONTACT` exported would otherwise see a different report.

use crate::common;

use std::path::Path;

const ENV: &[&str] = &["YIDAM_CONTACT", "CROSSREF_TOKEN"];

fn yidam(root: &Path, args: &[&str], env: &[(&str, &str)]) -> common::Run {
    let mut cmd = crate::common::yidam();
    cmd.args(["source", "--root"]).arg(root).args(args);
    for k in ENV {
        cmd.env_remove(k);
    }
    for (k, v) in env {
        cmd.env(k, v);
    }
    common::Run::of(&mut cmd)
}

fn json(root: &Path, args: &[&str], env: &[(&str, &str)]) -> serde_json::Value {
    let mut all = args.to_vec();
    all.extend(["--format", "json"]);
    let r = yidam(root, &all, env);
    assert_eq!(r.code, 0, "{}", r.said());
    serde_json::from_str(&r.said()).unwrap_or_else(|e| panic!("not JSON ({e}): {}", r.said()))
}

pub(super) fn git(dir: &Path, args: &[&str]) -> String {
    common::git::out_at(dir, args, common::git::FIXTURE_DATE)
}

/// A committed corpus holding one pack, `scholarly`, with `manifest`. `source_import`
/// drafts over the same corpus.
pub(super) fn corpus(manifest: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".yidam/decisions")).unwrap();
    std::fs::create_dir_all(root.join(".yidam/catalog")).unwrap();
    std::fs::write(root.join(".yidam/decisions/.keep"), "").unwrap();
    let pack = root.join(".yidam/sources/scholarly");
    std::fs::create_dir_all(pack.join("transforms")).unwrap();
    std::fs::create_dir_all(pack.join("fixtures")).unwrap();
    std::fs::write(pack.join("pack.toml"), manifest).unwrap();
    std::fs::write(pack.join("entry.md"), ENTRY).unwrap();
    std::fs::write(pack.join("transforms/crossref.glu"), CROSSREF).unwrap();
    std::fs::write(pack.join("fixtures/crossref-tvst.json"), TVST).unwrap();
    std::fs::write(pack.join("fixtures/crossref-search.json"), SEARCH).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "runner@test"]);
    git(root, &["config", "user.name", "Runner"]);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "init"]);
    dir
}

pub(super) const GOOD: &str = r#"[pack]
name        = "scholarly"
version     = "0.1.2"
description = "Papers, by DOI and PMCID."

[scheme.doi]
pattern  = '^10\.(?P<registrant>\d{4,9})/\S+$'
type     = "paper"
resolve  = { template = "https://api.crossref.org/works/{id}", media = "application/json" }
describe = "transforms/crossref.glu"
then     = [{ scheme = "pmc", from = "describe.pmcid" }]

[scheme.pmc]
pattern = '^PMC\d+$'
type    = "paper"
resolve = { template = "https://www.ebi.ac.uk/europepmc/webservices/rest/{id}/fullTextXML" }

[transport]
contact      = "required"
min_interval = "100ms"
auth         = [{ env = "CROSSREF_TOKEN", header = "Crossref-Plus-API-Token", prefix = "Bearer ", host = "api.crossref.org" }]

[defaults]
ttl_days = 365

[search]
scheme   = "doi"
template = "https://api.crossref.org/works?query={query}&rows={limit}"
media    = "application/json"
items    = "message/items/*"
id       = "DOI"
title    = "title/0"
fixtures = { "retinal imaging" = "crossref-search.json" }

[fixtures]
"doi:10.1167/tvst.8.5.14" = "crossref-tvst.json"
"#;

const ENTRY: &str = "# scholarly\n\n## What it is\n\n<!-- prompt -->\n\n## What was read\n\n\
                     <!-- prompt -->\n";

/// A describe over a Crossref work: its first title, and its PMCID when it has one.
const CROSSREF: &str = r#"\p ->
    let same : String -> String -> Bool = \a b -> a == b
    let pick name acc f =
        match acc with
        | Some found -> Some found
        | None -> if same f.path name then Some f.value else None
    let text : String -> Option String = \name ->
        match array.foldable.foldl (pick name) None p.fields with
        | Some (Text s) -> Some s
        | _ -> None
    let ids =
        match text "message/pmcid" with
        | Some d -> [{ key = "pmcid", value = d }]
        | None -> []
    { name = text "message/title/0", kind = None, date = None, description = None, identifiers = ids }
"#;

const TVST: &str = r#"{"message": {"title": ["Retinal Imaging"], "pmcid": "PMC6762077"}}"#;

const SEARCH: &str = r#"{"message": {"items": [
    {"DOI": "10.1167/tvst.8.5.14", "title": ["Retinal Imaging"]},
    {"title": ["Listed without an identifier"]},
    {"DOI": "10.1000/xyz", "title": ["Another"]},
    {"DOI": "10.1000/abc"}
]}}"#;

const DOI: &str = "doi:10.1167/tvst.8.5.14";

// ── list ─────────────────────────────────────────────────────────────────────────────────

#[test]
fn list_names_each_need_and_whether_it_is_met_and_never_a_value() {
    let dir = corpus(GOOD);
    let bare = json(dir.path(), &["list"], &[]);
    let p = &bare["source_packs"][0];
    assert_eq!(p["name"], "scholarly");
    assert_eq!(p["search"], "doi");
    assert_eq!(p["needs"]["contact"], "required");
    assert_eq!(p["needs"]["contact_set"], false);
    assert_eq!(p["needs"]["auth"][0]["var"], "CROSSREF_TOKEN");
    assert_eq!(p["needs"]["auth"][0]["set"], false);
    assert_eq!(p["ready"], false);
    let schemes: Vec<&str> = p["schemes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["scheme"].as_str().unwrap())
        .collect();
    assert_eq!(schemes, ["doi", "pmc"]);
    assert_eq!(p["schemes"][0]["then"][0], "pmc");

    let env = [
        ("YIDAM_CONTACT", "me@example.org"),
        ("CROSSREF_TOKEN", "s3cret-token"),
    ];
    let set = json(dir.path(), &["list"], &env);
    assert_eq!(set["source_packs"][0]["ready"], true);
    let text = yidam(dir.path(), &["list"], &env);
    assert_eq!(text.code, 0, "{}", text.said());
    for (_, v) in env {
        assert!(
            !text.said().contains(v),
            "a value was printed:\n{}",
            text.said()
        );
        assert!(!set.to_string().contains(v), "a value was reported: {set}");
    }
    assert!(
        text.said().contains("CROSSREF_TOKEN is set"),
        "{}",
        text.said()
    );
}

/// A set variable is not a reason, so the text says what is.
#[test]
fn list_says_why_a_pack_is_not_ready() {
    let dir = corpus(&GOOD.replace(", host = \"api.crossref.org\"", ""));
    let env = [
        ("YIDAM_CONTACT", "me@example.org"),
        ("CROSSREF_TOKEN", "s3cret-token"),
    ];
    let said = yidam(dir.path(), &["list"], &env).said();
    assert!(said.contains("CROSSREF_TOKEN is set"), "{said}");
    assert!(
        said.contains("does not say which host `CROSSREF_TOKEN` is for"),
        "{said}"
    );
    assert!(!said.contains("s3cret-token"), "{said}");
}

/// A `[licence]` table, as `legislation-uk` writes one (#1682).
const LICENCE: &str = r#"
[licence]
name        = "Open Government Licence v3.0"
id          = "OGL-UK-3.0"
url         = "https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/"
attribution = "Contains public sector information licensed under the Open Government Licence v3.0."
exclusions  = ["personal data"]
"#;

#[test]
fn list_shows_a_packs_licence_and_its_attribution() {
    let dir = corpus(&format!("{GOOD}{LICENCE}"));
    let report = json(dir.path(), &["list"], &[]);
    let l = &report["source_packs"][0]["licence"];
    assert_eq!(l["name"], "Open Government Licence v3.0");
    assert_eq!(l["id"], "OGL-UK-3.0");
    assert_eq!(
        l["url"],
        "https://www.nationalarchives.gov.uk/doc/open-government-licence/version/3/"
    );
    assert_eq!(
        l["attribution"],
        "Contains public sector information licensed under the Open Government Licence v3.0."
    );
    assert_eq!(l["exclusions"][0], "personal data");
    let text = yidam(dir.path(), &["list"], &[]);
    assert_eq!(text.code, 0, "{}", text.said());
    assert!(text.said().contains("OGL-UK-3.0"), "{}", text.said());
    assert!(
        text.said()
            .contains("attribution    Contains public sector information licensed"),
        "{}",
        text.said()
    );
    assert!(
        text.said().contains("not covered    personal data"),
        "{}",
        text.said()
    );
}

/// A pack that states no licence still loads, and says nothing rather than guessing.
#[test]
fn list_reports_no_licence_for_a_pack_that_states_none() {
    let dir = corpus(GOOD);
    let report = json(dir.path(), &["list"], &[]);
    assert!(report["source_packs"][0]["licence"].is_null(), "{report}");
    assert!(!yidam(dir.path(), &["list"], &[]).said().contains("licence"));
}

#[test]
fn list_with_no_packs_says_so() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".yidam/decisions")).unwrap();
    let r = yidam(dir.path(), &["list"], &[]);
    assert_eq!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("No enabled source packs"), "{}", r.said());
}

// ── search ───────────────────────────────────────────────────────────────────────────────

#[test]
fn search_offline_prints_the_identifiers_its_fixture_answers_and_writes_nothing() {
    let dir = corpus(GOOD);
    let before = git(dir.path(), &["status", "--porcelain"]);
    let r = json(
        dir.path(),
        &["search", "scholarly", "retinal imaging", "--offline"],
        &[],
    );
    let s = &r["search"];
    assert_eq!(s["answered"], "fixture");
    assert_eq!(
        s["url"],
        "https://api.crossref.org/works?query=retinal%20imaging&rows=10"
    );
    let ids: Vec<&str> = s["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["identifier"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [DOI, "doi:10.1000/xyz", "doi:10.1000/abc"]);
    assert_eq!(s["candidates"][0]["title"], "Retinal Imaging");

    let two = json(
        dir.path(),
        &[
            "search",
            "scholarly",
            "retinal imaging",
            "--offline",
            "--limit",
            "2",
        ],
        &[],
    );
    assert_eq!(two["search"]["candidates"].as_array().unwrap().len(), 2);
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), before);
}

#[test]
fn search_refuses_to_ask_a_publisher_whose_needs_are_unmet() {
    let dir = corpus(GOOD);
    let r = yidam(dir.path(), &["search", "scholarly", "anything"], &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("YIDAM_CONTACT"), "{}", r.said());
    assert!(r.said().contains("was not asked"), "{}", r.said());
}

#[test]
fn search_offline_names_the_queries_a_pack_recorded() {
    let dir = corpus(GOOD);
    let r = yidam(
        dir.path(),
        &["search", "scholarly", "glaucoma", "--offline"],
        &[],
    );
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("`retinal imaging`"), "{}", r.said());
}

#[test]
fn search_names_the_packs_there_are_and_a_pack_with_no_search() {
    let dir = corpus(GOOD);
    let r = yidam(dir.path(), &["search", "scolarly", "x", "--offline"], &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("scholarly"), "{}", r.said());

    let start = GOOD.find("[search]").unwrap();
    let end = GOOD.find("[fixtures]").unwrap();
    let without = format!("{}{}", &GOOD[..start], &GOOD[end..]);
    let dir = corpus(&without);
    let r = yidam(dir.path(), &["search", "scholarly", "x", "--offline"], &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("declares no [search]"), "{}", r.said());
}

// ── add ──────────────────────────────────────────────────────────────────────────────────

fn entry_path(report: &serde_json::Value) -> String {
    report["drafts"][0]["path"].as_str().unwrap().to_string()
}

#[test]
fn add_commits_one_draft_entry_obtained_false_and_nothing_else() {
    let dir = corpus(GOOD);
    let root = dir.path();
    let r = json(root, &["add", DOI, "--offline"], &[]);
    let rel = entry_path(&r);
    assert!(rel.starts_with(".yidam/catalog/"), "{rel}");
    assert_eq!(r["drafts"][0]["written"], true);

    assert_eq!(
        git(root, &["log", "-1", "--format=%s"]),
        format!(
            "catalog: {} from {DOI}",
            r["drafts"][0]["entry"].as_str().unwrap()
        )
    );
    assert_eq!(
        git(root, &["log", "-1", "--format=%an <%ae>"]),
        "yidam catalog <catalog@yidam>"
    );
    assert_eq!(
        git(root, &["show", "--name-only", "--format=", "HEAD"]),
        rel,
        "the commit touched something besides the entry"
    );
    assert_eq!(git(root, &["status", "--porcelain"]), "");

    let text = std::fs::read_to_string(root.join(&rel)).unwrap();
    assert!(text.contains("obtained: false\n"), "{text}");
    assert!(!text.contains("obtained: true"), "{text}");
    assert!(text.contains("type: paper\n"), "{text}");
    assert!(text.contains("ttl_days: 365\n"), "{text}");
    assert!(text.contains("  - kind: identifier\n"), "{text}");
    assert!(text.contains(&format!("value: {DOI}")), "{text}");
    assert!(text.contains("## What was read"), "{text}");
    assert!(
        !text.contains("# scholarly"),
        "the pack's own title was kept: {text}"
    );

    // The entry is one `catalog lint` reads as a catalog entry.
    let fm = text.split("---").nth(1).unwrap();
    let parsed: yidam_core::yaml::Value = yidam_core::yaml::from_str(fm).unwrap();
    assert_eq!(parsed["obtained"], yidam_core::yaml::Value::Bool(false));
}

#[test]
fn add_refuses_an_identifier_already_catalogued() {
    let dir = corpus(GOOD);
    json(dir.path(), &["add", DOI, "--offline"], &[]);
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let r = yidam(dir.path(), &["add", DOI, "--offline"], &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(r.said().contains("already catalogued"), "{}", r.said());
    assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head);
}

#[test]
fn add_writes_nothing_when_any_identifier_is_refused() {
    let dir = corpus(GOOD);
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    for bad in ["isbn:123", "doi:not-a-doi", "no-scheme"] {
        let r = yidam(dir.path(), &["add", DOI, bad, "--offline"], &[]);
        assert_ne!(r.code, 0, "{bad}: {}", r.said());
        assert!(
            r.said().contains("nothing was written"),
            "{bad}: {}",
            r.said()
        );
        assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head, "{bad}");
        assert_eq!(git(dir.path(), &["status", "--porcelain"]), "", "{bad}");
    }
}

/// `catalog-fetch` refuses a blocked pack's identifiers, so an entry `add` wrote for one would
/// carry a location nothing can follow. `--offline` changes nothing: the block is the pack's.
#[test]
fn add_refuses_an_identifier_its_pack_declares_blocked() {
    let dir = corpus(&GOOD.replace(
        "[transport]\n",
        "[transport]\nblocked      = \"terms forbid automated access\"\n",
    ));
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let r = yidam(dir.path(), &["add", DOI, "--offline"], &[]);
    assert_ne!(r.code, 0, "{}", r.said());
    assert!(
        r.said().contains("terms forbid automated access"),
        "{}",
        r.said()
    );
    assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head);
}

#[test]
fn add_dry_run_reports_the_draft_and_writes_nothing() {
    let dir = corpus(GOOD);
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    let r = json(dir.path(), &["add", DOI, "--offline", "--dry-run"], &[]);
    assert_eq!(r["drafts"][0]["written"], false);
    assert!(r["drafts"][0]["commit"].is_null());
    assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]), head);
    assert_eq!(git(dir.path(), &["status", "--porcelain"]), "");

    let both = yidam(dir.path(), &["add", DOI, "--fetch", "--dry-run"], &[]);
    assert_ne!(both.code, 0, "{}", both.said());
}

#[test]
fn add_gives_two_identifiers_two_entries_and_two_commits() {
    let dir = corpus(GOOD);
    let r = json(
        dir.path(),
        &["add", DOI, "doi:10.1000/xyz", "--offline"],
        &[],
    );
    let drafts = r["drafts"].as_array().unwrap();
    assert_eq!(drafts.len(), 2);
    assert_ne!(drafts[0]["path"], drafts[1]["path"]);
    assert_eq!(git(dir.path(), &["rev-list", "--count", "HEAD"]), "3");
}

/// Without transforms, nothing reads the answer, so the draft is the pack's templates and
/// the `then` it could not follow is named rather than dropped.
#[cfg(not(feature = "source-transforms"))]
#[test]
fn add_without_transforms_drafts_from_templates_and_names_what_it_did_not_follow() {
    let dir = corpus(GOOD);
    let r = json(dir.path(), &["add", DOI, "--offline"], &[]);
    let d = &r["drafts"][0];
    assert!(d["answered"].is_null(), "{d}");
    assert_eq!(d["locations"].as_array().unwrap().len(), 1, "{d}");
    let unfollowed = d["unfollowed"].to_string();
    assert!(unfollowed.contains("pmc"), "{unfollowed}");
}

/// With transforms, the describe names the title and the PMCID, and the PMCID becomes the
/// entry's second location.
#[cfg(feature = "source-transforms")]
#[test]
fn add_follows_then_and_titles_the_entry_from_the_describe() {
    let dir = corpus(GOOD);
    let r = json(dir.path(), &["add", DOI, "--offline"], &[]);
    let d = &r["drafts"][0];
    assert_eq!(d["answered"], "fixture");
    assert_eq!(d["entry"], "retinal-imaging");
    let ids: Vec<&str> = d["locations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["identifier"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [DOI, "pmc:PMC6762077"]);
    let text = std::fs::read_to_string(dir.path().join(entry_path(&r))).unwrap();
    assert!(text.contains("# Retinal Imaging\n"), "{text}");
    assert!(text.contains("named by"), "{text}");
}

/// A catalog scheme, offline: the recorded `data.json` is read for the dataset's file, and
/// the entry is written pinned to it.
#[test]
fn add_offline_reads_a_recorded_catalog_and_pins_the_file() {
    let manifest = GOOD
        .replace(
            "[transport]",
            "[scheme.cms]\npattern = '^[0-9a-f-]{36}$'\ntype    = \"dataset\"\n\
             resolve = { dcat = \"data.cms.gov\", media = \"text/csv\" }\n\n[transport]",
        )
        .replace(
            "[fixtures]\n",
            "[fixtures]\n\"cms:6a3aa708-3c9f-4c1a-8b8d-9d0c1d1e6b1a\" = \"cms-data.json\"\n",
        );
    let dir = corpus(&manifest);
    std::fs::write(
        dir.path().join(".yidam/sources/scholarly/fixtures/cms-data.json"),
        r#"{"dataset": [{"identifier": "6a3aa708-3c9f-4c1a-8b8d-9d0c1d1e6b1a",
            "distribution": [{"mediaType": "text/csv", "downloadURL": "https://data.cms.gov/files/a.csv"}]}]}"#,
    )
    .unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "a catalog fixture"]);

    let id = "cms:6a3aa708-3c9f-4c1a-8b8d-9d0c1d1e6b1a";
    let r = json(dir.path(), &["add", id, "--offline"], &[]);
    let d = &r["drafts"][0];
    assert_eq!(d["identifier"], id, "{d}");
    assert_eq!(d["locations"][0]["identifier"], format!("{id}@files/a.csv"));
    assert_eq!(d["locations"][0]["url"], "https://data.cms.gov/files/a.csv");
    let text = std::fs::read_to_string(dir.path().join(entry_path(&r))).unwrap();
    assert!(text.contains(&format!("value: {id}@files/a.csv")), "{text}");
    assert!(
        text.contains("pinned to the file https://data.cms.gov/data.json listed"),
        "{text}"
    );
}

/// A mutable identifier, offline: the recorded answer to its pin read is the revision the
/// title named, and the entry is written pinned to it (#1343). A second add of the title
/// finds that entry.
#[test]
fn add_offline_reads_a_recorded_pin_and_writes_the_pinned_identifier() {
    let manifest = GOOD
        .replace(
            "[transport]",
            "[scheme.wikipedia]\n\
             pattern = '^(?P<lang>[a-z]+)/(?P<title>[^\\s@#]+)@(?P<pin>\\d+)$'\n\
             type    = \"document\"\n\
             resolve = { template = \"https://{lang}.wikipedia.org/w/index.php?oldid={pin}&action=raw\" }\n\
             pin     = { mutable = '^(?P<lang>[a-z]+)/(?P<title>[^\\s@#]+)$', \
             read = \"https://{lang}.wikipedia.org/w/api.php?titles={title}\", \
             media = \"application/json\", value = \"query/pages/0/revisions/0/revid\", \
             pinned = \"{lang}/{title}@{pin}\" }\n\n[transport]",
        )
        .replace(
            "[fixtures]\n",
            "[fixtures]\n\"wikipedia:en/Allen_County,_Ohio\" = \"revid.json\"\n",
        );
    let dir = corpus(&manifest);
    std::fs::write(
        dir.path()
            .join(".yidam/sources/scholarly/fixtures/revid.json"),
        r#"{"query": {"pages": [{"revisions": [{"revid": 1375157827}]}]}}"#,
    )
    .unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "a pin read fixture"]);

    let id = "wikipedia:en/Allen_County,_Ohio";
    let pinned = "wikipedia:en/Allen_County,_Ohio@1375157827";
    let r = json(dir.path(), &["add", id, "--offline"], &[]);
    let d = &r["drafts"][0];
    assert_eq!(d["identifier"], id, "{d}");
    assert_eq!(d["answered"], "fixture", "{d}");
    assert_eq!(d["locations"][0]["identifier"], pinned);
    assert_eq!(
        d["locations"][0]["url"],
        "https://en.wikipedia.org/w/index.php?oldid=1375157827&action=raw"
    );
    let text = std::fs::read_to_string(dir.path().join(entry_path(&r))).unwrap();
    assert!(text.contains(&format!("value: {pinned}")), "{text}");
    assert!(
        text.contains(&format!("pinned to what `{id}` named")),
        "{text}"
    );

    let again = yidam(dir.path(), &["add", id, "--offline"], &[]);
    assert_ne!(again.code, 0);
    assert!(
        again.said().contains("already catalogued"),
        "{}",
        again.said()
    );
}

// ── the report contract ──────────────────────────────────────────────────────────────────

/// `report_goldens` reaches none of these three: its fixture holds no pack, and `add` commits.
/// So the paths each emits over a staged pack are held to report.schema.json here, both ways.
fn hold_source_add_reports() {
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            common::repo_root().join("yidam/sdks/parity/fixtures/reports/report.schema.json"),
        )
        .unwrap(),
    )
    .unwrap();
    // `blocked` reaches `needs.blocked` in the list. `add` refuses a blocked pack's
    // identifiers, so it runs over the same pack unblocked.
    // `[licence]` reaches `licence` and each of its fields.
    let blocked = corpus(&format!(
        "{}{LICENCE}",
        GOOD.replace(
            "[transport]\n",
            "[transport]\nblocked      = \"terms forbid automated access\"\n",
        )
    ));
    let dir = corpus(GOOD);
    // A pack that came with the template, and does not need a contact.
    let vendored = corpus(GOOD);
    let optional = GOOD.replace("\"required\"", "\"optional\"");
    let from = vendored.path().join(".yidam/sources/scholarly");
    let to = vendored.path().join(".yidam/.vendor/sources/scholarly");
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    std::fs::rename(&from, &to).unwrap();
    std::fs::write(to.join("pack.toml"), optional).unwrap();
    // A publisher on this machine, so a search can ask one.
    let body = SEARCH.as_bytes();
    let mut answer = format!(
        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
         connection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    answer.extend_from_slice(body);
    let (port, served) = crate::catalog_fetch::serve_bytes(vec![answer]);
    let asked = corpus(
        &GOOD
            .replace("contact      = \"required\"\n", "")
            .replace("host = \"api.crossref.org\"", "host = \"127.0.0.1\"")
            .replace(
                "https://api.crossref.org",
                &format!("http://127.0.0.1:{port}"),
            ),
    );
    let network = json(
        asked.path(),
        &["search", "scholarly", "retinal imaging"],
        &[("CROSSREF_TOKEN", "t")],
    );
    served.join().unwrap();
    let reports = [
        ("source list", json(blocked.path(), &["list"], &[])),
        ("source list", json(vendored.path(), &["list"], &[])),
        ("source search", network),
        (
            "source search",
            json(
                dir.path(),
                &["search", "scholarly", "retinal imaging", "--offline"],
                &[],
            ),
        ),
        (
            "source add",
            json(
                dir.path(),
                &["add", DOI, "doi:10.1000/xyz", "--offline"],
                &[],
            ),
        ),
    ];
    let mut emitted = std::collections::BTreeSet::new();
    for (command, report) in &reports {
        let mut mine = std::collections::BTreeSet::new();
        common::paths_of(report, "", &mut mine);
        for path in &mine {
            assert!(
                common::declares(&schema, path),
                "`{command}` emits `{path}`, which report.schema.json does not declare"
            );
        }
        emitted.extend(mine);
    }
    let of = |command| {
        let mine = reports.iter().filter(move |(c, _)| *c == command);
        mine.map(|(_, report)| report)
    };
    common::assert_emits("source list", of("source list"), &[]);
    common::assert_declared("source list", of("source list"));
    common::assert_field_printed("source list", "source_packs", of("source list"), &[]);
    common::assert_emits("source search", of("source search"), &[]);
    common::assert_shape("source search", of("source search"), &[]);
    common::assert_emits("source add", of("source add"), &[]);
    // Only a transform fills a draft's date and description, and the pack's has neither to give.
    // `catalog_fetch.rs` drafts from a publisher that answers.
    let mut unreached = vec![
        "drafts[].draft.date",
        "drafts[].draft.description",
        "drafts[].answered = network",
    ];
    // A pack's transform fills a draft, and a build without them leaves it unanswered.
    if cfg!(not(feature = "source-transforms")) {
        unreached.extend([
            "drafts[].answered",
            "drafts[].draft.by",
            "drafts[].draft.identifiers[]",
            "drafts[].draft.name",
            "drafts[].locations[].via",
            "drafts[].answered = fixture",
        ]);
    }
    let fetches = crate::catalog_fetch::source_add_fetches();
    let added = of("source add").chain(&fetches);
    common::assert_shape("source add", added, &unreached);
    for key in ["source_packs", "drafts"] {
        let items = &schema["properties"][key]["items"]["properties"];
        for field in items.as_object().unwrap().keys() {
            let path = format!("{key}[].{field}");
            assert!(
                emitted.contains(&path),
                "the schema declares `{path}` and nothing emits it"
            );
        }
    }
    for field in schema["properties"]["search"]["properties"]
        .as_object()
        .unwrap()
        .keys()
    {
        let path = format!("search.{field}");
        assert!(
            emitted.contains(&path),
            "the schema declares `{path}` and nothing emits it"
        );
    }
}

#[test]
#[cfg(not(feature = "source-transforms"))]
fn every_emitted_field_is_declared_in_the_schema() {
    hold_source_add_reports();
}

/// The same in a build with transforms. The name is this build's own, so a pull request runs it
/// (`feature_tests.rs`).
#[test]
#[cfg(feature = "source-transforms")]
fn every_field_a_build_with_transforms_emits_is_declared() {
    hold_source_add_reports();
}
