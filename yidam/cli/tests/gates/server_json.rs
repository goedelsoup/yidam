//! `server.json` is what the MCP registry is told about `yidam serve --mcp` (#2279).
//!
//! The file is validated against the registry's own schema, vendored at the dated URL the
//! file names (`2025-12-11`, the newest dated release when this was written; the registry
//! keeps those immutable). It is held to the version in `yidam/cli/Cargo.toml` because the
//! cli tag publishes it, and a registry entry that says `0.31.0` for a `0.32.0` release is
//! a silent wrong answer: the publish succeeds.
//!
//! The package is the crate, not an `.mcpb` bundle. The registry wants a `fileSha256` for a
//! bundle, which does not exist until the release has built it, so a tracked file could only
//! hold the previous release's hash. The crate has no such hash, and the registry verifies
//! it by finding `mcp-name: <name>` in the README crates.io renders — held here too.

use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(rel: &str) -> String {
    let p = root().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{} unreadable: {e}", p.display()))
}

fn server() -> serde_json::Value {
    serde_json::from_str(&read("server.json")).expect("server.json is JSON")
}

fn crate_version() -> String {
    read("yidam/cli/Cargo.toml")
        .lines()
        .find_map(|l| {
            l.strip_prefix("version = \"")
                .and_then(|r| r.strip_suffix('"'))
        })
        .expect("yidam/cli/Cargo.toml declares a version")
        .to_string()
}

#[test]
fn server_json_validates_against_the_registry_schema() {
    let schema: serde_json::Value =
        serde_json::from_str(&read("yidam/cli/tests/fixtures/server.schema.json")).unwrap();
    let doc = server();
    assert_eq!(
        doc["$schema"].as_str(),
        schema["$id"].as_str().or(Some(
            "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json"
        )),
        "server.json names a schema other than the vendored one"
    );
    let validator = jsonschema::validator_for(&schema).expect("the vendored schema compiles");
    let errors: Vec<String> = validator.iter_errors(&doc).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "server.json is not valid: {errors:#?}");
}

#[test]
fn server_json_version_is_the_crate_version() {
    let want = crate_version();
    let doc = server();
    assert_eq!(
        doc["version"].as_str(),
        Some(want.as_str()),
        "server.json `version` disagrees with yidam/cli/Cargo.toml; the cli tag publishes it"
    );
    let cargo: Vec<_> = doc["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .filter(|p| p["registryType"] == "cargo")
        .collect();
    assert_eq!(cargo.len(), 1, "exactly one cargo package, the crate");
    assert_eq!(cargo[0]["identifier"], "yidam");
    assert_eq!(cargo[0]["version"].as_str(), Some(want.as_str()));
    assert_eq!(cargo[0]["registryBaseUrl"], "https://crates.io");
}

#[test]
fn server_json_launches_the_stdio_server() {
    let doc = server();
    let p = &doc["packages"][0];
    assert_eq!(p["transport"]["type"], "stdio");
    let args: Vec<_> = p["packageArguments"]
        .as_array()
        .expect("packageArguments")
        .iter()
        .map(|a| a["value"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(args, ["serve", "--mcp"]);
}

#[test]
fn the_readme_carries_the_name_the_registry_looks_for() {
    let name = server()["name"].as_str().unwrap().to_string();
    assert_eq!(
        name, "io.github.goedelsoup/yidam",
        "the GitHub namespace is the owner's"
    );
    assert!(
        read("README.md").contains(&format!("`mcp-name: {name}`")),
        "README.md (the crate's readme) lacks `mcp-name: {name}` as visible text; crates.io \
         strips HTML comments, so the registry would refuse the package"
    );
}

#[test]
fn the_cli_release_publishes_it_and_forks_cannot() {
    let text = read(".github/workflows/publish-crates.yml");
    let wf: yidam_core::yaml::Value = yidam_core::yaml::from_str(&text).expect("workflow parses");
    let job = &wf["jobs"]["registry"];
    assert_eq!(
        job["needs"].as_str(),
        Some("publish"),
        "after the crate exists"
    );
    let cond = job["if"].as_str().expect("registry job is conditional");
    assert!(
        cond.contains("github.repository == 'goedelsoup/yidam'"),
        "fork guard: {cond}"
    );
    assert!(cond.contains("refs/tags/cli/v"), "cli tags only: {cond}");
    assert_eq!(job["permissions"]["id-token"].as_str(), Some("write"));
    assert!(
        text.contains("login github-oidc"),
        "OIDC, not a stored token"
    );
}
